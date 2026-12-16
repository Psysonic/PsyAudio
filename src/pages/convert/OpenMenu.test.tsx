import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { open, addFiles } = vi.hoisted(() => ({ open: vi.fn(), addFiles: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open }));
vi.mock("../../ipc/files", () => ({ inputExtensions: () => Promise.resolve(["mp3"]) }));
vi.mock("./addFiles", () => ({ addFiles }));

import { OpenMenu } from "./OpenMenu";

describe("open menu", () => {
  beforeEach(() => vi.clearAllMocks());

  it("opens_a_cue_file", async () => {
    open.mockResolvedValue(["/m/a.cue"]);
    render(<OpenMenu />);
    const button = screen.getByRole("button", { name: "Open" });
    expect(button).toHaveAttribute("aria-expanded", "false");
    fireEvent.click(button);
    fireEvent.click(screen.getByRole("menuitem", { name: /CUE file/ }));
    await waitFor(() => expect(addFiles).toHaveBeenCalledWith(["/m/a.cue"]));
    expect(open.mock.calls[0]?.[0].filters[0].extensions).toEqual(["cue"]);
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("works_with_the_keyboard", () => {
    render(<OpenMenu />);
    const button = screen.getByRole("button", { name: "Open" });
    fireEvent.click(button);
    const items = screen.getAllByRole("menuitem");
    expect(items[0]).toHaveFocus();
    fireEvent.keyDown(items[0]!, { key: "ArrowUp" });
    expect(items[2]).toHaveFocus();
    fireEvent.keyDown(items[2]!, { key: "ArrowDown" });
    expect(items[0]).toHaveFocus();
    fireEvent.keyDown(items[0]!, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(button).toHaveFocus();
  });
});
