import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../ipc/commands", () => ({ saveSettings: vi.fn(() => Promise.resolve()) }));
vi.mock("../ipc/update", () => ({
  findUpdate: vi.fn(),
  install: vi.fn(() => new Promise(() => {})),
  restart: vi.fn(() => Promise.resolve()),
  openReleasePage: vi.fn(() => Promise.resolve()),
}));

import type { Settings } from "../ipc/bindings/Settings";
import { findUpdate, install, type Offer, openReleasePage } from "../ipc/update";
import { useCd } from "../store/cd";
import { useRun } from "../store/run";
import { useSettings } from "../store/settings";
import { initialUpdate, useUpdate } from "../store/update";
import { UpdateDialog } from "./UpdateDialog";
import { lastCheckText, UpdatesBox } from "./UpdatesBox";

const offer = {
  version: "1.1.0",
  current: "1.0.7",
  notes:
    "## Highlights\n\n### Several drives\n\n- Rip with several drives at once\n- Own **cover**",
  update: {},
} as unknown as Offer;

beforeEach(() => {
  vi.mocked(install).mockClear();
  useUpdate.setState(initialUpdate());
  useRun.setState({ run: null });
  // one drive, shown: a rip runs on it
  useCd.setState({
    rip: null,
    drives: [{ id: "G", name: "G:", model: "Drive X" }],
    drive: "G",
    parked: {},
  });
  useSettings.getState().load({
    update: { auto_check: true, last_check: "", skipped: "", show_news: true, news_seen: "" },
    ui: { boxes_open: {} },
  } as unknown as Settings);
});

describe("update dialog", () => {
  it("stays hidden without an offer", () => {
    const { container } = render(<UpdateDialog />);
    expect(container).toBeEmptyDOMElement();
  });

  it("shows the version, what is new and the three answers", () => {
    useUpdate.setState({ offer, open: true });
    render(<UpdateDialog />);
    expect(screen.getByRole("dialog", { name: "New version available" })).toBeInTheDocument();
    expect(screen.getByText("PsyAudio 1.1.0 · you have 1.0.7")).toBeInTheDocument();
    expect(screen.getByText("Rip with several drives at once")).toBeInTheDocument();
    // the highlights of WHATS_NEW.md, as headings and lists
    expect(screen.getByRole("heading", { name: "Several drives" })).toBeInTheDocument();
    expect(screen.getByText("cover").tagName).toBe("STRONG");
    fireEvent.click(screen.getByRole("button", { name: "Full changelog on GitHub" }));
    expect(openReleasePage).toHaveBeenCalledWith("1.1.0");
    expect(screen.getByRole("button", { name: "Skip this version" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Later" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Update now" }));
    expect(install).toHaveBeenCalledTimes(1);
  });

  it("escape means later", () => {
    useUpdate.setState({ offer, open: true });
    render(<UpdateDialog />);
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    expect(useUpdate.getState().open).toBe(false);
  });

  it("during a rip the update waits", () => {
    useUpdate.setState({ offer, open: true });
    useCd.setState({ rip: { running: true, startedAt: 0, summary: null, log: [] } });
    render(<UpdateDialog />);
    fireEvent.click(screen.getByRole("button", { name: "Update when finished" }));
    expect(install).not.toHaveBeenCalled();
    expect(screen.getByRole("status")).toHaveTextContent(/as soon as the rip/);
  });

  it("the download shows step 1 with a progress bar", () => {
    useUpdate.setState({ offer, open: true, phase: "downloading", got: 20e6, total: 40e6 });
    render(<UpdateDialog />);
    expect(screen.getByText("Step 1 of 3")).toBeInTheDocument();
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "50");
    expect(screen.getByText("20 of 40 MB")).toBeInTheDocument();
  });

  it("a failure says so in words, details folded away", () => {
    useUpdate.setState({ offer, open: true, phase: "failed", error: "signature mismatch" });
    render(<UpdateDialog />);
    expect(screen.getByText(/could not be installed/)).toBeInTheDocument();
    expect(screen.queryByText("signature mismatch")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Details" }));
    expect(screen.getByText("signature mismatch")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Try again" })).toBeInTheDocument();
  });
});

describe("updates box", () => {
  it("switches the start check and looks on request", () => {
    vi.mocked(findUpdate).mockResolvedValue(null);
    render(<UpdatesBox />);
    const box = screen.getByRole("checkbox", { name: /Look for new versions/ });
    expect(box).toBeChecked();
    fireEvent.click(box);
    expect(useSettings.getState().settings?.update.auto_check).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Check now" }));
    expect(findUpdate).toHaveBeenCalled();
  });

  it("with a new version found, offers it", () => {
    useUpdate.setState({ offer });
    render(<UpdatesBox />);
    expect(screen.getByRole("status")).toHaveTextContent("PsyAudio 1.1.0 is available");
    fireEvent.click(screen.getByRole("button", { name: "Update now" }));
    expect(useUpdate.getState().open).toBe(true);
  });

  it("names the installed version", () => {
    render(<UpdatesBox />);
    expect(screen.getByText(`Version ${__APP_VERSION__}`)).toBeInTheDocument();
  });

  it("the suite motto stands above the version", () => {
    render(<UpdatesBox />);
    const motto = screen.getByText("Unleash Your Music");
    const version = screen.getByText(`Version ${__APP_VERSION__}`);
    expect(motto.compareDocumentPosition(version) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("the last look is a date in the reader's language", () => {
    expect(lastCheckText("", "en")).toBe("");
    expect(lastCheckText("2026-12-06", "en")).toBe("Dec 6, 2026");
    expect(lastCheckText("2026-12-06", "de")).toBe("06.12.2026");
  });
});
