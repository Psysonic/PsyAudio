import { i18n } from "../../i18n";
import { describeError, logProblem } from "../../ipc/system";
import { useUi } from "../../store/ui";

/** Starts an audio element; when the system cannot play it, says so instead of staying silent. */
export async function startPlaying(audio: HTMLAudioElement): Promise<boolean> {
  try {
    await audio.play();
    return true;
  } catch (e) {
    const media = audio.error
      ? ` (media error ${audio.error.code}${audio.error.message ? `: ${audio.error.message}` : ""})`
      : "";
    logProblem(`playback failed: ${describeError(e)}${media}`);
    useUi
      .getState()
      .notify(
        i18n.t(
          "The sound cannot be played: the system's media playback is missing or switched off.",
        ),
      );
    return false;
  }
}
