import { useCallback, useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import icon from "./assets/icon-128.png";
import { invoke } from "@tauri-apps/api/core";
import AboutPage from "./AboutPage";
import RecordingsPage from "./RecordingsPage";
import Footer from "./Footer";
import WelcomePage from "./WelcomePage";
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

/** "welcome" is the start screen: not a tab, reached by opening the app or
 * clicking the logo. */
type Page =
  | "welcome"
  | "studio"
  | "recordings"
  | "pronunciations"
  | "settings"
  | "help"
  | "about";

const PAGES: Tab<Page>[] = [
  { key: "studio", label: "Studio" },
  { key: "recordings", label: "Recordings" },
  { key: "pronunciations", label: "Pronunciations" },
  { key: "settings", label: "Settings" },
  { key: "help", label: "Help" },
  { key: "about", label: "About" },
];

export default function App() {
  const [page, setPage] = useState<Page>("studio");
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
          if (merged.showWelcome) setPage("welcome");
          void settingsSet(merged).then(setSettings).catch(() => {});
        } else {
          setSettings(view.settings);
          if (view.settings.showWelcome) setPage("welcome");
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

  // Requests to Studio and About from elsewhere: the welcome page's buttons
  // and the footer's links. A counter, so the same request can repeat.
  const [openRequest, setOpenRequest] = useState(0);
  const [focusRequest, setFocusRequest] = useState(0);
  const [docRequest, setDocRequest] = useState<{ doc: "terms" | "privacy"; n: number } | null>(null);
  const [version, setVersion] = useState<string | null>(null);
  useEffect(() => {
    invoke<{ appVersion: string }>("about_info")
      .then((a) => setVersion(a.appVersion))
      .catch(() => {});
  }, []);

  const needsAcceptance =
    settings !== null && settings.accepted?.version !== LEGAL_VERSION;

  return (
    <>
    {/* One bar at the top of the window: who we are, where to go, and the
        offline promise. Pinned, so navigation is always one click away. */}
    <header className="topbar">
      <div className="topbar-inner">
        <button
          className="brand"
          onClick={() => setPage("welcome")}
          title="Welcome page"
          aria-label="Textaudible, welcome page"
        >
          <img className="logo" src={icon} alt="" width={26} height={26} />
          <h1>Textaudible</h1>
        </button>
        <Tabs tabs={PAGES} active={page} onChange={setPage} />
        <span className="offline" title="Textaudible has no network access">
          Offline, nothing leaves this machine
        </span>
      </div>
    </header>
    <main className="app">

      {notice && (
        <div className="banner banner-error">
          <span>{notice}</span>
          <button className="link" onClick={() => setNotice(null)}>
            Dismiss
          </button>
        </div>
      )}

      {/* The footer shows the engine warming up; only a failure, which
          needs an action, is raised here. */}
      {!ready && engine?.error && (
        <div className="banner banner-error">
          <span>{engine.error}</span>
          <button className="link" onClick={() => void restart()}>
            Try again
          </button>
        </div>
      )}

      {/* Pages stay mounted while hidden, so switching never loses the
          script or interrupts a render. */}
      <section
        id="page-studio"
        role="tabpanel"
        aria-labelledby="tab-studio"
        hidden={page !== "studio"}
        className="page"
      >
        {settings && (
        <Studio
          openRequest={openRequest}
          focusRequest={focusRequest}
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
        id="page-recordings"
        role="tabpanel"
        aria-labelledby="tab-recordings"
        hidden={page !== "recordings"}
        className="page page-narrow"
      >
        <RecordingsPage folder={exportDir} active={page === "recordings"} />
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
        <AboutPage accepted={settings?.accepted ?? null} docRequest={docRequest} />
      </section>
      <section
        id="page-welcome"
        aria-label="Welcome"
        hidden={page !== "welcome"}
        className="page"
      >
        {settings && (
          <WelcomePage
            onStart={() => {
              setPage("studio");
              setFocusRequest((n) => n + 1);
            }}
            onOpen={() => {
              setPage("studio");
              setOpenRequest((n) => n + 1);
            }}
            showOnStart={settings.showWelcome}
            onShowOnStart={(on) => updateSettings({ showWelcome: on })}
          />
        )}
      </section>
    </main>
    {/* Above both bars: accepting the terms comes before anything else. */}
    {needsAcceptance && (
      <FirstRun
        returning={settings.accepted !== null}
        exportDir={exportDir}
        onChooseFolder={() => void chooseFolder()}
        onAccept={(accepted) => updateSettings({ accepted })}
      />
    )}
    <Footer
      state={ready ? "ready" : engine?.error ? "error" : "starting"}
      version={version}
      onDoc={(doc) => {
        setPage("about");
        setDocRequest((r) => ({ doc, n: (r?.n ?? 0) + 1 }));
      }}
    />
    </>
  );
}
