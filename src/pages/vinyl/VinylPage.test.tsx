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
}));

import { i18n } from "../../i18n";
import type { Settings } from "../../ipc/bindings/Settings";
import { vinylStart } from "../../ipc/vinyl";
import { useSettings } from "../../store/settings";
import { initialVinyl, setSide, useVinyl } from "../../store/vinyl";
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
    useVinyl.setState(initialVinyl());
  });

  it("opening the page lists the inputs and starts the test run", async () => {
    await act(async () => {
      render(<VinylPage />);
    });
    expect(vinylStart).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("heading", { name: "Set the level" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "USB Audio CODEC (default)" })).toBeInTheDocument();
    expect(screen.getByText("Record", { selector: "li" })).toHaveAttribute("aria-current", "step");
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
