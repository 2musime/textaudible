import { useCallback, useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import icon from "./assets/icon-128.png";
import Lexicon from "./Lexicon";
import Studio from "./Studio";
import Tabs, { type Tab } from "./Tabs";
import {
  engineStatus,
  restartEngine,
  toUiError,
  type EngineStatus,
} from "./api";

type Page = "home" | "pronunciations";

const PAGES: Tab<Page>[] = [
  { key: "home", label: "Home" },
  { key: "pronunciations", label: "Pronunciations" },
];

export default function App() {
  const [page, setPage] = useState<Page>("home");
  const [engine, setEngine] = useState<EngineStatus | null>(null);
  const [exportDir, setExportDir] = useState<string | null>(() =>
    localStorage.getItem("exportDir"),
  );
  const [voice, setVoice] = useState("");

  // The engine loads on a background task, so poll until it is resident. The
  // window is usable throughout, which is the point (C3). A restart starts a
  // new round of polling; the generation counter retires the old one.
  const generation = useRef(0);
  const watchEngine = useCallback(() => {
    const mine = ++generation.current;
    const tick = async () => {
      if (mine !== generation.current) return;
      try {
        const s = await engineStatus();
        if (mine !== generation.current) return;
        setEngine(s);
        if (s.error) return;
        if (s.ready && s.voices.length > 0) {
          setVoice((v) => (v && s.voices.includes(v) ? v : s.voices[0]));
          return;
        }
      } catch {
        /* backend not up yet */
      }
      setTimeout(tick, 400);
    };
    void tick();
  }, []);

  useEffect(() => {
    watchEngine();
    return () => {
      generation.current++;
    };
  }, [watchEngine]);

  async function restart() {
    setEngine({ ready: false, voices: [], error: null });
    try {
      await restartEngine();
    } catch (e) {
      setEngine({ ready: false, voices: [], error: toUiError(e).message });
      return;
    }
    watchEngine();
  }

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
          <div className="brand">
            <img className="logo" src={icon} alt="" width={28} height={28} />
            <h1>Textaudible</h1>
          </div>
          <span className="offline">Offline, nothing leaves this machine</span>
        </div>
        <p className="tagline">Turn writing into speech.</p>
      </header>

      <Tabs tabs={PAGES} active={page} onChange={setPage} />

      {!ready && (
        <div className={engine?.error ? "banner banner-error" : "banner"}>
          {engine?.error ? null : <span className="pulse" />}
          <span>{engine?.error ?? "Warming up the voice engine"}</span>
          {engine?.error && (
            <button className="link" onClick={() => void restart()}>
              Try again
            </button>
          )}
        </div>
      )}

      {/* Pages stay mounted while hidden, so switching never loses the
          script or interrupts a render. */}
      <section
        id="page-home"
        role="tabpanel"
        aria-labelledby="tab-home"
        hidden={page !== "home"}
        className="page"
      >
        <Studio
          voices={engine?.voices ?? []}
          voice={voice}
          onVoiceChange={setVoice}
          ready={ready}
          exportDir={exportDir}
          onChooseFolder={chooseFolder}
          onRestartEngine={() => void restart()}
        />
      </section>

      <section
        id="page-pronunciations"
        role="tabpanel"
        aria-labelledby="tab-pronunciations"
        hidden={page !== "pronunciations"}
        className="page page-narrow"
      >
        <Lexicon voice={voice} ready={ready} standalone />
      </section>
    </main>
  );
}
