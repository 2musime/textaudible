// Typed wrappers over the Tauri command surface. The frontend holds no shell
// and no network permission; these are its only route to the backend.
import { invoke } from "@tauri-apps/api/core";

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

export function engineStatus(): Promise<EngineStatus> {
  return invoke<EngineStatus>("engine_status");
}

export function previewLine(
  text: string,
  voice: string,
  speed: number,
): Promise<PreviewResult> {
  return invoke<PreviewResult>("preview_line", { text, voice, speed });
}

export function exportLine(args: {
  text: string;
  voice: string;
  speed: number;
  exportDir: string;
  index: number;
  overwrite: boolean;
}): Promise<string> {
  return invoke<string>("export_line", {
    text: args.text,
    voice: args.voice,
    speed: args.speed,
    exportDir: args.exportDir,
    index: args.index,
    overwrite: args.overwrite,
  });
}

/** Turn returned WAV bytes into a playable object URL. */
export function wavToUrl(bytes: number[]): string {
  const buf = new Uint8Array(bytes);
  return URL.createObjectURL(new Blob([buf], { type: "audio/wav" }));
}
