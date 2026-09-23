import { useEffect, useState } from "react";
import ErrorPanel from "./ErrorPanel";
import {
  lexiconList,
  lexiconRemove,
  lexiconSet,
  previewPronunciation,
  toUiError,
  wavToUrl,
  type LexEntry,
  type UiError,
} from "./api";

/**
 * Pronunciation list (FR-1.7, FR-1.8).
 *
 * Collapsed until needed. Most sessions never touch it, and it should not
 * compete with writing and rendering for attention. It opens automatically
 * once entries exist, because then it is worth seeing.
 */
export default function Lexicon({
  voice,
  ready,
  standalone = false,
}: {
  voice: string;
  ready: boolean;
  /** On its own page: always open, no toggle. */
  standalone?: boolean;
}) {
  const [entries, setEntries] = useState<LexEntry[]>([]);
  const [openState, setOpen] = useState(false);
  const open = standalone || openState;
  const [word, setWord] = useState("");
  const [respelling, setRespelling] = useState("");
  const [error, setError] = useState<UiError | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    lexiconList()
      .then((e) => {
        setEntries(e);
        if (e.length > 0) setOpen(true);
      })
      .catch((e) => setError(toUiError(e)));
  }, []);

  async function onSave() {
    setBusy(true);
    setError(null);
    try {
      setEntries(await lexiconSet(word, respelling));
      setWord("");
      setRespelling("");
    } catch (e) {
      setError(toUiError(e));
    } finally {
      setBusy(false);
    }
  }

  async function onHear() {
    setBusy(true);
    setError(null);
    try {
      const r = await previewPronunciation(respelling, voice);
      const url = wavToUrl(r.wav);
      const audio = new Audio(url);
      audio.onended = () => URL.revokeObjectURL(url);
      await audio.play();
    } catch (e) {
      setError(toUiError(e));
    } finally {
      setBusy(false);
    }
  }

  async function onRemove(w: string) {
    try {
      setEntries(await lexiconRemove(w));
    } catch (e) {
      setError(toUiError(e));
    }
  }

  return (
    <section className="section">
      <div className="section-head">
        <h2>Pronunciations</h2>
        {standalone ? (
          <span className="section-meta">
            {entries.length} saved
          </span>
        ) : (
          <button
            className="toggle"
            onClick={() => setOpen((o) => !o)}
            aria-expanded={open}
          >
            {open
              ? "Hide"
              : entries.length > 0
                ? `Show ${entries.length} saved`
                : "Add one"}
          </button>
        )}
      </div>

      {open && (
        <>
          <p className="hint">
            Teach the voice a name it gets wrong. Spell it out in{" "}
            <strong>real words</strong>: <em>Shopify</em> becomes{" "}
            <em>Shop if eye</em>. Made up spellings get read letter by letter,
            so listen before you save.
          </p>

          <div className="row">
            <label className="field">
              <span className="label">Word</span>
              <input
                type="text"
                value={word}
                onChange={(e) => setWord(e.target.value)}
                placeholder="Shopify"
                spellCheck={false}
              />
            </label>
            <label className="field">
              <span className="label">Sounds like</span>
              <input
                type="text"
                value={respelling}
                onChange={(e) => setRespelling(e.target.value)}
                placeholder="Shop if eye"
                spellCheck={false}
              />
            </label>
          </div>

          <div className="actions">
            <button
              onClick={onHear}
              disabled={!ready || !respelling.trim() || busy}
            >
              Listen
            </button>
            <button
              onClick={onSave}
              disabled={!word.trim() || !respelling.trim() || busy}
            >
              Save
            </button>
            {!respelling.trim() && (
              <span className="why">type how it should sound to hear it</span>
            )}
          </div>

          {error && (
            <ErrorPanel error={error} onDismiss={() => setError(null)} />
          )}

          {entries.length > 0 ? (
            <ul className="entries">
              {entries.map((e) => (
                <li key={e.word}>
                  <span className="entry-word">{e.word}</span>
                  <span className="entry-arrow">to</span>
                  <span className="entry-respell">{e.respelling}</span>
                  <button
                    className="link"
                    onClick={() => onRemove(e.word)}
                    aria-label={`Remove ${e.word}`}
                  >
                    Remove
                  </button>
                </li>
              ))}
            </ul>
          ) : (
            <p className="empty">
              Nothing saved yet. Anything you add here applies to every line.
            </p>
          )}
        </>
      )}
    </section>
  );
}
