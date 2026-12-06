import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../ipc/commands", () => ({ saveSettings: vi.fn(() => Promise.resolve()) }));
vi.mock("../../ipc/cd", async (original) => ({
  ...(await original<typeof import("../../ipc/cd")>()),
  measureDrive: vi.fn(() => Promise.resolve()),
  startRip: vi.fn(() => Promise.resolve()),
  cancelRip: vi.fn(() => Promise.resolve()),
}));

import type { Settings } from "../../ipc/bindings/Settings";
import { cancelRip, type RipEvent, startRip } from "../../ipc/cd";
import {
  discOf,
  emptyDisc,
  emptyMeta,
  emptyRow,
  patchDisc,
  runningRips,
  showDrive,
  useCd,
} from "../../store/cd";
import { useSettings } from "../../store/settings";
import { cancel, lookupHandler, nextDisc, ripAll } from "./cdFlow";
import { DriveTabs, tabLabel } from "./DriveTabs";

// two fake drives: the multi-drive part is tested without a second real drive
const G = { id: "G", name: "G:", model: "Band Drive X" };
const H = { id: "H", name: "H:", model: "Band Drive Y" };
const disc = (n: number) => ({
  tracks: Array.from({ length: n }, (_, i) => ({ number: i + 1, seconds: 180 })),
  total_seconds: 180 * n,
  musicbrainz_id: `mb-${n}`,
  freedb_id: `fd-${n}`,
});
const url = "https://db.cue.tools/ui/?tocid=Beispiel";
const t = (k: string, v?: Record<string, string>) =>
  k.replace(/\{(\w+)\}/g, (_, x: string) => v?.[x] ?? "");

function settings(): Settings {
  const profile = (model: string) => ({
    model,
    offset: 667,
    method: "Ctdb",
    measured: "2026-11-14",
    buffer_kb: null,
  });
  return {
    rip: { ctdb: true, drives: [profile(G.model), profile(H.model)], drive_offset: 0 },
    ui: { boxes_open: {} },
  } as unknown as Settings;
}

/** A read disc with every track ticked. */
function readDisc(n: number, album: string) {
  return {
    ...emptyDisc(),
    disc: disc(n),
    meta: { ...emptyMeta(), album },
    selected: Array(n).fill(true),
    rows: disc(n).tracks.map(emptyRow),
  };
}

beforeEach(() => {
  vi.mocked(startRip).mockClear();
  vi.mocked(cancelRip).mockClear();
  vi.stubGlobal("requestAnimationFrame", (f: FrameRequestCallback) => {
    f(0);
    return 0;
  });
  useSettings.getState().load(settings());
  useCd.setState({
    ...emptyDisc(),
    drives: [G, H],
    drive: "G",
    parked: {},
    offset: { busy: false, fraction: 0, drive: null },
  });
});

describe("two drives keep their own disc", () => {
  it("switching drives parks the shown disc and brings back the other", () => {
    patchDisc("G", readDisc(10, "Album G"));
    showDrive("H");
    expect(useCd.getState().drive).toBe("H");
    expect(useCd.getState().disc).toBeNull();
    expect(discOf(useCd.getState(), "G").meta.album).toBe("Album G");

    patchDisc("H", readDisc(8, "Album H"));
    showDrive("G");
    expect(useCd.getState().meta.album).toBe("Album G");
    expect(discOf(useCd.getState(), "H").meta.album).toBe("Album H");
    expect(useCd.getState().parked.G).toBeUndefined();
  });

  it("a change to a parked drive leaves the shown one alone", () => {
    patchDisc("G", readDisc(10, "Album G"));
    patchDisc("H", { meta: { ...emptyMeta(), album: "Album H" } });
    expect(useCd.getState().meta.album).toBe("Album G");
    expect(useCd.getState().parked.H?.meta.album).toBe("Album H");
  });

  it("a lookup for drive H does not touch drive G", () => {
    useCd.setState({ ctdb: { state: "busy", total: 0, url: null, reason: null } });
    patchDisc("H", { ctdb: { state: "busy", total: 0, url: null, reason: null } });
    lookupHandler("H", nextDisc("H"))({ kind: "Ctdb", total: 5, url });
    expect(useCd.getState().ctdb.state).toBe("busy");
    expect(discOf(useCd.getState(), "H").ctdb).toEqual({
      state: "done",
      total: 5,
      url,
      reason: null,
    });
  });

  it("reading a new disc in drive H keeps drive G's lookup current", () => {
    useCd.setState({ ctdb: { state: "busy", total: 0, url: null, reason: null } });
    const g = lookupHandler("G", nextDisc("G"));
    nextDisc("H"); // another drive reads its disc
    g({ kind: "Ctdb", total: 3, url });
    expect(useCd.getState().ctdb.state).toBe("done");
  });
});

describe("ripping with two drives", () => {
  it("rip all starts every drive with a disc ready, each with its own events", async () => {
    patchDisc("G", readDisc(2, "Album G"));
    patchDisc("H", readDisc(3, "Album H"));
    await ripAll();
    expect(
      vi
        .mocked(startRip)
        .mock.calls.map((c) => c[0])
        .sort(),
    ).toEqual(["G", "H"]);

    const onH = vi.mocked(startRip).mock.calls.find((c) => c[0] === "H")?.[4] as (
      e: RipEvent,
    ) => void;
    onH({ kind: "Progress", row: 1, fraction: 0.5, phase: { kind: "Encoding" } });
    expect(discOf(useCd.getState(), "H").rows[1]?.fraction).toBe(0.5);
    expect(useCd.getState().rows.every((r) => r.fraction === 0)).toBe(true);
    expect(runningRips(useCd.getState()).map((r) => r.drive)).toEqual(["G", "H"]);

    onH({ kind: "Finished", summary: { kind: "Cancelled" } });
    expect(runningRips(useCd.getState()).map((r) => r.drive)).toEqual(["G"]);
  });

  it("rip all skips a drive without a disc", async () => {
    patchDisc("G", readDisc(2, "Album G"));
    await ripAll();
    expect(vi.mocked(startRip).mock.calls.map((c) => c[0])).toEqual(["G"]);
  });

  it("cancel stops only the shown drive", () => {
    showDrive("H");
    cancel();
    expect(cancelRip).toHaveBeenCalledWith("H");
    expect(cancelRip).toHaveBeenCalledTimes(1);
  });
});

describe("drive tabs", () => {
  it("one drive shows no tabs: the page stays as it was", () => {
    useCd.setState({ drives: [G] });
    const { container } = render(<DriveTabs />);
    expect(container).toBeEmptyDOMElement();
  });

  it("two drives show a tab each, the shown one selected", () => {
    patchDisc("H", readDisc(8, "Album H"));
    render(<DriveTabs />);
    expect(screen.getByRole("tablist", { name: "CD drives" })).toBeInTheDocument();
    const tabs = screen.getAllByRole("tab");
    expect(tabs).toHaveLength(2);
    expect(tabs[0]).toHaveAttribute("aria-selected", "true");
    expect(tabs[0]).toHaveAttribute("tabindex", "0");
    expect(tabs[1]).toHaveAttribute("tabindex", "-1");
    expect(tabs[1]).toHaveAccessibleName("Drive H:, Album H, 8 tracks");
  });

  it("the arrow keys and a click switch the drive", () => {
    render(<DriveTabs />);
    fireEvent.keyDown(screen.getAllByRole("tab")[0] as HTMLElement, { key: "ArrowRight" });
    expect(useCd.getState().drive).toBe("H");
    fireEvent.keyDown(screen.getAllByRole("tab")[1] as HTMLElement, { key: "ArrowRight" });
    expect(useCd.getState().drive).toBe("G");
    fireEvent.keyDown(screen.getAllByRole("tab")[0] as HTMLElement, { key: "End" });
    expect(useCd.getState().drive).toBe("H");
    fireEvent.click(screen.getAllByRole("tab")[0] as HTMLElement);
    expect(useCd.getState().drive).toBe("G");
  });

  it("the label says the track and share while ripping", () => {
    const d = readDisc(10, "Album");
    d.rows[0] = { ...emptyRow(), fraction: 1, status: { kind: "Burst" } };
    d.rows[1] = { ...emptyRow(), fraction: 0.4 };
    const ripping = { ...d, rip: { running: true, startedAt: 0, summary: null, log: [] } };
    expect(tabLabel("G:", ripping, t).label).toBe("Drive G:, Album, Track 2 of 10 · 14 %");
    expect(tabLabel("G:", emptyDisc(), t).label).toBe("Drive G:, No CD read");
    const done = { ...d, rip: { ...ripping.rip, running: false, summary: { kind: "Cancelled" } } };
    expect(tabLabel("G:", done as typeof ripping, t).detail).toBe("Rip finished");
  });
});
