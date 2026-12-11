import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("../../ipc/vinyl", () => ({
  vinylInputs: vi.fn(),
  vinylStart: vi.fn(() => Promise.resolve()),
  vinylStop: vi.fn(() => Promise.resolve()),
  vinylSideFromFile: vi.fn(),
  vinylDiscard: vi.fn(() => Promise.resolve()),
  vinylSearchAlbum: vi.fn(),
  vinylReview: vi.fn(),
  vinylSnippet: vi.fn(),
  vinylCleanSample: vi.fn(() => Promise.resolve(new ArrayBuffer(0))),
}));

import { open } from "@tauri-apps/plugin-dialog";
import type { Settings } from "../../ipc/bindings/Settings";
import {
  type VinylEvent,
  type VinylReview,
  vinylDiscard,
  vinylInputs,
  vinylReview,
  vinylSideFromFile,
  vinylSnippet,
  vinylStart,
} from "../../ipc/vinyl";
import { useSettings } from "../../store/settings";
import {
  currentCheck,
  initialVinyl,
  nextLevel,
  setCheck,
  sideState,
  useVinyl,
} from "../../store/vinyl";
import { firstToCheck } from "./cuts";
import {
  acceptCuts,
  changeAlbum,
  checkCuts,
  cutsMoved,
  fitRate,
  listen,
  listenedAt,
  loadInputs,
  nativeRate,
  nextAlbum,
  record,
  recordAgain,
  remember,
  resetCuts,
  restoreChoices,
  sideFromFile,
  startLevel,
  takeAlbum,
} from "./vinylFlow";

const side = { path: "/home/user/tmp/PsyAudio side 1.wav", secs: 1290, rate: 48_000, channels: 2 };

/** The event handler the last start got. */
function lastHandler(): (e: VinylEvent) => void {
  const calls = vi.mocked(vinylStart).mock.calls;
  return calls[calls.length - 1][3];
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

  it("the choices kept in the settings come back once, a vanished input becomes the default", async () => {
    const vinyl = {
      input: "in-2",
      rate: 96_000,
      strength: "strong",
      numbering: "running",
      keep_raw: true,
    };
    useSettings.getState().load({ temp_folder: "", vinyl } as unknown as Settings);
    restoreChoices();
    const s = useVinyl.getState();
    expect(s).toMatchObject({
      input: "in-2",
      rate: 96_000,
      numbering: "running",
      keepRaw: true,
      restored: true,
    });
    expect(s.cleaning.strength).toBe("strong");
    useVinyl.setState({ rate: 48_000 });
    restoreChoices();
    expect(useVinyl.getState().rate).toBe(48_000);
    vi.mocked(vinylInputs).mockResolvedValue([{ id: "in-1", name: "USB", default: true }]);
    await loadInputs();
    expect(useVinyl.getState().input).toBeNull();
    remember((v) => {
      v.strength = "mild";
    });
    expect(useSettings.getState().settings?.vinyl.strength).toBe("mild");
  });

  it("a device that runs at 48 kHz records at 48 kHz even when 96 kHz is chosen", async () => {
    expect(fitRate(96_000, 48_000)).toBe(48_000);
    expect(fitRate(96_000, 44_100)).toBe(48_000);
    expect(fitRate(96_000, 96_000)).toBe(96_000);
    expect(fitRate(96_000, null)).toBe(96_000);
    const inputs = [
      { id: "in-1", name: "USB", default: true, native_rate: 48_000 },
      { id: "in-2", name: "Interface", default: false, native_rate: 96_000 },
    ];
    expect(nativeRate({ inputs, input: null })).toBe(48_000);
    expect(nativeRate({ inputs, input: "in-2" })).toBe(96_000);
    expect(nativeRate({ inputs: null, input: null })).toBeNull();
    useVinyl.setState({ inputs, input: null, rate: 96_000 });
    await startLevel();
    expect(vi.mocked(vinylStart).mock.calls[0][1]).toBe(48_000);
    expect(useVinyl.getState().rate).toBe(96_000);
  });

  it("no input at all is said, not shown as an empty list", async () => {
    vi.mocked(vinylInputs).mockResolvedValue([]);
    await loadInputs();
    expect(useVinyl.getState().problem).toBe("no_device");
  });

  it("the test run measures only and keeps the loudest peak of each channel", async () => {
    await startLevel();
    expect(vi.mocked(vinylStart).mock.calls[0].slice(0, 3)).toEqual([null, 48_000, false]);
    expect(useVinyl.getState().sides.A.phase).toBe("level");
    lastHandler()(level({ peak_db: [-9, -20] }));
    lastHandler()(level({ peak_db: [-30, -11] }));
    expect(useVinyl.getState().level?.hold).toEqual([-9, -11]);
  });

  it("a recording ends as a recorded side with the spots that clipped", async () => {
    await record();
    expect(vi.mocked(vinylStart).mock.calls[0][2]).toBe(true);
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

  it("the next album starts afresh at choosing it; input, format and choices stay", async () => {
    useVinyl.setState({
      input: "line-in",
      rate: 96_000,
      numbering: "counted",
      keepRaw: true,
      search: { text: "Band Album", media: "cassette", busy: false, found: null, index: 2 },
    });
    useVinyl.setState((s) => ({ cleaning: { ...s.cleaning, strength: "strong" } }));
    takeAlbum(false);
    await record();
    lastHandler()({ kind: "Done", side, clips: [], problem: null });
    const run = useVinyl.getState().run;
    nextAlbum();
    const s = useVinyl.getState();
    expect(s).toMatchObject({
      step: "album",
      album: null,
      side: "A",
      input: "line-in",
      rate: 96_000,
      numbering: "counted",
      keepRaw: true,
      search: { text: "", media: "cassette", found: null, index: 0 },
    });
    expect(s.cleaning.strength).toBe("strong");
    expect(s.sides.A.recorded).toBeNull();
    expect(s.run).toBeGreaterThan(run);
  });

  it("going back from a test run ends it", async () => {
    takeAlbum(false);
    await startLevel();
    await changeAlbum();
    expect(useVinyl.getState().sides.A.phase).toBe("idle");
  });
});

const review: VinylReview = {
  secs: 252,
  step: 0.02,
  peaks: [],
  start: 2,
  end: 248,
  speed: 1,
  cuts: [103, 150.4],
  gaps: [
    { start: 102, end: 104 },
    { start: 150, end: 150.8 },
    { start: 184, end: 186 },
  ],
  expected: [100, 80, 62],
  clicks: Array.from({ length: 252 }, (_, s) => (s >= 120 && s < 125 ? 4 : 0)),
};

describe("checking the cuts", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useSettings.getState().load({ temp_folder: "" } as unknown as Settings);
    useVinyl.setState(initialVinyl());
    vi.mocked(vinylReview).mockResolvedValue(review);
  });

  const recorded = (name: string, path = side.path) => ({
    ...sideState(useVinyl.getState(), name),
    phase: "done" as const,
    recorded: { ...side, path },
  });

  it("the side is read with the album's lengths and opens at the first cut that does not fit", async () => {
    useVinyl.setState({
      album: {
        sides: [
          {
            name: "A",
            guessed: false,
            tracks: [
              { position: "A1", title: "", artist: "", secs: 100 },
              { position: "A2", title: "", artist: "", secs: null },
            ],
          },
        ],
      } as never,
      sides: { A: recorded("A") },
    });
    await checkCuts();
    expect(vinylReview).toHaveBeenCalledWith(side.path, [100, null]);
    const check = currentCheck(sideState(useVinyl.getState(), "A"));
    expect(useVinyl.getState().step).toBe("check");
    expect(check?.cuts).toEqual([103, 150.4]);
    expect(check?.index).toBe(1);
  });

  it("a side read once is not read again; a new recording is", async () => {
    useVinyl.setState({ sides: { A: recorded("A") } });
    await checkCuts();
    await checkCuts();
    expect(vinylReview).toHaveBeenCalledTimes(1);
    useVinyl.setState({ sides: { A: recorded("A", "/home/user/tmp/PsyAudio side 2.wav") } });
    expect(currentCheck(sideState(useVinyl.getState(), "A"))).toBeNull();
    await checkCuts();
    expect(vinylReview).toHaveBeenCalledTimes(2);
  });

  it("taking the cuts goes on to cleaning the side, with the sample at the most clicks", async () => {
    useVinyl.setState({ sides: { A: recorded("A"), B: recorded("B", "/home/user/tmp/b.wav") } });
    await checkCuts();
    acceptCuts();
    const s = useVinyl.getState();
    expect(s).toMatchObject({ side: "A", step: "clean" });
    expect(currentCheck(sideState(s, "A"))?.accepted).toBe(true);
    expect(sideState(s, "A").ticks).toEqual([true, true, true]);
    expect(s.cleaning.sample).toBe(115);
  });

  it("moved cuts go back to the suggestion, at the first cut to look at", async () => {
    useVinyl.setState({ sides: { A: recorded("A") } });
    await checkCuts();
    const now = () => currentCheck(sideState(useVinyl.getState(), "A"));
    expect(cutsMoved(now() ?? { review: null, cuts: [] })).toBe(false);
    setCheck("A", { cuts: [103, 160], index: 0 });
    expect(cutsMoved(now() ?? { review: null, cuts: [] })).toBe(true);
    resetCuts("A");
    expect(now()?.cuts).toEqual([103, 150.4]);
    expect(now()?.index).toBe(firstToCheck(review, review.cuts));
    expect(cutsMoved(now() ?? { review: null, cuts: [] })).toBe(false);
  });

  it("listening shows where it plays, a second press stops it, and so does its end", async () => {
    const pause = vi.fn();
    class FakeAudio {
      static last: FakeAudio | null = null;
      constructor() {
        FakeAudio.last = this;
      }
      currentTime = 1.5;
      onended: (() => void) | null = null;
      play = () => Promise.resolve();
      pause = pause;
    }
    vi.stubGlobal("Audio", FakeAudio);
    vi.stubGlobal("URL", { createObjectURL: () => "blob:x", revokeObjectURL: vi.fn() });
    vi.mocked(vinylSnippet).mockResolvedValue(new ArrayBuffer(0));
    useVinyl.setState({ sides: { A: recorded("A") } });
    await listen(103);
    expect(vinylSnippet).toHaveBeenCalledWith(side.path, 100, 106);
    expect(useVinyl.getState().listening).toEqual({ from: 100, to: 106 });
    expect(listenedAt()).toBe(101.5);
    await listen(103);
    expect(pause).toHaveBeenCalled();
    expect(useVinyl.getState().listening).toBeNull();
    expect(listenedAt()).toBeNull();
    await listen(150);
    expect(useVinyl.getState().listening).toEqual({ from: 147, to: 153 });
    FakeAudio.last?.onended?.();
    expect(useVinyl.getState().listening).toBeNull();
    vi.unstubAllGlobals();
  });

  it("a side that cannot be read says so", async () => {
    vi.mocked(vinylReview).mockRejectedValue("unreadable");
    useVinyl.setState({ sides: { A: recorded("A") } });
    await checkCuts();
    expect(currentCheck(sideState(useVinyl.getState(), "A"))?.failed).toBe(true);
  });
});
