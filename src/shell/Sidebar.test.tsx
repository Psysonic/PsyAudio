import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Settings } from "../ipc/bindings/Settings";

vi.mock("../ipc/commands", () => ({ saveSettings: vi.fn(() => Promise.resolve()) }));

import { useSettings } from "../store/settings";
import { useUi } from "../store/ui";
import { Sidebar } from "./Sidebar";

describe("Sidebar", () => {
  beforeEach(() => {
    const ui = { panel_open: {}, tile: {}, sidebar_collapsed: false, boxes_open: {} };
    useSettings.getState().load({ ui } as unknown as Settings);
    useUi.setState({ page: "convert" });
  });

  it("nav_switches_page", () => {
    render(<Sidebar />);
    fireEvent.click(screen.getByRole("button", { name: /CD-Ripper/ }));
    expect(useUi.getState().page).toBe("cd");
    expect(screen.getByRole("button", { name: /CD-Ripper/ })).toHaveAttribute(
      "aria-current",
      "page",
    );
  });

  it("vinyl_page_is_in_every_build", () => {
    render(<Sidebar />);
    fireEvent.click(screen.getByRole("button", { name: /Vinyl & cassette/ }));
    expect(useUi.getState().page).toBe("vinyl");
  });

  it("foot_shows_only_ffmpeg_not_the_version", () => {
    render(<Sidebar ffmpeg />);
    expect(screen.getByText("FFmpeg ready")).toBeInTheDocument();
    expect(screen.queryByText(__APP_VERSION__, { exact: false })).toBeNull();
  });

  it("badge_shows_file_count", () => {
    render(<Sidebar counts={{ convert: 12 }} />);
    expect(screen.getByRole("button", { name: /Convert/ })).toHaveTextContent("12");
  });
});
