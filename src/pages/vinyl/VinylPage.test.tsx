import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("../../ipc/vinyl", () => ({
  vinylInputs: vi.fn(() =>
    Promise.resolve([{ id: "in-1", name: "USB Audio CODEC", default: true }]),
  ),
  vinylStart: vi.fn(() => Promise.resolve()),
  vinylStop: vi.fn(() => Promise.resolve()),
  vinylSideFromFile: vi.fn(),
  vinylDiscard: vi.fn(() => Promise.resolve()),
  vinylSearchAlbum: vi.fn(),
  vinylReview: vi.fn(),
  vinylSnippet: vi.fn(),
  vinylCleanSample: vi.fn(() => Promise.resolve(new ArrayBuffer(0))),
  vinylSave: vi.fn(() => Promise.resolve()),
  vinylCancelSave: vi.fn(() => Promise.resolve()),
  vinylPreviewName: vi.fn(() => Promise.resolve("/home/user/Music/Album/A1 - One.flac")),
}));
// the CD ripper's own settings are tested with the CD page
vi.mock("../../ipc/files", async (orig) => ({
  ...(await orig<typeof import("../../ipc/files")>()),
  revealFile: vi.fn(() => Promise.resolve()),
}));
vi.mock("../cd/RipPanels", () => ({
  RipFormatPanel: () => null,
  RipFolderField: () => null,
  RipSchemeEditor: () => null,
  SavedAs: ({ path }: { path: string | null }) => <p>{path}</p>,
}));

import { i18n } from "../../i18n";
import type { Settings } from "../../ipc/bindings/Settings";
import { revealFile } from "../../ipc/files";
import {
  type Album,
  type SaveEvent,
  type VinylReview,
  vinylInputs,
  vinylSave,
  vinylSearchAlbum,
  vinylSnippet,
  vinylStart,
} from "../../ipc/vinyl";
import { useSettings } from "../../store/settings";
import { initialVinyl, type SideState, setSide, useVinyl } from "../../store/vinyl";
import { sideHeading } from "./AlbumSearch";
import { atTime, signed } from "./CheckView";
import { LevelMeter, meterPos } from "./LevelMeter";
import { VinylPage } from "./VinylPage";

const side = { path: "/home/user/tmp/PsyAudio side 1.wav", secs: 1292, rate: 48_000, channels: 2 };

describe("vinyl page", () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    await act(() => i18n.changeLanguage("en"));
    useSettings.getState().load({
      temp_folder: "",
      ui: { panel_open: {}, tile: {}, boxes_open: {} },
    } as unknown as Settings);
    useVinyl.setState({ ...initialVinyl(), step: "record" });
  });

  it("opening the page lists the inputs and starts the test run", async () => {
    await act(async () => {
      render(<VinylPage />);
    });
    expect(vinylStart).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("heading", { name: "Set the level" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "USB Audio CODEC (default)" })).toBeInTheDocument();
    expect(screen.getByText("Record", { selector: "li" })).toHaveAttribute("aria-current", "step");
    const steps = within(screen.getByRole("navigation", { name: "Steps" }));
    const back = steps.getByRole("button", { name: "Choose album" });
    expect(back.closest("li")).toHaveClass("done");
    expect(steps.queryByRole("button", { name: "Check cuts" })).toBeNull();
    await act(async () => {
      fireEvent.click(back);
    });
    expect(useVinyl.getState().step).toBe("album");
  });

  it("an input that runs at 48 kHz locks the format to 48 kHz and says why", async () => {
    vi.mocked(vinylInputs).mockResolvedValueOnce([
      { id: "in-1", name: "USB Audio CODEC", default: true, native_rate: 48_000 },
    ]);
    useVinyl.setState({ rate: 96_000 });
    await act(async () => {
      render(<VinylPage />);
    });
    expect(screen.getByRole("radio", { name: "24 bit · 48 kHz" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "24 bit · 96 kHz" })).toBeDisabled();
    expect(screen.getByText(/This input runs at 48 kHz/)).toBeInTheDocument();
    expect(vi.mocked(vinylStart).mock.calls[0][1]).toBe(48_000);
  });

  it("clipping during the test run is said in words, with the count", async () => {
    await act(async () => {
      render(<VinylPage />);
    });
    act(() =>
      useVinyl.setState({
        level: { peak: [0, -3], hold: [0, -3], max: 0, advice: "over", clips: [1.2, 3.4], secs: 4 },
      }),
    );
    expect(screen.getByRole("status")).toHaveTextContent("Clipped: 2×");
  });

  it("a recorded side shows its length and where it clipped, with recording again", async () => {
    useVinyl.setState({ inputs: [] });
    setSide("A", { phase: "done", recorded: side, clips: [312] });
    await act(async () => {
      render(<VinylPage />);
    });
    expect(screen.getByRole("heading", { name: "Side A recorded" })).toBeInTheDocument();
    expect(screen.getByText(/21:32/)).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("clipped at 5:12");
    expect(screen.getByRole("button", { name: "Record again" })).toBeEnabled();
    expect(vinylStart).not.toHaveBeenCalled();
  });

  it("while recording only stopping is offered and the sides cannot change", async () => {
    setSide("A", { phase: "recording" });
    await act(async () => {
      render(<VinylPage />);
    });
    expect(screen.getByRole("button", { name: "Stop side A" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Record side A" })).toBeNull();
    const sides = screen.getByRole("radiogroup", { name: "Side" });
    expect(within(sides).getByRole("radio", { name: "Side B" })).toBeDisabled();
  });

  it("side B gets its own test run", async () => {
    await act(async () => {
      render(<VinylPage />);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("radio", { name: "Side B" }));
    });
    expect(useVinyl.getState().side).toBe("B");
    expect(screen.getByRole("button", { name: "Record side B" })).toBeInTheDocument();
    expect(vinylStart).toHaveBeenCalledTimes(2);
  });
});

describe("level meter", () => {
  it("each channel is a meter with its held peak in words for the screen reader", () => {
    render(
      <LevelMeter
        level={{
          peak: [-9, -20],
          hold: [-5.8, -12],
          max: -5.8,
          advice: "good",
          clips: [],
          secs: 1,
        }}
      />,
    );
    const [left, right] = screen.getAllByRole("meter");
    expect(left).toHaveAccessibleName("Level Left");
    expect(left).toHaveAttribute("aria-valuetext", "Peak −5.8 dBFS");
    expect(right).toHaveAttribute("aria-valuenow", "-20");
  });

  it("the scale runs from −60 to 0 dBFS", () => {
    expect(meterPos(-60)).toBe(0);
    expect(meterPos(-30)).toBe(0.5);
    expect(meterPos(3)).toBe(1);
  });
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
  missing_lengths: 1,
  sides: [
    {
      name: "A",
      guessed: false,
      tracks: [{ position: "A1", title: "One", artist: "Band", secs: 222 }],
    },
    {
      name: "B",
      guessed: false,
      tracks: [
        { position: "B1", title: "Two", artist: "Band", secs: 245 },
        { position: "B2", title: "Three", artist: "Band", secs: null },
      ],
    },
    {
      name: "C",
      guessed: false,
      tracks: [{ position: "C1", title: "Four", artist: "Band", secs: 300 }],
    },
  ],
};

describe("choosing the album", () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    await act(() => i18n.changeLanguage("en"));
    useSettings.getState().load({
      temp_folder: "",
      ui: { panel_open: {}, tile: {}, boxes_open: {} },
    } as unknown as Settings);
    useVinyl.setState(initialVinyl());
  });

  it("the page starts with the search and no test run", async () => {
    await act(async () => {
      render(<VinylPage />);
    });
    expect(screen.getByLabelText("Search album")).toBeInTheDocument();
    expect(screen.getByText("Choose album", { selector: "li" })).toHaveAttribute(
      "aria-current",
      "step",
    );
    expect(vinylStart).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Take this album" })).toBeDisabled();
  });

  it("a search shows the hits with their lengths and the sides of the first", async () => {
    vi.mocked(vinylSearchAlbum).mockResolvedValue({
      albums: [album],
      failed: [],
      discogs_skipped: true,
    });
    await act(async () => {
      render(<VinylPage />);
    });
    fireEvent.change(screen.getByLabelText("Search album"), { target: { value: "ABC 1234" } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Search" }));
    });
    expect(vi.mocked(vinylSearchAlbum).mock.calls[0].slice(1)).toEqual(["ABC 1234", "vinyl"]);
    const hit = within(screen.getByRole("listbox", { name: "Albums" })).getByRole("option");
    expect(hit).toHaveTextContent("Band – Album");
    expect(hit).toHaveTextContent("lengths missing: 1");
    expect(screen.getByText("Side B · 4:05 without B2")).toBeInTheDocument();
    expect(screen.getByText(/only with a token/)).toBeInTheDocument();
  });

  it("taking the album goes on to recording with its sides", async () => {
    useVinyl.setState({
      search: {
        text: "x",
        media: "vinyl",
        busy: false,
        found: { albums: [album], failed: [], discogs_skipped: false },
        index: 0,
      },
    });
    await act(async () => {
      render(<VinylPage />);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Take this album" }));
    });
    expect(useVinyl.getState().album).toEqual(album);
    const sides = screen.getByRole("radiogroup", { name: "Side" });
    expect(
      within(sides)
        .getAllByRole("radio")
        .map((r) => r.closest("label")?.textContent),
    ).toEqual(["Side A", "Side B", "Side C"]);
    expect(screen.getByRole("button", { name: "Change album" })).toBeInTheDocument();
    expect(vinylStart).toHaveBeenCalledTimes(1);
  });

  it("nothing found says what to try instead", async () => {
    vi.mocked(vinylSearchAlbum).mockResolvedValue({
      albums: [],
      failed: ["MusicBrainz is busy right now; try again in a minute"],
      discogs_skipped: false,
    });
    await act(async () => {
      render(<VinylPage />);
    });
    fireEvent.change(screen.getByLabelText("Search album"), { target: { value: "Band Album" } });
    await act(async () => {
      fireEvent.submit(screen.getByLabelText("Search album"));
    });
    expect(screen.getByRole("alert")).toHaveTextContent("busy");
    expect(screen.getByText(/Nothing found/)).toBeInTheDocument();
  });

  it("a side heading has its running time and the tracks without a length", () => {
    const t = (k: string, v?: Record<string, string>) =>
      k.replace(/\{(\w+)\}/g, (_, n: string) => v?.[n] ?? "");
    expect(sideHeading(album.sides[0], t)).toBe("Side A · 3:42");
    expect(sideHeading(album.sides[1], t)).toBe("Side B · 4:05 without B2");
  });
});

describe("checking the cuts on the page", () => {
  const review: VinylReview = {
    secs: 252,
    step: 0.02,
    peaks: [],
    start: 2,
    end: 248,
    speed: 1,
    cuts: [103, 150.4],
    gaps: [
      { start: 0, end: 2 },
      { start: 102, end: 104 },
      { start: 150, end: 150.8 },
      { start: 184, end: 186 },
      { start: 248, end: 252 },
    ],
    expected: [100, 80, 62],
  };
  const path = "/home/user/tmp/PsyAudio side 1.wav";

  beforeEach(async () => {
    vi.clearAllMocks();
    await act(() => i18n.changeLanguage("en"));
    useSettings.getState().load({
      temp_folder: "",
      ui: { panel_open: {}, tile: {}, boxes_open: {} },
    } as unknown as Settings);
    useVinyl.setState({
      ...initialVinyl(),
      step: "check",
      sides: {
        A: {
          phase: "done",
          recorded: { path, secs: 252, rate: 48_000, channels: 2 },
          clips: [],
          fromFile: false,
          check: { path, review, failed: false, cuts: review.cuts, index: 1, accepted: false },
        },
      },
    });
  });

  it("the cut that does not fit says why, and “into the pause” fixes it", async () => {
    await act(async () => {
      render(<VinylPage />);
    });
    expect(screen.getByRole("heading", { name: "Cut 2 · 2 → 3" })).toBeInTheDocument();
    expect(screen.getByText("2 would be 34.0 s too short")).toBeInTheDocument();
    expect(screen.getByText("1 of 2 cuts fit")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Into the pause" }));
    expect(screen.getByText("2 of 2 cuts fit")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Into the pause" })).toBeDisabled();
  });

  it("the arrow keys choose a cut, with Shift they move it", async () => {
    await act(async () => {
      render(<VinylPage />);
    });
    const mark = screen.getByRole("slider", { name: "Cut 2 · 2 → 3" });
    fireEvent.keyDown(mark, { key: "ArrowLeft" });
    expect(screen.getByRole("slider", { name: "Cut 1 · 1 → 2" })).toHaveAttribute(
      "aria-valuetext",
      "1:43.0",
    );
    fireEvent.keyDown(screen.getByRole("slider"), { key: "ArrowRight", shiftKey: true });
    expect(screen.getByRole("slider")).toHaveAttribute("aria-valuetext", "1:43.1");
  });

  it("the list in the right column names the track each cut begins and chooses it", async () => {
    const tracks = ["One", "Two", "Three"].map((title, k) => ({
      position: `A${k + 1}`,
      title,
      artist: "Band",
      secs: review.expected[k] ?? null,
    }));
    useVinyl.setState({ album: { ...album, sides: [{ name: "A", guessed: false, tracks }] } });
    await act(async () => {
      render(<VinylPage />);
    });
    const cards = screen.getAllByRole("button", { name: /A[23] (Two|Three)/ });
    expect(cards).toHaveLength(2);
    expect(cards[0]).toHaveAccessibleName(/A2 Two/);
    expect(cards[1]).toHaveAccessibleName(/A3 Three/);
    expect(cards[1]).toHaveAttribute("aria-current", "true");
    // a title cut short in the narrow column is shown whole on hover
    expect(within(cards[0]).getByTitle("A2 Two")).toBeInTheDocument();
    fireEvent.click(cards[0]);
    expect(screen.getByRole("heading", { name: "Cut 1 · A1 → A2" })).toBeInTheDocument();
  });

  it("while a cut is heard a line runs through the magnifier and “Listen” stops it", async () => {
    vi.stubGlobal(
      "Audio",
      class {
        currentTime = 0;
        onended = null;
        play = () => Promise.resolve();
        pause = () => {};
      },
    );
    vi.stubGlobal("URL", { createObjectURL: () => "blob:x", revokeObjectURL: () => {} });
    vi.mocked(vinylSnippet).mockResolvedValue(new ArrayBuffer(0));
    const { container } = await act(async () => render(<VinylPage />));
    expect(container.querySelector(".vinyl-playhead")).toBeNull();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Listen" }));
    });
    expect(container.querySelector(".vinyl-playhead")).not.toBeNull();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    });
    expect(container.querySelector(".vinyl-playhead")).toBeNull();
    expect(screen.getByRole("button", { name: "Listen" })).toBeInTheDocument();
    vi.unstubAllGlobals();
  });

  it("times and lengths are written in the reader's language", () => {
    expect(atTime(775.44, "de")).toBe("12:55,4");
    expect(atTime(59.96, "en")).toBe("1:00.0");
    expect(signed(0.2, "de")).toBe("+0,2");
    expect(signed(-24, "en")).toBe("-24.0");
  });
});

describe("checking the cuts of a side without an album", () => {
  const review: VinylReview = {
    secs: 252,
    step: 0.02,
    peaks: [],
    start: 2,
    end: 248,
    speed: 1,
    cuts: [103, 185],
    gaps: [
      { start: 0, end: 2 },
      { start: 102, end: 104 },
      { start: 150, end: 150.8 },
      { start: 184, end: 186 },
      { start: 248, end: 252 },
    ],
    expected: [null, null, null],
  };
  const path = "/home/user/tmp/PsyAudio side 1.wav";

  beforeEach(async () => {
    vi.clearAllMocks();
    await act(() => i18n.changeLanguage("en"));
    useSettings.getState().load({
      temp_folder: "",
      ui: { panel_open: {}, tile: {}, boxes_open: {} },
    } as unknown as Settings);
    useVinyl.setState({
      ...initialVinyl(),
      step: "check",
      sides: {
        A: {
          phase: "done",
          recorded: { path, secs: 252, rate: 48_000, channels: 2 },
          clips: [],
          fromFile: false,
          check: { path, review, failed: false, cuts: review.cuts, index: 1, accepted: false },
        },
      },
    });
  });

  const cuts = () => useVinyl.getState().sides.A?.check?.cuts;

  it("lists every pause with a tick; the quiet spot is only offered", async () => {
    await act(async () => {
      render(<VinylPage />);
    });
    const boxes = screen.getAllByRole("checkbox");
    expect(boxes.map((b) => (b as HTMLInputElement).checked)).toEqual([true, false, true]);
    expect(screen.getByRole("heading", { name: "Spot at 2:30.4" })).toBeInTheDocument();
    expect(screen.getByText("Cuts: 2 · tracks: 3")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("checkbox", { name: "Cut at 2:30.4" }));
    expect(cuts()).toEqual([103, 150.4, 185]);
    expect(screen.getByText("Cuts: 3 · tracks: 4")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("checkbox", { name: "Cut at 1:43.0" }));
    expect(cuts()).toEqual([150.4, 185]);
  });

  it("names applause as applause", async () => {
    const check = useVinyl.getState().sides.A?.check;
    if (!check) throw new Error("no check");
    const gaps = review.gaps.map((g) => (g.start === 184 ? { ...g, applause: true } : g));
    useVinyl.setState({
      sides: {
        A: {
          ...useVinyl.getState().sides.A!,
          check: { ...check, review: { ...review, gaps }, cuts: [103, 186], index: 2 },
        },
      },
    });
    const { container } = await act(async () => render(<VinylPage />));
    expect(screen.getAllByText("Applause 2.0 s").length).toBeGreaterThan(0);
    // the applause lies before its cut, and so does its name under the magnifier
    expect(container.querySelector(".vinyl-mark-label")).toHaveClass("before");
    expect(screen.getAllByText("Pause 2.0 s").length).toBeGreaterThan(0);
  });

  it("“cut here” and Enter switch the spot under the magnifier", async () => {
    await act(async () => {
      render(<VinylPage />);
    });
    fireEvent.click(screen.getByRole("button", { name: "Cut here" }));
    expect(cuts()).toEqual([103, 150.4, 185]);
    expect(screen.getByRole("heading", { name: "Cut 2 at 2:30.4" })).toBeInTheDocument();
    fireEvent.keyDown(screen.getByRole("slider"), { key: "Enter" });
    expect(cuts()).toEqual([103, 185]);
    expect(screen.getByRole("button", { name: "Cut here" })).toBeInTheDocument();
  });

  it("N sets a cut of one's own in the middle of the magnifier", async () => {
    await act(async () => {
      render(<VinylPage />);
    });
    // the magnifier of 44 s shows 128.4 to 172.4 s around the quiet spot
    fireEvent.keyDown(screen.getByRole("slider"), { key: "n" });
    expect(cuts()).toEqual([103, 150.4, 185]);
    fireEvent.keyDown(screen.getByRole("slider"), { key: "ArrowRight", shiftKey: true });
    expect(cuts()?.[1]).toBeCloseTo(150.5, 5);
  });
});

describe("cleaning and saving a side", () => {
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
    clicks: Array.from({ length: 100 }, (_, s) => (s >= 60 && s < 64 ? 5 : 0)),
  };
  const path = "/home/user/tmp/PsyAudio side 1.wav";

  beforeEach(async () => {
    vi.clearAllMocks();
    await act(() => i18n.changeLanguage("en"));
    useSettings.getState().load({
      temp_folder: "",
      rip: { embed_art: true, folder_jpg: true },
      ui: { panel_open: {}, tile: {}, boxes_open: {} },
    } as unknown as Settings);
    useVinyl.setState({
      ...initialVinyl(),
      step: "check",
      sides: {
        A: {
          phase: "done",
          recorded: { path, secs: 100, rate: 48_000, channels: 2 },
          clips: [],
          fromFile: false,
          check: { path, review, failed: false, cuts: [40], index: 0, accepted: false },
          ticks: null,
          save: null,
        },
      },
    });
  });

  it("taking the cuts opens the cleaning with the sample where the clicks are", async () => {
    await act(async () => {
      render(<VinylPage />);
    });
    fireEvent.click(screen.getByRole("button", { name: "Take the cuts" }));
    expect(screen.getByText("Clean", { selector: "li" })).toHaveAttribute("aria-current", "step");
    expect(screen.getByRole("radio", { name: "Medium" })).toBeChecked();
    expect(
      screen.getByRole("heading", { name: "Listening sample · 2, 0:54–1:04 (most clicks)" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Removes clicks and lowers the hiss by 12 dB.", { exact: false }));
    fireEvent.click(screen.getByRole("checkbox", { name: /Track 2/ }));
    expect(useVinyl.getState().sides.A?.ticks).toEqual([true, false]);
    fireEvent.click(screen.getByRole("radio", { name: "Off" }));
    expect(screen.getByText("The tracks are saved as recorded.", { exact: false }));
    fireEvent.click(screen.getByRole("button", { name: /Advanced/ }));
    expect(screen.getByRole("checkbox", { name: "Remove clicks" })).not.toBeChecked();
  });

  it("saving shows the tracks, then the side as saved with its folder", async () => {
    useVinyl.setState({ step: "save" });
    await act(async () => {
      render(<VinylPage />);
    });
    expect(
      screen.getByRole("checkbox", { name: "Keep the recording of the side" }),
    ).not.toBeChecked();
    expect(await screen.findByText("/home/user/Music/Album/A1 - One.flac")).toBeInTheDocument();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Save side A" }));
    });
    const on = vi.mocked(vinylSave).mock.calls[0]?.[2] as (e: SaveEvent) => void;
    act(() => on({ kind: "TrackDone", row: 0, problem: null }));
    expect(screen.getByRole("button", { name: "Cancel" })).toBeInTheDocument();
    act(() => on({ kind: "TrackDone", row: 1, problem: null }));
    act(() =>
      on({
        kind: "Finished",
        saved: 2,
        failed: 0,
        cancelled: false,
        folder: "/home/user/Music/Album",
        raw_removed: true,
        raw_kept: null,
      }),
    );
    expect(screen.getByRole("heading", { name: "Side A is saved" })).toBeInTheDocument();
    expect(screen.getAllByText("saved")).toHaveLength(2);
    expect(screen.getByRole("button", { name: "Open folder" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Record side B" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Show recording" })).toBeNull();
  });

  it("once every side is saved, the next album starts at choosing it", async () => {
    const finished = {
      kind: "Finished" as const,
      saved: 2,
      failed: 0,
      cancelled: false,
      folder: "/home/user/Music/Album",
      raw_removed: true,
      raw_kept: null,
    };
    useVinyl.setState((s) => ({
      step: "save",
      sides: {
        ...s.sides,
        B: {
          ...(s.sides.A as SideState),
          save: { rows: [], running: false, error: null, finished },
        },
      },
    }));
    await act(async () => {
      render(<VinylPage />);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Save side A" }));
    });
    const on = vi.mocked(vinylSave).mock.calls[0]?.[2] as (e: SaveEvent) => void;
    act(() => on(finished));
    expect(screen.getByText("Every side is saved.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Next album" }));
    expect(useVinyl.getState()).toMatchObject({ step: "album", album: null });
    expect(useVinyl.getState().sides.A?.recorded).toBeNull();
  });

  it("a kept recording is named after saving and shown in its folder", async () => {
    useVinyl.setState({ step: "save" });
    await act(async () => {
      render(<VinylPage />);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Save side A" }));
    });
    const on = vi.mocked(vinylSave).mock.calls[0]?.[2] as (e: SaveEvent) => void;
    const kept = "/home/user/.local/share/PsyAudio/Recordings/PsyAudio side 1.wav";
    act(() =>
      on({
        kind: "Finished",
        saved: 2,
        failed: 0,
        cancelled: false,
        folder: "/home/user/Music/Album",
        raw_removed: false,
        raw_kept: kept,
      }),
    );
    expect(screen.getByText(/Recording kept/)).toBeInTheDocument();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Show recording" }));
    });
    expect(revealFile).toHaveBeenCalledWith(kept);
  });
});
