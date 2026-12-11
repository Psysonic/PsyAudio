import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("../../ipc/vinyl", () => ({
  vinylReview: vi.fn(),
  vinylSnippet: vi.fn(),
  vinylStart: vi.fn(() => Promise.resolve()),
  vinylStop: vi.fn(() => Promise.resolve()),
  vinylCleanSample: vi.fn(() => Promise.resolve(new ArrayBuffer(0))),
}));

import type { Settings } from "../../ipc/bindings/Settings";
import type { VinylReview } from "../../ipc/vinyl";
import { useSettings } from "../../store/settings";
import {
  emptySide,
  initialVinyl,
  type SideState,
  useVinyl,
  type VinylStep,
} from "../../store/vinyl";
import { goToStep, reachableSteps } from "./steps";

const path = "/home/user/tmp/PsyAudio side 1.wav";
const review: VinylReview = {
  secs: 100,
  step: 0.02,
  peaks: [],
  start: 2,
  end: 95,
  speed: 1,
  cuts: [40],
  gaps: [],
  expected: [null, null],
  clicks: [],
};

const recorded = (accepted: boolean): SideState => ({
  ...emptySide(),
  phase: "done",
  recorded: { path, secs: 100, rate: 48_000, channels: 2 },
  check: { path, review, failed: false, cuts: [40], index: 0, accepted },
});

const reach = () => [...reachableSteps(useVinyl.getState())].sort();

describe("the step bar", () => {
  beforeEach(() => {
    useSettings.getState().load({ temp_folder: "" } as unknown as Settings);
    useVinyl.setState(initialVinyl());
  });

  it("while choosing the album no step can be clicked", () => {
    expect(reach()).toEqual([]);
  });

  it("before recording only choosing the album is open", () => {
    useVinyl.setState({ step: "record" });
    expect(reach()).toEqual(["album"]);
  });

  it("a recorded side opens its check; taken cuts open cleaning and saving", () => {
    useVinyl.setState({ step: "record", sides: { A: recorded(false) } });
    expect(reach()).toEqual(["album", "check"]);
    useVinyl.setState({ step: "check", sides: { A: recorded(true) } });
    expect(reach()).toEqual(["album", "clean", "record", "save"]);
  });

  it("nothing can be clicked while a side records or saves", () => {
    useVinyl.setState({ step: "record", sides: { A: { ...recorded(true), phase: "recording" } } });
    expect(reach()).toEqual([]);
    const saving = { rows: [], running: true, error: null, finished: null };
    useVinyl.setState({ step: "save", sides: { A: { ...recorded(true), save: saving } } });
    expect(reach()).toEqual([]);
  });

  it("a click goes to the step; a step that is not open stays put", async () => {
    useVinyl.setState({ step: "save", sides: { A: recorded(true) } });
    const go = async (step: VinylStep) => {
      await goToStep(step);
      return useVinyl.getState().step;
    };
    expect(await go("clean")).toBe("clean");
    expect(await go("check")).toBe("check");
    expect(await go("record")).toBe("record");
    expect(await go("album")).toBe("album");
    expect(await go("save")).toBe("album");
    expect(useVinyl.getState().sides.A?.recorded?.path).toBe(path);
  });
});
