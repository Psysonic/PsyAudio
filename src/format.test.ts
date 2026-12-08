import { describe, expect, it } from "vitest";
import { encodingSpeed, fmtDb, longDuration } from "./format";

const t = (key: string, values?: Record<string, string>) =>
  key.replace(/\{(\w+)\}/g, (_, k: string) => values?.[k] ?? "");

describe("durations in words (as timefmt.rs)", () => {
  it("duration_and_speed_wording", () => {
    expect(longDuration(0, true, t)).toBe("0 seconds");
    expect(longDuration(1, true, t)).toBe("1 second");
    expect(longDuration(75, false, t)).toBe("1 minute 15 seconds");
    expect(longDuration(5 * 60 + 9, false, t)).toBe("5 minutes");
    expect(longDuration(5 * 60 + 9, true, t)).toBe("5 minutes 9 seconds");
    expect(longDuration(90_000, true, t)).toBe("1 day 1 hour");
    expect(encodingSpeed(300, 100, t, "en")).toBe("3.0× encoding speed");
    expect(encodingSpeed(300, 100, t, "de")).toBe("3,0× encoding speed");
    expect(encodingSpeed(300, 40, t, "de")).toBe("8× encoding speed");
  });
});

describe("levels", () => {
  it("a level has one decimal, the reader's decimal mark and a real minus sign", () => {
    expect(fmtDb(-5.84, "de")).toBe("−5,8");
    expect(fmtDb(-12, "en")).toBe("−12.0");
    expect(fmtDb(-0.01, "en")).toBe("0.0");
    expect(fmtDb(-120, "de")).toBe("−∞");
  });
});
