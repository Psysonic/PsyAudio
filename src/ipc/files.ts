import { Channel, invoke } from "@tauri-apps/api/core";
import type { Codec } from "./bindings/Codec";
import type { Info } from "./bindings/Info";

export interface FileEntry {
  id: number;
  path: string;
  root: string | null;
  size: number;
  /** The tracks a CUE file finds in this file. */
  album: AlbumEntry | null;
}

/** An album kept as one file. */
export interface AlbumEntry {
  sheet: string;
  keep: Codec | null;
  lossy: boolean;
  tracks: (FileInfo & { path: string; size: number })[];
}

export interface AddedFiles {
  files: FileEntry[];
  /** What was wrong with a CUE file, ready to show. */
  problems: string[];
}

export interface FileInfo {
  id: number;
  tags: Record<string, string>;
  info: Info;
  cover: boolean;
}

/** Files, folders and CUE files → audio files, albums with their tracks. */
export function addPaths(paths: string[], root: string | null = null): Promise<AddedFiles> {
  return invoke<AddedFiles>("add_paths", { paths, root });
}

/** Reads tags and length in the background; each file reports on its own. */
export function readFileInfo(
  items: [number, string][],
  onInfo: (i: FileInfo) => void,
): Promise<void> {
  const on = new Channel<FileInfo>();
  on.onmessage = onInfo;
  return invoke<void>("read_file_info", { items, on });
}

/** The folder a file lies in, with the file selected. */
export function revealFile(path: string): Promise<void> {
  return invoke<void>("reveal_file", { path });
}

export function revealFolder(path: string): Promise<void> {
  return invoke<void>("reveal_folder", { path });
}

export function inputExtensions(): Promise<string[]> {
  return invoke<string[]>("input_extensions");
}
