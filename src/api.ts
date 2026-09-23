// Typed wrappers over the Tauri command surface. The frontend holds no shell
// and no network permission; these are its only route to the backend.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface EngineStatus {
  ready: boolean;
  voices: string[];
  error: string | null;
}

export interface PreviewResult {
  wav: number[];
  duration_secs: number;
  elapsed_secs: number;
}

/** What the backend sends when a command fails. See `UiError` in error.rs. */
export interface UiError {
  code: string;
  message: string;
  action: string | null;
  details: string | null;
}

/** Codes where a fresh engine is the likely fix. */
export const RESTARTABLE = new Set([
  "crashed",
  "timed_out",
  "no_reply",
  "engine_unavailable",
]);

/** Normalise anything thrown into a UiError, so the UI has one shape to show. */
export function toUiError(e: unknown): UiError {
  if (e && typeof e === "object" && "code" in e && "message" in e) {
    return e as UiError;
  }
  const text = e instanceof Error ? e.message : String(e);
  return { code: "unknown", message: text, action: null, details: null };
}

/**
 * Invoke with a watchdog. The backend bounds every synthesis itself; this is
 * the net under that, so a reply lost anywhere between the two still ends the
 * wait with a message instead of leaving a button stuck on "Listening...".
 */
async function call<T>(
  cmd: string,
  args: Record<string, unknown>,
  timeoutMs: number,
): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const watchdog = new Promise<never>((_, reject) => {
    timer = setTimeout(
      () =>
        reject({
          code: "no_reply",
          message: "The voice engine did not answer in time.",
          action: "Try again. If it keeps happening, restart the voice engine.",
          details: null,
        } satisfies UiError),
      timeoutMs,
    );
  });
  try {
    return await Promise.race([invoke<T>(cmd, args), watchdog]);
  } catch (e) {
    throw toUiError(e);
  } finally {
    clearTimeout(timer);
  }
}

const QUICK_MS = 15_000;
/**
 * A net for a lost reply, not a time limit: the backend bounds each segment
 * itself, and the user can press Stop at any point.
 */
const PREVIEW_MS = 600_000;

export function engineStatus(): Promise<EngineStatus> {
  return call<EngineStatus>("engine_status", {}, QUICK_MS);
}

export function restartEngine(): Promise<void> {
  return call<void>("restart_engine", {}, QUICK_MS);
}

export function previewLine(
  text: string,
  voice: string,
  speed: number,
): Promise<PreviewResult> {
  return call<PreviewResult>("preview_line", { text, voice, speed }, PREVIEW_MS);
}

export function cancelPreview(): Promise<void> {
  return call<void>("cancel_preview", {}, QUICK_MS);
}

/** Turn returned WAV bytes into a playable object URL. */
export function wavToUrl(bytes: number[]): string {
  const buf = new Uint8Array(bytes);
  return URL.createObjectURL(new Blob([buf], { type: "audio/wav" }));
}

// --- Pronunciation lexicon ---

export interface LexEntry {
  word: string;
  respelling: string;
}

export function lexiconList(): Promise<LexEntry[]> {
  return call<LexEntry[]>("lexicon_list", {}, QUICK_MS);
}

export function lexiconSet(
  word: string,
  respelling: string,
): Promise<LexEntry[]> {
  return call<LexEntry[]>("lexicon_set", { word, respelling }, QUICK_MS);
}

export function lexiconRemove(word: string): Promise<LexEntry[]> {
  return call<LexEntry[]>("lexicon_remove", { word }, QUICK_MS);
}

/** FR-1.8: hear a respelling before saving it. */
export function previewPronunciation(
  respelling: string,
  voice: string,
): Promise<PreviewResult> {
  return call<PreviewResult>(
    "preview_pronunciation",
    { respelling, voice },
    PREVIEW_MS,
  );
}

// --- Batch rendering ---

export interface LineSpec {
  text: string;
  speed: number;
  pause_after_ms: number;
}

export type LineOutcome =
  | { kind: "written"; path: string; cached: boolean }
  | { kind: "skipped"; reason: string }
  | { kind: "failed"; error: string }
  | { kind: "cancelled" };

export type RenderProgress =
  | { event: "started"; total: number }
  | { event: "line"; index: number; outcome: LineOutcome }
  | {
      event: "finished";
      written: number;
      failed: number;
      skipped: number;
      cancelled: boolean;
    };

export function renderScript(args: {
  lines: LineSpec[];
  voice: string;
  exportDir: string;
  overwrite: boolean;
}): Promise<LineOutcome[]> {
  // No watchdog: a render legitimately runs for minutes. Progress events and a
  // stall notice in the UI cover it instead.
  return invoke<LineOutcome[]>("render_script", {
    lines: args.lines,
    voice: args.voice,
    exportDir: args.exportDir,
    overwrite: args.overwrite,
  }).catch((e) => {
    throw toUiError(e);
  });
}

export function cancelRender(): Promise<void> {
  return call<void>("cancel_render", {}, QUICK_MS);
}

/** Progress is pushed, not polled, so a long render never blocks the UI. */
export function onRenderProgress(
  handler: (p: RenderProgress) => void,
): Promise<() => void> {
  return listen<RenderProgress>("render:progress", (e) => handler(e.payload));
}
