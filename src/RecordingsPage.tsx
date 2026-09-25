import { useEffect, useRef, useState } from "react";
import ErrorPanel from "./ErrorPanel";
import { shortPath } from "./FolderPicker";
import Player, { type PlayerHandle } from "./Player";
import { PlayIcon } from "./icons";
import {
  formatDuration,
  listRecordings,
  readRecording,
  toUiError,
  wavToUrl,
  type Recording,
  type UiError,
} from "./api";

function size(bytes: number): string {
  return bytes >= 1024 * 1024
    ? `${(bytes / (1024 * 1024)).toFixed(1)} MB`
    : `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

function when(secs: number): string {
  const d = new Date(secs * 1000);
  const today = new Date();
  const sameDay = d.toDateString() === today.toDateString();
  return sameDay
    ? d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
    : d.toLocaleDateString([], { day: "numeric", month: "short", year: "numeric" });
}

/**
 * The recordings in the save folder, playable here so nobody has to open
 * another app. Listing reads file headers only; a file's audio is loaded when
 * it is played, and the previous one is released.
 */
export default function RecordingsPage({
  folder,
  active,
}: {
  folder: string | null;
  /** Refresh each time the page is opened; nothing runs in the background. */
  active: boolean;
}) {
  const [items, setItems] = useState<Recording[] | null>(null);
  const [error, setError] = useState<UiError | null>(null);
  const [current, setCurrent] = useState<string | null>(null);
  const [loading, setLoading] = useState<string | null>(null);
  const [url, setUrl] = useState<string | null>(null);
  const [wav, setWav] = useState<Uint8Array | null>(null);
  const player = useRef<PlayerHandle | null>(null);

  useEffect(() => {
    if (!active || !folder) return;
    listRecordings()
      .then((r) => {
        setItems(r);
        setError(null);
      })
      .catch((e) => setError(toUiError(e)));
  }, [active, folder]);

  // Release the loaded file when leaving, so it does not sit in memory.
  useEffect(() => {
    return () => {
      if (url) URL.revokeObjectURL(url);
    };
  }, [url]);

  async function play(r: Recording) {
    if (current === r.name && url) {
      player.current?.play();
      return;
    }
    setLoading(r.name);
    try {
      const bytes = await readRecording(r.name);
      setUrl(wavToUrl(bytes));
      setWav(bytes);
      setCurrent(r.name);
    } catch (e) {
      setError(toUiError(e));
    } finally {
      setLoading(null);
    }
  }

  const playing = items?.find((r) => r.name === current) ?? null;

  if (!folder) {
    return (
      <div className="recordings">
        <p className="hint">Choose where to save in Studio, and your recordings appear here.</p>
      </div>
    );
  }

  return (
    <div className="recordings">
      <Player
        ref={player}
        url={url}
        wav={wav}
        label={playing ? playing.name : null}
        detail={
          playing
            ? `${formatDuration(playing.durationSecs)}, ${size(playing.bytes)}`
            : "Choose a recording below to play it."
        }
        autoPlay
      />

      <div className="section-head recordings-head">
        <h2>Recordings</h2>
        <span className="section-meta" title={folder}>
          {items ? `${items.length} in ${shortPath(folder)}` : shortPath(folder)}
        </span>
      </div>

      {items && items.length === 0 && (
        <p className="hint">No recordings in this folder yet. Make one in Studio.</p>
      )}

      {items && items.length > 0 && (
        <ul className="recording-list">
          {items.map((r) => (
            <li key={r.name} className={r.name === current ? "current" : ""}>
              <button
                className="icon-button quiet"
                onClick={() => void play(r)}
                disabled={loading !== null}
                aria-label={`Play ${r.name}`}
                title="Play"
              >
                {loading === r.name ? <span className="spinner dark" aria-hidden="true" /> : <PlayIcon size={14} />}
              </button>
              <span className="recording-name" title={r.name}>
                {r.name}
              </span>
              <span className="recording-meta">{formatDuration(r.durationSecs)}</span>
              <span className="recording-meta">{size(r.bytes)}</span>
              <span className="recording-meta">{when(r.modified)}</span>
            </li>
          ))}
        </ul>
      )}

      {error && <ErrorPanel error={error} onDismiss={() => setError(null)} />}
    </div>
  );
}
