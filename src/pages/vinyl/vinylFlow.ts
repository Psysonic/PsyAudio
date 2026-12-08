import { open } from "@tauri-apps/plugin-dialog";
import {
  type VinylEvent,
  type VinylProblem,
  vinylDiscard,
  vinylInputs,
  vinylSideFromFile,
  vinylStart,
  vinylStop,
} from "../../ipc/vinyl";
import { useSettings } from "../../store/settings";
import { nextLevel, type SideName, setSide, useVinyl } from "../../store/vinyl";

/** File types a side recorded elsewhere may have: lossless only. */
export const SIDE_EXTENSIONS = ["wav", "flac", "aif", "aiff"];

function asProblem(e: unknown): VinylProblem {
  const known: VinylProblem[] = [
    "no_device",
    "denied",
    "busy",
    "unsupported",
    "unreadable",
    "lossy",
    "running",
  ];
  return known.includes(e as VinylProblem) ? (e as VinylProblem) : "other";
}

export async function loadInputs(): Promise<void> {
  try {
    const inputs = await vinylInputs();
    useVinyl.setState({ inputs, problem: inputs.length === 0 ? "no_device" : null });
  } catch (e) {
    useVinyl.setState({ inputs: [], problem: asProblem(e) });
  }
}

/** Starts a run and routes its events to the side it belongs to. */
async function start(side: SideName, record: boolean): Promise<void> {
  const settings = useSettings.getState().settings;
  if (!settings) return;
  const run = useVinyl.getState().run + 1;
  useVinyl.setState({ run, level: null, problem: null });
  setSide(side, {
    phase: record ? "recording" : "level",
    ...(record ? { recorded: null, clips: [], fromFile: false } : {}),
  });
  const { input, rate } = useVinyl.getState();
  const onEvent = (e: VinylEvent) => {
    if (useVinyl.getState().run !== run) return;
    if (e.kind === "Level") {
      useVinyl.setState((s) => ({
        level: nextLevel(s.level, {
          peak: e.peak_db,
          max: e.max_db,
          advice: e.advice,
          clips: e.clips,
          secs: e.secs,
        }),
      }));
      return;
    }
    useVinyl.setState({ level: null, problem: e.problem });
    if (record && e.side) setSide(side, { phase: "done", recorded: e.side, clips: e.clips });
    else setSide(side, { phase: "idle" });
  };
  try {
    await vinylStart(settings, input, rate, record, onEvent);
  } catch (e) {
    useVinyl.setState({ problem: asProblem(e) });
    setSide(side, { phase: "idle" });
  }
}

/** The test run for leveling: measures, records nothing. */
export function startLevel(): Promise<void> {
  return start(useVinyl.getState().side, false);
}

/** The loudest peak and the clips start again: the test run starts anew. */
export async function resetPeaks(): Promise<void> {
  await vinylStop();
  await startLevel();
}

/** Records the current side; it ends by itself after the silence after the music. */
export async function record(): Promise<void> {
  await vinylStop();
  await start(useVinyl.getState().side, true);
}

/** Ends the test run or the recording; a recording keeps what was recorded. */
export function stop(): Promise<void> {
  return vinylStop();
}

/** The recorded side is not kept (clipped, wrong side): to the recycle bin, then level again. */
export async function recordAgain(): Promise<void> {
  const { side, sides } = useVinyl.getState();
  const settings = useSettings.getState().settings;
  const rec = sides[side].recorded;
  if (rec && !sides[side].fromFile && settings) {
    await vinylDiscard(settings, rec.path).catch(() => undefined);
  }
  setSide(side, { phase: "idle", recorded: null, clips: [], fromFile: false });
  await startLevel();
}

/** A side recorded elsewhere instead of a recording. */
export async function sideFromFile(label: string): Promise<void> {
  const picked = await open({
    multiple: false,
    directory: false,
    filters: [{ name: label, extensions: SIDE_EXTENSIONS }],
  });
  if (typeof picked !== "string") return;
  const { side } = useVinyl.getState();
  try {
    const recorded = await vinylSideFromFile(picked);
    await vinylStop();
    useVinyl.setState((s) => ({ run: s.run + 1, level: null, problem: null }));
    setSide(side, { phase: "done", recorded, clips: [], fromFile: true });
  } catch (e) {
    useVinyl.setState({ problem: asProblem(e) });
  }
}
