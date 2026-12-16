import type { Codec } from "../ipc/bindings/Codec";
import type { CueRef, Item } from "../ipc/run";
import type { FileRow } from "./files";

/** Where a track of an album kept as one file comes from. */
export interface CueTrack {
  /** The CUE file. */
  sheet: string;
  /** The audio file holding the whole album. */
  audio: string;
  /** Its place in the sheet, from 0. */
  track: number;
  /** The format it can stay in without losing quality. */
  keep: Codec | null;
  /** Converting it costs quality. */
  lossy: boolean;
}

/** Keep the source's format, or convert to the chosen one. */
export type CueMode = "keep" | "convert";

/** What tells two entries apart: tracks of one album share their audio file, and a file with a
 * track's name may lie beside it. */
export function fileKey(f: { path: string; cue?: { audio: string; track: number } | null }) {
  return f.cue ? `${f.cue.audio}\u0000${f.cue.track}` : f.path;
}

/** How the tracks from CUE files are written; null when there is nothing to choose (no such
 * tracks, or only in formats that cannot be cut without converting). Unless chosen, a
 * compressed album stays as it is and a lossless one takes the set format. */
export function cueMode(files: FileRow[], chosen: CueMode | null): CueMode | null {
  const tracks = files.filter((f) => f.cue?.keep);
  if (tracks.length === 0) return null;
  return chosen ?? (tracks.some((f) => f.cue?.lossy) ? "keep" : "convert");
}

const isKept = (f: FileRow, mode: CueMode | null) => mode === "keep" && Boolean(f.cue?.keep);

/** Every file in the list keeps its format, so the chosen one plays no part. */
export function allKept(files: FileRow[], mode: CueMode | null): boolean {
  return files.length > 0 && files.every((f) => isKept(f, mode));
}

/** What a run or a preview gets to know about a list entry. */
export function toItem(f: FileRow, mode: CueMode | null): Item {
  const cue: CueRef | null = f.cue
    ? { sheet: f.cue.sheet, audio: f.cue.audio, track: f.cue.track, keep: isKept(f, mode) }
    : null;
  return { path: f.path, root: f.root, cue };
}
