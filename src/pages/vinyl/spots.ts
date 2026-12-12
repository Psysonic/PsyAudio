import type { VinylGap, VinylReview } from "../../ipc/vinyl";
import { cutPoint, innerGaps, QUIET_S, snap } from "./cuts";

/**
 * Without an album nothing says how many tracks a side has: the check then lists every place a
 * track could begin, a "spot". A clear pause is cut at by itself, a quiet spot is only offered,
 * and a cut set by hand away from any pause is a spot of its own.
 */
export interface Spot {
  /** Where it is cut, or where a cut in its pause would go while it is not. */
  at: number;
  /** The pause it lies in; undefined for a cut set in the middle of music. */
  gap: VinylGap | undefined;
  /** Whether the side is cut here. */
  on: boolean;
}

/** Whether the side has the album's lengths to check its cuts against. */
export function hasLengths(r: VinylReview): boolean {
  return r.expected.some((x) => x !== null && x !== undefined);
}

/** Whether a pause is a clear one rather than a quiet spot inside a track. */
export function isClear(g: VinylGap): boolean {
  return g.end - g.start >= QUIET_S;
}

const inGap = (g: VinylGap, at: number) => at >= g.start && at <= g.end;

/** Every pause of the side and every cut, in order along the side. */
export function spots(r: VinylReview, cuts: number[]): Spot[] {
  const gaps = innerGaps(r);
  const out: Spot[] = gaps.map((g) => {
    const cut = cuts.find((c) => inGap(g, c));
    return { at: cut ?? cutPoint(g), gap: g, on: cut !== undefined };
  });
  for (const c of cuts)
    if (!gaps.some((g) => inGap(g, c))) out.push({ at: c, gap: undefined, on: true });
  return out.sort((a, b) => a.at - b.at);
}

/** The spot to open at: the first one only offered, else the first. */
export function firstSpot(r: VinylReview, cuts: number[]): number {
  return Math.max(
    0,
    spots(r, cuts).findIndex((s) => !s.on),
  );
}

/** The spot a point belongs to: the one whose pause it lies in, or a cut right there. */
export function spotAt(r: VinylReview, cuts: number[], at: number): number {
  const all = spots(r, cuts);
  const i = all.findIndex((s) => (s.gap ? inGap(s.gap, at) : Math.abs(s.at - at) < 1e-6));
  return Math.max(0, i);
}

/** The spot whose mark lies within `within` seconds of a point, the nearest one; -1 for none. */
export function spotNear(r: VinylReview, cuts: number[], at: number, within: number): number {
  let best = -1;
  let dist = within;
  spots(r, cuts).forEach((s, i) => {
    const d = Math.abs(s.at - at);
    if (d <= dist) {
      best = i;
      dist = d;
    }
  });
  return best;
}

/** The cuts with spot `i` switched: cut where its pause takes a cut, or no longer cut. */
export function toggleSpot(r: VinylReview, cuts: number[], i: number): number[] {
  const s = spots(r, cuts)[i];
  if (!s) return cuts;
  if (s.on) return cuts.filter((c) => (s.gap ? !inGap(s.gap, c) : c !== s.at));
  return [...cuts, s.at].sort((a, b) => a - b);
}

/** The cuts with one more at `at`, put in a pause near it unless `free`; unchanged if cut there already. */
export function addCut(r: VinylReview, cuts: number[], at: number, free = false): number[] {
  const to = Math.min(r.end - 0.1, Math.max(r.start + 0.1, snap(r, at, free)));
  const g = innerGaps(r).find((x) => inGap(x, to));
  if (cuts.some((c) => (g ? inGap(g, c) : Math.abs(c - to) < 0.1))) return cuts;
  return [...cuts, to].sort((a, b) => a - b);
}
