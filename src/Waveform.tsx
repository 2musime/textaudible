import { useEffect, useRef } from "react";

/**
 * The audio you just made, drawn from its own samples.
 *
 * Partially answers FR-4.10. It is also the one piece of decoration in the
 * interface, and it earns its place by being real: these are the peaks of the
 * actual WAV, not an animation. Before anything is previewed it draws a flat
 * line, which is what silence looks like.
 *
 * Parses the PCM directly rather than going through AudioContext: the format
 * is known (mono 16 bit at 24 kHz), and decoding by hand keeps this synchronous
 * and free of audio graph setup.
 */
export default function Waveform({
  wav,
  playing,
}: {
  wav: number[] | Uint8Array | null;
  playing: boolean;
}) {
  const ref = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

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

    // Silence: a single quiet line across the middle.
    if (!wav || wav.length < 45) {
      ctx.strokeStyle = faint;
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(0, mid);
      ctx.lineTo(cssWidth, mid);
      ctx.stroke();
      return;
    }

    // 16 bit PCM after the 44 byte canonical WAV header.
    const bytes = wav instanceof Uint8Array ? wav : new Uint8Array(wav);
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const start = 44;
    const count = Math.floor((bytes.length - start) / 2);
    if (count <= 0) return;

    const barWidth = 2;
    const gap = 1;
    const bars = Math.max(1, Math.floor(cssWidth / (barWidth + gap)));
    const perBar = Math.max(1, Math.floor(count / bars));

    ctx.fillStyle = playing ? accent : faint;

    for (let b = 0; b < bars; b++) {
      let peak = 0;
      const from = b * perBar;
      const to = Math.min(count, from + perBar);
      // Stride through rather than reading every sample: at 24 kHz a long line
      // holds far more samples than the canvas has pixels.
      const stride = Math.max(1, Math.floor((to - from) / 48));
      for (let i = from; i < to; i += stride) {
        const v = Math.abs(view.getInt16(start + i * 2, true)) / 32768;
        if (v > peak) peak = v;
      }
      // Slight floor so quiet passages stay visible as a line rather than gaps.
      const h = Math.max(1, peak * (cssHeight - 4));
      ctx.fillRect(b * (barWidth + gap), mid - h / 2, barWidth, h);
    }
  }, [wav, playing]);

  return <canvas ref={ref} className="waveform" aria-hidden="true" />;
}
