import { beforeEach, describe, expect, it, vi } from "vitest";
import { useUi } from "../../store/ui";
import { startPlaying } from "./playback";

describe("playback", () => {
  beforeEach(() => {
    vi.spyOn(console, "error").mockImplementation(() => {});
  });

  it("a sound that cannot be played is said, not left silent", async () => {
    const notify = vi.fn();
    useUi.setState({ notify });
    const audio = { play: () => Promise.reject(new Error("NotSupportedError")) };
    expect(await startPlaying(audio as unknown as HTMLAudioElement)).toBe(false);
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
