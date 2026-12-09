import { create } from "zustand";
import type {
  Album,
  AlbumsFound,
  LevelAdvice,
  MediaFilter,
  VinylInput,
  VinylProblem,
  VinylReview,
  VinylSide,
} from "../ipc/vinyl";

/** "A", "B", "C" … as the album names its sides. */
export type SideName = string;

/** The step of the page: choosing the album, recording its sides, checking their cuts. */
export type VinylStep = "album" | "record" | "check";

/** The check of a recorded side's cuts. */
export interface CheckState {
  /** The side file it belongs to: a new recording needs a new check. */
  path: string;
  /** The waveform and the cuts suggested; null while the side is read. */
  review: VinylReview | null;
  failed: boolean;
  /** The cuts as moved, seconds into the side. */
  cuts: number[];
  /** The cut shown under the magnifier. */
  index: number;
  accepted: boolean;
}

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
  check: CheckState | null;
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
  check: null,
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

/** The check of a side, when it belongs to the side as recorded now. */
export function currentCheck(s: SideState): CheckState | null {
  return s.check && s.recorded && s.check.path === s.recorded.path ? s.check : null;
}

/** Changes the check of one side. */
export function setCheck(side: SideName, change: Partial<CheckState>) {
  useVinyl.setState((s) => {
    const state = sideState(s, side);
    if (!state.check) return {};
    return { sides: { ...s.sides, [side]: { ...state, check: { ...state.check, ...change } } } };
  });
}

/** Changes the state of one side. */
export function setSide(side: SideName, change: Partial<SideState>) {
  useVinyl.setState((s) => ({
    sides: { ...s.sides, [side]: { ...sideState(s, side), ...change } },
  }));
}
