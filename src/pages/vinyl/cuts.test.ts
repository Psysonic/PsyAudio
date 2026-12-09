import { describe, expect, it } from "vitest";
import type { VinylReview } from "../../ipc/vinyl";
import {
  bestPause,
  checkCut,
  firstToCheck,
  fitsIn,
  fittingCount,
  moveCut,
  offBy,
  snap,
  trackLengths,
} from "./cuts";

/** Lead-in to 2 s, tracks of 100, 80 and 60 s with pauses of 2 s, a quiet spot at 150 s. */
const review = (expected: (number | null)[]): VinylReview => ({
  secs: 252,
  step: 0.02,
  peaks: [],
  start: 2,
  end: 248,
  speed: 1,
  cuts: [103, 185],
  gaps: [
    { start: 0, end: 2 },
    { start: 102, end: 104 },
    { start: 150, end: 150.8 },
    { start: 184, end: 186 },
    { start: 248, end: 252 },
  ],
  expected,
});

const album = review([100, 80, 62]);

describe("the cuts of a side", () => {
  it("a cut in a pause leaves the pause out of both tracks", () => {
    expect(trackLengths(album, [103, 185])).toEqual([100, 80, 62]);
    expect(offBy(album, [103, 185])).toEqual([0, 0, 0]);
  });

  it("a cut in the quiet spot does not fit and says by how much the track is off", () => {
    const c = checkCut(album, [103, 150.4], 1);
    expect(c.fits).toBe(false);
    expect(c.off).toBeCloseTo(-34, 0);
    expect(c.gap).toEqual({ start: 150, end: 150.8 });
    expect(fittingCount(album, [103, 150.4])).toBe(1);
    expect(firstToCheck(album, [103, 150.4])).toBe(1);
  });

  it("“into the pause” finds the pause that gives both tracks their lengths", () => {
    expect(bestPause(album, [103, 150.4], 1)).toBe(185);
    expect(fitsIn(album, [103, 150.4], 1, { start: 184, end: 186 })).toBe(true);
    expect(fitsIn(album, [103, 150.4], 1, { start: 150, end: 150.8 })).toBe(false);
  });

  it("without lengths a cut fits in a clear pause, not in a quiet spot", () => {
    const none = review([null, null, null]);
    expect(checkCut(none, [103, 185], 0).fits).toBe(true);
    expect(checkCut(none, [103, 150.4], 1).fits).toBe(false);
    expect(bestPause(none, [103, 160], 1)).toBe(185);
  });

  it("a mark near a pause snaps to its middle unless Alt is held", () => {
    expect(snap(album, 101.8)).toBe(103);
    expect(snap(album, 101.8, true)).toBe(101.8);
    expect(snap(album, 120)).toBe(120);
  });

  it("a cut stays between its neighbours", () => {
    expect(moveCut(album, [103, 185], 0, 300)).toEqual([184.9, 185]);
    expect(moveCut(album, [103, 185], 0, -5)).toEqual([2.1, 185]);
  });
});
