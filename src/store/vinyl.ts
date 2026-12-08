import { create } from "zustand";
import type { LevelAdvice, VinylInput, VinylProblem, VinylSide } from "../ipc/vinyl";

export type SideName = "A" | "B";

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

/** Changes the state of one side. */
export function setSide(side: SideName, change: Partial<SideState>) {
  useVinyl.setState((s) => ({ sides: { ...s.sides, [side]: { ...s.sides[side], ...change } } }));
}
