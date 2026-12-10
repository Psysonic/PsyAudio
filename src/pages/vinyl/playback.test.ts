import { beforeEach, describe, expect, it, vi } from "vitest";
import { logProblem } from "../../ipc/system";
import { useUi } from "../../store/ui";

vi.mock("../../ipc/system", async (orig) => ({
  ...(await orig<typeof import("../../ipc/system")>()),
  logProblem: vi.fn(),
}));

import { startPlaying } from "./playback";

describe("playback", () => {
  beforeEach(() => {
    vi.spyOn(console, "error").mockImplementation(() => {});
  });

  it("a sound that cannot be played is said, not left silent", async () => {
    const notify = vi.fn();
    useUi.setState({ notify });
    const failed = new DOMException("The element has no supported sources.", "NotSupportedError");
    const audio = { play: () => Promise.reject(failed), error: { code: 4, message: "no decoder" } };
    expect(await startPlaying(audio as unknown as HTMLAudioElement)).toBe(false);
    expect(logProblem).toHaveBeenCalledWith(
      "playback failed: NotSupportedError: The element has no supported sources. (media error 4: no decoder)",
    );
    expect(notify).toHaveBeenCalledWith(
      "The sound cannot be played: the system's media playback is missing or switched off.",
    );
  });

  it("a sound that plays says nothing", async () => {
    const notify = vi.fn();
    useUi.setState({ notify });
    const audio = { play: () => Promise.resolve() };
    expect(await startPlaying(audio as unknown as HTMLAudioElement)).toBe(true);
    expect(notify).not.toHaveBeenCalled();
  });
});
