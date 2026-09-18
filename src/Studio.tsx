import { useEffect, useRef, useState } from "react";
import {
  renderScript,
  cancelRender,
  onRenderProgress,
  type LineOutcome,
  type LineSpec,
} from "./api";

/**
 * Multi-line script workspace (FR-4.1, FR-4.5 to FR-4.9).
 *
 * Rendering is a background job with per-line progress and a cancel button,
 * never a button that eventually returns. At the measured RTF of 0.367 a long
 * script takes minutes, so nothing here implies it is instant (NFR-2.3).
 */
export default function Studio({
  voice,
  exportDir,
  ready,
}: {
  voice: string;
  exportDir: string | null;
  ready: boolean;
}) {
  const [script, setScript] = useState("");
  const [speed, setSpeed] = useState(1.0);
  const [pauseMs, setPauseMs] = useState(0);
  const [overwrite, setOverwrite] = useState(false);

  const [rendering, setRendering] = useState(false);
  const [done, setDone] = useState(0);
  const [total, setTotal] = useState(0);
  const [outcomes, setOutcomes] = useState<Record<number, LineOutcome>>({});
  const [summary, setSummary] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const unlisten = useRef<(() => void) | null>(null);

  useEffect(() => {
    onRenderProgress((p) => {
      if (p.event === "started") {
        setTotal(p.total);
        setDone(0);
        setOutcomes({});
      } else if (p.event === "line") {
        setDone((d) => d + 1);
        setOutcomes((o) => ({ ...o, [p.index]: p.outcome }));
      } else {
        const bits = [`${p.written} written`];
        if (p.failed) bits.push(`${p.failed} failed`);
        if (p.skipped) bits.push(`${p.skipped} skipped`);
        if (p.cancelled) bits.push("cancelled");
        setSummary(bits.join(", "));
      }
    }).then((fn) => {
      unlisten.current = fn;
    });
    return () => unlisten.current?.();
  }, []);

  const lines = script.split("\n");
  const nonEmpty = lines.filter((l) => l.trim()).length;

  async function onRender() {
    if (!exportDir) {
      setError("Choose an export folder first.");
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

  const pct = total > 0 ? Math.round((done / total) * 100) : 0;

  return (
    <section className="studio">
      <h2>Script</h2>
      <p className="hint">
        One line per row. Each becomes its own WAV file, numbered in order.
        Rendering a long script takes several minutes — you can cancel at any
        point.
      </p>

      <textarea
        className="script"
        value={script}
        onChange={(e) => setScript(e.target.value)}
        placeholder={"Your first line.\nYour second line.\nAnd so on."}
        rows={10}
        spellCheck
        disabled={rendering}
      />

      <div className="row">
        <label className="field">
          <span className="label">Speed — {speed.toFixed(2)}×</span>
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
          <span className="label">Pause after each line — {pauseMs} ms</span>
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

      <label className="checkbox">
        <input
          type="checkbox"
          checked={overwrite}
          onChange={(e) => setOverwrite(e.target.checked)}
          disabled={rendering}
        />
        <span>Replace files that already exist</span>
      </label>

      <div className="actions">
        <button
          className="primary"
          onClick={onRender}
          disabled={!ready || nonEmpty === 0 || rendering}
        >
          {rendering ? "Rendering…" : `Render ${nonEmpty} line${nonEmpty === 1 ? "" : "s"}`}
        </button>
        {rendering && (
          <button onClick={() => void cancelRender()}>Cancel</button>
        )}
      </div>

      {total > 0 && (
        <div className="progress">
          <div className="bar">
            <div className="fill" style={{ width: `${pct}%` }} />
          </div>
          <span className="timing">
            {done} of {total} lines
          </span>
        </div>
      )}

      {summary && <p className="message">{summary}</p>}
      {error && <pre className="message error">{error}</pre>}

      {Object.keys(outcomes).length > 0 && (
        <ul className="outcomes">
          {lines.map((text, i) => {
            const o = outcomes[i];
            if (!o) return null;
            return (
              <li key={i} className={`outcome ${o.kind}`}>
                <span className="idx">{String(i + 1).padStart(3, "0")}</span>
                <span className="text">{text || <em>blank</em>}</span>
                <span className="state">
                  {o.kind === "written"
                    ? o.cached
                      ? "unchanged"
                      : "written"
                    : o.kind === "failed"
                      ? o.error.split("\n")[0]
                      : o.kind === "skipped"
                        ? o.reason
                        : "cancelled"}
                </span>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
