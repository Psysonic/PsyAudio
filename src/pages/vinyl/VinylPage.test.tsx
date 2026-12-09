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
}));

import { i18n } from "../../i18n";
import type { Settings } from "../../ipc/bindings/Settings";
import { type Album, vinylSearchAlbum, vinylStart } from "../../ipc/vinyl";
import { useSettings } from "../../store/settings";
import { initialVinyl, setSide, useVinyl } from "../../store/vinyl";
import { sideHeading } from "./AlbumSearch";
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
    expect(screen.getByText("Choose album", { selector: "li" })).toHaveClass("done");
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
