import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import noticesHtml from "../THIRD_PARTY_LICENSES.md?html";
import mark from "./assets/mark-blue.png";
import { LegalView } from "./FirstRun";
import { LEGAL_DOCS, type LegalDoc } from "./legal";

interface AboutInfo {
  appVersion: string;
  engine: string;
  model: string;
  pronunciation: string;
  platform: string;
}

const NOTICES: LegalDoc = {
  key: "terms",
  title: "Third-party notices",
  version: "",
  html: noticesHtml,
};

type DocKey = LegalDoc["key"] | "notices";

/** Versions, credits and the documents that govern the app (NFR-6.5). */
export default function AboutPage({
  accepted,
  docRequest,
}: {
  accepted: { at: number } | null;
  /** From the footer's Terms and Privacy links. */
  docRequest: { doc: "terms" | "privacy"; n: number } | null;
}) {
  const [info, setInfo] = useState<AboutInfo | null>(null);
  const [reading, setReading] = useState<DocKey>("terms");
  const [copied, setCopied] = useState<string | null>(null);

  useEffect(() => {
    invoke<AboutInfo>("about_info").then(setInfo).catch(() => {});
  }, []);

  useEffect(() => {
    if (!docRequest) return;
    setReading(docRequest.doc);
    setTimeout(
      () => document.getElementById("about-documents")?.scrollIntoView({ block: "start" }),
      0,
    );
  }, [docRequest]);

  async function copyDiagnostics() {
    try {
      const text = await invoke<string>("diagnostics");
      await navigator.clipboard.writeText(text);
      setCopied("Copied. It holds no script text and no file paths.");
    } catch {
      setCopied("Could not copy. Try again.");
    }
  }

  const doc =
    reading === "notices" ? NOTICES : (LEGAL_DOCS.find((d) => d.key === reading) ?? LEGAL_DOCS[0]);

  return (
    <div className="about">
      <section className="section about-head">
        <img src={mark} alt="" className="about-mark" />
        <div>
          <h2 className="about-name">Textaudible {info ? info.appVersion : ""}</h2>
          <p className="hint">Offline text to speech for content creators.</p>
          <p className="hint">
            Published by Sokrab Information Technology,{" "}
            <span className="url">https://sokrab.com</span>
          </p>
        </div>
      </section>

      <section className="section">
        <div className="section-head">
          <h2>Inside</h2>
        </div>
        {info && (
          <dl className="facts">
            <dt>Speech engine</dt>
            <dd>{info.engine}</dd>
            <dt>Voice model</dt>
            <dd>{info.model}</dd>
            <dt>Pronunciation</dt>
            <dd>{info.pronunciation}</dd>
            <dt>Platform</dt>
            <dd>{info.platform}</dd>
          </dl>
        )}
        <p className="hint">
          The voices come from the Kokoro-82M model by hexgrad, released under
          the Apache 2.0 licence. Full credits are in the third-party notices
          below.
        </p>
      </section>

      <section className="section">
        <div className="section-head">
          <h2 id="about-documents">Documents</h2>
          {accepted && (
            <span className="section-meta">
              accepted {new Date(accepted.at * 1000).toLocaleDateString()}
            </span>
          )}
        </div>
        <div className="segmented four" role="tablist" aria-label="Documents">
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
          <button
            role="tab"
            aria-selected={reading === "notices"}
            className={reading === "notices" ? "on" : ""}
            onClick={() => setReading("notices")}
          >
            Third-party notices
          </button>
        </div>
        <LegalView doc={doc} />
      </section>

      <section className="section">
        <div className="section-head">
          <h2>Support</h2>
        </div>
        <p className="hint">
          For help, visit <span className="url">https://sokrab.com</span>. If
          you report a problem, include the diagnostics below.
        </p>
        <div className="actions">
          <button onClick={() => void copyDiagnostics()}>Copy diagnostics</button>
          {copied && <span className="why">{copied}</span>}
        </div>
      </section>
    </div>
  );
}
