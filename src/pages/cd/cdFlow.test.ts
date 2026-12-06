import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../ipc/commands", () => ({ saveSettings: vi.fn(() => Promise.resolve()) }));
vi.mock("../../ipc/cd", async (original) => ({
  ...(await original<typeof import("../../ipc/cd")>()),
  measureDrive: vi.fn(() => Promise.resolve()),
  chooseRelease: vi.fn(),
}));

import type { Settings } from "../../ipc/bindings/Settings";
import { chooseRelease, type DiscMetaView, measureDrive } from "../../ipc/cd";
import { useCd } from "../../store/cd";
import { useSettings } from "../../store/settings";
import { chooseCandidate, lookupHandler, nextDisc } from "./cdFlow";

const url = "https://db.cue.tools/ui/?tocid=Beispiel";
const drive = { id: "G", name: "G:", model: "Band Drive X" };

function settings(drives: unknown[]): Settings {
  return {
    rip: { ctdb: true, drives, drive_offset: 0 },
    ui: { boxes_open: {} },
  } as unknown as Settings;
}

describe("cd lookups", () => {
  beforeEach(() => {
    vi.mocked(measureDrive).mockClear();
    useSettings.getState().load(
      settings([
        {
          model: "Band Drive X",
          offset: 667,
          method: "Ctdb",
          measured: "2026-11-14",
          buffer_kb: null,
        },
      ]),
    );
    useCd.setState({
      cover: null,
      candidates: [],
      drives: [drive],
      drive: "G",
      rip: null,
      offset: { busy: false, fraction: 0, drive: null },
      ctdb: { state: "busy", total: 0, url: null, reason: null },
    });
  });

  it("stale_lookup_is_ignored", () => {
    const old = lookupHandler("G", nextDisc("G"));
    nextDisc("G"); // the next disc was read meanwhile
    old({ kind: "Cover", mime: "image/jpeg", data_base64: "AAAA" });
    old({ kind: "Ctdb", total: 7, url });
    expect(useCd.getState().cover).toBeNull();
    expect(useCd.getState().ctdb.state).toBe("busy");
  });

  it("current_lookup_applies", () => {
    const now = lookupHandler("G", nextDisc("G"));
    now({ kind: "Ctdb", total: 7, url });
    expect(useCd.getState().ctdb).toEqual({ state: "done", total: 7, url, reason: null });
  });

  it("auto_measure_runs_only_without_profile", () => {
    lookupHandler("G", nextDisc("G"))({ kind: "Ctdb", total: 7, url });
    expect(measureDrive).not.toHaveBeenCalled();
    useSettings.getState().load(settings([]));
    lookupHandler("G", nextDisc("G"))({ kind: "Ctdb", total: 7, url });
    expect(measureDrive).toHaveBeenCalledWith("G", expect.any(Function));
  });

  it("no_auto_measure_with_a_disc_ctdb_does_not_know", () => {
    useSettings.getState().load(settings([]));
    lookupHandler("G", nextDisc("G"))({ kind: "Ctdb", total: 0, url });
    expect(measureDrive).not.toHaveBeenCalled();
  });
});

describe("choosing another match", () => {
  const release = (id: string, album: string): DiscMetaView => ({
    source: "MusicBrainz",
    album,
    artist: "Band",
    year: "",
    genre: "",
    disc: 1,
    disc_total: 1,
    label: "",
    release_id: id,
    tracks: [],
  });
  const first = release("release-1", "Album One");
  const second = release("release-2", "Album Two");

  beforeEach(() => {
    vi.mocked(chooseRelease).mockReset();
    useCd.setState({
      drive: "G",
      disc: { tracks: [], total_seconds: 0, musicbrainz_id: "", freedb_id: "" },
      candidates: [first, second],
      meta: first,
      cover: "data:image/jpeg;base64,FIRST",
    });
  });

  it("brings_the_cover_of_the_chosen_release", async () => {
    vi.mocked(chooseRelease).mockResolvedValue({ mime: "image/png", data_base64: "SECOND" });
    await chooseCandidate(1);
    expect(chooseRelease).toHaveBeenCalledWith("G", "release-2");
    expect(useCd.getState().meta.album).toBe("Album Two");
    expect(useCd.getState().cover).toBe("data:image/png;base64,SECOND");
  });

  it("a_release_without_cover_drops_the_first_ones", async () => {
    vi.mocked(chooseRelease).mockResolvedValue(null);
    await chooseCandidate(1);
    expect(useCd.getState().cover).toBeNull();
  });

  it("the_first_cover_arriving_late_does_not_replace_the_chosen_one", async () => {
    const handler = lookupHandler("G", nextDisc("G"));
    useCd.setState({ candidates: [first, second], meta: first, cover: null });
    vi.mocked(chooseRelease).mockResolvedValue({ mime: "image/png", data_base64: "SECOND" });
    await chooseCandidate(1);
    handler({ kind: "Cover", mime: "image/jpeg", data_base64: "FIRST" });
    expect(useCd.getState().cover).toBe("data:image/png;base64,SECOND");
  });

  it("a_cover_for_a_match_left_meanwhile_is_dropped", async () => {
    let answer: (v: { mime: string; data_base64: string }) => void = () => {};
    vi.mocked(chooseRelease).mockReturnValue(new Promise((r) => (answer = r)));
    const pending = chooseCandidate(1);
    useCd.setState({ meta: first });
    answer({ mime: "image/png", data_base64: "SECOND" });
    await pending;
    expect(useCd.getState().cover).toBe("data:image/jpeg;base64,FIRST");
  });
});
