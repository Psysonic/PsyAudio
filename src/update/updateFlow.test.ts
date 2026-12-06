import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../ipc/commands", () => ({ saveSettings: vi.fn(() => Promise.resolve()) }));
vi.mock("../ipc/update", () => ({
  findUpdate: vi.fn(),
  install: vi.fn(),
  restart: vi.fn(() => Promise.resolve()),
}));

import type { Settings } from "../ipc/bindings/Settings";
import { findUpdate, install, type Offer } from "../ipc/update";
import { emptyDisc, useCd } from "../store/cd";
import { useRun } from "../store/run";
import { useSettings } from "../store/settings";
import { initialUpdate, useUpdate } from "../store/update";
import {
  afterWork,
  checkAtStart,
  checkNow,
  dueAtStart,
  installNow,
  installWhenFree,
  later,
  noteLines,
  skip,
  today,
  workRunning,
} from "./updateFlow";

const offer = { version: "1.1.0", current: "1.0.0", notes: "", update: {} } as unknown as Offer;
const day = new Date(2026, 11, 6, 9, 30);

function load(update: Partial<Settings["update"]> = {}) {
  useSettings.getState().load({
    update: { auto_check: true, last_check: "", skipped: "", ...update },
  } as unknown as Settings);
}

beforeEach(() => {
  vi.mocked(findUpdate).mockReset();
  vi.mocked(install).mockReset();
  useUpdate.setState(initialUpdate());
  useRun.setState({ run: null });
  // one drive, shown: a rip runs on it
  useCd.setState({
    rip: null,
    drives: [{ id: "G", name: "G:", model: "Drive X" }],
    drive: "G",
    parked: {},
  });
  load();
});

describe("when to look", () => {
  it("looks once a day, and not when switched off", () => {
    expect(today(day)).toBe("2026-12-06");
    const u = { auto_check: true, last_check: "", skipped: "" };
    expect(dueAtStart(u, day)).toBe(true);
    expect(dueAtStart({ ...u, last_check: "2026-12-06" }, day)).toBe(false);
    expect(dueAtStart({ ...u, last_check: "2026-12-05" }, day)).toBe(true);
    expect(dueAtStart({ ...u, auto_check: false }, day)).toBe(false);
  });

  it("a newer version at the start opens the dialog and notes the day", async () => {
    vi.mocked(findUpdate).mockResolvedValue(offer);
    await checkAtStart(day);
    expect(useUpdate.getState().open).toBe(true);
    expect(useSettings.getState().settings?.update.last_check).toBe(today(new Date()));
  });

  it("the start stays quiet for a skipped version, offline, and after today's look", async () => {
    load({ skipped: "1.1.0" });
    vi.mocked(findUpdate).mockResolvedValue(offer);
    await checkAtStart(day);
    expect(useUpdate.getState().open).toBe(false);

    load();
    vi.mocked(findUpdate).mockRejectedValue(new Error("offline"));
    await checkAtStart(day);
    expect(useUpdate.getState().open).toBe(false);

    load({ last_check: "2026-12-06" });
    vi.mocked(findUpdate).mockClear();
    await checkAtStart(day);
    expect(findUpdate).not.toHaveBeenCalled();
  });

  it("check now offers even a skipped version and says when all is current", async () => {
    load({ skipped: "1.1.0" });
    vi.mocked(findUpdate).mockResolvedValue(offer);
    await checkNow();
    expect(useUpdate.getState().open).toBe(true);

    useUpdate.setState(initialUpdate());
    vi.mocked(findUpdate).mockResolvedValue(null);
    await checkNow();
    expect(useUpdate.getState().result).toEqual({ kind: "current" });

    vi.mocked(findUpdate).mockRejectedValue(new Error("no network"));
    await checkNow();
    expect(useUpdate.getState().result?.kind).toBe("failed");
    expect(useUpdate.getState().checking).toBe(false);
  });
});

describe("the answers", () => {
  it("later closes, skip remembers the version", () => {
    useUpdate.setState({ offer, open: true });
    later();
    expect(useUpdate.getState().open).toBe(false);
    useUpdate.setState({ open: true });
    skip();
    expect(useUpdate.getState().open).toBe(false);
    expect(useSettings.getState().settings?.update.skipped).toBe("1.1.0");
  });

  it("installs with progress, then waits for the restart", async () => {
    useUpdate.setState({ offer, open: true });
    vi.mocked(install).mockImplementation(async (_o, on) => {
      on({ kind: "Started", total: 100 });
      on({ kind: "Progress", bytes: 40 });
      expect(useUpdate.getState()).toMatchObject({ phase: "downloading", got: 40, total: 100 });
      on({ kind: "Progress", bytes: 60 });
      on({ kind: "Finished" });
      expect(useUpdate.getState().phase).toBe("checking");
    });
    await installNow();
    expect(useUpdate.getState().phase).toBe("done");
  });

  it("a failed install keeps PsyAudio as it is and says why", async () => {
    useUpdate.setState({ offer, open: true });
    vi.mocked(install).mockRejectedValue(new Error("signature mismatch"));
    await installNow();
    expect(useUpdate.getState().phase).toBe("failed");
    expect(useUpdate.getState().error).toContain("signature mismatch");
  });

  it("never installs while a rip runs", async () => {
    useUpdate.setState({ offer, open: true });
    useCd.setState({ rip: { running: true, startedAt: 0, summary: null, log: [] } });
    expect(workRunning()).toBe(true);
    await installNow();
    expect(install).not.toHaveBeenCalled();
    expect(useUpdate.getState().phase).toBe("idle");
  });
});

describe("during a rip", () => {
  it("an update waits for the end of the rip, then installs", async () => {
    useUpdate.setState({ offer, open: true });
    vi.mocked(install).mockResolvedValue();
    useCd.setState({ rip: { running: true, startedAt: 0, summary: null, log: [] } });
    installWhenFree();
    expect(useUpdate.getState().queued).toBe(true);
    afterWork();
    expect(install).not.toHaveBeenCalled();
    useCd.setState({ rip: { running: false, startedAt: 0, summary: null, log: [] } });
    afterWork();
    expect(useUpdate.getState().queued).toBe(false);
    expect(install).toHaveBeenCalledTimes(1);
  });

  it("a rip on a drive that is not shown counts as well", () => {
    const G = { id: "G", name: "G:", model: "Drive X" };
    const H = { id: "H", name: "H:", model: "Drive Y" };
    useCd.setState({
      ...emptyDisc(),
      drives: [G, H],
      drive: "G",
      parked: {
        H: { ...emptyDisc(), rip: { running: true, startedAt: 0, summary: null, log: [] } },
      },
    });
    expect(workRunning()).toBe(true);
    useCd.setState({ parked: {} });
    expect(workRunning()).toBe(false);
  });
});

describe("release notes", () => {
  it("become short lines without links or markup", () => {
    const notes =
      "### Added\n\n- Rip with **several** drives at once (reported in [#12](https://x/12)).\n- Own cover\n\nText\n* Third";
    expect(noteLines(notes)).toEqual([
      "Rip with several drives at once (reported in #12).",
      "Own cover",
      "Third",
    ]);
    expect(noteLines("- a\n- b\n- c", 2)).toEqual(["a", "b"]);
  });
});
