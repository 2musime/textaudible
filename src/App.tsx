import { useCallback, useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import icon from "./assets/icon-128.png";
import AboutPage from "./AboutPage";
import FirstRun from "./FirstRun";
import HelpPage from "./HelpPage";
import { LEGAL_VERSION } from "./legal";
import Lexicon from "./Lexicon";
import SettingsPage from "./SettingsPage";
import Studio from "./Studio";
import Tabs, { type Tab } from "./Tabs";
import {
  engineStatus,
  restartEngine,
  settingsGet,
  settingsSet,
  toUiError,
  type EngineStatus,
  type Settings,
} from "./api";

/**
 * Choices kept in browser storage before settings.json existed. Read once, on
 * the first launch that has no settings file, so an upgrade keeps them.
 */
function legacyChoices(): Partial<Settings> {
  const patch: Partial<Settings> = {};
  try {
    const dir = localStorage.getItem("exportDir");
    if (dir) patch.exportDir = dir;
    const limit = localStorage.getItem("lengthLimit");
    if (limit === "full") patch.limitSecs = null;
    else if (limit && Number(limit) > 0) patch.limitSecs = Number(limit);
    const mode = localStorage.getItem("outputMode");
    if (mode) patch.singleFile = mode !== "perLine";
  } catch {
    /* storage unavailable: nothing to carry over */
  }
  return patch;
}

type Page = "home" | "pronunciations" | "settings" | "help" | "about";

const PAGES: Tab<Page>[] = [
  { key: "home", label: "Home" },
  { key: "pronunciations", label: "Pronunciations" },
  { key: "settings", label: "Settings" },
  { key: "help", label: "Help" },
  { key: "about", label: "About" },
];

export default function App() {
  const [page, setPage] = useState<Page>("home");
  const [engine, setEngine] = useState<EngineStatus | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [dataDir, setDataDir] = useState<string | null>(null);
  const saveTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  // Changes apply at once and are written shortly after, so dragging a
  // slider does not write the file on every step.
  const updateSettings = useCallback((patch: Partial<Settings>) => {
    setSettings((prev) => {
      if (!prev) return prev;
      const next = { ...prev, ...patch };
      clearTimeout(saveTimer.current);
      saveTimer.current = setTimeout(() => {
        settingsSet(next).catch((e) => setNotice(toUiError(e).message));
      }, 300);
      return next;
    });
  }, []);

  useEffect(() => {
    settingsGet()
      .then((view) => {
        setDataDir(view.dataDir);
        if (view.notice) setNotice(view.notice);
        if (view.fresh) {
          const merged = { ...view.settings, ...legacyChoices() };
          setSettings(merged);
          void settingsSet(merged).then(setSettings).catch(() => {});
        } else {
          setSettings(view.settings);
        }
      })
      .catch((e) => setNotice(toUiError(e).message));
  }, []);

  const voice = settings?.voice ?? "";
  const exportDir = settings?.exportDir ?? null;
  const setVoice = (v: string) => updateSettings({ voice: v });
  const [voices, setVoices] = useState<string[]>([]);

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
          setVoices(s.voices);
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

  // A saved voice that is no longer installed falls back to the first one.
  useEffect(() => {
    if (!settings || voices.length === 0) return;
    if (!settings.voice || !voices.includes(settings.voice)) {
      updateSettings({ voice: voices[0] });
    }
  }, [settings, voices, updateSettings]);

  async function chooseFolder() {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") updateSettings({ exportDir: picked });
  }

  const ready = Boolean(engine?.ready);

  const needsAcceptance =
    settings !== null && settings.accepted?.version !== LEGAL_VERSION;

  return (
    <>
    {/* One bar at the top of the window: who we are, where to go, and the
        offline promise. Pinned, so navigation is always one click away. */}
    <header className="topbar">
      <div className="topbar-inner">
        <div className="brand">
          <img className="logo" src={icon} alt="" width={26} height={26} />
          <h1>Textaudible</h1>
        </div>
        <Tabs tabs={PAGES} active={page} onChange={setPage} />
        <span className="offline" title="Textaudible has no network access">
          Offline, nothing leaves this machine
        </span>
      </div>
    </header>
    <main className="app">
      {needsAcceptance && (
        <FirstRun
          returning={settings.accepted !== null}
          exportDir={exportDir}
          onChooseFolder={() => void chooseFolder()}
          onAccept={(accepted) => updateSettings({ accepted })}
        />
      )}

      {notice && (
        <div className="banner banner-error">
          <span>{notice}</span>
          <button className="link" onClick={() => setNotice(null)}>
            Dismiss
          </button>
        </div>
      )}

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
        {settings && (
        <Studio
          settings={settings}
          onSettings={updateSettings}
          voices={engine?.voices ?? []}
          voice={voice}
          onVoiceChange={setVoice}
          ready={ready}
          exportDir={exportDir}
          onChooseFolder={chooseFolder}
          onRestartEngine={() => void restart()}
        />
        )}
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

      <section
        id="page-settings"
        role="tabpanel"
        aria-labelledby="tab-settings"
        hidden={page !== "settings"}
        className="page page-narrow"
      >
        {settings && (
          <SettingsPage
            settings={settings}
            onSettings={updateSettings}
            onReplaced={setSettings}
            onChooseFolder={() => void chooseFolder()}
            dataDir={dataDir}
            active={page === "settings"}
          />
        )}
      </section>

      <section
        id="page-help"
        role="tabpanel"
        aria-labelledby="tab-help"
        hidden={page !== "help"}
        className="page page-narrow"
      >
        <HelpPage />
      </section>

      <section
        id="page-about"
        role="tabpanel"
        aria-labelledby="tab-about"
        hidden={page !== "about"}
        className="page page-narrow"
      >
        <AboutPage accepted={settings?.accepted ?? null} />
      </section>
    </main>
    </>
  );
}
