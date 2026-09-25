import mark from "./assets/mark-blue.png";

/**
 * Where the app opens: the promise in one line, and the way in. Users know
 * what the app is; the page gets out of their way.
 */
export default function WelcomePage({
  onStart,
  onOpen,
  showOnStart,
  onShowOnStart,
}: {
  onStart: () => void;
  onOpen: () => void;
  showOnStart: boolean;
  onShowOnStart: (on: boolean) => void;
}) {
  return (
    <div className="welcome">
      <img src={mark} alt="" className="welcome-mark" />
      <h1 className="welcome-title">Your scripts, spoken. On your own computer.</h1>
      <div className="welcome-actions">
        <button className="primary big" onClick={onStart} autoFocus>
          Start writing
        </button>
        <button onClick={onOpen}>Open a script</button>
      </div>

      <div className="welcome-foot">
        <label className="checkbox">
          <input
            type="checkbox"
            checked={showOnStart}
            onChange={(e) => onShowOnStart(e.target.checked)}
          />
          <span>Show this page when Textaudible opens</span>
        </label>
      </div>
    </div>
  );
}
