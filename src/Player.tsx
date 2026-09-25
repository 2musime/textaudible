import { forwardRef, useEffect, useImperativeHandle, useRef, useState } from "react";
import Waveform from "./Waveform";
import { PauseIcon, PlayIcon, VolumeIcon } from "./icons";

export interface PlayerHandle {
  play: () => void;
}

function clock(secs: number): string {
  if (!Number.isFinite(secs) || secs < 0) return "0:00";
  const s = Math.floor(secs);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/**
 * The one player: previews and finished files load here.
 *
 * Replaces the browser's own audio controls with the app's: play and pause,
 * the waveform as a seek bar (FR-4.3, FR-4.10), and elapsed against total
 * time. The waveform is also a keyboard slider: arrows move five seconds,
 * Home and End jump to either end (NFR-2.6).
 */
const Player = forwardRef<
  PlayerHandle,
  {
    url: string | null;
    wav: number[] | Uint8Array | null;
    /** What is loaded, such as "Line 3 preview". */
    label: string | null;
    detail: string | null;
    autoPlay: boolean;
  }
>(function Player({ url, wav, label, detail, autoPlay }, handle) {
  const audio = useRef<HTMLAudioElement | null>(null);
  const [playing, setPlaying] = useState(false);
  const [time, setTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [volume, setVolume] = useState(1);
  const [muted, setMuted] = useState(false);
  // Elapsed / total, or elapsed / time still to play.
  const [showRemaining, setShowRemaining] = useState(false);

  // Volume and mute carry over when a new file loads.
  useEffect(() => {
    const a = audio.current;
    if (!a) return;
    a.volume = volume;
    a.muted = muted;
  }, [volume, muted, url]);

  useImperativeHandle(handle, () => ({
    play: () => void audio.current?.play().catch(() => {}),
  }));

  useEffect(() => {
    setTime(0);
    setDuration(0);
    setPlaying(false);
    if (url && autoPlay) {
      const a = audio.current;
      // After the new source has been attached.
      setTimeout(() => void a?.play().catch(() => {}), 0);
    }
  }, [url, autoPlay]);

  // Smooth progress while playing; timeupdate alone fires only a few times
  // a second.
  useEffect(() => {
    if (!playing) return;
    let frame = 0;
    const tick = () => {
      if (audio.current) setTime(audio.current.currentTime);
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [playing]);

  function seek(fraction: number) {
    const a = audio.current;
    if (!a || !duration) return;
    a.currentTime = Math.min(duration, Math.max(0, fraction * duration));
    setTime(a.currentTime);
  }

  function onKey(e: React.KeyboardEvent) {
    const a = audio.current;
    if (!a || !duration) return;
    const step =
      e.key === "ArrowRight" ? 5 : e.key === "ArrowLeft" ? -5 : null;
    if (step !== null) {
      e.preventDefault();
      seek((a.currentTime + step) / duration);
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      seek(e.key === "Home" ? 0 : 1);
    } else if (e.key === " ") {
      e.preventDefault();
      void (a.paused ? a.play() : a.pause());
    }
  }

  const loaded = Boolean(url);

  return (
    <div className={loaded ? "player" : "player idle"}>
      {url && (
        <audio
          ref={audio}
          src={url}
          preload="auto"
          onLoadedMetadata={(e) => setDuration(e.currentTarget.duration)}
          onPlay={() => setPlaying(true)}
          onPause={() => setPlaying(false)}
          onEnded={() => {
            setPlaying(false);
            setTime(duration);
          }}
        />
      )}
      <button
        className="play-button"
        disabled={!loaded}
        onClick={() => {
          const a = audio.current;
          if (a) void (a.paused ? a.play() : a.pause());
        }}
        aria-label={playing ? "Pause" : "Play"}
      >
        {playing ? <PauseIcon size={18} /> : <PlayIcon size={18} />}
      </button>
      <div className="player-body">
        <div className="player-head">
          <span className="player-label">
            {label ?? "Your audio appears here"}
          </span>
          {loaded && (
            <button
              className="player-time"
              onClick={() => setShowRemaining((r) => !r)}
              title={showRemaining ? "Show total length" : "Show time remaining"}
              aria-label={
                showRemaining
                  ? `${clock(time)} played, ${clock(duration - time)} remaining. Show total length`
                  : `${clock(time)} of ${clock(duration)}. Show time remaining`
              }
            >
              {clock(time)} / {showRemaining ? `-${clock(duration - time)}` : clock(duration)}
            </button>
          )}
        </div>
        <div
          className="player-wave"
          role="slider"
          tabIndex={loaded ? 0 : -1}
          aria-label="Position"
          aria-valuemin={0}
          aria-valuemax={Math.round(duration)}
          aria-valuenow={Math.round(time)}
          aria-valuetext={`${clock(time)} of ${clock(duration)}`}
          onKeyDown={onKey}
        >
          <Waveform
            wav={wav}
            progress={duration ? time / duration : 0}
            onSeek={seek}
          />
        </div>
        <div className="player-foot">
        <p className="player-detail">
          {detail ??
            (loaded
              ? ""
              : "Put the cursor on a line and press Hear, or make the audio file.")}
        </p>
        {loaded && (
          <div className="volume">
            <button
              className="icon-button quiet"
              onClick={() => setMuted((m) => !m)}
              aria-label={muted ? "Unmute" : "Mute"}
              aria-pressed={muted}
              title={muted ? "Unmute" : "Mute"}
            >
              <VolumeIcon muted={muted || volume === 0} size={16} />
            </button>
            <input
              type="range"
              min={0}
              max={1}
              step={0.05}
              value={muted ? 0 : volume}
              onChange={(e) => {
                setVolume(Number(e.target.value));
                setMuted(false);
              }}
              aria-label="Volume"
            />
          </div>
        )}
        </div>
      </div>
    </div>
  );
});

export default Player;
