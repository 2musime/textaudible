import mark from "./assets/mark-blue.png";
import Keys from "./Keys";

/**
 * Where the app opens: what Textaudible is, why it exists, and the three
 * steps to a finished file. One screen, no scrolling, one obvious next step.
 */
export default function WelcomePage({
  onStart,
  onOpen,
  onGuide,
  showOnStart,
  onShowOnStart,
}: {
  onStart: () => void;
  onOpen: () => void;
  onGuide: () => void;
  showOnStart: boolean;
  onShowOnStart: (on: boolean) => void;
}) {
  return (
    <div className="welcome">
      <img src={mark} alt="" className="welcome-mark" />
      <h1 className="welcome-title">Your scripts, spoken. On your own computer.</h1>
      <p className="welcome-lead">
        Textaudible turns written text into clear narration without sending a
        word anywhere. No account, no internet connection, no cost per
        character.
      </p>

      <ol className="welcome-steps">
        <li>
          <span className="step-num">1</span>
          <div>
            <h2>Write or open a script</h2>
            <p>Type, paste, or open a text file. Hear any line as you go.</p>
          </div>
        </li>
        <li>
          <span className="step-num">2</span>
          <div>
            <h2>Choose a voice and length</h2>
            <p>Six English voices. Speak the full script, or a 1, 3 or 5 minute sample.</p>
          </div>
        </li>
        <li>
          <span className="step-num">3</span>
          <div>
            <h2>Make the audio file</h2>
            <p>One WAV file, ready for your video or podcast editor.</p>
          </div>
        </li>
      </ol>

      <div className="welcome-actions">
        <button className="primary big" onClick={onStart} autoFocus>
          Start writing
        </button>
        <button onClick={onOpen}>Open a script</button>
        <button className="link" onClick={onGuide}>
          Read the guide
        </button>
      </div>

      <p className="welcome-why">
        Why offline: drafts, client work and unpublished ideas stay yours. The
        app has no network access at all, so it works on a plane or during a
        power cut too.
      </p>

      <div className="welcome-foot">
        <label className="checkbox">
          <input
            type="checkbox"
            checked={showOnStart}
            onChange={(e) => onShowOnStart(e.target.checked)}
          />
          <span>Show this page when Textaudible opens</span>
        </label>
        <span className="hint">
          Hear a line with <Keys keys={["Ctrl", "Enter"]} />
        </span>
      </div>
    </div>
  );
}
