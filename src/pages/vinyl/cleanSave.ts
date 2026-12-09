import type { Album, CleanSettings, SaveAlbum, SaveTrack, VinylReview } from "../../ipc/vinyl";
import type { SideName } from "../../store/vinyl";

/** How strongly a side is cleaned; "Advanced" sets clicks and hiss on their own. */
export type { Strength } from "../../ipc/bindings/Strength";

import type { Strength } from "../../ipc/bindings/Strength";

export const STRENGTHS: Strength[] = ["off", "mild", "medium", "strong"];

/** The clicks and hiss of every strength; the same as the core's `Clean::from_strength`. */
export function cleanOf(s: Strength): CleanSettings {
  switch (s) {
    case "mild":
      return { declick: 1, denoise_db: 6 };
    case "medium":
      return { declick: 2, denoise_db: 12 };
    case "strong":
      return { declick: 3, denoise_db: 20 };
    default:
      return { declick: 0, denoise_db: 0 };
  }
}

export function isOff(c: CleanSettings): boolean {
  return c.declick === 0 && c.denoise_db === 0;
}

/** Highest noise reduction offered under "Advanced". */
export const MAX_DENOISE_DB = 30;

/** Seconds of the listening sample. */
export const SAMPLE_S = 10;

export interface Bounds {
  from: number;
  to: number;
}

/** Start and end of every track: from the start of the music over the cuts to its end. */
export function trackBounds(r: VinylReview, cuts: number[]): Bounds[] {
  const edges = [r.start, ...cuts, r.end];
  return edges.slice(0, -1).map((from, i) => ({ from, to: edges[i + 1] ?? r.end }));
}

/**
 * The start of the `SAMPLE_S` seconds with the most clicks inside one of the tracks ticked for
 * cleaning; starts in `skip` and the seconds around them are passed over ("Another spot").
 * Null when no ticked track is long enough.
 */
export function busiestSpot(
  clicks: number[],
  bounds: Bounds[],
  ticked: boolean[],
  skip: number[] = [],
): number | null {
  let best: number | null = null;
  let most = -1;
  bounds.forEach((b, k) => {
    if (!ticked[k]) return;
    const first = Math.ceil(b.from);
    const last = Math.floor(b.to - SAMPLE_S);
    for (let s = first; s <= last; s++) {
      if (skip.some((x) => Math.abs(x - s) < SAMPLE_S)) continue;
      let n = 0;
      for (let i = s; i < s + SAMPLE_S; i++) n += clicks[i] ?? 0;
      if (n > most) {
        most = n;
        best = s;
      }
    }
  });
  return best;
}

/** The album fields a saved track carries; empty without an album. */
export function saveAlbum(album: Album | null): SaveAlbum {
  return {
    artist: album?.artist ?? "",
    album: album?.album ?? "",
    year: album?.year ?? "",
    label: album?.label ?? "",
    catalog: album?.catalog ?? "",
    total: album ? album.sides.reduce((n, s) => n + s.tracks.length, 0) : 0,
  };
}

/**
 * The tracks of a side to save: positions and titles from the album where it has them, else
 * the side's letter with the number and `untitled(k)`; numbered through the album after the
 * tracks of the sides before (`before`: their number of tracks).
 */
export function sideTracks(
  album: Album | null,
  side: SideName,
  bounds: Bounds[],
  ticked: boolean[],
  before: number,
  untitled: (k: number) => string,
): SaveTrack[] {
  const listed = album?.sides.find((s) => s.name === side)?.tracks ?? [];
  return bounds.map((b, k) => ({
    position: listed[k]?.position || `${side}${k + 1}`,
    title: listed[k]?.title || untitled(k),
    artist: listed[k]?.artist ?? "",
    number: before + k + 1,
    from: b.from,
    to: b.to,
    clean: ticked[k] ?? true,
  }));
}

/**
 * Tracks of the sides before `side`: from the album, else from the cuts of those sides
 * (`counted`: tracks per side as cut).
 */
export function tracksBefore(
  album: Album | null,
  names: SideName[],
  side: SideName,
  counted: Record<SideName, number>,
): number {
  const earlier = names.slice(0, Math.max(0, names.indexOf(side)));
  return earlier.reduce((n, name) => {
    const listed = album?.sides.find((s) => s.name === name)?.tracks.length;
    return n + (listed ?? counted[name] ?? 0);
  }, 0);
}

/**
 * The peak (0 to 255) of every `step` seconds of a PCM WAV (16, 24 or 32 bit integer, or 32 bit
 * float), placed after `offset` seconds of silence so it lines up with the side's waveform.
 */
export function wavPeaks(bytes: ArrayBuffer, step: number, offset = 0): number[] {
  const v = new DataView(bytes);
  const text = (at: number) => String.fromCharCode(...new Uint8Array(bytes, at, 4));
  if (bytes.byteLength < 12 || text(0) !== "RIFF" || text(8) !== "WAVE") return [];
  let at = 12;
  let fmt: { format: number; channels: number; rate: number; bits: number } | null = null;
  let data: [number, number] | null = null;
  while (at + 8 <= bytes.byteLength) {
    const id = text(at);
    const size = v.getUint32(at + 4, true);
    if (id === "fmt ") {
      let format = v.getUint16(at + 8, true);
      // WAVE_FORMAT_EXTENSIBLE: the real format is the start of the sub-format GUID
      if (format === 0xfffe && size >= 26) format = v.getUint16(at + 32, true);
      fmt = {
        format,
        channels: v.getUint16(at + 10, true),
        rate: v.getUint32(at + 12, true),
        bits: v.getUint16(at + 22, true),
      };
    } else if (id === "data") {
      data = [at + 8, Math.min(size, bytes.byteLength - at - 8)];
      break;
    }
    at += 8 + size + (size % 2);
  }
  if (!fmt || !data || fmt.channels === 0) return [];
  const width = fmt.bits / 8;
  const frame = width * fmt.channels;
  const per = Math.max(1, Math.round(fmt.rate * step));
  const read = (p: number): number => {
    if (fmt.format === 3 && fmt.bits === 32) return v.getFloat32(p, true);
    if (fmt.bits === 16) return v.getInt16(p, true) / 32768;
    if (fmt.bits === 24) {
      const x = v.getUint8(p) | (v.getUint8(p + 1) << 8) | (v.getInt8(p + 2) << 16);
      return x / 8388608;
    }
    if (fmt.bits === 32) return v.getInt32(p, true) / 2147483648;
    return 0;
  };
  const frames = Math.floor(data[1] / frame);
  const out: number[] = new Array(Math.round(offset / step)).fill(0);
  for (let f = 0; f < frames; f += per) {
    let m = 0;
    const end = Math.min(frames, f + per);
    for (let g = f; g < end; g++) {
      for (let c = 0; c < fmt.channels; c++)
        m = Math.max(m, Math.abs(read(data[0] + g * frame + c * width)));
    }
    out.push(Math.round(Math.min(1, m) * 255));
  }
  return out;
}
