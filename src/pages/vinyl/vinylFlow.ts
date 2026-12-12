import { open } from "@tauri-apps/plugin-dialog";
import type { VinylSettings } from "../../ipc/bindings/VinylSettings";
import {
  type VinylEvent,
  type VinylInput,
  type VinylProblem,
  type VinylReview,
  vinylDiscard,
  vinylInputs,
  vinylReview,
  vinylSearchAlbum,
  vinylSideFromFile,
  vinylSnippet,
  vinylStart,
  vinylStop,
} from "../../ipc/vinyl";
import { useSettings } from "../../store/settings";
import {
  currentCheck,
  initialVinyl,
  nextLevel,
  type SideName,
  setCheck,
  setSide,
  sideNames,
  sideState,
  useVinyl,
} from "../../store/vinyl";
import { goClean } from "./cleanFlow";
import { cleanOf } from "./cleanSave";
import { firstToCheck } from "./cuts";
import { startPlaying } from "./playback";
import { firstSpot, hasLengths } from "./spots";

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

/** Keeps a choice of the page in the settings, for the next start. */
export function remember(change: (v: VinylSettings) => void): void {
  if (useSettings.getState().settings?.vinyl) useSettings.getState().update((s) => change(s.vinyl));
}

/** Takes the choices kept in the settings, once per session: input, format, cleaning, naming. */
export function restoreChoices(): void {
  const v = useSettings.getState().settings?.vinyl;
  if (!v || useVinyl.getState().restored) return;
  useVinyl.setState((s) => ({
    restored: true,
    input: v.input || null,
    rate: v.rate === 96_000 ? 96_000 : 48_000,
    numbering: v.numbering,
    keepRaw: v.keep_raw,
    cleaning: { ...s.cleaning, strength: v.strength, own: cleanOf(v.strength) },
  }));
}

/** The rate to record at: 48 kHz instead of more when the device itself runs slower; the
 *  sound server would only convert up, so 96 kHz would double the file for nothing. */
export function fitRate(want: number, native: number | null | undefined): number {
  return native != null && want > 48_000 && native < want ? 48_000 : want;
}

/** The rate the chosen input (or the default one) runs at, if known. */
export function nativeRate(s: {
  inputs: VinylInput[] | null;
  input: string | null;
}): number | null {
  const list = s.inputs ?? [];
  const i = s.input === null ? list.find((x) => x.default) : list.find((x) => x.id === s.input);
  return i?.native_rate ?? null;
}

export async function loadInputs(): Promise<void> {
  try {
    const inputs = await vinylInputs();
    // an input kept from an earlier start that is gone now: the system's default
    const input = useVinyl.getState().input;
    useVinyl.setState({
      inputs,
      input: input && inputs.some((i) => i.id === input) ? input : null,
      problem: inputs.length === 0 ? "no_device" : null,
    });
  } catch (e) {
    useVinyl.setState({ inputs: [], problem: asProblem(e) });
  }
}

/** Starts a run and routes its events to the side it belongs to. */
async function start(side: SideName, record: boolean): Promise<void> {
  const run = useVinyl.getState().run + 1;
  useVinyl.setState({ run, level: null, problem: null });
  setSide(side, {
    phase: record ? "recording" : "level",
    ...(record ? { recorded: null, clips: [], fromFile: false } : {}),
  });
  const { input } = useVinyl.getState();
  const rate = fitRate(useVinyl.getState().rate, nativeRate(useVinyl.getState()));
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
    await vinylStart(input, rate, record, onEvent);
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
  const { side } = useVinyl.getState();
  const settings = useSettings.getState().settings;
  const state = sideState(useVinyl.getState(), side);
  const rec = state.recorded;
  if (rec && !state.fromFile && settings) {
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

/** Searches the album by what the search field holds. */
export async function searchAlbum(): Promise<void> {
  const settings = useSettings.getState().settings;
  const { text, media } = useVinyl.getState().search;
  if (!settings || !text.trim()) return;
  useVinyl.setState((s) => ({ search: { ...s.search, busy: true } }));
  try {
    const found = await vinylSearchAlbum(settings, text, media);
    useVinyl.setState((s) => ({ search: { ...s.search, busy: false, found, index: 0 } }));
  } catch (e) {
    useVinyl.setState((s) => ({
      search: {
        ...s.search,
        busy: false,
        found: { albums: [], failed: [String(e)], discogs_skipped: false },
      },
    }));
  }
}

/** Takes the shown hit (or none: recording without an album) and goes on to recording. */
export function takeAlbum(withAlbum: boolean): void {
  const { search } = useVinyl.getState();
  const album = withAlbum ? (search.found?.albums[search.index] ?? null) : null;
  const names = sideNames(album);
  useVinyl.setState((s) => ({
    album,
    step: "record",
    side: names.includes(s.side) ? s.side : names[0],
  }));
}

/** Back to choosing the album; recorded sides stay. */
export async function changeAlbum(): Promise<void> {
  await vinylStop();
  const { side } = useVinyl.getState();
  if (sideState(useVinyl.getState(), side).phase === "level") setSide(side, { phase: "idle" });
  useVinyl.setState((s) => ({ step: "album", run: s.run + 1, level: null, problem: null }));
}

/** Every side is saved: a fresh start at choosing the next album. The input, the format and the
 * choices for cleaning and naming stay. */
export function nextAlbum(): void {
  const s = useVinyl.getState();
  const fresh = initialVinyl();
  useVinyl.setState({
    ...fresh,
    inputs: s.inputs,
    input: s.input,
    rate: s.rate,
    numbering: s.numbering,
    keepRaw: s.keepRaw,
    restored: s.restored,
    cleaning: {
      ...fresh.cleaning,
      strength: s.cleaning.strength,
      advanced: s.cleaning.advanced,
      own: s.cleaning.own,
    },
    search: { ...fresh.search, media: s.search.media },
    run: s.run + 1,
  });
}

/** The album lengths of a side's tracks; empty without an album. */
export function sideLengths(side: SideName): (number | null)[] {
  const album = useVinyl.getState().album;
  return album?.sides.find((x) => x.name === side)?.tracks.map((t) => t.secs) ?? [];
}

/** Reads a recorded side for its check, unless it was read already. */
export async function loadCheck(side: SideName): Promise<void> {
  const state = sideState(useVinyl.getState(), side);
  const rec = state.recorded;
  if (!rec || currentCheck(state)) return;
  const path = rec.path;
  setSide(side, {
    check: { path, review: null, failed: false, cuts: [], index: 0, accepted: false },
  });
  try {
    const review = await vinylReview(path, sideLengths(side));
    if (sideState(useVinyl.getState(), side).check?.path !== path) return;
    const index = hasLengths(review)
      ? firstToCheck(review, review.cuts)
      : firstSpot(review, review.cuts);
    setCheck(side, { review, cuts: review.cuts, index });
  } catch {
    if (sideState(useVinyl.getState(), side).check?.path === path) setCheck(side, { failed: true });
  }
}

/** On to checking the cuts of the current side. */
export async function checkCuts(): Promise<void> {
  await vinylStop();
  useVinyl.setState((s) => ({ step: "check", run: s.run + 1, level: null, problem: null }));
  await loadCheck(useVinyl.getState().side);
}

/** Another side while checking: its check is read when it is recorded. */
export async function chooseCheckSide(side: SideName): Promise<void> {
  useVinyl.setState({ side });
  await loadCheck(side);
}

/** Back to recording the current side, to record it again. */
export function backToRecording(): void {
  useVinyl.setState({ step: "record" });
}

/** Whether the cuts of a check were moved away from the suggestion. */
export function cutsMoved(check: { review: VinylReview | null; cuts: number[] }): boolean {
  const suggested = check.review?.cuts;
  if (!suggested) return false;
  return suggested.length !== check.cuts.length || suggested.some((c, i) => c !== check.cuts[i]);
}

/** Puts the cuts of a side back where the check suggested them, at the first one to look at. */
export function resetCuts(side: SideName): void {
  const review = currentCheck(sideState(useVinyl.getState(), side))?.review;
  if (!review) return;
  const index = hasLengths(review)
    ? firstToCheck(review, review.cuts)
    : firstSpot(review, review.cuts);
  setCheck(side, { cuts: [...review.cuts], index });
}

/** The cuts of the current side are taken; on to cleaning it. */
export function acceptCuts(): void {
  const s = useVinyl.getState();
  setCheck(s.side, { accepted: true });
  goClean();
}

/** Seconds played before and after a cut. */
export const LISTEN_S = 3;

let playing: HTMLAudioElement | null = null;

/** Plays the side around a point; pressed again while it plays, it stops. */
export async function listen(at: number): Promise<void> {
  const rec = sideState(useVinyl.getState(), useVinyl.getState().side).recorded;
  if (!rec) return;
  if (playing) {
    stopListening();
    return;
  }
  const from = Math.max(0, at - LISTEN_S);
  const to = at + LISTEN_S;
  const bytes = await vinylSnippet(rec.path, from, to);
  const url = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
  const audio = new Audio(url);
  playing = audio;
  useVinyl.setState({ listening: { from, to } });
  audio.onended = () => {
    URL.revokeObjectURL(url);
    if (playing === audio) stopListening();
  };
  if (!(await startPlaying(audio)) && playing === audio) stopListening();
}

/** The second of the side playing now; null when nothing plays. */
export function listenedAt(): number | null {
  const heard = useVinyl.getState().listening;
  return playing && heard ? heard.from + playing.currentTime : null;
}

/** Stops what is playing. */
export function stopListening(): void {
  playing?.pause();
  playing = null;
  if (useVinyl.getState().listening) useVinyl.setState({ listening: null });
}
