import {
  currentCheck,
  sideState,
  useVinyl,
  type VinylState,
  type VinylStep,
} from "../../store/vinyl";
import { goClean, goSave, stopSample } from "./cleanFlow";
import { changeAlbum, checkCuts, stopListening } from "./vinylFlow";

/**
 * The steps a click in the step bar can go to now: back to any step done, forward only to a step
 * the side has reached before. While a side records or saves, none; on the album step, none (the
 * album is taken with its own buttons).
 */
export function reachableSteps(s: VinylState): Set<VinylStep> {
  const open = new Set<VinylStep>();
  if (s.step === "album") return open;
  const side = sideState(s, s.side);
  const busy =
    Object.values(s.sides).some((x) => x.phase === "recording") || side.save?.running === true;
  if (busy) return open;
  open.add("album");
  open.add("record");
  if (side.recorded) open.add("check");
  if (currentCheck(side)?.accepted) {
    open.add("clean");
    open.add("save");
  }
  open.delete(s.step);
  return open;
}

/** Goes to a step from the step bar, when it is open. */
export async function goToStep(step: VinylStep): Promise<void> {
  if (!reachableSteps(useVinyl.getState()).has(step)) return;
  stopListening();
  stopSample();
  if (step === "album") await changeAlbum();
  else if (step === "record") useVinyl.setState({ step: "record" });
  else if (step === "check") await checkCuts();
  else if (step === "clean") goClean();
  else goSave();
}
