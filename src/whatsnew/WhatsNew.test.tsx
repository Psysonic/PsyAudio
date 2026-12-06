import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../ipc/commands", () => ({ saveSettings: vi.fn(() => Promise.resolve()) }));
vi.mock("../ipc/update", () => ({
  openReleasePage: vi.fn(() => Promise.resolve()),
  fetchHighlights: vi.fn(() => Promise.resolve(null)),
}));
vi.mock("../../WHATS_NEW.md?raw", () => ({
  default:
    "# What's New\n\n## [9.1.0] - 2026-12-12\n\n## Highlights\n\n### Several drives\n\n- One tab per drive\n",
}));
vi.mock("../../CHANGELOG.md?raw", () => ({
  default:
    "# Changelog\n\n## [9.1.0] - 2026-12-12\n\n### Added\n\n- Rip with several drives (reported on Discord).\n",
}));

import type { Settings } from "../ipc/bindings/Settings";
import { fetchHighlights, openReleasePage } from "../ipc/update";
import { useSettings } from "../store/settings";
import { useUi } from "../store/ui";
import { NewsHint } from "./NewsHint";
import { firstStart, newsDue, resolveHighlights } from "./news";
import { WhatsNewPage } from "./WhatsNewPage";

const NEW = "9.1.0";

function load(update: Partial<Settings["update"]> = {}) {
  useSettings.getState().load({
    update: {
      auto_check: true,
      last_check: "",
      skipped: "",
      show_news: true,
      news_seen: "",
      ...update,
    },
  } as unknown as Settings);
}

const seen = () => useSettings.getState().settings?.update.news_seen;

beforeEach(() => {
  load();
  useUi.setState({ page: "cd", previous: "cd" });
});

describe("when the sidebar points to what is new", () => {
  it("after an update, once, while switched on", () => {
    const u = useSettings.getState().settings!.update;
    expect(newsDue(u, NEW, true)).toBe(true);
    expect(newsDue({ ...u, news_seen: NEW }, NEW, true)).toBe(false);
    expect(newsDue({ ...u, show_news: false }, NEW, true)).toBe(false);
    // nothing written for this version: no hint
    expect(newsDue(u, NEW, false)).toBe(false);
  });

  it("a fresh install has seen everything; an update has not", () => {
    firstStart(true, NEW);
    expect(seen()).toBe("");
    firstStart(false, NEW);
    expect(seen()).toBe(NEW);
  });
});

describe("the hint in the sidebar", () => {
  it("opens the page and goes away", () => {
    render(<NewsHint collapsed={false} version={NEW} />);
    fireEvent.click(screen.getByRole("button", { name: /New in PsyAudio/ }));
    expect(useUi.getState().page).toBe("whatsnew");
    expect(seen()).toBe(NEW);
  });

  it("× hides it until the next version", () => {
    const { container } = render(<NewsHint collapsed={false} version={NEW} />);
    fireEvent.click(screen.getByRole("button", { name: "Hide the hint" }));
    expect(seen()).toBe(NEW);
    expect(container).toBeEmptyDOMElement();
    expect(useUi.getState().page).toBe("cd");
  });

  it("collapsed, only the sparkle with its name", () => {
    render(<NewsHint collapsed version={NEW} />);
    expect(screen.getByRole("button", { name: "New in PsyAudio 9.1.0" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Hide the hint" })).toBeNull();
  });

  it("not for a version without highlights, nor when switched off", () => {
    const { container, rerender } = render(<NewsHint collapsed={false} version="9.2.0" />);
    expect(container).toBeEmptyDOMElement();
    load({ show_news: false });
    rerender(<NewsHint collapsed={false} version={NEW} />);
    expect(container).toBeEmptyDOMElement();
  });
});

describe("where the highlights come from", () => {
  it("the release's whats-new.md first, with the built-in date", async () => {
    const fetch = vi.fn(() => Promise.resolve("## Highlights\n\n- From the release\n"));
    const s = await resolveHighlights(NEW, { dev: false, fetch });
    expect(fetch).toHaveBeenCalledWith(NEW);
    expect(s).toEqual({ date: "2026-12-12", body: "## Highlights\n\n- From the release" });
  });

  it("without it (offline, no asset), the text built into the app", async () => {
    const s = await resolveHighlights(NEW, { dev: false, fetch: () => Promise.resolve(null) });
    expect(s?.body).toContain("One tab per drive");
    const empty = await resolveHighlights(NEW, { dev: false, fetch: () => Promise.resolve("  ") });
    expect(empty?.body).toContain("One tab per drive");
  });

  it("a development build reads only its working copy", async () => {
    const fetch = vi.fn(() => Promise.resolve("remote"));
    expect((await resolveHighlights(NEW, { dev: true, fetch }))?.body).toContain(
      "One tab per drive",
    );
    expect(fetch).not.toHaveBeenCalled();
  });
});

describe("the page", () => {
  it("shows the highlights, then the changelog", () => {
    render(<WhatsNewPage version={NEW} />);
    expect(screen.getByRole("heading", { level: 1, name: "What's new" })).toHaveFocus();
    expect(screen.getByText("Version 9.1.0 · 2026-12-12")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Several drives" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("tab", { name: "Changelog" }));
    expect(screen.getByRole("tab", { name: "Changelog" })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByText("Rip with several drives (reported on Discord).")).toBeInTheDocument();
  });

  it("the tabs follow the arrow keys", () => {
    render(<WhatsNewPage version={NEW} />);
    fireEvent.keyDown(screen.getByRole("tab", { name: "Highlights" }), { key: "ArrowRight" });
    expect(screen.getByRole("tab", { name: "Changelog" })).toHaveFocus();
    fireEvent.keyDown(screen.getByRole("tab", { name: "Changelog" }), { key: "Home" });
    expect(screen.getByRole("tab", { name: "Highlights" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
  });

  it("closes back to the page before, also with Escape", () => {
    useUi.getState().setPage("whatsnew");
    render(<WhatsNewPage version={NEW} />);
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(useUi.getState().page).toBe("cd");
    useUi.getState().setPage("whatsnew");
    fireEvent.keyDown(screen.getByRole("tabpanel"), { key: "Escape" });
    expect(useUi.getState().page).toBe("cd");
  });

  it("Escape belongs to a dialog above the page", () => {
    useUi.getState().setPage("whatsnew");
    render(
      <>
        <WhatsNewPage version={NEW} />
        <div role="dialog" aria-modal="true" />
      </>,
    );
    fireEvent.keyDown(screen.getByRole("tabpanel"), { key: "Escape" });
    expect(useUi.getState().page).toBe("whatsnew");
  });

  it("the highlights of the release replace the built-in ones; the changelog stays built in", async () => {
    // a shipped build (vitest itself runs as a development build)
    vi.stubEnv("DEV", false);
    vi.mocked(fetchHighlights).mockResolvedValueOnce("## Highlights\n\n- Written for the release");
    render(<WhatsNewPage version={NEW} />);
    // the built-in text first, then the release's
    expect(screen.getByText("One tab per drive")).toBeInTheDocument();
    expect(await screen.findByText("Written for the release")).toBeInTheDocument();
    expect(screen.queryByText("One tab per drive")).toBeNull();
    fireEvent.click(screen.getByRole("tab", { name: "Changelog" }));
    expect(screen.getByText("Rip with several drives (reported on Discord).")).toBeInTheDocument();
    vi.unstubAllEnvs();
  });

  it("links to the release on GitHub; says so when nothing is written down", () => {
    render(<WhatsNewPage version="9.2.0" />);
    expect(screen.getByText("Nothing written down for this version.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "On GitHub" }));
    expect(openReleasePage).toHaveBeenCalledWith("9.2.0");
  });
});
