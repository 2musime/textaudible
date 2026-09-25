import { useEffect, useMemo, useRef, useState } from "react";
import { ask, open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import ErrorPanel from "./ErrorPanel";
import Editor from "./Editor";
import FolderPicker from "./FolderPicker";
import Keys from "./Keys";
import Player, { type PlayerHandle } from "./Player";
import { CheckIcon, PlayIcon, SpeakerIcon, StopIcon } from "./icons";
import { voiceLabel, voiceMeta } from "./voices";
import {
  cancelPreview,
  cancelRender,
  estimateScript,
  formatDuration,
  formatWait,
  onRenderProgress,
  outputAudio,
  previewLine,
  readScript,
  rememberedScript,
  rememberScript,
  saveScript,
  voiceSample,
  renderScript,
  toUiError,
  wavToUrl,
  type LineOutcome,
  type LineSpec,
  type ScriptEstimate,
  type Settings,
  type UiError,
} from "./api";

/**
 * FR-4.12, framed as intent: the full script, or a sample of its opening.
 * `limitSecs` is still the stored value; `null` is the full script.
 */
const SAMPLES = [60, 180, 300];
/** A full script past this gets a gentle warning; past the cap it is refused. */
const LONG_SECS = 10 * 60;
const MAX_SECS = 30 * 60;

/** The backend reports UTF-8 byte offsets; the editor counts UTF-16 units. */
function byteToIndex(text: string, byteOffset: number): number {
  const enc = new TextEncoder();
  let bytes = 0;
  let i = 0;
  for (const ch of text) {
    if (bytes >= byteOffset) break;
    bytes += enc.encode(ch).length;
    i += ch.length;
  }
  return i;
}

/** With no progress for this long, say the render is still going. */
const STALL_MS = 60_000;

/**
 * The workspace: write, hear one line, render the lot.
 *
 * One editor, not two. An earlier version had a separate single line box for
 * preview and a script box for rendering, which meant copying text between
 * them. Nobody writes that way, so Preview now acts on the line the cursor is
 * in.
 */
export default function Studio({
  voices,
  voice,
  onVoiceChange,
  ready,
  exportDir,
  onChooseFolder,
  onRestartEngine,
  settings,
  onSettings,
  openRequest,
  focusRequest,
}: {
  voices: string[];
  voice: string;
  onVoiceChange: (v: string) => void;
  ready: boolean;
  exportDir: string | null;
  onChooseFolder: () => void;
  onRestartEngine: () => void;
  /** Saved preferences; every change here persists (settings.rs). */
  settings: Settings;
  onSettings: (patch: Partial<Settings>) => void;
  /** Bumped by the welcome page: open a script, or focus the editor. */
  openRequest: number;
  focusRequest: number;
}) {
  const [script, setScript] = useState("");
  // The file the script came from or was last saved to, and whether it has
  // changed since.
  const [file, setFile] = useState<string | null>(null);
  const [dirty, setDirty] = useState(false);
  const restored = useRef(false);
  const [caret, setCaret] = useState(0);
  const speed = settings.speed;
  const setSpeed = (speed: number) => onSettings({ speed });
  const pauseMs = settings.pauseMs;
  const setPauseMs = (pauseMs: number) => onSettings({ pauseMs });
  const overwrite = settings.overwrite;
  const limit = settings.limitSecs;
  const setLimit = (limitSecs: number | null) => onSettings({ limitSecs });
  const singleFile = settings.singleFile;
  // Speed and pause stay folded into one line until asked for.
  const [tuning, setTuning] = useState(false);
  // Choosing Sample again returns to the last sample length used.
  const lastSample = useRef(limit ?? 300);
  useEffect(() => {
    if (limit !== null) lastSample.current = limit;
  }, [limit]);
  const setSingleFile = (singleFile: boolean) => onSettings({ singleFile });
  const [estimate, setEstimate] = useState<ScriptEstimate | null>(null);
  const estimateId = useRef(0);
  const editorRef = useRef<HTMLTextAreaElement | null>(null);

  const [previewing, setPreviewing] = useState(false);
  const [rendering, setRendering] = useState(false);
  const [done, setDone] = useState(0);
  const [total, setTotal] = useState(0);
  const [outcomes, setOutcomes] = useState<Record<number, LineOutcome>>({});
  const [summary, setSummary] = useState<string | null>(null);
  const [error, setError] = useState<UiError | null>(null);
  const [stopping, setStopping] = useState(false);
  const [stalled, setStalled] = useState(false);
  const lastProgress = useRef(0);
  // Speech-weighted progress: estimated seconds said so far, of the total.
  const [work, setWork] = useState({ done: 0, total: 0 });
  const renderStarted = useRef(0);
  const [elapsed, setElapsed] = useState(0);
  // Each preview gets a number; a reply for an older number is ignored, so
  // Stop takes effect at once even if the engine answers later.
  const previewId = useRef(0);

  const [audioUrl, setAudioUrl] = useState<string | null>(null);
  const [wav, setWav] = useState<number[] | Uint8Array | null>(null);
  const [playerLabel, setPlayerLabel] = useState<string | null>(null);
  const [playerDetail, setPlayerDetail] = useState<string | null>(null);
  // Previews play at once; a finished file waits for "Play result".
  const [autoPlay, setAutoPlay] = useState(true);
  const [resultReady, setResultReady] = useState(false);
  // "Saved" on the main button, until anything that would change the output
  // changes.
  const [justSaved, setJustSaved] = useState(false);
  const [sampling, setSampling] = useState(false);
  const player = useRef<PlayerHandle | null>(null);
  const lastTook = useRef(0);
  const unlisten = useRef<(() => void) | null>(null);

  useEffect(() => {
    onRenderProgress((p) => {
      lastProgress.current = Date.now();
      setStalled(false);
      if (p.event === "started") {
        setTotal(p.total);
        setDone(0);
        setOutcomes({});
        setSummary(null);
        setWork({ done: 0, total: 0 });
      } else if (p.event === "planned") {
        setWork({ done: 0, total: p.est_secs });
      } else if (p.event === "segment") {
        setWork({ done: p.done_secs, total: p.est_secs });
      } else if (p.event === "line") {
        setDone((d) => d + 1);
        setOutcomes((o) => ({ ...o, [p.index]: p.outcome }));
      } else {
        const took = (Date.now() - renderStarted.current) / 1000;
        // One-file renders report lines as written into the same file, so
        // count files, not lines.
        const bits = [
          p.file
            ? "Saved as one file"
            : `${p.written} file${p.written === 1 ? "" : "s"} written`,
        ];
        if (p.output_secs > 0)
          bits.push(
            `${formatDuration(p.output_secs)} of speech made in ${formatDuration(took)}`,
          );
        if (p.failed) bits.push(`${p.failed} failed`);
        if (p.limit_reached) bits.push("stopped at the length limit");
        if (p.cancelled) bits.push("stopped early");
        // A clean one-file save is already said by the button and the
        // player; the notice is for what needs attention.
        const worthSaying =
          !p.file || p.failed > 0 || p.cancelled || p.limit_reached;
        setSummary(worthSaying ? bits.join(", ") : null);
        lastTook.current = took;
        setJustSaved(p.written > 0 && p.failed === 0 && !p.cancelled);
        setStopping(false);
        if (p.file) void loadResult(p.file, p.output_secs);
      }
    }).then((fn) => {
      unlisten.current = fn;
    });
    return () => unlisten.current?.();
  }, []);

  useEffect(() => {
    return () => {
      if (audioUrl) URL.revokeObjectURL(audioUrl);
    };
  }, [audioUrl]);

  useEffect(() => {
    if (!rendering) {
      setStalled(false);
      return;
    }
    const id = setInterval(() => {
      if (Date.now() - lastProgress.current > STALL_MS) setStalled(true);
      setElapsed((Date.now() - renderStarted.current) / 1000);
    }, 1_000);
    return () => clearInterval(id);
  }, [rendering]);

  const lines = useMemo(() => script.split("\n"), [script]);
  const spoken = lines.filter((l) => l.trim());

  // Which line the cursor sits in, so Preview has an obvious target.
  const caretLine = useMemo(() => {
    const before = script.slice(0, caret);
    return before.split("\n").length - 1;
  }, [script, caret]);
  const currentLine = lines[caretLine] ?? "";

  // Re-estimate after a pause in typing. Stale replies are dropped by number.
  useEffect(() => {
    if (spoken.length === 0) {
      setEstimate(null);
      return;
    }
    const id = ++estimateId.current;
    const timer = setTimeout(() => {
      const specs = lines.map((text) => ({
        text,
        speed,
        pause_after_ms: pauseMs,
      }));
      estimateScript(specs, voice, limit)
        .then((e) => {
          if (id === estimateId.current) setEstimate(e);
        })
        .catch(() => {
          // An estimate is advice; failing to make one must not block work.
          if (id === estimateId.current) setEstimate(null);
        });
    }, 400);
    return () => clearTimeout(timer);
  }, [lines, voice, speed, pauseMs, limit, spoken.length]);

  const tooLong =
    limit === null && estimate !== null && estimate.full_secs > MAX_SECS;

  function showCut() {
    const cut = estimate?.cut;
    const el = editorRef.current;
    if (!cut || !el) return;
    const before = lines.slice(0, cut.line).reduce((n, l) => n + l.length + 1, 0);
    const at = before + byteToIndex(lines[cut.line] ?? "", cut.offset);
    el.focus();
    el.setSelectionRange(at, script.length);
    setCaret(at);
  }

  // Opt-in only (C5): restore once at start, then keep the copy current.
  useEffect(() => {
    if (restored.current || !settings.rememberScript) return;
    restored.current = true;
    rememberedScript()
      .then((text) => {
        if (text) setScript((cur) => cur || text);
      })
      .catch(() => {});
  }, [settings.rememberScript]);

  useEffect(() => {
    if (!settings.rememberScript) return;
    restored.current = true;
    const t = setTimeout(() => {
      rememberScript(script).catch(() => {});
    }, 1000);
    return () => clearTimeout(t);
  }, [script, settings.rememberScript]);

  const filters = [{ name: "Text script", extensions: ["txt", "md"] }];

  async function openScript() {
    if (
      dirty &&
      script.trim() &&
      !(await ask("Replace the current script? Changes that are not saved will be lost.", {
        title: "Open a script",
        kind: "warning",
        okLabel: "Replace",
        cancelLabel: "Keep editing",
      }))
    ) {
      return;
    }
    try {
      const picked = await openDialog({ multiple: false, filters });
      if (typeof picked !== "string") return;
      setScript(await readScript(picked));
      setFile(picked);
      setDirty(false);
      setCaret(0);
    } catch (e) {
      setError(toUiError(e));
    }
  }

  async function saveCurrent(as = false) {
    try {
      let target = as ? null : file;
      if (!target) {
        const picked = await saveDialog({
          filters,
          defaultPath: file ?? "script.txt",
        });
        if (!picked) return;
        target = /\.(txt|md)$/i.test(picked) ? picked : `${picked}.txt`;
      }
      await saveScript(target, script);
      setFile(target);
      setDirty(false);
    } catch (e) {
      setError(toUiError(e));
    }
  }

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const k = e.key.toLowerCase();
      if (k === "enter" && e.shiftKey) {
        e.preventDefault();
        if (!renderWhy && !busy) void doRender();
      } else if (k === "o") {
        e.preventDefault();
        void openScript();
      } else if (k === "s") {
        e.preventDefault();
        void saveCurrent(e.shiftKey);
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  useEffect(() => {
    if (openRequest > 0) void openScript();
    // Only a new request should open the dialog.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [openRequest]);
  useEffect(() => {
    if (focusRequest > 0) setTimeout(() => editorRef.current?.focus(), 0);
  }, [focusRequest]);

  const fileName = file ? (file.split(/[\\/]/).pop() ?? file) : null;

  useEffect(() => {
    setJustSaved(false);
  }, [script, voice, speed, pauseMs, limit, singleFile]);

  const busy = previewing || rendering;

  async function doPreview(lineIndex = caretLine) {
    const text = lines[lineIndex] ?? "";
    if (!text.trim() || !ready || busy) return;
    const id = ++previewId.current;
    setPreviewing(true);
    setError(null);
    try {
      const r = await previewLine(text, voice, speed);
      if (id !== previewId.current) return;
      if (audioUrl) URL.revokeObjectURL(audioUrl);
      setAutoPlay(true);
      setAudioUrl(wavToUrl(r.wav));
      setWav(r.wav);
      setResultReady(false);
      setPlayerLabel(`Line ${lineIndex + 1} preview`);
      setPlayerDetail(
        `${formatDuration(r.duration_secs)} of speech, made in ${formatDuration(r.elapsed_secs)}`,
      );
    } catch (e) {
      if (id !== previewId.current) return;
      const err = toUiError(e);
      if (err.code !== "cancelled") setError(err);
    } finally {
      if (id === previewId.current) setPreviewing(false);
    }
  }

  /** Put the finished file in the player, so it can be heard at once. */
  async function loadResult(file: string, secs: number) {
    try {
      const bytes = await outputAudio();
      setAutoPlay(false);
      setAudioUrl((old) => {
        if (old) URL.revokeObjectURL(old);
        return wavToUrl(bytes);
      });
      setWav(bytes);
      const name = file.split(/[\\/]/).pop() ?? file;
      setPlayerLabel(`Result: ${name}`);
      setPlayerDetail(
        `${formatDuration(secs)} of speech, made in ${formatDuration(lastTook.current)}, saved in your folder`,
      );
      setResultReady(true);
    } catch (e) {
      setError(toUiError(e));
    }
  }

  async function listenToVoice() {
    if (!ready || sampling) return;
    setSampling(true);
    try {
      const r = await voiceSample(voice);
      const url = wavToUrl(r.wav);
      const a = new Audio(url);
      a.onended = () => URL.revokeObjectURL(url);
      await a.play();
    } catch (e) {
      setError(toUiError(e));
    } finally {
      setSampling(false);
    }
  }

  function stopPreview() {
    previewId.current++;
    setPreviewing(false);
    void cancelPreview().catch(() => {});
  }

  async function stopRender() {
    setStopping(true);
    try {
      await cancelRender();
    } catch (e) {
      setStopping(false);
      setError(toUiError(e));
    }
  }

  async function doRender() {
    if (!exportDir) {
      setError({
        code: "no_folder",
        message: "No folder is chosen to save into.",
        action: "Choose a folder first.",
        details: null,
      });
      return;
    }
    setError(null);
    setSummary(null);
    setStopping(false);
    lastProgress.current = Date.now();
    renderStarted.current = Date.now();
    setElapsed(0);
    setRendering(true);
    const specs: LineSpec[] = lines.map((text) => ({
      text,
      speed,
      pause_after_ms: pauseMs,
    }));
    try {
      await renderScript({
        lines: specs,
        voice,
        exportDir,
        overwrite,
        limitSecs: limit,
        singleFile,
      });
    } catch (e) {
      setError(toUiError(e));
    } finally {
      setRendering(false);
      setStopping(false);
    }
  }

  function onKeyDown(e: React.KeyboardEvent<HTMLTextAreaElement>) {
    // Shift + Enter is the window-wide "make the file" shortcut below.
    if ((e.metaKey || e.ctrlKey) && e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      void doPreview();
    }
  }

  // Say why an action is unavailable rather than showing a dead grey button.
  const previewWhy = !ready
    ? "waiting for the voice engine"
    : !currentLine.trim()
      ? "put the cursor on a line with words in it"
      : null;
  const renderWhy = !ready
    ? "Waiting for the voice engine"
    : spoken.length === 0
      ? "Write or open a script first"
      : !exportDir
        ? "No folder to save into yet."
        : tooLong
          ? "Longer than 30 minutes: choose Sample, or split the script"
          : null;

  const pct =
    work.total > 0
      ? Math.min(100, Math.round((work.done / work.total) * 100))
      : total > 0
        ? Math.round((done / total) * 100)
        : 0;
  // Time left from this render's own throughput. Held back until there is
  // enough of it to mean something, because an early guess swings wildly.
  const left =
    work.total > 0 && work.done / work.total >= 0.05 && elapsed >= 8
      ? (elapsed * (work.total - work.done)) / work.done
      : null;

  const words = spoken.reduce((n, l) => n + l.split(/\s+/).filter(Boolean).length, 0);
  const renderLabel =
    singleFile || spoken.length <= 1
      ? "Make the audio file"
      : `Make ${spoken.length} audio files`;

  return (
    <div className="workspace">
      <div className="main">
        <div className="script-head">
          <h2>Script</h2>
          {fileName && (
            <span className="file-name" title={file ?? undefined}>
              {fileName}
              {dirty ? ", not saved" : ""}
            </span>
          )}
          <span className="spacer" />
          <button className="link" onClick={() => void openScript()} disabled={rendering} title="Open a script (Ctrl + O)">
            Open
          </button>
          <button className="link" onClick={() => void saveCurrent()} disabled={!script.trim()} title="Save the script (Ctrl + S)">
            Save
          </button>
        </div>

        <Editor
          value={script}
          onChange={(v, c) => {
            setScript(v);
            setDirty(true);
            setCaret(c);
          }}
          onCaret={setCaret}
          caretLine={caretLine}
          onPlayLine={(i) => void doPreview(i)}
          canPlay={ready && !busy}
          onKeyDown={onKeyDown}
          placeholder={
            singleFile
              ? "Write or paste your script here.\nEach new line can have a short pause after it."
              : "One line per row.\nEach line becomes its own audio file."
          }
          disabled={rendering}
          textareaRef={editorRef}
        />

        <div className="editor-foot">
          <span>
            {spoken.length === 0
              ? "No lines yet"
              : `${spoken.length} line${spoken.length === 1 ? "" : "s"}, ${words} word${words === 1 ? "" : "s"}`}
          </span>
          {estimate && (
            <span>
              About <b>{formatDuration(estimate.output_secs)}</b> of speech
              {limit !== null && !estimate.cut ? ", within the limit" : ""}. Takes{" "}
              {formatWait(estimate.wait_secs_low, estimate.wait_secs_high)} to make.
            </span>
          )}
        </div>

        {estimate?.cut && (
          <p className="notice">
            Speech stops near line {estimate.cut.line + 1}, at the{" "}
            {formatDuration(limit ?? 0)} limit. {estimate.cut.words_left} word
            {estimate.cut.words_left === 1 ? "" : "s"} after that will not be
            spoken.{" "}
            <button className="link" onClick={showCut}>
              Show where
            </button>
          </p>
        )}
        {limit === null && estimate && estimate.full_secs > LONG_SECS && !tooLong && (
          <p className="notice warn">
            This is a long render. A sample keeps the wait shorter.
          </p>
        )}
        {tooLong && (
          <p className="notice warn">
            This script is longer than one render can make (30 minutes).
            Choose Sample, or split it into parts.
          </p>
        )}

        <div className="action-bar">
          <div className="action-left">
            {previewing ? (
              <button onClick={stopPreview}>
                <StopIcon size={14} /> Stop
              </button>
            ) : (
              <button onClick={() => void doPreview()} disabled={Boolean(previewWhy) || busy}>
                <PlayIcon size={14} /> Hear line {caretLine + 1}
              </button>
            )}
            <Keys keys={["Ctrl", "Enter"]} />
            {previewing && <span className="status">Making the preview...</span>}
          </div>

          <div className="action-right">
            {rendering ? (
              <>
                <span className="status" aria-live="polite">
                  {stopping
                    ? "Stopping after the current part"
                    : left === null
                      ? `${formatDuration(elapsed)} so far`
                      : left < 5
                        ? "Almost done"
                        : `About ${formatDuration(left)} left`}
                </span>
                <button onClick={() => void stopRender()} disabled={stopping}>
                  <StopIcon size={14} /> {stopping ? "Stopping" : "Stop"}
                </button>
                <button
                  className="primary big busy"
                  aria-disabled="true"
                  aria-busy="true"
                  tabIndex={-1}
                  style={{ ["--pct" as string]: `${pct}%` }}
                >
                  <span className="spinner" aria-hidden="true" />
                  Making audio {pct}%
                </button>
              </>
            ) : (
              <>
                {renderWhy && (
                  <span className="status why">
                    {renderWhy}
                    {!exportDir && ready && spoken.length > 0 && (
                      <>
                        {" "}
                        <button className="link" onClick={onChooseFolder}>
                          Choose folder
                        </button>
                      </>
                    )}
                  </span>
                )}
                {resultReady && !renderWhy && (
                  <button onClick={() => player.current?.play()}>
                    <PlayIcon size={14} /> Play result
                  </button>
                )}
                <button
                  className={justSaved ? "primary big done" : "primary big"}
                  onClick={doRender}
                  disabled={Boolean(renderWhy) || busy}
                  title={
                    justSaved
                      ? "Saved. Press to make it again (Ctrl + Shift + Enter)"
                      : "Ctrl + Shift + Enter"
                  }
                >
                  {justSaved ? (
                    <>
                      <CheckIcon size={16} /> Saved
                    </>
                  ) : (
                    renderLabel
                  )}
                </button>
              </>
            )}
          </div>
        </div>

        {rendering && stalled && !stopping && (
          <p className="notice">
            Still working on a long part. You can keep waiting, or press Stop.
          </p>
        )}
        {summary && !rendering && <p className="notice done">{summary}</p>}
        {error && (
          <ErrorPanel
            error={error}
            onDismiss={() => setError(null)}
            onRestart={() => {
              setError(null);
              onRestartEngine();
            }}
          />
        )}

        <Player
          ref={player}
          url={audioUrl}
          wav={wav}
          label={playerLabel}
          detail={playerDetail}
          autoPlay={autoPlay}
        />

        {/* Line by line only when it tells you something: a file per line,
            or a line that failed or was left out. */}
        {Object.keys(outcomes).length > 0 &&
          (!singleFile ||
            Object.values(outcomes).some(
              (o) =>
                o.kind === "failed" ||
                (o.kind === "skipped" && o.reason !== "Blank line"),
            )) && (
          <ul className="outcomes">
            {lines.map((text, i) => {
              const o = outcomes[i];
              if (!o) return null;
              const state =
                o.kind === "written"
                  ? o.trimmed
                    ? "saved, cut at the limit"
                    : o.cached
                      ? "unchanged"
                      : "saved"
                  : o.kind === "failed"
                    ? o.error.split("\n")[0]
                    : o.kind === "skipped"
                      ? o.reason.toLowerCase()
                      : "stopped";
              return (
                <li key={i} className={`outcome ${o.kind}`}>
                  <span className="idx">{String(i + 1).padStart(3, "0")}</span>
                  <span className="text">{text || "blank line"}</span>
                  <span className="state">{state}</span>
                </li>
              );
            })}
          </ul>
        )}
      </div>

      <div className="rail">
        <section className="section">
          <div className="section-head">
            <h2 id="voice-title">Voice</h2>
          </div>
          <div className="voice-row">
            <select
              aria-labelledby="voice-title"
              aria-describedby="voice-meta"
              value={voice}
              onChange={(e) => onVoiceChange(e.target.value)}
              disabled={!ready || rendering}
            >
              {voices.map((v) => (
                <option key={v} value={v}>
                  {voiceLabel(v)}
                </option>
              ))}
            </select>
            <button
              onClick={() => void listenToVoice()}
              disabled={!ready || sampling || rendering}
              title="Hear a short sample of this voice"
            >
              <SpeakerIcon size={15} /> {sampling ? "Loading" : "Listen"}
            </button>
          </div>
          {voice && (
            <p className="hint" id="voice-meta">
              {voiceMeta(voice)}
            </p>
          )}
        </section>

        <section className="section">
          <div className="section-head">
            <h2 id="delivery-title">Delivery</h2>
            <button
              className="link"
              aria-expanded={tuning}
              aria-controls="delivery-controls"
              onClick={() => setTuning((t) => !t)}
            >
              {tuning ? "Done" : "Adjust"}
            </button>
          </div>
          {!tuning && (
            <p className="summary">
              Speed <b>{speed.toFixed(2)}x</b>,{" "}
              {pauseMs === 0 ? (
                "no pause between lines"
              ) : (
                <>
                  <b>{(pauseMs / 1000).toFixed(2)} s</b> pause after each line
                </>
              )}
            </p>
          )}
          {tuning && (
            <div id="delivery-controls" className="controls">
              <label className="field">
                <span className="label">
                  Speed <b>{speed.toFixed(2)}x</b>
                </span>
                <input
                  type="range"
                  min={0.5}
                  max={2}
                  step={0.05}
                  value={speed}
                  onChange={(e) => setSpeed(Number(e.target.value))}
                  disabled={rendering}
                />
              </label>
              <label className="field">
                <span className="label">
                  Pause after each line <b>{(pauseMs / 1000).toFixed(2)} s</b>
                </span>
                <input
                  type="range"
                  min={0}
                  max={2000}
                  step={50}
                  value={pauseMs}
                  onChange={(e) => setPauseMs(Number(e.target.value))}
                  disabled={rendering}
                />
              </label>
            </div>
          )}
        </section>

        <section className="section">
          <div className="section-head">
            <h2 id="length-title">Length</h2>
          </div>
          <div className="segmented two" role="radiogroup" aria-labelledby="length-title">
            <button
              role="radio"
              aria-checked={limit === null}
              className={limit === null ? "on" : ""}
              onClick={() => setLimit(null)}
              disabled={rendering}
              title="Speak the whole script, up to 30 minutes"
            >
              Full script
            </button>
            <button
              role="radio"
              aria-checked={limit !== null}
              className={limit !== null ? "on" : ""}
              onClick={() => setLimit(limit ?? lastSample.current)}
              disabled={rendering}
              title="Speak only the opening part of the script"
            >
              Sample
            </button>
          </div>
          {limit !== null && (
            <div className="segmented three" role="radiogroup" aria-label="Sample length">
              {SAMPLES.map((secs) => (
                <button
                  key={secs}
                  role="radio"
                  aria-checked={limit === secs}
                  className={limit === secs ? "on" : ""}
                  onClick={() => setLimit(secs)}
                  disabled={rendering}
                  title={`Speech stops at the last whole sentence within ${secs / 60} minute${secs === 60 ? "" : "s"}`}
                >
                  {secs / 60} min
                </button>
              ))}
            </div>
          )}
          <p className="hint">
            {limit === null
              ? "Speaks the whole script, up to 30 minutes."
              : `Speaks the opening of the script, up to ${formatDuration(limit)}, ending at the last whole sentence that fits.`}{" "}
            Nothing is sped up or cut mid-sentence.
          </p>
        </section>

        <section className="section">
          <div className="section-head">
            <h2>Save to</h2>
          </div>
          <FolderPicker path={exportDir} onChoose={onChooseFolder} disabled={rendering} />
          <div className="segmented two" role="radiogroup" aria-label="Output">
            <button
              role="radio"
              aria-checked={singleFile}
              className={singleFile ? "on" : ""}
              onClick={() => setSingleFile(true)}
              disabled={rendering}
            >
              One file
            </button>
            <button
              role="radio"
              aria-checked={!singleFile}
              className={!singleFile ? "on" : ""}
              onClick={() => setSingleFile(false)}
              disabled={rendering}
            >
              A file per line
            </button>
          </div>
          {overwrite && (
            <p className="hint">Files already there will be replaced.</p>
          )}
        </section>
      </div>
    </div>
  );
}
