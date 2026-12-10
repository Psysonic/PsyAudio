import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../ipc/vinyl", () => ({
  vinylReview: vi.fn(),
  vinylSnippet: vi.fn(),
  vinylStop: vi.fn(() => Promise.resolve()),
  vinylCleanSample: vi.fn(() => Promise.resolve(new ArrayBuffer(0))),
  vinylSave: vi.fn(() => Promise.resolve()),
  vinylCancelSave: vi.fn(() => Promise.resolve()),
}));

import type { Settings } from "../../ipc/bindings/Settings";
import { type SaveEvent, type VinylReview, vinylReview, vinylSave } from "../../ipc/vinyl";
import { useSettings } from "../../store/settings";
import { emptySide, initialVinyl, type SideState, sideState, useVinyl } from "../../store/vinyl";
import {
  applySaveEvent,
  changeClean,
  chosenClean,
  findSample,
  goNextSide,
  isSaved,
  nextOpenSide,
  startSave,
  toggleTick,
} from "./cleanFlow";

const review: VinylReview = {
  secs: 100,
  step: 0.02,
  peaks: [],
  start: 2,
  end: 95,
  speed: 1.01,
  cuts: [40],
  gaps: [],
  expected: [],
  clicks: Array.from({ length: 100 }, (_, s) =>
    s >= 60 && s < 64 ? 5 : s >= 10 && s < 12 ? 3 : 0,
  ),
};

function side(path: string, accepted: boolean, change: Partial<SideState> = {}): SideState {
  return {
    ...emptySide(),
    phase: "done",
    recorded: { path, secs: 100, rate: 48_000, channels: 2 },
    check: { path, review, failed: false, cuts: [40], index: 0, accepted },
    ...change,
  };
}

const finished = (failed = 0): SaveEvent => ({
  kind: "Finished",
  saved: 2 - failed,
  failed,
  cancelled: false,
  folder: "/home/user/Music/Album",
  raw_removed: true,
  raw_kept: null,
});

describe("cleaning and saving", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useSettings.getState().load({ temp_folder: "" } as unknown as Settings);
    useVinyl.setState({
      ...initialVinyl(),
      step: "clean",
      sides: { A: side("/home/user/tmp/a.wav", true), B: side("/home/user/tmp/b.wav", false) },
    });
  });

  it("the sample moves off a track that is unticked", () => {
    findSample(false);
    expect(useVinyl.getState().cleaning.sample).toBe(54);
    toggleTick(1);
    expect(sideState(useVinyl.getState(), "A").ticks).toEqual([true, false]);
    expect(useVinyl.getState().cleaning.sample).toBe(2);
  });

  it("another spot is a new one, then the busiest again once all were heard", () => {
    findSample(false);
    findSample(true);
    const second = useVinyl.getState().cleaning.sample ?? 0;
    expect(Math.abs(second - 54)).toBeGreaterThanOrEqual(10);
  });

  it("advanced settings replace the strength", () => {
    expect(chosenClean()).toEqual({ declick: 2, denoise_db: 12 });
    changeClean({ advanced: true, own: { declick: 1, denoise_db: 0 } });
    expect(chosenClean()).toEqual({ declick: 1, denoise_db: 0 });
    changeClean({ strength: "strong", advanced: false });
    expect(chosenClean()).toEqual({ declick: 3, denoise_db: 20 });
  });

  it("saving sends the tracks of the side with album, cleaning and notes", async () => {
    useVinyl.setState({ inputs: [{ id: "in", name: "Line in", default: true }], keepRaw: false });
    toggleTick(0);
    await startSave((k) => `Track ${k + 1}`);
    const [, req] = vi.mocked(vinylSave).mock.calls[0] ?? [];
    expect(req?.tracks.map((x) => [x.position, x.title, x.number, x.from, x.to, x.clean])).toEqual([
      ["A1", "Track 1", 1, 2, 40, false],
      ["A2", "Track 2", 2, 40, 95, true],
    ]);
    expect(req?.notes).toMatchObject({ side: "A", source: "Line in", speed: null });
    expect(req?.keepRaw).toBe(false);
    expect(sideState(useVinyl.getState(), "A").save?.running).toBe(true);
  });

  it("a file taken instead of a recording is always kept", async () => {
    useVinyl.setState((s) => ({ sides: { ...s.sides, A: { ...s.sides.A, fromFile: true } } }));
    await startSave(String);
    expect(vi.mocked(vinylSave).mock.calls[0]?.[1].keepRaw).toBe(true);
    expect(vi.mocked(vinylSave).mock.calls[0]?.[1].notes.source).toBe("a.wav");
  });

  it("the events of a save mark the tracks and the end", () => {
    const start = {
      rows: [0, 1].map(() => ({ fraction: 0, done: false, problem: null })),
      running: true,
      error: null,
      finished: null,
    };
    let s = applySaveEvent(start, { kind: "Progress", row: 0, fraction: 0.5 });
    expect(s.rows[0]?.fraction).toBe(0.5);
    s = applySaveEvent(s, { kind: "TrackDone", row: 0, problem: null });
    s = applySaveEvent(s, { kind: "TrackDone", row: 1, problem: "disk full" });
    expect(s.rows.map((r) => [r.done, r.problem])).toEqual([
      [true, null],
      [false, "disk full"],
    ]);
    s = applySaveEvent(s, finished(1));
    expect(s.running).toBe(false);
    expect(s.finished?.failed).toBe(1);
  });

  it("after a side is saved the next one goes on where it stands", async () => {
    vi.mocked(vinylReview).mockResolvedValue(review);
    const done = { rows: [], running: false, error: null, finished: finished() as never };
    useVinyl.setState((s) => ({ sides: { ...s.sides, A: { ...s.sides.A, save: done } } }));
    expect(isSaved("A")).toBe(true);
    expect(nextOpenSide()).toBe("B");
    await goNextSide();
    expect(useVinyl.getState()).toMatchObject({ side: "B", step: "check" });

    useVinyl.setState((s) => ({ side: "A", sides: { ...s.sides, B: { ...emptySide() } } }));
    await goNextSide();
    expect(useVinyl.getState()).toMatchObject({ side: "B", step: "record" });

    useVinyl.setState((s) => ({
      side: "A",
      sides: { ...s.sides, B: side("/home/user/tmp/b.wav", true) },
    }));
    await goNextSide();
    expect(useVinyl.getState()).toMatchObject({ side: "B", step: "clean" });
  });

  it("a save with a failed track does not count as saved", () => {
    const done = { rows: [], running: false, error: null, finished: finished(1) as never };
    useVinyl.setState((s) => ({ sides: { ...s.sides, A: { ...s.sides.A, save: done } } }));
    expect(isSaved("A")).toBe(false);
  });
});
