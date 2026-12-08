import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("../../ipc/cd", async (original) => ({
  ...(await original<typeof import("../../ipc/cd")>()),
  setOwnCover: vi.fn(() => Promise.resolve({ mime: "image/png", data_base64: "UE5H" })),
  removeCover: vi.fn(() => Promise.resolve()),
  pickCoverOnCov: vi.fn(),
  cancelCov: vi.fn(() => Promise.resolve()),
}));

import { open } from "@tauri-apps/plugin-dialog";
import { cancelCov, pickCoverOnCov, removeCover, setOwnCover } from "../../ipc/cd";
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

/** Opens the tile's menu and clicks `item` in it. */
async function fromMenu(tile: string, item: string) {
  fireEvent.click(screen.getByRole("button", { name: tile }));
  await act(async () => {
    fireEvent.click(screen.getByRole("menuitem", { name: item }));
  });
}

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
      ownFrom: null,
      coverRemoved: false,
    });
  });

  it("without_a_cover_the_tile_adds_one", async () => {
    vi.mocked(open).mockResolvedValue("C:/Temp/front.png");
    render(<CoverTile />);
    expect(screen.getByText("or drop it here")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remove cover" })).toBeNull();
    await fromMenu("Add cover", "Choose picture …");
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
    await fromMenu("Add cover", "Choose picture …");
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

  it("the_tile_offers_a_file_and_cov_in_a_menu", () => {
    render(<CoverTile />);
    const tile = screen.getByRole("button", { name: "Add cover" });
    expect(tile).toHaveAttribute("aria-haspopup", "menu");
    fireEvent.click(tile);
    expect(tile).toHaveAttribute("aria-expanded", "true");
    const items = screen.getAllByRole("menuitem").map((b) => b.textContent);
    expect(items).toEqual(["Choose picture …", "Choose cover on COV …"]);
    expect(screen.getByRole("separator")).toBeInTheDocument();
    expect(screen.getAllByRole("menuitem")[0]).toHaveFocus();
    fireEvent.keyDown(screen.getByRole("menu"), { key: "ArrowDown" });
    expect(screen.getAllByRole("menuitem")[1]).toHaveFocus();
    fireEvent.keyDown(screen.getByRole("menu"), { key: "ArrowDown" });
    expect(screen.getAllByRole("menuitem")[0]).toHaveFocus();
    fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(tile).toHaveFocus();
    expect(open).not.toHaveBeenCalled();
    expect(pickCoverOnCov).not.toHaveBeenCalled();
  });

  it("a_right_click_on_the_tile_opens_the_same_menu", () => {
    useCd.setState({ cover: MB });
    render(<CoverTile />);
    const shown = fireEvent.contextMenu(screen.getByRole("button", { name: "Replace cover" }), {
      clientX: 40,
      clientY: 60,
    });
    expect(shown).toBe(false); // the browser's own menu stays closed
    const menu = screen.getByRole("menu");
    expect(menu).toHaveStyle({ left: "40px", top: "60px" });
    expect(screen.getAllByRole("menuitem")).toHaveLength(2);
  });

  it("a_cover_picked_on_cov_becomes_the_cover_and_names_its_source", async () => {
    useCd.setState({ meta: { ...emptyMeta(), artist: "Band", album: "Album" } });
    let done: (v: Awaited<ReturnType<typeof pickCoverOnCov>>) => void = () => {};
    vi.mocked(pickCoverOnCov).mockReturnValue(new Promise((r) => (done = r)));
    render(<CoverTile />);
    await fromMenu("Add cover", "Choose cover on COV …");
    expect(pickCoverOnCov).toHaveBeenCalledWith("G", "Band", "Album");
    const wait = screen.getByRole("dialog", { name: "Choose cover on COV" });
    expect(wait).toHaveTextContent("The browser shows the matches for “Album” by Band.");
    expect(wait).toHaveTextContent("covers.musichoarders.xyz");
    await act(async () => {
      done({ cover: { mime: "image/jpeg", data_base64: "Q09W" }, source: "Amazon Music" });
    });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(useCd.getState().ownCover).toBe("data:image/jpeg;base64,Q09W");
    expect(screen.getByText("From COV (Amazon Music)")).toBeInTheDocument();
  });

  it("cancelling_cov_keeps_the_cover", async () => {
    useCd.setState({ cover: MB });
    let done: (v: null) => void = () => {};
    vi.mocked(pickCoverOnCov).mockReturnValue(new Promise((r) => (done = r)));
    render(<CoverTile />);
    await fromMenu("Replace cover", "Choose cover on COV …");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(cancelCov).toHaveBeenCalled();
    await act(async () => done(null));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByText("From MusicBrainz")).toBeInTheDocument();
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
      ownFrom: null,
      coverRemoved: false,
    });
    expect(afterRemove({ ownCover: null, coverRemoved: false })).toEqual({
      ownCover: null,
      ownFrom: null,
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
