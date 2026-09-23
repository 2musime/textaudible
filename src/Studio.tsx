import { useEffect, useMemo, useRef, useState } from "react";
import { ask, open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import ErrorPanel from "./ErrorPanel";
import Waveform from "./Waveform";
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
  renderScript,
  toUiError,
  wavToUrl,
  type LineOutcome,
  type LineSpec,
  type ScriptEstimate,
  type Settings,
  type UiError,
} from "./api";

/** FR-4.12. `null` is the full text. */
const LIMITS: { label: string; secs: number | null }[] = [
  { label: "1 min", secs: 60 },
  { label: "3 min", secs: 180 },
  { label: "5 min", secs: 300 },
  { label: "Full text", secs: null },
];

/** Full text past this gets a gentle warning; past the cap it is refused. */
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
  const [playing, setPlaying] = useState(false);
  const [timing, setTiming] = useState<string | null>(null);
  const audioRef = useRef<HTMLAudioElement | null>(null);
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
        const bits = [`${p.written} file${p.written === 1 ? "" : "s"} written`];
        if (p.output_secs > 0)
          bits.push(
            `${formatDuration(p.output_secs)} of speech made in ${formatDuration(took)}`,
          );
        if (p.failed) bits.push(`${p.failed} failed`);
        if (p.limit_reached) bits.push("stopped at the length limit");
        if (p.cancelled) bits.push("stopped early");
        setSummary(bits.join(", "));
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
      if (k === "o") {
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

  const fileName = file ? (file.split(/[\\/]/).pop() ?? file) : null;

  const busy = previewing || rendering;

  async function doPreview() {
    if (!currentLine.trim() || !ready || busy) return;
    const id = ++previewId.current;
    setPreviewing(true);
    setError(null);
    try {
      const r = await previewLine(currentLine, voice, speed);
      if (id !== previewId.current) return;
      if (audioUrl) URL.revokeObjectURL(audioUrl);
      const url = wavToUrl(r.wav);
      setAudioUrl(url);
      setWav(r.wav);
      setTiming(
        `${r.duration_secs.toFixed(1)}s of audio, made in ${r.elapsed_secs.toFixed(1)}s`,
      );
      setTimeout(() => void audioRef.current?.play().catch(() => {}), 0);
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
      setAudioUrl((old) => {
        if (old) URL.revokeObjectURL(old);
        return wavToUrl(bytes);
      });
      setWav(bytes);
      const name = file.split(/[\\/]/).pop() ?? file;
      setTiming(`${formatDuration(secs)}, saved as ${name}`);
    } catch (e) {
      setError(toUiError(e));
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
    if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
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
    ? "waiting for the voice engine"
    : spoken.length === 0
      ? "write a line first"
      : !exportDir
        ? "choose a folder to save into"
        : tooLong
          ? "longer than 30 minutes: choose a length limit"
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

  return (
    <div className="workspace">
      <div className="main">
        <section className="section">
          <div className="section-head">
            <div className="script-head">
              <h2>Script</h2>
              {fileName && (
                <span className="section-meta">
                  {fileName}
                  {dirty ? ", not saved" : ""}
                </span>
              )}
              <button className="link" onClick={() => void openScript()} disabled={rendering} title="Ctrl + O">
                Open
              </button>
              <button className="link" onClick={() => void saveCurrent()} disabled={!script.trim()} title="Ctrl + S">
                Save
              </button>
            </div>
            <span className="section-meta">
              {spoken.length === 0
                ? "no lines yet"
                : `${spoken.length} line${spoken.length === 1 ? "" : "s"}${estimate ? `, ${formatDuration(estimate.full_secs)} of speech` : ""}`}
            </span>
          </div>

          <textarea
            ref={editorRef}
            className="script"
            value={script}
            onChange={(e) => {
              setScript(e.target.value);
              setDirty(true);
              setCaret(e.target.selectionStart);
            }}
            onKeyUp={(e) => setCaret(e.currentTarget.selectionStart)}
            onClick={(e) => setCaret(e.currentTarget.selectionStart)}
            onKeyDown={onKeyDown}
            placeholder={
              singleFile
                ? "Write or paste your script.\nNew lines become short pauses when a gap is set."
                : "One line per row.\nEach line becomes its own audio file."
            }
            spellCheck
            disabled={rendering}
          />

          {estimate && (
            <div className="estimate">
              <p>
                About <b>{formatDuration(estimate.output_secs)}</b> of speech
                {limit !== null && !estimate.cut
                  ? `, the text ends before the ${formatDuration(limit)} limit`
                  : ""}
                . Making it takes{" "}
                {formatWait(estimate.wait_secs_low, estimate.wait_secs_high)}{" "}
                on this computer.
              </p>
              {estimate.cut && (
                <p className="estimate-cut">
                  Speech stops near line {estimate.cut.line + 1}.{" "}
                  {estimate.cut.words_left} word
                  {estimate.cut.words_left === 1 ? "" : "s"} after that will
                  not be spoken.{" "}
                  <button className="link" onClick={showCut}>
                    Show where
                  </button>
                </p>
              )}
              {limit === null && estimate.full_secs > LONG_SECS && !tooLong && (
                <p className="estimate-warn">
                  This is a long render. A length limit keeps the wait
                  shorter.
                </p>
              )}
              {tooLong && (
                <p className="estimate-warn">
                  This script is longer than one render can make (30
                  minutes). Choose a length limit, or split it into parts.
                </p>
              )}
            </div>
          )}

          <div className="stage">
            <Waveform wav={wav} playing={playing} />
            {audioUrl ? (
              <>
                <audio
                  ref={audioRef}
                  controls
                  src={audioUrl}
                  onPlay={() => setPlaying(true)}
                  onPause={() => setPlaying(false)}
                  onEnded={() => setPlaying(false)}
                />
                {timing && <p className="timing">{timing}</p>}
              </>
            ) : (
              <p className="stage-idle">
                Nothing heard yet. Write a line and press Ctrl + Enter.
              </p>
            )}
          </div>

          <div className="actions">
            <button onClick={doPreview} disabled={Boolean(previewWhy) || busy}>
              {previewing ? "Listening..." : `Hear line ${caretLine + 1}`}
            </button>
            {previewing ? (
              <button onClick={stopPreview}>Stop</button>
            ) : (
              <kbd>Ctrl + Enter</kbd>
            )}
            {previewWhy && <span className="why">{previewWhy}</span>}
          </div>

          <div className="actions">
            <button
              className="primary"
              onClick={doRender}
              disabled={Boolean(renderWhy) || busy}
            >
              {rendering
                ? "Making audio..."
                : singleFile || spoken.length === 1
                  ? "Make the audio file"
                  : spoken.length === 0
                    ? "Make audio files"
                    : `Make ${spoken.length} audio files`}
            </button>
            {rendering && (
              <button onClick={() => void stopRender()} disabled={stopping}>
                {stopping ? "Stopping..." : "Stop"}
              </button>
            )}
            {renderWhy && !rendering && (
              <span className="why">{renderWhy}</span>
            )}
          </div>

          {rendering && total > 0 && (
            <div className="progress">
              <div className="bar">
                <div className="fill" style={{ width: `${pct}%` }} />
              </div>
              <div className="progress-meta">
                <span>
                  {formatDuration(elapsed)} so far, line {Math.min(done + 1, total)}{" "}
                  of {total}
                </span>
                <span>
                  {left === null
                    ? "working out the time left"
                    : left < 5
                      ? "almost done"
                      : `about ${formatDuration(left)} left`}
                </span>
              </div>
            </div>
          )}

          {rendering && stopping && (
            <p className="message working">
              Stopping after the part being spoken now. This can take a few
              seconds.
            </p>
          )}
          {rendering && stalled && !stopping && (
            <p className="message working">
              Still working on a long part. You can keep waiting, or press Stop.
            </p>
          )}
          {summary && <p className="message done">{summary}</p>}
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

          {Object.keys(outcomes).length > 0 && (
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
        </section>
      </div>

      <div className="rail">
        <section className="section">
          <div className="section-head">
            <h2>Length</h2>
          </div>
          <div className="segmented" role="radiogroup" aria-label="Length limit">
            {LIMITS.map((l) => (
              <button
                key={l.label}
                role="radio"
                aria-checked={limit === l.secs}
                className={limit === l.secs ? "on" : ""}
                onClick={() => setLimit(l.secs)}
                disabled={rendering}
              >
                {l.label}
              </button>
            ))}
          </div>
          <p className="hint">
            {limit === null
              ? "Speaks the whole script."
              : `Never longer than ${formatDuration(limit)}. Stops at the last whole sentence that fits, or sooner if the text ends.`}
          </p>
        </section>

        <section className="section">
          <div className="section-head">
            <h2>Voice</h2>
          </div>

          <div className="controls">
            <label className="field">
              <select
                value={voice}
                onChange={(e) => onVoiceChange(e.target.value)}
                disabled={!ready || rendering}
              >
                {voices.map((v) => (
                  <option key={v} value={v}>
                    {v}
                  </option>
                ))}
              </select>
            </label>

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
                Gap after each line <b>{(pauseMs / 1000).toFixed(2)}s</b>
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
        </section>

        <section className="section">
          <div className="section-head">
            <h2>Saving to</h2>
          </div>
          <div className="export">
            <span className={exportDir ? "path" : "path unset"}>
              {exportDir ?? "no folder chosen yet"}
            </span>
            <button onClick={onChooseFolder} disabled={rendering}>
              {exportDir ? "Change" : "Choose"}
            </button>
          </div>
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
