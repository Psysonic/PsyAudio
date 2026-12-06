import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../ipc/commands", () => ({ saveSettings: vi.fn(() => Promise.resolve()) }));
vi.mock("../ipc/cd", () => ({
  verifyDiscogsToken: vi.fn(),
  openDiscogsTokens: vi.fn(() => Promise.resolve()),
}));

import type { Settings } from "../ipc/bindings/Settings";
import { openDiscogsTokens, verifyDiscogsToken } from "../ipc/cd";
import { useSettings } from "../store/settings";
import { SourceOrder, SourcesBox } from "./SourcesBox";

function load(sources: Partial<Settings["sources"]> = {}) {
  useSettings.getState().load({
    sources: { order: [], off: [], discogs_token: "", gnudb_email: "", ...sources },
    ui: { boxes_open: {} },
  } as unknown as Settings);
}
const sources = () => useSettings.getState().settings!.sources;
const rows = () => screen.getAllByRole("listitem").map((li) => li.querySelector("b")?.textContent);

beforeEach(() => {
  vi.mocked(verifyDiscogsToken).mockReset();
  load();
});

describe("the order of the sources", () => {
  it("arrow buttons and Alt+arrow keys move a source", () => {
    render(<SourceOrder />);
    expect(rows()).toEqual(["MusicBrainz", "gnudb", "Discogs"]);
    fireEvent.click(screen.getByRole("button", { name: "Move Discogs up" }));
    expect(sources().order).toEqual(["MusicBrainz", "Discogs", "gnudb"]);
    fireEvent.keyDown(screen.getByRole("checkbox", { name: /MusicBrainz/ }), {
      key: "ArrowDown",
      altKey: true,
    });
    expect(sources().order).toEqual(["Discogs", "MusicBrainz", "gnudb"]);
    expect(screen.getByRole("button", { name: "Move Discogs up" })).toBeDisabled();
  });

  it("the check takes a source out; one without what it needs says so", () => {
    render(<SourceOrder />);
    fireEvent.click(screen.getByRole("checkbox", { name: /MusicBrainz/ }));
    expect(sources().off).toEqual(["MusicBrainz"]);
    expect(screen.getAllByText(/Not set up yet: it is left out\./)).toHaveLength(2);
  });
});

describe("settings: sources for track info", () => {
  it("a token that works shows the account", async () => {
    vi.mocked(verifyDiscogsToken).mockResolvedValue("someone");
    render(<SourcesBox />);
    fireEvent.change(screen.getByLabelText("Discogs token"), { target: { value: " abc " } });
    expect(sources().discogs_token).toBe("abc");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Check" }));
    });
    expect(verifyDiscogsToken).toHaveBeenCalledWith("abc");
    expect(screen.getByText("Works: signed in as someone")).toBeInTheDocument();
  });

  it("a token Discogs refuses says why; the page for tokens opens", async () => {
    vi.mocked(verifyDiscogsToken).mockRejectedValue("Discogs does not accept the token.");
    load({ discogs_token: "bad" });
    render(<SourcesBox />);
    fireEvent.click(screen.getByRole("button", { name: "Get a token" }));
    expect(openDiscogsTokens).toHaveBeenCalled();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Check" }));
    });
    expect(screen.getByText("Discogs does not accept the token.")).toBeInTheDocument();
  });

  it("the e-mail address for gnudb, checked as it is typed", () => {
    render(<SourcesBox />);
    const field = screen.getByLabelText("E-mail address for gnudb");
    expect(screen.getByText(/Without an address gnudb is left out/)).toBeInTheDocument();
    fireEvent.change(field, { target: { value: "someone@" } });
    expect(field).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByText("This does not look like an e-mail address yet.")).toBeInTheDocument();
    fireEvent.change(field, { target: { value: "someone@example.org" } });
    expect(field).toHaveAttribute("aria-invalid", "false");
    expect(sources().gnudb_email).toBe("someone@example.org");
  });
});
