import { invoke } from "@tauri-apps/api/core";
import type { Settings } from "./bindings/Settings";

export interface Program {
  key: "ffmpeg" | "mac" | "mpcenc" | "sox";
  /** Where it was found; null when missing. */
  found: string | null;
  /** True for the copy that ships with PsyAudio. */
  bundled: boolean;
}

export interface SystemInfo {
  cores: number;
  temp_default: string;
  os: "windows" | "linux" | "macos";
}

/** The four external programs with where each was found; `refresh` asks FFmpeg again. */
export function programs(settings: Settings, refresh = false): Promise<Program[]> {
  return invoke<Program[]>("programs", { settings, refresh });
}

/** FFmpeg's download page in the browser (when no FFmpeg is found). */
export function openFfmpegDownload(): Promise<void> {
  return invoke<void>("open_ffmpeg_download");
}

/** A thrown value as one readable line: the error's name and message where it has them. */
export function describeError(e: unknown): string {
  // DOMException (what a failed play() throws) is not an Error everywhere, so go by the fields
  if (e && typeof e === "object" && "name" in e) {
    const { name, message } = e as { name: unknown; message?: unknown };
    return message ? `${String(name)}: ${String(message)}` : String(name);
  }
  return String(e);
}

/**
 * Writes a problem of the window to the terminal PsyAudio was started from; the window's own
 * console is out of reach there. Never fails: logging must not add a second problem.
 */
export function logProblem(text: string): void {
  console.error(text);
  invoke<void>("log_problem", { text }).catch(() => {});
}

export function systemInfo(): Promise<SystemInfo> {
  return invoke<SystemInfo>("system_info");
}

/** The defaults with the profiles kept ("Reset all settings to default"). */
export function resetSettings(settings: Settings): Promise<Settings> {
  return invoke<Settings>("reset_settings", { settings });
}
