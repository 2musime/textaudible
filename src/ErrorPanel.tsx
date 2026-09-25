import { useState } from "react";
import { RESTARTABLE, type UiError } from "./api";

/**
 * One way to show a failure everywhere: what failed, what to do, and the
 * underlying detail folded away (NFR-2.5).
 */
export default function ErrorPanel({
  error,
  onDismiss,
  onRestart,
}: {
  error: UiError;
  onDismiss: () => void;
  onRestart?: () => void;
}) {
  const [showDetails, setShowDetails] = useState(false);
  const canRestart = Boolean(onRestart) && RESTARTABLE.has(error.code);

  return (
    <div className="error-panel" role="alert">
      <p className="error-what">{error.message}</p>
      {error.action && <p className="error-action">{error.action}</p>}
      {error.details && showDetails && (
        <pre className="error-details">{error.details}</pre>
      )}
      <div className="error-buttons">
        {canRestart && (
          <button className="primary" onClick={onRestart}>
            Restart voice engine
          </button>
        )}
        {error.details && (
          <button className="link" onClick={() => setShowDetails((s) => !s)}>
            {showDetails ? "Hide details" : "Details"}
          </button>
        )}
        <button className="link" onClick={onDismiss}>
          Dismiss
        </button>
      </div>
    </div>
  );
}
