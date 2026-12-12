import { describe, expect, it } from "vitest";
import type { VinylReview } from "../../ipc/vinyl";
import { addCut, firstSpot, hasLengths, spotAt, spotNear, spots, toggleSpot } from "./spots";

/** Lead-in to 2 s, three tracks with clear pauses at 103 and 185 s, a quiet spot at 150 s. */
const side = (expected: (number | null)[] = [null, null, null]): VinylReview => ({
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

describe("the spots of a side without an album", () => {
  const r = side();

  it("knows when there are lengths to check against", () => {
    expect(hasLengths(r)).toBe(false);
    expect(hasLengths(side([100, null, null]))).toBe(true);
  });

  it("lists every pause between the music; the quiet spot is only offered", () => {
    expect(spots(r, [103, 185])).toEqual([
      { at: 103, gap: { start: 102, end: 104 }, on: true },
      { at: 150.4, gap: { start: 150, end: 150.8 }, on: false },
      { at: 185, gap: { start: 184, end: 186 }, on: true },
    ]);
    expect(firstSpot(r, [103, 185])).toBe(1);
    expect(firstSpot(r, [103, 150.4, 185])).toBe(0);
  });

  it("a cut set by hand in the music is a spot of its own", () => {
    const all = spots(r, [103, 120, 185]);
    expect(all.map((s) => s.at)).toEqual([103, 120, 150.4, 185]);
    expect(all[1]).toEqual({ at: 120, gap: undefined, on: true });
    expect(spotAt(r, [103, 120, 185], 120)).toBe(1);
    expect(spotAt(r, [103, 120, 185], 184.5)).toBe(3);
  });

  it("ticking a spot cuts in the middle of its pause, unticking takes the cut away", () => {
    const cuts = toggleSpot(r, [103, 185], 1);
    expect(cuts).toEqual([103, 150.4, 185]);
    expect(toggleSpot(r, cuts, 0)).toEqual([150.4, 185]);
    // a cut moved inside its pause is still taken away
    expect(toggleSpot(r, [103.6, 185], 0)).toEqual([185]);
    // a cut set by hand goes, and its spot with it
    expect(toggleSpot(r, [103, 120, 185], 1)).toEqual([103, 185]);
  });

  it("a cut added near a pause goes to its middle, once", () => {
    expect(addCut(r, [103, 185], 150.9)).toEqual([103, 150.4, 185]);
    expect(addCut(r, [103, 185], 102.2)).toEqual([103, 185]);
    expect(addCut(r, [103, 185], 120)).toEqual([103, 120, 185]);
    expect(addCut(r, [103, 185], 150.9, true)).toEqual([103, 150.9, 185]);
    // never before the music or after it
    expect(addCut(r, [], 1)).toEqual([2.1]);
  });

  it("finds the spot whose mark lies near a point", () => {
    expect(spotNear(r, [103, 185], 150, 1)).toBe(1);
    expect(spotNear(r, [103, 185], 130, 1)).toBe(-1);
  });
});

describe("the spots of a live side", () => {
  it("applause is offered at its end, where the next track begins", () => {
    const r: VinylReview = {
      ...side([null, null]),
      cuts: [],
      gaps: [
        { start: 0, end: 2 },
        { start: 95, end: 101, applause: true },
        { start: 248, end: 252 },
      ],
    };
    expect(spots(r, [])[0]?.at).toBe(101);
    expect(toggleSpot(r, [], 0)).toEqual([101]);
  });
});
