import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../ipc/commands", () => ({ saveSettings: vi.fn(() => Promise.resolve()) }));
vi.mock("../../ipc/cd", async (original) => ({
  ...(await original<typeof import("../../ipc/cd")>()),
  lookupDisc: vi.fn(() => Promise.resolve()),
  searchDiscogs: vi.fn(),
  chooseRelease: vi.fn(() => Promise.resolve(null)),
  openDiscogsRelease: vi.fn(() => Promise.resolve()),
}));

import type { Settings } from "../../ipc/bindings/Settings";
import {
  chooseRelease,
  type DiscMetaView,
  type DiscogsHit,
  lookupDisc,
  openDiscogsRelease,
  searchDiscogs,
} from "../../ipc/cd";
import { emptyMeta, useCd } from "../../store/cd";
import { useSettings } from "../../store/settings";
import { useUi } from "../../store/ui";
import { lookupHandler, nextDisc, sameRelease } from "./cdFlow";
import { DiscHeader } from "./DiscHeader";

const G = { id: "G", name: "G:", model: "Drive X" };

function release(source: string, album: string): DiscMetaView {
  return {
    source,
    album,
    artist: "Band",
    year: "2001",
    genre: "",
    disc: 1,
    disc_total: 1,
    label: "",
    release_id: null,
    tracks: [{ title: "One", artist: "Band", isrc: "" }],
  };
}

function hit(
  album: string,
  tracks: [string, number | null][],
  meta: DiscMetaView | null,
  fits = meta !== null,
): DiscogsHit {
  return {
    url: `https://www.discogs.com/release/${album.length}`,
    artist: "Band",
    album,
    year: "2001",
    country: "Germany",
    format: "CD",
    label: "Label",
    catalog: "LBL 1",
    tracks: tracks.map(([title, seconds]) => ({ title, seconds })),
    meta,
    fits,
  };
}

function load(sources: Partial<Settings["sources"]> = {}) {
  useSettings.getState().load({
    rip: { ctdb: false, drives: [] },
    sources: { order: [], off: [], discogs_token: "", gnudb_email: "", ...sources },
    ui: { boxes_open: {} },
  } as unknown as Settings);
}

beforeEach(() => {
  vi.mocked(lookupDisc).mockClear();
  vi.mocked(searchDiscogs).mockReset();
  load();
  useCd.setState({
    drives: [G],
    drive: "G",
    parked: {},
    disc: {
      tracks: [{ number: 1, seconds: 180 }],
      total_seconds: 180,
      musicbrainz_id: "x",
      freedb_id: "y",
    },
    meta: emptyMeta(),
    candidates: [],
    lookup: "idle",
    lookupError: null,
    ctdb: { state: "idle", total: 0, url: null, reason: null },
  });
});

describe("track info from several sources", () => {
  it("the matches name their source", () => {
    lookupHandler("G", nextDisc("G"))({ kind: "Candidates", list: [release("gnudb", "Album")] });
    render(<DiscHeader />);
    expect(screen.getByText("gnudb: 1 match")).toBeInTheDocument();
    expect(useCd.getState().meta.album).toBe("Album");
  });

  it("nothing reachable says so, with the reasons on the chip", () => {
    lookupHandler(
      "G",
      nextDisc("G"),
    )({ kind: "Failed", source: "tracks", reason: "gnudb not reachable" });
    render(<DiscHeader />);
    expect(screen.getByText("Track info not reachable").closest(".chip")).toHaveAttribute(
      "title",
      "gnudb not reachable",
    );
  });

  it("the source field asks the chosen source first and keeps it", async () => {
    load({ gnudb_email: "someone@example.org" });
    render(<DiscHeader />);
    const field = screen.getByRole("combobox", { name: "Ask first" });
    expect(screen.getByRole("option", { name: "Discogs (set up in Settings)" })).toBeDisabled();
    await act(async () => {
      fireEvent.change(field, { target: { value: "gnudb" } });
    });
    expect(useSettings.getState().settings!.sources.order).toEqual([
      "gnudb",
      "MusicBrainz",
      "Discogs",
    ]);
    expect(vi.mocked(lookupDisc).mock.calls[0]?.[3].order[0]).toBe("gnudb");
  });

  it("Search Discogs by hand lists the releases; the chosen one's tracks stand beside the disc's", async () => {
    const { unmount } = render(<DiscHeader />);
    expect(screen.queryByRole("button", { name: "Search Discogs …" })).toBeNull();
    unmount();
    load({ discogs_token: "token" });
    useCd.setState({ meta: { ...emptyMeta(), artist: "Band", album: "Album" } });
    const fits = hit("Album (Remaster)", [["One", 181]], release("Discogs", "Album (Remaster)"));
    const deluxe = {
      ...release("Discogs", "Album (Deluxe)"),
      tracks: [
        { title: "One", artist: "Band", isrc: "" },
        { title: "Two", artist: "Band", isrc: "" },
      ],
    };
    const other = hit(
      "Album (Deluxe)",
      [
        ["One", 181],
        ["Two", null],
      ],
      deluxe,
      false,
    );
    vi.mocked(searchDiscogs).mockResolvedValue({ disc: [180], hits: [fits, other] });
    render(<DiscHeader />);
    fireEvent.click(screen.getByRole("button", { name: "Search Discogs …" }));
    expect(within(screen.getByRole("dialog")).getByLabelText("Artist")).toHaveValue("Band");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Search" }));
    });
    expect(searchDiscogs).toHaveBeenCalledWith("G", "Band", "Album", "", "token");
    const dialog = screen.getByRole("dialog", { name: "Discogs results" });
    expect(
      within(dialog).getByText("Band · Album · Matches: 2 · Tracks on this disc: 1"),
    ).toBeInTheDocument();
    const [first, second] = within(dialog).getAllByRole("option");
    expect(first).toHaveAttribute("aria-selected", "true");
    expect(within(dialog).getByLabelText("Length fits")).toBeInTheDocument();
    expect(within(dialog).getByText("3:01")).toBeInTheDocument();

    // another edition: listed and marked, its tracks shown, and it can be taken all the same
    fireEvent.click(second);
    expect(within(dialog).getByRole("status")).toHaveTextContent(
      "This release has 2 tracks, the disc has 1. It is probably another edition. " +
        "“Use this release” takes its titles in order; check them in the track list.",
    );
    expect(within(dialog).getByRole("button", { name: "Use this release" })).toBeEnabled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Open on Discogs" }));
    expect(openDiscogsRelease).toHaveBeenCalledWith(other.url);

    fireEvent.click(first);
    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: "Use this release" }));
    });
    expect(useCd.getState().meta.album).toBe("Album (Remaster)");
    expect(useCd.getState().candidates).toHaveLength(1);
    expect(chooseRelease).toHaveBeenCalledWith("G", null);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByText("Discogs: 1 match")).toBeInTheDocument();
  });

  it("another edition with one track more is taken in order and joins the matches", async () => {
    load({ discogs_token: "token" });
    useCd.setState({ meta: { ...emptyMeta(), artist: "Band", album: "Album" } });
    const tape = {
      ...release("Discogs", "Album"),
      format: "Cassette",
      tracks: [
        { title: "One", artist: "Band", isrc: "" },
        { title: "Two", artist: "Band", isrc: "" },
      ],
    };
    vi.mocked(searchDiscogs).mockResolvedValue({
      disc: [180],
      hits: [
        hit(
          "Album",
          [
            ["One", null],
            ["Two", null],
          ],
          tape,
          false,
        ),
      ],
    });
    render(<DiscHeader />);
    fireEvent.click(screen.getByRole("button", { name: "Search Discogs …" }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Search" }));
    });
    await act(async () => {
      fireEvent.keyDown(
        within(screen.getByRole("dialog", { name: "Discogs results" })).getByRole("option"),
        { key: "Enter" },
      );
    });
    expect(screen.queryByRole("dialog")).toBeNull();
    // the disc has one track: it gets the first title of the release
    expect(useCd.getState().meta.tracks.map((t) => t.title)).toEqual(["One"]);
    expect(useCd.getState().candidates).toEqual([tape]);
  });

  it("Search Discogs by a pasted address; a double click takes it, vinyl says so", async () => {
    load({ discogs_token: "token" });
    useCd.setState({ meta: { ...emptyMeta(), artist: "Various", album: "Jazz Christmas" } });
    const vinyl = { ...release("Discogs", "The Best Of"), format: "Vinyl" };
    vi.mocked(searchDiscogs).mockResolvedValue({
      disc: [180],
      hits: [
        hit("Jazz Christmas", [["One", 180]], release("Discogs", "Jazz Christmas")),
        hit("The Best Of", [["One", 180]], vinyl),
      ],
    });
    render(<DiscHeader />);
    fireEvent.click(screen.getByRole("button", { name: "Search Discogs …" }));
    const field = within(screen.getByRole("dialog")).getByLabelText("Discogs address or number");
    expect(field).toHaveAccessibleDescription(
      "A release or master page from discogs.com. The address wins over the name.",
    );
    const address = "https://www.discogs.com/release/1-Band-Album";
    fireEvent.change(field, { target: { value: address } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Search" }));
    });
    expect(searchDiscogs).toHaveBeenCalledWith("G", "Various", "Jazz Christmas", address, "token");
    await act(async () => {
      fireEvent.doubleClick(screen.getAllByRole("option")[0]);
    });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(
      screen.getByRole("option", { name: "Band – The Best Of (2001) · Vinyl" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("option", { name: "Band – Jazz Christmas (2001)" }),
    ).toBeInTheDocument();
  });

  it("a failed or empty Discogs search says why in the window, which stays open", async () => {
    load({ discogs_token: "token" });
    useCd.setState({ meta: { ...emptyMeta(), artist: "Band", album: "Album" } });
    vi.mocked(searchDiscogs).mockRejectedValue("Discogs does not know this address");
    render(<DiscHeader />);
    fireEvent.click(screen.getByRole("button", { name: "Search Discogs …" }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Search" }));
    });
    expect(screen.getByRole("alert")).toHaveTextContent("Discogs does not know this address");
    expect(screen.getByRole("dialog", { name: "Search Discogs" })).toBeInTheDocument();
    expect(useCd.getState().lookup).toBe("idle");

    vi.mocked(searchDiscogs).mockResolvedValue({ disc: [180], hits: [] });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Search" }));
    });
    expect(screen.getByRole("alert")).toHaveTextContent("Nothing found on Discogs.");

    // Back from the results leads to the search as it was
    vi.mocked(searchDiscogs).mockResolvedValue({
      disc: [180],
      hits: [hit("Album", [["One", 180]], null)],
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Search" }));
    });
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(within(screen.getByRole("dialog")).getByLabelText("Album")).toHaveValue("Album");
  });

  it("a source left out for lack of an address or token says so and leads to the settings", () => {
    // gnudb and Discogs are on by default, but neither has what it needs
    lookupHandler("G", nextDisc("G"))({ kind: "Candidates", list: [] });
    render(<DiscHeader />);
    expect(screen.getByText("No track info found")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Discogs left out: no token/ })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /gnudb left out: no e-mail address/ }));
    expect(useUi.getState().page).toBe("settings");
    expect(useSettings.getState().settings!.ui.boxes_open.sources).toBe(true);
  });

  it("no such hint once a source found the disc, nor before the lookup", () => {
    const { unmount } = render(<DiscHeader />);
    expect(screen.queryByText(/left out/)).toBeNull();
    unmount();
    lookupHandler(
      "G",
      nextDisc("G"),
    )({ kind: "Candidates", list: [release("MusicBrainz", "Album")] });
    render(<DiscHeader />);
    expect(screen.queryByText(/left out/)).toBeNull();
  });

  it("a match without an id is told apart by source, names and disc", () => {
    const a = release("gnudb", "Album");
    expect(sameRelease(a, { ...a })).toBe(true);
    expect(sameRelease(a, { ...a, album: "Other" })).toBe(false);
    expect(sameRelease({ ...a, release_id: "r1" }, { ...a, release_id: "r2" })).toBe(false);
  });
});
