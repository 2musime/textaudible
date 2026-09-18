import { useEffect, useState } from "react";
import {
  lexiconList,
  lexiconSet,
  lexiconRemove,
  previewPronunciation,
  wavToUrl,
  type LexEntry,
} from "./api";

/**
 * Pronunciation list (FR-1.7, FR-1.8).
 *
 * Respellings, not phonetic notation: creators write "Shop if eye", not IPA.
 * A first attempt often misses, so the entry can be auditioned before saving.
 */
export default function Lexicon({
  voice,
  ready,
}: {
  voice: string;
  ready: boolean;
}) {
  const [entries, setEntries] = useState<LexEntry[]>([]);
  const [word, setWord] = useState("");
  const [respelling, setRespelling] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    lexiconList().then(setEntries).catch(() => {});
  }, []);

  async function onSave() {
    setBusy(true);
    setError(null);
    try {
      setEntries(await lexiconSet(word, respelling));
      setWord("");
      setRespelling("");
    } catch (e) {
      setError(String(e));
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
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function onRemove(w: string) {
    try {
      setEntries(await lexiconRemove(w));
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <section className="lexicon">
      <h2>Pronunciations</h2>
      <p className="hint">
        Fix a name the voice gets wrong. Spell it out using{" "}
        <strong>real words</strong>: <em>Shopify</em> becomes{" "}
        <em>Shop if eye</em>, and <em>Kahneman</em> becomes{" "}
        <em>Con uh man</em>. Made up spellings get read letter by letter, so
        listen before you save.
      </p>

      <div className="row">
        <label className="field">
          <span className="label">Word</span>
          <input
            value={word}
            onChange={(e) => setWord(e.target.value)}
            placeholder="Shopify"
            spellCheck={false}
          />
        </label>
        <label className="field">
          <span className="label">Sounds like</span>
          <input
            value={respelling}
            onChange={(e) => setRespelling(e.target.value)}
            placeholder="Shop if eye"
            title="Use real words. Made up spellings are read letter by letter."
            spellCheck={false}
          />
        </label>
      </div>

      <div className="actions">
        <button onClick={onHear} disabled={!ready || !respelling.trim() || busy}>
          Listen
        </button>
        <button
          onClick={onSave}
          disabled={!word.trim() || !respelling.trim() || busy}
        >
          Save
        </button>
      </div>

      {error && <pre className="message error">{error}</pre>}

      {entries.length > 0 && (
        <ul className="entries">
          {entries.map((e) => (
            <li key={e.word}>
              <span className="entry-word">{e.word}</span>
              <span className="entry-arrow">→</span>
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
      )}
    </section>
  );
}
