import { beforeEach, describe, expect, it } from "vitest";
import type { Codec } from "../ipc/bindings/Codec";
import { allKept, cueMode, fileKey, toItem } from "./cueTracks";
import { type CueAlbum, type FileRow, useFiles } from "./files";

let next = 0;
const row = (path: string): FileRow => {
  next += 1;
  return { id: next, path, root: null, size: 1, tags: {}, info: undefined, cover: false };
};
function album(name: string, keep: Codec | null, lossy: boolean): CueAlbum {
  const audio = `/m/${name}.bin`;
  const tracks = [0, 1, 2].map((track) => ({
    ...row(`/m/0${track + 1} - ${name}.bin`),
    cue: { sheet: `/m/${name}.cue`, audio, track, keep, lossy },
  }));
  return { whole: row(audio), tracks };
}
const list = () => useFiles.getState().files.map((f) => f.path);

describe("how tracks from CUE files are written", () => {
  const mp3 = album("a", "Mp3", true).tracks;
  const flac = album("b", "Flac", false).tracks;
  const opus = album("c", null, true).tracks;

  it("compressed_stays_lossless_converts_until_chosen", () => {
    expect(cueMode(mp3, null)).toBe("keep");
    expect(cueMode(flac, null)).toBe("convert");
    expect(cueMode([...flac, ...mp3], null)).toBe("keep");
    expect(cueMode(mp3, "convert")).toBe("convert");
    expect(cueMode(flac, "keep")).toBe("keep");
  });

  it("nothing_to_choose_without_tracks_that_can_stay", () => {
    expect(cueMode([row("/x.mp3")], "keep")).toBeNull();
    expect(cueMode(opus, "keep")).toBeNull();
  });

  it("only_a_list_of_kept_tracks_needs_no_format", () => {
    expect(allKept(mp3, "keep")).toBe(true);
    expect(allKept(mp3, "convert")).toBe(false);
    expect(allKept([...mp3, row("/x.mp3")], "keep")).toBe(false);
    expect(allKept([...mp3, ...opus], "keep")).toBe(false);
    expect(allKept([], "keep")).toBe(false);
  });

  it("a_run_gets_the_place_in_the_sheet", () => {
    expect(toItem(mp3[1]!, "keep").cue).toEqual({
      sheet: "/m/a.cue",
      audio: "/m/a.bin",
      track: 1,
      keep: true,
    });
    expect(toItem(opus[0]!, "keep").cue?.keep).toBe(false);
    expect(toItem(row("/x.mp3"), "keep").cue).toBeNull();
    expect(fileKey(toItem(mp3[1]!, "keep"))).toBe(fileKey(mp3[1]!));
  });
});

describe("an album in the list", () => {
  beforeEach(() => useFiles.getState().clear());

  it("switches_in_its_place", () => {
    const a = album("a", "Mp3", true);
    const { add, showAlbum } = useFiles.getState();
    add([row("/1")]);
    add(a.tracks, { "/m/a.bin": a });
    add([row("/2")]);
    useFiles.setState({ selected: new Set([a.tracks[0]!.id]) });
    showAlbum("/m/a.bin", "file");
    expect(list()).toEqual(["/1", "/m/a.bin", "/2"]);
    expect(useFiles.getState().selected.size).toBe(0);
    showAlbum("/m/a.bin", "tracks");
    expect(list()).toEqual(["/1", ...a.tracks.map((f) => f.path), "/2"]);
  });

  it("is_not_added_twice_in_either_form", () => {
    const a = album("a", "Mp3", true);
    const { add, showAlbum } = useFiles.getState();
    add(a.tracks, { "/m/a.bin": a });
    expect(add([row("/m/a.bin")])).toEqual([]);
    expect(add(a.tracks, { "/m/a.bin": a })).toEqual([]);
    showAlbum("/m/a.bin", "file");
    expect(add(a.tracks, { "/m/a.bin": a })).toEqual([]);
    expect(list()).toEqual(["/m/a.bin"]);
  });
});
