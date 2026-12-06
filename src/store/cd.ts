import { create } from "zustand";
import type { DriveProfile } from "../ipc/bindings/DriveProfile";
import type {
  CtdbResult,
  DiscInfo,
  DiscMetaView,
  DriveInfo,
  RipPhase,
  RipSummary,
  TrackStatus,
} from "../ipc/cd";

/** One row of the track list during and after a rip. */
export interface TrackRow {
  /** Share of the row done (0..1). */
  fraction: number;
  phase: RipPhase | null;
  status: TrackStatus | null;
  ctdb: CtdbResult | null;
}

export interface RipState {
  running: boolean;
  /** Date.now() at the start. */
  startedAt: number;
  summary: RipSummary | null;
  log: string[];
}

export type LookupState = "idle" | "busy" | "done" | "failed";

export interface CdState {
  drives: DriveInfo[];
  drive: string | null;
  /** The drives were listed at least once. */
  scanned: boolean;
  reading: boolean;
  error: string | null;
  disc: DiscInfo | null;
  meta: DiscMetaView;
  candidates: DiscMetaView[];
  /** The cover MusicBrainz found, as a data URL. */
  cover: string | null;
  /** A picture chosen by hand (data URL); wins over the one from MusicBrainz. */
  ownCover: string | null;
  /** The cover was removed: the rip writes none, even when MusicBrainz finds one later. */
  coverRemoved: boolean;
  lookup: LookupState;
  lookupError: string | null;
  /** The CUETools database: how many rips of the disc it knows, and the disc's page. */
  ctdb: { state: LookupState; total: number; url: string | null; reason: string | null };
  selected: boolean[];
  rows: TrackRow[];
  rip: RipState | null;
  offset: { busy: boolean; fraction: number };
  /** A measurement that would replace an offset entered by hand: waits for "Replace" or "Keep". */
  pendingProfile: { profile: DriveProfile; agreeing: number } | null;
}

export const emptyMeta = (): DiscMetaView => ({
  album: "",
  artist: "",
  year: "",
  genre: "",
  disc: 1,
  disc_total: 1,
  label: "",
  release_id: null,
  tracks: [],
});

export const emptyRow = (): TrackRow => ({ fraction: 0, phase: null, status: null, ctdb: null });

export const useCd = create<CdState>(() => ({
  drives: [],
  drive: null,
  scanned: false,
  reading: false,
  error: null,
  disc: null,
  meta: emptyMeta(),
  candidates: [],
  cover: null,
  ownCover: null,
  coverRemoved: false,
  lookup: "idle",
  lookupError: null,
  ctdb: { state: "idle", total: 0, url: null, reason: null },
  selected: [],
  rows: [],
  rip: null,
  offset: { busy: false, fraction: 0 },
  pendingProfile: null,
}));

/** Share of the ticked tracks done, for the footer and the sidebar. */
export function ripProgress(s: Pick<CdState, "rows" | "selected">): number {
  const rows = s.rows.filter((_, i) => s.selected[i]);
  return rows.length === 0 ? 0 : rows.reduce((sum, r) => sum + r.fraction, 0) / rows.length;
}

export type CoverSource = "musicbrainz" | "own";

/** The cover the header shows and the rip writes, and where it comes from (as `cd_cmd` decides). */
export function shownCover(
  s: Pick<CdState, "cover" | "ownCover" | "coverRemoved">,
): { src: string; source: CoverSource } | null {
  if (s.ownCover) return { src: s.ownCover, source: "own" };
  if (s.coverRemoved || !s.cover) return null;
  return { src: s.cover, source: "musicbrainz" };
}

/** What "Remove cover" leaves: an own picture gives way to MusicBrainz' one, that one goes entirely. */
export function afterRemove(
  s: Pick<CdState, "ownCover" | "coverRemoved">,
): Pick<CdState, "ownCover" | "coverRemoved"> {
  return s.ownCover
    ? { ownCover: null, coverRemoved: s.coverRemoved }
    : { ownCover: null, coverRemoved: true };
}

/** A new disc (or none) starts without a chosen cover. */
export const noCoverChoice = { ownCover: null, coverRemoved: false } as const;
