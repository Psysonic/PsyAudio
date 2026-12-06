import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../ipc/commands", () => ({ saveSettings: vi.fn(() => Promise.resolve()) }));
vi.mock("../../ipc/cd", async (original) => ({
  ...(await original<typeof import("../../ipc/cd")>()),
  lookupDisc: vi.fn(() => Promise.resolve()),
  searchDiscogs: vi.fn(),
}));

import type { Settings } from "../../ipc/bindings/Settings";
import { type DiscMetaView, lookupDisc, searchDiscogs } from "../../ipc/cd";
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

  it("Search Discogs by hand, with a token only", async () => {
    const { unmount } = render(<DiscHeader />);
    expect(screen.queryByRole("button", { name: "Search Discogs …" })).toBeNull();
    unmount();
    load({ discogs_token: "token" });
    useCd.setState({ meta: { ...emptyMeta(), artist: "Band", album: "Album" } });
    vi.mocked(searchDiscogs).mockResolvedValue([release("Discogs", "Album (Remaster)")]);
    render(<DiscHeader />);
    fireEvent.click(screen.getByRole("button", { name: "Search Discogs …" }));
    expect(within(screen.getByRole("dialog")).getByLabelText("Artist")).toHaveValue("Band");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Search" }));
    });
    expect(searchDiscogs).toHaveBeenCalledWith("G", "Band", "Album", "", "token");
    expect(useCd.getState().meta.album).toBe("Album (Remaster)");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByText("Discogs: 1 match")).toBeInTheDocument();
  });

  it("Search Discogs by a pasted address; vinyl and cassette matches say so", async () => {
    load({ discogs_token: "token" });
    useCd.setState({ meta: { ...emptyMeta(), artist: "Various", album: "Jazz Christmas" } });
    const vinyl = { ...release("Discogs", "The Best Of"), format: "Vinyl" };
    vi.mocked(searchDiscogs).mockResolvedValue([release("Discogs", "Jazz Christmas"), vinyl]);
    render(<DiscHeader />);
    fireEvent.click(screen.getByRole("button", { name: "Search Discogs …" }));
    const dialog = screen.getByRole("dialog");
    const field = within(dialog).getByLabelText("Discogs address or number");
    expect(field).toHaveAccessibleDescription(
      "A release or master page from discogs.com. The address wins over the name.",
    );
    const address = "https://www.discogs.com/release/1-Band-Album";
    fireEvent.change(field, { target: { value: address } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Search" }));
    });
    expect(searchDiscogs).toHaveBeenCalledWith("G", "Various", "Jazz Christmas", address, "token");
    expect(
      screen.getByRole("option", { name: "Band – The Best Of (2001) · Vinyl" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("option", { name: "Band – Jazz Christmas (2001)" }),
    ).toBeInTheDocument();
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
