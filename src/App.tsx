import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import Lexicon from "./Lexicon";
import Studio from "./Studio";
import {
  engineStatus,
  previewLine,
  exportLine,
  wavToUrl,
  type EngineStatus,
} from "./api";

type Status = "idle" | "working" | "error";

export default function App() {
  const [engine, setEngine] = useState<EngineStatus | null>(null);
  const [text, setText] = useState("");
  const [voice, setVoice] = useState("");
  const [speed, setSpeed] = useState(1.0);
  const [exportDir, setExportDir] = useState<string | null>(
    () => localStorage.getItem("exportDir"),
  );

  const [status, setStatus] = useState<Status>("idle");
  const [message, setMessage] = useState<string | null>(null);
  const [audioUrl, setAudioUrl] = useState<string | null>(null);
  const [lastTiming, setLastTiming] = useState<string | null>(null);

  const audioRef = useRef<HTMLAudioElement | null>(null);

  // The engine loads on a background task, so poll until it is resident.
  useEffect(() => {
    let cancelled = false;
    const tick = async () => {
      try {
        const s = await engineStatus();
        if (cancelled) return;
        setEngine(s);
        if (s.ready && s.voices.length > 0) {
          setVoice((v) => v || s.voices[0]);
          return;
        }
      } catch {
        /* backend not up yet; try again */
      }
      if (!cancelled) setTimeout(tick, 400);
    };
    void tick();
    return () => {
      cancelled = true;
    };
  }, []);

  // Revoke the previous blob URL so previews do not accumulate in memory.
  useEffect(() => {
    return () => {
      if (audioUrl) URL.revokeObjectURL(audioUrl);
    };
  }, [audioUrl]);

  useEffect(() => {
    if (exportDir) localStorage.setItem("exportDir", exportDir);
  }, [exportDir]);

  const busy = status === "working";
  const canAct = Boolean(engine?.ready && text.trim() && voice && !busy);

  async function onPreview() {
    setStatus("working");
    setMessage(null);
    try {
      const r = await previewLine(text, voice, speed);
      if (audioUrl) URL.revokeObjectURL(audioUrl);
      const url = wavToUrl(r.wav);
      setAudioUrl(url);
      setLastTiming(
        `${r.duration_secs.toFixed(1)}s of audio, generated in ${r.elapsed_secs.toFixed(1)}s`,
      );
      setStatus("idle");
      // Let the element pick up the new source before playing.
      setTimeout(() => void audioRef.current?.play().catch(() => {}), 0);
    } catch (e) {
      setStatus("error");
      setMessage(String(e));
    }
  }

  async function onChooseFolder() {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") setExportDir(picked);
  }

  async function onExport() {
    if (!exportDir) {
      setStatus("error");
      setMessage("Choose an export folder first.");
      return;
    }
    setStatus("working");
    setMessage(null);
    try {
      const path = await exportLine({
        text,
        voice,
        speed,
        exportDir,
        index: 0,
        overwrite: false,
      });
      setStatus("idle");
      setMessage(`Saved to ${path}`);
    } catch (e) {
      setStatus("error");
      setMessage(String(e));
    }
  }

  return (
    <main className="app">
      <header className="header">
        <h1>TextAudible</h1>
        <p className="tagline">
          Offline text-to-speech. Nothing you type leaves this machine.
        </p>
      </header>

      {!engine?.ready && (
        <div className={engine?.error ? "banner banner-error" : "banner"}>
          {engine?.error ?? "Starting the speech engine…"}
        </div>
      )}

      <label className="field">
        <span className="label">Your line</span>
        <textarea
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder="Type a line of your script."
          rows={4}
          spellCheck
        />
      </label>

      <div className="row">
        <label className="field">
          <span className="label">Voice</span>
          <select
            value={voice}
            onChange={(e) => setVoice(e.target.value)}
            disabled={!engine?.ready}
          >
            {engine?.voices.map((v) => (
              <option key={v} value={v}>
                {v}
              </option>
            ))}
          </select>
        </label>

        <label className="field">
          <span className="label">Speed — {speed.toFixed(2)}×</span>
          <input
            type="range"
            min={0.5}
            max={2}
            step={0.05}
            value={speed}
            onChange={(e) => setSpeed(Number(e.target.value))}
          />
        </label>
      </div>

      <div className="actions">
        <button onClick={onPreview} disabled={!canAct} className="primary">
          {busy ? "Generating…" : "Preview"}
        </button>
        <button onClick={onExport} disabled={!canAct}>
          Save as WAV
        </button>
      </div>

      {audioUrl && (
        <div className="player">
          <audio ref={audioRef} controls src={audioUrl} />
          {lastTiming && <p className="timing">{lastTiming}</p>}
        </div>
      )}

      <section className="export">
        <span className="label">Export folder</span>
        <div className="row">
          <code className="path">{exportDir ?? "None chosen"}</code>
          <button onClick={onChooseFolder}>Choose…</button>
        </div>
      </section>

      <Studio
        voice={voice}
        exportDir={exportDir}
        ready={Boolean(engine?.ready)}
      />

      <Lexicon voice={voice} ready={Boolean(engine?.ready)} />

      {message && (
        <pre className={status === "error" ? "message error" : "message"}>
          {message}
        </pre>
      )}
    </main>
  );
}
