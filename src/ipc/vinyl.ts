import { Channel, invoke } from "@tauri-apps/api/core";
import type { Settings } from "./bindings/Settings";

/** An input of the computer to record from. */
export interface VinylInput {
  id: string;
  name: string;
  default: boolean;
}

/** A recorded side, or one taken from a file. */
export interface VinylSide {
  path: string;
  secs: number;
  rate: number;
  channels: number;
}

/** Why something failed; the page turns it into a sentence. */
export type VinylProblem =
  | "no_device"
  | "denied"
  | "busy"
  | "unsupported"
  | "unreadable"
  | "lossy"
  | "running"
  | "other";

export type LevelAdvice = "too_quiet" | "good" | "loud" | "over";

export type VinylEvent =
  | {
      kind: "Level";
      /** Peak of every channel since the last event, in dBFS. */
      peak_db: number[];
      /** Loudest peak since the start, in dBFS. */
      max_db: number;
      advice: LevelAdvice;
      /** Seconds into the recording of every clip so far. */
      clips: number[];
      secs: number;
      ended: boolean;
    }
  | { kind: "Done"; side: VinylSide | null; clips: number[]; problem: VinylProblem | null };

export function vinylInputs(): Promise<VinylInput[]> {
  return invoke<VinylInput[]>("vinyl_inputs");
}

/** Starts the test run (`record` false) or the recording of a side. */
export function vinylStart(
  settings: Settings,
  input: string | null,
  rate: number,
  record: boolean,
  onEvent: (e: VinylEvent) => void,
): Promise<void> {
  const on = new Channel<VinylEvent>();
  on.onmessage = onEvent;
  return invoke<void>("vinyl_start", { settings, input, rate, record, on });
}

export function vinylStop(): Promise<void> {
  return invoke<void>("vinyl_stop");
}

export function vinylSideFromFile(path: string): Promise<VinylSide> {
  return invoke<VinylSide>("vinyl_side_from_file", { path });
}

/** A recorded side not kept goes to the recycle bin. */
export function vinylDiscard(settings: Settings, path: string): Promise<void> {
  return invoke<void>("vinyl_discard", { settings, path });
}

export interface AlbumTrack {
  /** As printed: "A1"; for a guessed side the track number. */
  position: string;
  title: string;
  artist: string;
  secs: number | null;
}

export interface AlbumSide {
  name: string;
  tracks: AlbumTrack[];
  /** No side letters at the source: the split is PsyAudio's guess. */
  guessed: boolean;
}

export interface Album {
  source: string;
  release_id: string;
  artist: string;
  album: string;
  year: string;
  country: string;
  label: string;
  catalog: string;
  /** "Vinyl", "2× Vinyl", "Cassette". */
  format: string;
  sides: AlbumSide[];
  missing_lengths: number;
}

export interface AlbumsFound {
  albums: Album[];
  /** One sentence per source that failed. */
  failed: string[];
  discogs_skipped: boolean;
}

export type MediaFilter = "vinyl" | "cassette" | "both";

/** Searches MusicBrainz and Discogs by barcode, catalogue number or names. */
export function vinylSearchAlbum(
  settings: Settings,
  text: string,
  media: MediaFilter,
): Promise<AlbumsFound> {
  return invoke<AlbumsFound>("vinyl_search_album", { settings, text, media });
}
