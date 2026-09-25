import { useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import mark from "./assets/mark-blue.png";
import { LEGAL_DOCS, LEGAL_VERSION, type LegalDoc } from "./legal";

/** One legal document, scrollable, as bundled HTML. */
export function LegalView({ doc }: { doc: LegalDoc }) {
  return (
    <article
      className="legal"
      // Bundled at build time from our own Markdown (vite.config.ts), with
      // links already turned into text. No user or remote content.
      dangerouslySetInnerHTML={{ __html: doc.html }}
    />
  );
}

/**
 * First launch, and any launch after the legal documents change.
 *
 * A first launch walks through welcome, terms, and a folder to save into.
 * When only the documents changed, it shows just the terms step and says so.
 */
export default function FirstRun({
  returning,
  exportDir,
  onChooseFolder,
  onAccept,
}: {
  /** Accepted an earlier version before: skip the welcome. */
  returning: boolean;
  exportDir: string | null;
  onChooseFolder: () => void;
  onAccept: (acceptance: { version: string; at: number }) => void;
}) {
  const [step, setStep] = useState<"welcome" | "terms" | "folder">(
    returning ? "terms" : "welcome",
  );
  const [reading, setReading] = useState<LegalDoc["key"]>("terms");
  const [agreed, setAgreed] = useState(false);
  const doc = LEGAL_DOCS.find((d) => d.key === reading) ?? LEGAL_DOCS[0];

  function accept() {
    onAccept({ version: LEGAL_VERSION, at: Math.floor(Date.now() / 1000) });
  }

  return (
    <div className="first-run" role="dialog" aria-modal="true" aria-labelledby="fr-title">
      <div className="first-run-card">
        {step === "welcome" && (
          <>
            <img src={mark} alt="" className="first-run-mark" />
            <h1 id="fr-title">Welcome to Textaudible</h1>
            <p>
              Turn your scripts into spoken audio on this computer. Choose a
              length of 1, 3 or 5 minutes, see how long the speech will be,
              and save it as one file.
            </p>
            <ul className="promises">
              <li>Works offline. It has no network access at all.</li>
              <li>Your scripts never leave this computer.</li>
              <li>No account, no subscription, no per-character billing.</li>
            </ul>
            <div className="actions">
              <button className="primary" onClick={() => setStep("terms")}>
                Continue
              </button>
            </div>
          </>
        )}

        {step === "terms" && (
          <>
            <h1 id="fr-title">
              {returning ? "The terms have been updated" : "Before you start"}
            </h1>
            <p>
              {returning
                ? "Please read and accept the updated documents to keep using Textaudible."
                : "Textaudible is free to use and to share. Please read and accept these documents."}
            </p>
            <div className="segmented three" role="tablist" aria-label="Documents">
              {LEGAL_DOCS.map((d) => (
                <button
                  key={d.key}
                  role="tab"
                  aria-selected={reading === d.key}
                  className={reading === d.key ? "on" : ""}
                  onClick={() => setReading(d.key)}
                >
                  {d.title}
                </button>
              ))}
            </div>
            <LegalView doc={doc} />
            <label className="checkbox">
              <input
                type="checkbox"
                checked={agreed}
                onChange={(e) => setAgreed(e.target.checked)}
              />
              <span>
                I have read and agree to the Terms of Use, the Privacy Policy
                and the Acceptable Use Policy.
              </span>
            </label>
            <div className="actions">
              <button
                className="primary"
                disabled={!agreed}
                onClick={() => (returning ? accept() : setStep("folder"))}
              >
                {returning ? "Accept and continue" : "Accept"}
              </button>
              <button onClick={() => void getCurrentWindow().close()}>
                Decline and quit
              </button>
            </div>
          </>
        )}

        {step === "folder" && (
          <>
            <h1 id="fr-title">Where should audio go?</h1>
            <p>
              Choose a folder for the audio you make. You can change it later
              in Settings.
            </p>
            <div className="export">
              <span className={exportDir ? "path" : "path unset"}>
                {exportDir ?? "no folder chosen yet"}
              </span>
              <button onClick={onChooseFolder}>
                {exportDir ? "Change" : "Choose"}
              </button>
            </div>
            <div className="actions">
              <button className="primary" onClick={accept}>
                {exportDir ? "Start" : "Skip for now"}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
