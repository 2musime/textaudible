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

/** A short sample of a voice; cached by the backend after the first time. */
export function voiceSample(voice: string): Promise<PreviewResult> {
  return call<PreviewResult>("voice_sample", { voice }, PREVIEW_MS);
}

export function cancelPreview(): Promise<void> {
  return call<void>("cancel_preview", {}, QUICK_MS);
}

/** Turn returned WAV bytes into a playable object URL. */
export function wavToUrl(bytes: number[] | Uint8Array<ArrayBuffer>): string {
  const buf = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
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
  | { kind: "written"; path: string; cached: boolean; trimmed: boolean }
  | { kind: "skipped"; reason: string }
  | { kind: "failed"; error: string }
  | { kind: "cancelled" };

export type RenderProgress =
  | { event: "started"; total: number }
  | { event: "planned"; segments: number; est_secs: number }
  | {
      event: "segment";
      done: number;
      segments: number;
      done_secs: number;
      est_secs: number;
    }
  | { event: "line"; index: number; outcome: LineOutcome }
  | {
      event: "finished";
      written: number;
      failed: number;
      skipped: number;
      cancelled: boolean;
      output_secs: number;
      limit_reached: boolean;
      synthesized_secs: number;
      /** The single output file, when one was written. */
      file: string | null;
    };

/** Where the length limit is expected to stop the speech. */
export interface Cut {
  line: number;
  /** Byte offset in that line, from the backend. */
  offset: number;
  words_left: number;
}

export interface ScriptEstimate {
  full_secs: number;
  output_secs: number;
  line_secs: number[];
  cut: Cut | null;
  wait_secs_low: number;
  wait_secs_high: number;
}

/** FR-4.13: text work only, cheap enough to run as the user types. */
export function estimateScript(
  lines: LineSpec[],
  voice: string,
  limitSecs: number | null,
): Promise<ScriptEstimate> {
  return call<ScriptEstimate>(
    "estimate_script",
    { lines, voice, limitSecs },
    QUICK_MS,
  );
}

export function renderScript(args: {
  lines: LineSpec[];
  voice: string;
  exportDir: string;
  overwrite: boolean;
  limitSecs: number | null;
  singleFile: boolean;
}): Promise<LineOutcome[]> {
  // No watchdog: a render legitimately runs for minutes. Progress events and a
  // stall notice in the UI cover it instead.
  return invoke<LineOutcome[]>("render_script", {
    lines: args.lines,
    voice: args.voice,
    exportDir: args.exportDir,
    overwrite: args.overwrite,
    limitSecs: args.limitSecs,
    singleFile: args.singleFile,
  }).catch((e) => {
    throw toUiError(e);
  });
}

/** The file the last render wrote, as raw bytes for the player. */
export async function outputAudio(): Promise<Uint8Array<ArrayBuffer>> {
  const buf = await call<ArrayBuffer>("output_audio", {}, 60_000);
  return new Uint8Array(buf);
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

/** "45 s", "4 min 50 s", "12 min". */
export function formatDuration(secs: number): string {
  const s = Math.max(0, Math.round(secs));
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  const r = s % 60;
  if (m >= 10 || r === 0) return `${Math.round(s / 60)} min`;
  return `${m} min ${r} s`;
}

/** A range, stated loosely: a precise wrong number is worse than a vague one. */
export function formatWait(low: number, high: number): string {
  if (high < 60) {
    const a = Math.max(1, Math.round(low / 5) * 5);
    const b = Math.max(a + 5, Math.round(high / 5) * 5);
    return `about ${a} to ${b} seconds`;
  }
  const a = Math.max(1, Math.round(low / 60));
  const b = Math.max(a + 1, Math.round(high / 60));
  return `about ${a} to ${b} minutes`;
}

// --- Settings ---

/** Mirrors `Settings` in settings.rs. */
export interface Settings {
  schema: number;
  voice: string | null;
  speed: number;
  pauseMs: number;
  limitSecs: number | null;
  singleFile: boolean;
  exportDir: string | null;
  overwrite: boolean;
  rememberScript: boolean;
  showWelcome: boolean;
  accepted: { version: string; at: number } | null;
}

export interface SettingsView {
  settings: Settings;
  /** No settings file existed yet. */
  fresh: boolean;
  /** Set when a damaged settings file was replaced by defaults. */
  notice: string | null;
  dataDir: string | null;
}

export function settingsGet(): Promise<SettingsView> {
  return call<SettingsView>("settings_get", {}, QUICK_MS);
}

export function settingsSet(settings: Settings): Promise<Settings> {
  return call<Settings>("settings_set", { settings }, QUICK_MS);
}

export function settingsReset(): Promise<Settings> {
  return call<Settings>("settings_reset", {}, QUICK_MS);
}

export interface PerformanceInfo {
  engines: number;
  threadsPerEngine: number | null;
  cpus: number;
  ramGb: number | null;
  measuredRtf: number | null;
  defaultRtf: number;
}

export function performanceInfo(): Promise<PerformanceInfo> {
  return call<PerformanceInfo>("performance_info", {}, QUICK_MS);
}

export function resetMeasuredSpeed(): Promise<void> {
  return call<void>("reset_measured_speed", {}, QUICK_MS);
}

// --- Script files ---

export function readScript(path: string): Promise<string> {
  return call<string>("read_script", { path }, QUICK_MS);
}

export function saveScript(path: string, text: string): Promise<void> {
  return call<void>("save_script", { path, text }, QUICK_MS);
}

/** Refused by the backend unless "Remember my script" is on. */
export function rememberScript(text: string): Promise<void> {
  return call<void>("remember_script", { text }, QUICK_MS);
}

export function rememberedScript(): Promise<string | null> {
  return call<string | null>("remembered_script", {}, QUICK_MS);
}

export function forgetScript(): Promise<void> {
  return call<void>("forget_script", {}, QUICK_MS);
}

// --- Recordings ---

export interface Recording {
  name: string;
  durationSecs: number;
  bytes: number;
  /** Seconds since the Unix epoch. */
  modified: number;
}

/** WAV files in the save folder, newest first. Headers only. */
export function listRecordings(): Promise<Recording[]> {
  return call<Recording[]>("list_recordings", {}, QUICK_MS);
}

/** One recording's bytes, loaded only when it is played. */
export async function readRecording(name: string): Promise<Uint8Array<ArrayBuffer>> {
  const buf = await call<ArrayBuffer>("read_recording", { name }, 60_000);
  return new Uint8Array(buf);
}
