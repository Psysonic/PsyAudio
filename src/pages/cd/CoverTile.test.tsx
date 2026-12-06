import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("../../ipc/cd", async (original) => ({
  ...(await original<typeof import("../../ipc/cd")>()),
  setOwnCover: vi.fn(() => Promise.resolve({ mime: "image/png", data_base64: "UE5H" })),
  removeCover: vi.fn(() => Promise.resolve()),
}));

import { open } from "@tauri-apps/plugin-dialog";
import { removeCover, setOwnCover } from "../../ipc/cd";
import { afterRemove, emptyMeta, shownCover, useCd } from "../../store/cd";
import { useUi } from "../../store/ui";
import { CoverTile } from "./CoverTile";
import { coverDrop, isCoverPath, lookupHandler, nextDisc } from "./cdFlow";

const disc = {
  tracks: [{ number: 1, seconds: 180 }],
  total_seconds: 180,
  musicbrainz_id: "x",
  freedb_id: "y",
};
const MB = "data:image/jpeg;base64,TUI=";

describe("cover tile", () => {
  beforeEach(() => {
    vi.mocked(open).mockReset();
    vi.mocked(setOwnCover).mockClear();
    vi.mocked(removeCover).mockClear();
    useUi.setState({ dragging: false });
    useCd.setState({
      drive: "G",
      disc,
      meta: emptyMeta(),
      cover: null,
      ownCover: null,
      coverRemoved: false,
    });
  });

  it("without_a_cover_the_tile_adds_one", async () => {
    vi.mocked(open).mockResolvedValue("C:/Temp/front.png");
    render(<CoverTile />);
    expect(screen.getByText("or drop it here")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remove cover" })).toBeNull();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Add cover" }));
    });
    expect(open).toHaveBeenCalledWith(
      expect.objectContaining({
        filters: [expect.objectContaining({ extensions: ["jpg", "jpeg", "jfif", "png"] })],
      }),
    );
    expect(setOwnCover).toHaveBeenCalledWith("G", "C:/Temp/front.png");
    expect(useCd.getState().ownCover).toBe("data:image/png;base64,UE5H");
    expect(screen.getByRole("button", { name: "Replace cover" })).toBeInTheDocument();
    expect(screen.getByText("Own picture")).toBeInTheDocument();
  });

  it("a_cancelled_dialog_changes_nothing", async () => {
    vi.mocked(open).mockResolvedValue(null);
    render(<CoverTile />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Add cover" }));
    });
    expect(setOwnCover).not.toHaveBeenCalled();
    expect(useCd.getState().ownCover).toBeNull();
  });

  it("a_musicbrainz_cover_is_replaceable_and_removable", async () => {
    useCd.setState({ cover: MB });
    render(<CoverTile />);
    expect(screen.getByRole("button", { name: "Replace cover" })).toBeInTheDocument();
    expect(screen.getByText("From MusicBrainz")).toBeInTheDocument();
    // the hint on hover/focus is part of the tile, not a second name for the screen reader
    expect(screen.getByText("Replace")).toHaveAttribute("aria-hidden", "true");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove cover" }));
    });
    expect(removeCover).toHaveBeenCalledWith("G");
    expect(screen.getByRole("button", { name: "Add cover" })).toBeInTheDocument();
  });

  it("dragging_shows_where_to_drop", () => {
    useUi.setState({ dragging: true });
    render(<CoverTile />);
    expect(screen.getByText("Drop the picture to use it")).toBeInTheDocument();
  });
});

describe("cover choice", () => {
  beforeEach(() => {
    useCd.setState({ drive: "G", disc, cover: null, ownCover: null, coverRemoved: false });
  });

  it("an_own_picture_wins_over_musicbrainz", () => {
    expect(shownCover({ cover: MB, ownCover: null, coverRemoved: false })).toEqual({
      src: MB,
      source: "musicbrainz",
    });
    expect(shownCover({ cover: MB, ownCover: "own", coverRemoved: false })).toEqual({
      src: "own",
      source: "own",
    });
    expect(shownCover({ cover: MB, ownCover: null, coverRemoved: true })).toBeNull();
    expect(shownCover({ cover: null, ownCover: null, coverRemoved: false })).toBeNull();
  });

  it("removing_steps_back_like_the_backend", () => {
    expect(afterRemove({ ownCover: "own", coverRemoved: false })).toEqual({
      ownCover: null,
      coverRemoved: false,
    });
    expect(afterRemove({ ownCover: null, coverRemoved: false })).toEqual({
      ownCover: null,
      coverRemoved: true,
    });
  });

  it("a_late_musicbrainz_cover_does_not_replace_the_own_one", () => {
    useCd.setState({ ownCover: "own" });
    lookupHandler("G", nextDisc("G"))({ kind: "Cover", mime: "image/jpeg", data_base64: "TUI=" });
    expect(shownCover(useCd.getState())?.source).toBe("own");
  });

  it("only_a_single_picture_dropped_on_a_disc_becomes_the_cover", () => {
    expect(isCoverPath("C:/a/Front.JPG")).toBe(true);
    expect(isCoverPath("/a/b.png")).toBe(true);
    expect(isCoverPath("/a/b.flac")).toBe(false);
    expect(isCoverPath("/a/png")).toBe(false);
    expect(coverDrop(["/a/front.jpg"])).toBe("/a/front.jpg");
    expect(coverDrop(["/a/song.flac"])).toBeNull();
    expect(coverDrop(["/a/front.jpg", "/a/back.jpg"])).toBeNull();
    useCd.setState({ disc: null });
    expect(coverDrop(["/a/front.jpg"])).toBeNull();
  });
});
