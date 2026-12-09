import { describe, expect, it } from "vitest";
import type { Album, VinylReview } from "../../ipc/vinyl";
import {
  busiestSpot,
  cleanOf,
  saveAlbum,
  sideTracks,
  trackBounds,
  tracksBefore,
  wavPeaks,
} from "./cleanSave";

const review = (cuts: number[]): VinylReview => ({
  secs: 100,
  step: 0.02,
  peaks: [],
  start: 2,
  end: 95,
  speed: 1,
  cuts,
  gaps: [],
  expected: [],
  clicks: [],
});

const album: Album = {
  source: "MusicBrainz",
  release_id: "release-1",
  artist: "Band",
  album: "Album",
  year: "1979",
  country: "DE",
  label: "Label",
  catalog: "ABC 1234",
  format: "Vinyl",
  missing_lengths: 0,
  sides: [
    {
      name: "A",
      guessed: false,
      tracks: [
        { position: "A1", title: "One", artist: "", secs: 40 },
        { position: "A2", title: "Two", artist: "Band feat. Guest", secs: 50 },
      ],
    },
    {
      name: "B",
      guessed: false,
      tracks: [{ position: "B1", title: "Three", artist: "", secs: 60 }],
    },
  ],
};

describe("cleaning and saving a side", () => {
  it("the strengths match the core's", () => {
    expect(cleanOf("off")).toEqual({ declick: 0, denoise_db: 0 });
    expect(cleanOf("medium")).toEqual({ declick: 2, denoise_db: 12 });
    expect(cleanOf("strong")).toEqual({ declick: 3, denoise_db: 20 });
  });

  it("the tracks run from the start of the music over the cuts to its end", () => {
    expect(trackBounds(review([40, 70]), [40, 70])).toEqual([
      { from: 2, to: 40 },
      { from: 40, to: 70 },
      { from: 70, to: 95 },
    ]);
  });

  it("the sample lies where most clicks are, in a ticked track only", () => {
    const clicks = new Array(100).fill(0);
    for (let s = 50; s < 56; s++) clicks[s] = 5; // track 2
    for (let s = 10; s < 13; s++) clicks[s] = 3; // track 1
    const b = trackBounds(review([40, 70]), [40, 70]);
    expect(busiestSpot(clicks, b, [true, true, true])).toBe(46);
    expect(busiestSpot(clicks, b, [true, false, true])).toBe(3);
    expect(busiestSpot(clicks, b, [false, false, false])).toBeNull();
  });

  it("another spot passes over the ones heard", () => {
    const clicks = new Array(100).fill(1);
    for (let s = 50; s < 56; s++) clicks[s] = 5;
    const b = trackBounds(review([]), []);
    const first = busiestSpot(clicks, b, [true]);
    const second = busiestSpot(clicks, b, [true], [first ?? 0]);
    expect(second).not.toBeNull();
    expect(Math.abs((second ?? 0) - (first ?? 0))).toBeGreaterThanOrEqual(10);
  });

  it("the tracks of a side take the album's titles and count through the album", () => {
    const b = trackBounds(review([40]), [40]);
    const a = sideTracks(album, "A", b, [true, false], 0, (k) => `Track ${k + 1}`);
    expect(a.map((x) => [x.position, x.title, x.number, x.clean])).toEqual([
      ["A1", "One", 1, true],
      ["A2", "Two", 2, false],
    ]);
    expect(a[1].artist).toBe("Band feat. Guest");
    const before = tracksBefore(album, ["A", "B"], "B", {});
    const bside = sideTracks(album, "B", trackBounds(review([]), []), [true], before, String);
    expect(bside[0]).toMatchObject({ position: "B1", number: 3 });
    expect(saveAlbum(album)).toMatchObject({ artist: "Band", total: 3, catalog: "ABC 1234" });
  });

  it("without an album the tracks are numbered by side and by the cuts before", () => {
    const b = trackBounds(review([30, 60]), [30, 60]);
    const before = tracksBefore(null, ["A", "B"], "B", { A: 4 });
    const t = sideTracks(null, "B", b, [true, true, true], before, (k) => `Track ${k + 1}`);
    expect(t.map((x) => [x.position, x.title, x.number])).toEqual([
      ["B1", "Track 1", 5],
      ["B2", "Track 2", 6],
      ["B3", "Track 3", 7],
    ]);
    expect(saveAlbum(null).total).toBe(0);
  });

  it("the peaks of a 24-bit WAV line up after the offset", () => {
    const rate = 100;
    const frames = 100;
    const buf = new ArrayBuffer(44 + frames * 6);
    const v = new DataView(buf);
    const put = (at: number, s: string) => {
      for (let i = 0; i < 4; i++) v.setUint8(at + i, s.charCodeAt(i));
    };
    put(0, "RIFF");
    v.setUint32(4, 36 + frames * 6, true);
    put(8, "WAVE");
    put(12, "fmt ");
    v.setUint32(16, 16, true);
    v.setUint16(20, 1, true);
    v.setUint16(22, 2, true);
    v.setUint32(24, rate, true);
    v.setUint32(28, rate * 6, true);
    v.setUint16(32, 6, true);
    v.setUint16(34, 24, true);
    put(36, "data");
    v.setUint32(40, frames * 6, true);
    // half scale in the first half second, silence after
    for (let f = 0; f < 50; f++) {
      const x = 4194304;
      v.setUint8(44 + f * 6, x & 255);
      v.setUint8(45 + f * 6, (x >> 8) & 255);
      v.setUint8(46 + f * 6, (x >> 16) & 255);
    }
    const p = wavPeaks(buf, 0.1, 0.3);
    expect(p.slice(0, 3)).toEqual([0, 0, 0]);
    expect(p.slice(3, 8)).toEqual([128, 128, 128, 128, 128]);
    expect(p.slice(8)).toEqual([0, 0, 0, 0, 0]);
    expect(wavPeaks(new ArrayBuffer(4), 0.1)).toEqual([]);
  });
});
