import { useEffect, useMemo, useRef, useState } from "react";

/**
 * The audio, drawn from its own samples, doubling as the progress bar.
 *
 * Answers FR-4.10: bars already played are drawn in the accent colour, and a
 * click anywhere jumps there. These are the peaks of the actual WAV, not an
 * animation; with nothing loaded it draws a flat line, which is what silence
 * looks like.
 *
 * Parses the PCM directly rather than going through AudioContext: the format
 * is known (mono 16 bit at 24 kHz), and decoding by hand keeps this
 * synchronous and free of audio graph setup.
 */
export default function Waveform({
  wav,
  progress = 0,
  onSeek,
}: {
  wav: number[] | Uint8Array | null;
  /** Fraction played, 0 to 1. */
  progress?: number;
  onSeek?: (fraction: number) => void;
}) {
  const ref = useRef<HTMLCanvasElement | null>(null);
  const [width, setWidth] = useState(0);

  // Redraw on resize, so the bars always fill the card.
  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ro = new ResizeObserver(() => setWidth(canvas.clientWidth));
    ro.observe(canvas);
    return () => ro.disconnect();
  }, []);

  // Decoded once per file: 16 bit PCM after the 44 byte canonical WAV header.
  const pcm = useMemo(() => {
    if (!wav || wav.length < 45) return null;
    const bytes = wav instanceof Uint8Array ? wav : new Uint8Array(wav);
    return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  }, [wav]);

  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;

    const dpr = window.devicePixelRatio || 1;
    const cssWidth = canvas.clientWidth;
    const cssHeight = canvas.clientHeight;
    canvas.width = Math.max(1, Math.floor(cssWidth * dpr));
    canvas.height = Math.max(1, Math.floor(cssHeight * dpr));
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, cssWidth, cssHeight);

    const mid = cssHeight / 2;
    const style = getComputedStyle(document.documentElement);
    const accent = style.getPropertyValue("--accent").trim() || "#1f6feb";
    const faint = style.getPropertyValue("--line-strong").trim() || "#c9cfd7";

    if (!pcm) {
      ctx.strokeStyle = faint;
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(0, mid);
      ctx.lineTo(cssWidth, mid);
      ctx.stroke();
      return;
    }

    const start = 44;
    const count = Math.floor((pcm.byteLength - start) / 2);
    if (count <= 0) return;

    const barWidth = 2;
    const gap = 1;
    const bars = Math.max(1, Math.floor(cssWidth / (barWidth + gap)));
    const perBar = Math.max(1, Math.floor(count / bars));
    const played = Math.round(bars * Math.min(1, Math.max(0, progress)));

    for (let b = 0; b < bars; b++) {
      let peak = 0;
      const from = b * perBar;
      const to = Math.min(count, from + perBar);
      // Stride through rather than reading every sample: at 24 kHz a long
      // file holds far more samples than the canvas has pixels.
      const stride = Math.max(1, Math.floor((to - from) / 48));
      for (let i = from; i < to; i += stride) {
        const v = Math.abs(pcm.getInt16(start + i * 2, true)) / 32768;
        if (v > peak) peak = v;
      }
      const h = Math.max(1, peak * (cssHeight - 4));
      ctx.fillStyle = b < played ? accent : faint;
      ctx.fillRect(b * (barWidth + gap), mid - h / 2, barWidth, h);
    }
  }, [pcm, progress, width]);

  return (
    <canvas
      ref={ref}
      className={onSeek && pcm ? "waveform seekable" : "waveform"}
      aria-hidden="true"
      onClick={(e) => {
        if (!onSeek || !pcm) return;
        const r = e.currentTarget.getBoundingClientRect();
        onSeek((e.clientX - r.left) / r.width);
      }}
    />
  );
}
