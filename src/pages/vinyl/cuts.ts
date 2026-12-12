import type { VinylGap, VinylReview } from "../../ipc/vinyl";

/** A track whose length lies this close to the album's fits. */
export const FITS_S = 3;
/** A pause shorter than this is a quiet spot inside a track rather than a pause between two. */
export const QUIET_S = 1.5;
/** A mark dropped this close to a pause goes where a cut in it belongs. */
export const SNAP_S = 0.4;

/** A track is at least this long, in seconds; shorter is a piece of one. */
const MIN_TRACK_S = 20;

/**
 * The pauses between the music, without the lead-in and the run-out. Applause with no track
 * before or after it on the side belongs to the track it is next to and is left out too.
 */
export function innerGaps(r: VinylReview): VinylGap[] {
  return r.gaps.filter(
    (g) =>
      g.start >= r.start - 1e-6 &&
      g.end <= r.end + 1e-6 &&
      g.end > r.start &&
      g.start < r.end &&
      !(g.applause && (g.start - r.start < MIN_TRACK_S || r.end - g.end < MIN_TRACK_S)),
  );
}

/** Where a cut in a pause goes: its middle, or the end of applause. */
export function cutPoint(g: VinylGap): number {
  return g.applause ? g.end : (g.start + g.end) / 2;
}

/** The pause a point lies in, if any. */
export function gapAt(r: VinylReview, at: number): VinylGap | undefined {
  return innerGaps(r).find((g) => at >= g.start && at <= g.end);
}

/**
 * Where the tracks on both sides of a cut end and start: a cut in a pause leaves the pause out,
 * applause stays with the track before.
 */
function border(r: VinylReview, at: number): [number, number] {
  const g = gapAt(r, at);
  if (!g) return [at, at];
  return g.applause ? [g.end, g.end] : [g.start, g.end];
}

/** The music of every track between the cuts. */
export function trackLengths(r: VinylReview, cuts: number[]): number[] {
  let from = r.start;
  const out: number[] = [];
  for (const c of cuts) {
    const [end, next] = border(r, c);
    out.push(end - from);
    from = next;
  }
  out.push(r.end - from);
  return out;
}

/** Per track: its length minus the album's, `null` without an album length. */
export function offBy(r: VinylReview, cuts: number[]): (number | null)[] {
  return trackLengths(r, cuts).map((len, i) => {
    const want = r.expected[i];
    return want === null || want === undefined ? null : len - want;
  });
}

export interface CutCheck {
  /** The track before the cut against its album length; null without one. */
  off: number | null;
  /** The pause the cut lies in; undefined in the middle of music. */
  gap: VinylGap | undefined;
  fits: boolean;
}

/** Whether cut `i` fits: the track before it has its length (or, without one, it lies in a pause). */
export function checkCut(r: VinylReview, cuts: number[], i: number): CutCheck {
  const off = offBy(r, cuts)[i] ?? null;
  const gap = gapAt(r, cuts[i] ?? r.start);
  const fits =
    off === null ? gap !== undefined && gap.end - gap.start >= QUIET_S : Math.abs(off) <= FITS_S;
  return { off, gap, fits };
}

export function fittingCount(r: VinylReview, cuts: number[]): number {
  return cuts.filter((_, i) => checkCut(r, cuts, i).fits).length;
}

/** The first cut that does not fit, else the first. */
export function firstToCheck(r: VinylReview, cuts: number[]): number {
  const i = cuts.findIndex((_, k) => !checkCut(r, cuts, k).fits);
  return Math.max(0, i);
}

/** A cut moved to `at`, kept between its neighbours. */
export function moveCut(r: VinylReview, cuts: number[], i: number, at: number): number[] {
  const lo = (cuts[i - 1] ?? r.start) + 0.1;
  const hi = (cuts[i + 1] ?? r.end) - 0.1;
  const next = [...cuts];
  next[i] = Math.min(hi, Math.max(lo, at));
  return next;
}

/** A point near a pause goes where a cut in it belongs; `free` (Alt held) keeps it where it is. */
export function snap(r: VinylReview, at: number, free = false): number {
  if (free) return at;
  const g = innerGaps(r).find((g) => at >= g.start - SNAP_S && at <= g.end + SNAP_S);
  return g ? cutPoint(g) : at;
}

/** Whether moving cut `i` into pause `g` makes both tracks beside it fit their lengths. */
export function fitsIn(r: VinylReview, cuts: number[], i: number, g: VinylGap): boolean {
  const moved = [...cuts];
  moved[i] = cutPoint(g);
  const off = offBy(r, moved);
  return [off[i], off[i + 1]].every((d) => d === null || d === undefined || Math.abs(d) <= FITS_S);
}

/**
 * The pause cut `i` belongs in: between its neighbours, the one where both tracks beside it come
 * closest to their lengths; without lengths, the clear pause nearest to it. Where a cut in it goes, or null.
 */
export function bestPause(r: VinylReview, cuts: number[], i: number): number | null {
  const lo = cuts[i - 1] ?? r.start;
  const hi = cuts[i + 1] ?? r.end;
  const at = cuts[i] ?? lo;
  const candidates = innerGaps(r).filter((g) => g.start > lo && g.end < hi);
  if (candidates.length === 0) return null;
  const known = (r.expected[i] ?? null) !== null || (r.expected[i + 1] ?? null) !== null;
  const score = (g: VinylGap) => {
    if (!known) return Math.abs(cutPoint(g) - at) + (g.end - g.start >= QUIET_S ? 0 : 1e6);
    const moved = [...cuts];
    moved[i] = cutPoint(g);
    const off = offBy(r, moved);
    return Math.abs(off[i] ?? 0) + Math.abs(off[i + 1] ?? 0);
  };
  const best = candidates.reduce((a, b) => (score(b) < score(a) ? b : a));
  return cutPoint(best);
}
