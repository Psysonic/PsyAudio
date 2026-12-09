import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("../../ipc/vinyl", () => ({
  vinylInputs: vi.fn(),
  vinylStart: vi.fn(() => Promise.resolve()),
  vinylStop: vi.fn(() => Promise.resolve()),
  vinylSideFromFile: vi.fn(),
  vinylDiscard: vi.fn(() => Promise.resolve()),
  vinylSearchAlbum: vi.fn(),
}));

import { open } from "@tauri-apps/plugin-dialog";
import type { Settings } from "../../ipc/bindings/Settings";
import {
  type VinylEvent,
  vinylDiscard,
  vinylInputs,
  vinylSideFromFile,
  vinylStart,
} from "../../ipc/vinyl";
import { useSettings } from "../../store/settings";
import { initialVinyl, nextLevel, useVinyl } from "../../store/vinyl";
import {
  changeAlbum,
  loadInputs,
  record,
  recordAgain,
  sideFromFile,
  startLevel,
  takeAlbum,
} from "./vinylFlow";

const side = { path: "/home/user/tmp/PsyAudio side 1.wav", secs: 1290, rate: 48_000, channels: 2 };

/** The event handler the last start got. */
function lastHandler(): (e: VinylEvent) => void {
  const calls = vi.mocked(vinylStart).mock.calls;
  return calls[calls.length - 1][4];
}

const level = (over: Partial<Extract<VinylEvent, { kind: "Level" }>> = {}): VinylEvent => ({
  kind: "Level",
  peak_db: [-14, -15],
  max_db: -14,
  advice: "good",
  clips: [],
  secs: 2,
  ended: false,
  ...over,
});

describe("vinyl recording", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useSettings.getState().load({ temp_folder: "" } as unknown as Settings);
    useVinyl.setState(initialVinyl());
  });

  it("no input at all is said, not shown as an empty list", async () => {
    vi.mocked(vinylInputs).mockResolvedValue([]);
    await loadInputs();
    expect(useVinyl.getState().problem).toBe("no_device");
  });

  it("the test run measures only and keeps the loudest peak of each channel", async () => {
    await startLevel();
    expect(vi.mocked(vinylStart).mock.calls[0].slice(1, 4)).toEqual([null, 48_000, false]);
    expect(useVinyl.getState().sides.A.phase).toBe("level");
    lastHandler()(level({ peak_db: [-9, -20] }));
    lastHandler()(level({ peak_db: [-30, -11] }));
    expect(useVinyl.getState().level?.hold).toEqual([-9, -11]);
  });

  it("a recording ends as a recorded side with the spots that clipped", async () => {
    await record();
    expect(vi.mocked(vinylStart).mock.calls[0][3]).toBe(true);
    expect(useVinyl.getState().sides.A.phase).toBe("recording");
    lastHandler()({ kind: "Done", side, clips: [312.5], problem: null });
    const a = useVinyl.getState().sides.A;
    expect(a.phase).toBe("done");
    expect(a.recorded).toEqual(side);
    expect(a.clips).toEqual([312.5]);
  });

  it("events of an earlier run do not reach the new one", async () => {
    await startLevel();
    const old = lastHandler();
    await record();
    old({ kind: "Done", side: null, clips: [], problem: null });
    expect(useVinyl.getState().sides.A.phase).toBe("recording");
  });

  it("a recording that breaks off names the problem and goes back", async () => {
    await record();
    lastHandler()({ kind: "Done", side: null, clips: [], problem: "busy" });
    expect(useVinyl.getState().sides.A.phase).toBe("idle");
    expect(useVinyl.getState().problem).toBe("busy");
  });

  it("recording again throws the clipped side away and levels anew", async () => {
    await record();
    lastHandler()({ kind: "Done", side, clips: [1], problem: null });
    await recordAgain();
    expect(vinylDiscard).toHaveBeenCalledWith(expect.anything(), side.path);
    expect(useVinyl.getState().sides.A.phase).toBe("level");
  });

  it("a side from a file is taken as recorded and never thrown away", async () => {
    vi.mocked(open).mockResolvedValue("/home/user/Music/side.flac");
    vi.mocked(vinylSideFromFile).mockResolvedValue({ ...side, path: "/home/user/Music/side.flac" });
    await sideFromFile("Sides");
    expect(useVinyl.getState().sides.A).toMatchObject({ phase: "done", fromFile: true });
    await recordAgain();
    expect(vinylDiscard).not.toHaveBeenCalled();
  });

  it("a lossy file is refused with its reason", async () => {
    vi.mocked(open).mockResolvedValue("/home/user/Music/side.mp3");
    vi.mocked(vinylSideFromFile).mockRejectedValue("lossy");
    await sideFromFile("Sides");
    expect(useVinyl.getState().problem).toBe("lossy");
    expect(useVinyl.getState().sides.A.phase).toBe("idle");
  });

  it("the held peak only rises", () => {
    const a = nextLevel(null, { peak: [-10, -12], max: -10, advice: "good", clips: [], secs: 0 });
    const b = nextLevel(a, { peak: [-20, -5], max: -5, advice: "good", clips: [], secs: 0 });
    expect(b.hold).toEqual([-10, -5]);
  });

  it("without an album the sides are A and B; going back keeps what was recorded", async () => {
    useVinyl.setState({ side: "C" });
    takeAlbum(false);
    expect(useVinyl.getState()).toMatchObject({ step: "record", album: null, side: "A" });
    await record();
    lastHandler()({ kind: "Done", side, clips: [], problem: null });
    await changeAlbum();
    expect(useVinyl.getState().step).toBe("album");
    expect(useVinyl.getState().sides.A.recorded).toEqual(side);
  });

  it("going back from a test run ends it", async () => {
    takeAlbum(false);
    await startLevel();
    await changeAlbum();
    expect(useVinyl.getState().sides.A.phase).toBe("idle");
  });
});
