import { useEffect, useState } from "react";
import ErrorPanel from "./ErrorPanel";
import {
  forgetScript,
  performanceInfo,
  resetMeasuredSpeed,
  settingsReset,
  toUiError,
  type PerformanceInfo,
  type Settings,
  type UiError,
} from "./api";

/**
 * Preferences that change rarely. Voice, speed, gap and length live on Home,
 * where they are used, and are saved from there too.
 */
export default function SettingsPage({
  settings,
  onSettings,
  onReplaced,
  onChooseFolder,
  dataDir,
  active,
}: {
  settings: Settings;
  onSettings: (patch: Partial<Settings>) => void;
  /** After a reset, the whole object is new. */
  onReplaced: (s: Settings) => void;
  onChooseFolder: () => void;
  dataDir: string | null;
  /** Refresh machine figures each time the page is opened. */
  active: boolean;
}) {
  const [perf, setPerf] = useState<PerformanceInfo | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [error, setError] = useState<UiError | null>(null);

  useEffect(() => {
    if (!active) return;
    performanceInfo()
      .then(setPerf)
      .catch((e) => setError(toUiError(e)));
  }, [active]);

  async function resetSpeed() {
    try {
      await resetMeasuredSpeed();
      setPerf(await performanceInfo());
    } catch (e) {
      setError(toUiError(e));
    }
  }

  async function resetAll() {
    try {
      onReplaced(await settingsReset());
      setConfirming(false);
    } catch (e) {
      setError(toUiError(e));
    }
  }

  const rtf = perf?.measuredRtf ?? null;

  return (
    <div className="settings">
      <section className="section">
        <div className="section-head">
          <h2>Saving</h2>
        </div>
        <div className="export">
          <span className={settings.exportDir ? "path" : "path unset"}>
            {settings.exportDir ?? "no folder chosen yet"}
          </span>
          <button onClick={onChooseFolder}>
            {settings.exportDir ? "Change" : "Choose"}
          </button>
        </div>
        <div className="segmented two" role="radiogroup" aria-label="Output">
          <button
            role="radio"
            aria-checked={settings.singleFile}
            className={settings.singleFile ? "on" : ""}
            onClick={() => onSettings({ singleFile: true })}
          >
            One file
          </button>
          <button
            role="radio"
            aria-checked={!settings.singleFile}
            className={!settings.singleFile ? "on" : ""}
            onClick={() => onSettings({ singleFile: false })}
          >
            A file per line
          </button>
        </div>
        <label className="checkbox">
          <input
            type="checkbox"
            checked={settings.overwrite}
            onChange={(e) => onSettings({ overwrite: e.target.checked })}
          />
          <span>Replace files that are already there</span>
        </label>
      </section>

      <section className="section">
        <div className="section-head">
          <h2>Your data</h2>
        </div>
        <p className="hint">
          Settings and pronunciations are kept on this computer only, in:
        </p>
        <code className="path-block">{dataDir ?? "not available"}</code>
        <label className="checkbox">
          <input
            type="checkbox"
            checked={settings.rememberScript}
            onChange={(e) => {
              const on = e.target.checked;
              onSettings({ rememberScript: on });
              if (!on) void forgetScript().catch(() => {});
            }}
          />
          <span>Remember my script between sessions</span>
        </label>
        <p className="hint">
          {settings.rememberScript
            ? "Your current script is kept in the folder above, and restored when you next open Textaudible. Turning this off deletes that copy."
            : "Off: your script is not saved unless you save it yourself. Nothing is ever sent anywhere."}
        </p>
        <p className="hint">
          A small log of technical events, never your text, is kept in the
          logs folder there, for troubleshooting.
        </p>
      </section>

      <section className="section">
        <div className="section-head">
          <h2>Performance</h2>
        </div>
        {perf && (
          <dl className="facts">
            <dt>Processor</dt>
            <dd>{perf.cpus} logical cores</dd>
            <dt>Memory</dt>
            <dd>{perf.ramGb ? `${Math.round(perf.ramGb)} GB` : "not known"}</dd>
            <dt>Voice engines</dt>
            <dd>
              {perf.engines}
              {perf.threadsPerEngine
                ? `, ${perf.threadsPerEngine} threads each`
                : ", threads chosen automatically"}
            </dd>
            <dt>Measured speed</dt>
            <dd>
              {rtf
                ? `makes speech ${(1 / rtf).toFixed(1)} times faster than it plays`
                : "not measured yet: estimates use a typical 4-core laptop"}
            </dd>
          </dl>
        )}
        <p className="hint">
          Engines are chosen from measurements on this kind of machine.
          Waiting-time estimates learn from your own renders.
        </p>
        <div className="actions">
          <button onClick={() => void resetSpeed()} disabled={!rtf}>
            Forget measured speed
          </button>
        </div>
      </section>

      <section className="section">
        <div className="section-head">
          <h2>Reset</h2>
        </div>
        <p className="hint">
          Returns every setting to its default. Your pronunciation list and
          your acceptance of the terms are kept.
        </p>
        <div className="actions">
          {confirming ? (
            <>
              <button className="primary" onClick={() => void resetAll()}>
                Reset all settings
              </button>
              <button onClick={() => setConfirming(false)}>Cancel</button>
            </>
          ) : (
            <button onClick={() => setConfirming(true)}>
              Reset all settings
            </button>
          )}
        </div>
      </section>

      {error && <ErrorPanel error={error} onDismiss={() => setError(null)} />}
    </div>
  );
}
