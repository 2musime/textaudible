import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import Lexicon from "./Lexicon";
import Studio from "./Studio";
import { engineStatus, type EngineStatus } from "./api";

export default function App() {
  const [engine, setEngine] = useState<EngineStatus | null>(null);
  const [exportDir, setExportDir] = useState<string | null>(() =>
    localStorage.getItem("exportDir"),
  );
  const [voice, setVoice] = useState("");

  // The engine loads on a background task, so poll until it is resident. The
  // window is usable throughout, which is the point (C3).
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
        /* backend not up yet */
      }
      if (!cancelled) setTimeout(tick, 400);
    };
    void tick();
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (exportDir) localStorage.setItem("exportDir", exportDir);
  }, [exportDir]);

  async function chooseFolder() {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") setExportDir(picked);
  }

  const ready = Boolean(engine?.ready);

  return (
    <main className="app">
      <header className="header">
        <div className="header-row">
          <h1>Textaudible</h1>
          <span className="offline">Offline, nothing leaves this machine</span>
        </div>
        <p className="tagline">Turn writing into speech.</p>
      </header>

      {!ready && (
        <div className={engine?.error ? "banner banner-error" : "banner"}>
          {engine?.error ? null : <span className="pulse" />}
          <span>{engine?.error ?? "Warming up the voice engine"}</span>
        </div>
      )}

      <Studio
        voices={engine?.voices ?? []}
        voice={voice}
        onVoiceChange={setVoice}
        ready={ready}
        exportDir={exportDir}
        onChooseFolder={chooseFolder}
        railExtra={<Lexicon voice={voice} ready={ready} />}
      />
    </main>
  );
}
