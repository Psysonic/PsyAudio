import { create } from "zustand";
import type {
  Album,
  AlbumsFound,
  LevelAdvice,
  MediaFilter,
  VinylInput,
  VinylProblem,
  VinylSide,
} from "../ipc/vinyl";

/** "A", "B", "C" … as the album names its sides. */
export type SideName = string;

/** The step of the page: choosing the album, or recording its sides. */
export type VinylStep = "album" | "record";

export interface AlbumSearch {
  text: string;
  media: MediaFilter;
  busy: boolean;
  /** What the last search found; null before the first. */
  found: AlbumsFound | null;
  /** The hit shown beside the list. */
  index: number;
}

/** Where a side stands: nothing yet, leveling (test run), recording, recorded. */
export type SidePhase = "idle" | "level" | "recording" | "done";

export interface SideState {
  phase: SidePhase;
  /** The recorded side, or the file taken instead. */
  recorded: VinylSide | null;
  /** Seconds into the side where the recording clipped. */
  clips: number[];
  fromFile: boolean;
}

export interface LevelState {
  /** Peak of every channel since the last event, in dBFS. */
  peak: number[];
  /** Loudest peak of every channel since the start of the run, in dBFS. */
  hold: number[];
  /** Loudest peak of any channel since the start of the run, in dBFS. */
  max: number;
  advice: LevelAdvice;
  clips: number[];
  secs: number;
}

export interface VinylState {
  /** The inputs of the computer; null until listed. */
  inputs: VinylInput[] | null;
  /** The chosen input; null is the system's default input. */
  input: string | null;
  rate: number;
  step: VinylStep;
  search: AlbumSearch;
  /** The album taken; null when recording without one. */
  album: Album | null;
  side: SideName;
  sides: Record<SideName, SideState>;
  /** The level of the running test run or recording. */
  level: LevelState | null;
  problem: VinylProblem | null;
  /** Counts the starts; events of an earlier start are ignored. */
  run: number;
}

export const emptySide = (): SideState => ({
  phase: "idle",
  recorded: null,
  clips: [],
  fromFile: false,
});

export const initialVinyl = (): VinylState => ({
  inputs: null,
  input: null,
  rate: 48_000,
  step: "album",
  search: { text: "", media: "vinyl", busy: false, found: null, index: 0 },
  album: null,
  side: "A",
  sides: { A: emptySide(), B: emptySide() },
  level: null,
  problem: null,
  run: 0,
});

export const useVinyl = create<VinylState>(() => initialVinyl());

/** The next level reading; the held peak of each channel only rises. */
export function nextLevel(prev: LevelState | null, e: Omit<LevelState, "hold">): LevelState {
  const hold = e.peak.map((p, i) => Math.max(p, prev?.hold[i] ?? -Infinity));
  return { ...e, hold };
}

/** The names of the sides to record: the album's, else A and B. */
export function sideNames(album: Album | null): SideName[] {
  const names = album?.sides.map((s) => s.name) ?? [];
  return names.length > 0 ? names : ["A", "B"];
}

/** The state of a side; a side not touched yet is empty. */
export function sideState(s: VinylState, side: SideName): SideState {
  return s.sides[side] ?? emptySide();
}

/** Changes the state of one side. */
export function setSide(side: SideName, change: Partial<SideState>) {
  useVinyl.setState((s) => ({
    sides: { ...s.sides, [side]: { ...sideState(s, side), ...change } },
  }));
}
