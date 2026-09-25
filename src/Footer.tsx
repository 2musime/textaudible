/**
 * The status bar: engine state on the left, the documents on the right,
 * then version and publisher. Always visible, never
 * more than one line.
 */
export default function Footer({
  state,
  version,
  onDoc,
}: {
  state: "ready" | "starting" | "error";
  version: string | null;
  onDoc: (doc: "terms" | "privacy") => void;
}) {
  const status =
    state === "ready"
      ? "Voice engine ready"
      : state === "starting"
        ? "Warming up the voice engine"
        : "Voice engine unavailable";

  return (
    <footer className="footer">
      <div className="footer-inner">
        <span className={`footer-status ${state}`} role="status">
          {status}
        </span>
        <nav className="footer-links" aria-label="Documents">
          <button className="link" onClick={() => onDoc("terms")}>
            Terms
          </button>
          <button className="link" onClick={() => onDoc("privacy")}>
            Privacy
          </button>
        </nav>
        <span className="footer-meta">
          {version ? `Textaudible ${version}` : "Textaudible"} · © 2026 Sokrab
          Information Technology
        </span>
      </div>
    </footer>
  );
}
