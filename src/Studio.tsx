import { useEffect, useMemo, useRef, useState } from "react";
import Waveform from "./Waveform";
import {
  cancelRender,
  onRenderProgress,
  previewLine,
  renderScript,
  wavToUrl,
  type LineOutcome,
  type LineSpec,
} from "./api";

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
  railExtra,
}: {
  voices: string[];
  voice: string;
  onVoiceChange: (v: string) => void;
  ready: boolean;
  exportDir: string | null;
  onChooseFolder: () => void;
  /** Rendered at the foot of the rail so it shares the column. */
  railExtra?: React.ReactNode;
}) {
  const [script, setScript] = useState("");
  const [speed, setSpeed] = useState(1.0);
  const [pauseMs, setPauseMs] = useState(0);
  const [overwrite, setOverwrite] = useState(false);
  const [caret, setCaret] = useState(0);

  const [previewing, setPreviewing] = useState(false);
  const [rendering, setRendering] = useState(false);
  const [done, setDone] = useState(0);
  const [total, setTotal] = useState(0);
  const [outcomes, setOutcomes] = useState<Record<number, LineOutcome>>({});
  const [summary, setSummary] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const [audioUrl, setAudioUrl] = useState<string | null>(null);
  const [wav, setWav] = useState<number[] | null>(null);
  const [playing, setPlaying] = useState(false);
  const [timing, setTiming] = useState<string | null>(null);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const unlisten = useRef<(() => void) | null>(null);

  useEffect(() => {
    onRenderProgress((p) => {
      if (p.event === "started") {
        setTotal(p.total);
        setDone(0);
        setOutcomes({});
        setSummary(null);
      } else if (p.event === "line") {
        setDone((d) => d + 1);
        setOutcomes((o) => ({ ...o, [p.index]: p.outcome }));
      } else {
        const bits = [`${p.written} file${p.written === 1 ? "" : "s"} written`];
        if (p.failed) bits.push(`${p.failed} failed`);
        if (p.skipped) bits.push(`${p.skipped} skipped`);
        if (p.cancelled) bits.push("stopped early");
        setSummary(bits.join(", "));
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

  const lines = useMemo(() => script.split("\n"), [script]);
  const spoken = lines.filter((l) => l.trim());

  // Which line the cursor sits in, so Preview has an obvious target.
  const caretLine = useMemo(() => {
    const before = script.slice(0, caret);
    return before.split("\n").length - 1;
  }, [script, caret]);
  const currentLine = lines[caretLine] ?? "";

  /**
   * Rough render time, re-derived from measurement on 22 Sep 2026. Speech runs
   * near 23.3 characters per second of audio, and the effective RTF across the
   * two engine pool is 0.53 on a machine that is also being used for other
   * things. Together that is about 44 characters rendered per second.
   *
   * The previous constants assumed 14 characters per second and RTF 0.565,
   * which over-stated the wait by roughly 1.8x. Checked against a real render:
   * 1526 characters took 32 to 38 seconds, and this predicts 35.
   *
   * Deliberately vague wording, because a wrong precise number is worse than
   * an honest approximation, and an idle machine is nearly twice as fast.
   */
  const estimate = useMemo(() => {
    const chars = spoken.join(" ").length;
    if (chars === 0) return null;
    const seconds = Math.max(1, Math.round(chars / 44));
    if (seconds < 60) return `about ${seconds} seconds`;
    const mins = Math.round(seconds / 60);
    return `about ${mins} minute${mins === 1 ? "" : "s"}`;
  }, [spoken]);

  const busy = previewing || rendering;

  async function doPreview() {
    if (!currentLine.trim() || !ready || busy) return;
    setPreviewing(true);
    setError(null);
    try {
      const r = await previewLine(currentLine, voice, speed);
      if (audioUrl) URL.revokeObjectURL(audioUrl);
      const url = wavToUrl(r.wav);
      setAudioUrl(url);
      setWav(r.wav);
      setTiming(
        `${r.duration_secs.toFixed(1)}s of audio, made in ${r.elapsed_secs.toFixed(1)}s`,
      );
      setTimeout(() => void audioRef.current?.play().catch(() => {}), 0);
    } catch (e) {
      setError(String(e));
    } finally {
      setPreviewing(false);
    }
  }

  async function doRender() {
    if (!exportDir) {
      setError("Choose a folder to save into first.");
      return;
    }
    setError(null);
    setSummary(null);
    setRendering(true);
    const specs: LineSpec[] = lines.map((text) => ({
      text,
      speed,
      pause_after_ms: pauseMs,
    }));
    try {
      await renderScript({ lines: specs, voice, exportDir, overwrite });
    } catch (e) {
      setError(String(e));
    } finally {
      setRendering(false);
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
        : null;

  const pct = total > 0 ? Math.round((done / total) * 100) : 0;
  const remaining = total > 0 && done > 0 ? total - done : null;

  return (
    <div className="workspace">
      <div className="main">
        <section className="section">
          <div className="section-head">
            <h2>Script</h2>
            <span className="section-meta">
              {spoken.length === 0
                ? "no lines yet"
                : `${spoken.length} line${spoken.length === 1 ? "" : "s"}${estimate ? `, ${estimate}` : ""}`}
            </span>
          </div>

          <textarea
            className="script"
            value={script}
            onChange={(e) => {
              setScript(e.target.value);
              setCaret(e.target.selectionStart);
            }}
            onKeyUp={(e) => setCaret(e.currentTarget.selectionStart)}
            onClick={(e) => setCaret(e.currentTarget.selectionStart)}
            onKeyDown={onKeyDown}
            placeholder={"One line per row.\nEach line becomes its own audio file."}
            spellCheck
            disabled={rendering}
          />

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
            <kbd>Ctrl + Enter</kbd>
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
                : spoken.length === 0
                  ? "Make audio files"
                  : spoken.length === 1
                    ? "Make 1 audio file"
                    : `Make ${spoken.length} audio files`}
            </button>
            {rendering && (
              <button onClick={() => void cancelRender()}>Stop</button>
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
                  {done} of {total}
                </span>
                <span>{remaining ? `${remaining} to go` : "starting"}</span>
              </div>
            </div>
          )}

          {summary && <p className="message done">{summary}</p>}
          {error && <pre className="message error">{error}</pre>}

          {Object.keys(outcomes).length > 0 && (
            <ul className="outcomes">
              {lines.map((text, i) => {
                const o = outcomes[i];
                if (!o) return null;
                const state =
                  o.kind === "written"
                    ? o.cached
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
          <label className="checkbox">
            <input
              type="checkbox"
              checked={overwrite}
              onChange={(e) => setOverwrite(e.target.checked)}
              disabled={rendering}
            />
            <span>Replace files that are already there</span>
          </label>
        </section>

        {railExtra}
      </div>
    </div>
  );
}
