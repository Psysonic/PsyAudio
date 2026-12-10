import { describe, expect, it } from "vitest";
import { describeError } from "./system";

describe("describeError", () => {
  it("names an error by its name and message", () => {
    expect(describeError(new TypeError("bad value"))).toBe("TypeError: bad value");
    expect(describeError(new DOMException("", "NotAllowedError"))).toBe("NotAllowedError");
  });

  it("turns anything else into text", () => {
    expect(describeError("plain")).toBe("plain");
    expect(describeError({ name: "MediaError" })).toBe("MediaError");
    expect(describeError(undefined)).toBe("undefined");
  });
});
