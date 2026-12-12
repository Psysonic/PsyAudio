import { Channel, invoke } from "@tauri-apps/api/core";
import type { Settings } from "./bindings/Settings";

/** An input of the computer to record from. */
export interface VinylInput {
  id: string;
  name: string;
  default: boolean;
  /** The rate the device itself runs at, if the audio system says. */
  native_rate: number | null;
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
  | "no_ffmpeg"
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
  input: string | null,
  rate: number,
  record: boolean,
  onEvent: (e: VinylEvent) => void,
): Promise<void> {
  const on = new Channel<VinylEvent>();
  on.onmessage = onEvent;
  return invoke<void>("vinyl_start", { input, rate, record, on });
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

export interface VinylGap {
  start: number;
  end: number;
  /** Applause rather than a pause: a cut in it goes at its end, the applause stays with the track before. */
  applause?: boolean;
}

/** A recorded side with its waveform and the cuts suggested. */
export interface VinylReview {
  secs: number;
  /** Seconds per waveform value. */
  step: number;
  /** Loudest sample of every step, 0 to 255. */
  peaks: number[];
  /** Where the music starts and ends, after the lead-in and before the run-out groove. */
  start: number;
  end: number;
  speed: number;
  cuts: number[];
  /** Every pause found, lead-in and run-out included. */
  gaps: VinylGap[];
  /** Per track: the album length at the side's speed. */
  expected: (number | null)[];
  /** Clicks found in every second of the side. */
  clicks: number[];
}

/** Reads a side and suggests its cuts for the album lengths of its tracks (empty: no album). */
export function vinylReview(path: string, lengths: (number | null)[]): Promise<VinylReview> {
  return invoke<VinylReview>("vinyl_review", { path, lengths });
}

/** Seconds `from` to `to` of a side as WAV bytes. */
export function vinylSnippet(path: string, from: number, to: number): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("vinyl_snippet", { path, from, to });
}

/** What the cleaning does: clicks removed (0 off, 1 light to 3 strong), hiss lowered by dB (0 off). */
export interface CleanSettings {
  declick: number;
  denoise_db: number;
}

/** The seconds `from` to `to` of a side, cleaned, as a WAV to listen to. */
export function vinylCleanSample(
  settings: Settings,
  path: string,
  from: number,
  to: number,
  clean: CleanSettings,
): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("vinyl_clean_sample", { settings, path, from, to, clean });
}

/** File names number the tracks as on the record (A1, A2) or through the album (01, 02). */
export type { Numbering } from "./bindings/Numbering";

import type { Numbering } from "./bindings/Numbering";

export interface SaveAlbum {
  artist: string;
  album: string;
  year: string;
  label: string;
  catalog: string;
  /** Tracks of all sides together. */
  total: number;
}

export interface SaveTrack {
  position: string;
  title: string;
  artist: string;
  /** Counted through the album, from 1. */
  number: number;
  from: number;
  to: number;
  clean: boolean;
}

export interface SaveNotes {
  side: string;
  source: string;
  rate: number;
  channels: number;
  speed: number | null;
}

export type SaveEvent =
  | { kind: "Progress"; row: number; fraction: number }
  | { kind: "TrackDone"; row: number; problem: string | null }
  | {
      kind: "Finished";
      saved: number;
      failed: number;
      cancelled: boolean;
      folder: string | null;
      raw_removed: boolean;
      /** The recording PsyAudio made, when it was kept. */
      raw_kept: string | null;
    };

export interface SaveRequest {
  path: string;
  album: SaveAlbum;
  releaseId: string;
  tracks: SaveTrack[];
  numbering: Numbering;
  clean: CleanSettings;
  notes: SaveNotes;
  keepRaw: boolean;
}

/** Saves the tracks of a side with the CD ripper's format, folder and naming. */
export function vinylSave(
  settings: Settings,
  r: SaveRequest,
  onEvent: (e: SaveEvent) => void,
): Promise<void> {
  const on = new Channel<SaveEvent>();
  on.onmessage = onEvent;
  return invoke<void>("vinyl_save", { settings, ...r, on });
}

export function vinylCancelSave(): Promise<void> {
  return invoke<void>("vinyl_cancel_save");
}

/** Where a track would be saved with the CD ripper's folder, naming and format. */
export function vinylPreviewName(
  settings: Settings,
  album: SaveAlbum,
  track: SaveTrack,
  numbering: Numbering,
): Promise<string | null> {
  return invoke<string | null>("vinyl_preview_name", { settings, album, track, numbering });
}
