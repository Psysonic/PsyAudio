import {
  type CleanSettings,
  type SaveEvent,
  vinylCancelSave,
  vinylCleanSample,
  vinylSave,
  vinylSnippet,
} from "../../ipc/vinyl";
import { useSettings } from "../../store/settings";
import {
  currentCheck,
  type SaveState,
  type SideName,
  setCleaning,
  setSide,
  sideNames,
  sideState,
  useVinyl,
} from "../../store/vinyl";
import {
  busiestSpot,
  cleanOf,
  isOff,
  SAMPLE_S,
  saveAlbum,
  sideTracks,
  trackBounds,
  tracksBefore,
  wavPeaks,
} from "./cleanSave";
import { startPlaying } from "./playback";
import { chooseCheckSide } from "./vinylFlow";

/** The cleaning as chosen: the strength, or the own settings under "Advanced". */
export function chosenClean(): CleanSettings {
  const c = useVinyl.getState().cleaning;
  return c.advanced ? c.own : cleanOf(c.strength);
}

/** The check of the current side, with its waveform. */
function checked() {
  const s = useVinyl.getState();
  const state = sideState(s, s.side);
  const check = currentCheck(state);
  return check?.review && state.recorded ? { s, state, check, review: check.review } : null;
}

/** The tracks of the current side ticked for cleaning (all, until changed). */
export function ticksOf(side: SideName): boolean[] {
  const state = sideState(useVinyl.getState(), side);
  const n = (currentCheck(state)?.cuts.length ?? 0) + 1;
  const ticks = state.ticks ?? [];
  return Array.from({ length: n }, (_, k) => ticks[k] ?? true);
}

/** On to cleaning the current side, with the sample at the spot with the most clicks. */
export function goClean(): void {
  const { side } = useVinyl.getState();
  setSide(side, { ticks: ticksOf(side) });
  useVinyl.setState({ step: "clean" });
  setCleaning({ heard: [] });
  findSample(false);
}

/** The sample at the spot with the most clicks; `other`: a spot not heard yet. */
export function findSample(other: boolean): void {
  const c = checked();
  if (!c) return;
  const { cleaning } = c.s;
  const heard = other && cleaning.sample !== null ? [...cleaning.heard, cleaning.sample] : [];
  const bounds = trackBounds(c.review, c.check.cuts);
  const ticks = ticksOf(c.s.side);
  let at = busiestSpot(c.review.clicks, bounds, ticks, heard);
  // every spot heard: start over at the busiest
  if (at === null && other) at = busiestSpot(c.review.clicks, bounds, ticks, []);
  stopSample();
  setCleaning({ sample: at, heard: at === null ? [] : heard, after: null });
  void prepareAfter();
}

/** Ticks or unticks track `k` of the current side for cleaning. */
export function toggleTick(k: number): void {
  const { side } = useVinyl.getState();
  const ticks = ticksOf(side);
  ticks[k] = !ticks[k];
  setSide(side, { ticks });
  const sample = useVinyl.getState().cleaning.sample;
  const c = checked();
  if (c && sample !== null) {
    const b = trackBounds(c.review, c.check.cuts)[k];
    if (!ticks[k] && b && sample >= b.from && sample < b.to) findSample(false);
  }
}

/** Another strength, or own settings under "Advanced": the cleaned sample is made again. */
export function changeClean(change: Parameters<typeof setCleaning>[0]): void {
  stopSample();
  setCleaning({ ...change, after: null });
  void prepareAfter();
}

let made = 0;

/** Makes the cleaned sample for its waveform (and for listening). */
export async function prepareAfter(): Promise<void> {
  const c = checked();
  const settings = useSettings.getState().settings;
  const at = useVinyl.getState().cleaning.sample;
  if (!c || !settings || at === null) return;
  const clean = chosenClean();
  if (isOff(clean)) {
    setCleaning({ after: null, busy: false });
    return;
  }
  const mine = ++made;
  setCleaning({ busy: true });
  try {
    const bytes = await vinylCleanSample(
      settings,
      c.state.recorded?.path ?? "",
      at,
      at + SAMPLE_S,
      clean,
    );
    if (mine !== made) return;
    cache.after = bytes;
    cache.key = sampleKey();
    setCleaning({ after: wavPeaks(bytes, c.review.step, at), busy: false });
  } catch {
    if (mine === made) setCleaning({ after: null, busy: false });
  }
}

/** The two versions of the sample heard last. */
const cache: { key: string; after: ArrayBuffer | null } = { key: "", after: null };

function sampleKey(): string {
  const s = useVinyl.getState();
  const c = chosenClean();
  return `${sideState(s, s.side).recorded?.path}|${s.cleaning.sample}|${c.declick}|${c.denoise_db}`;
}

let player: HTMLAudioElement | null = null;
let playerUrl: string | null = null;

/** Plays the sample before or after cleaning, in a loop; a switch keeps the spot in it. */
export async function playSample(which: "before" | "after"): Promise<void> {
  const c = checked();
  const at = useVinyl.getState().cleaning.sample;
  const settings = useSettings.getState().settings;
  if (!c || !settings || at === null) return;
  const path = c.state.recorded?.path ?? "";
  const clean = chosenClean();
  const offset = player?.currentTime ?? 0;
  let bytes: ArrayBuffer;
  if (which === "after" && !isOff(clean)) {
    bytes =
      cache.key === sampleKey() && cache.after
        ? cache.after
        : await vinylCleanSample(settings, path, at, at + SAMPLE_S, clean);
  } else bytes = await vinylSnippet(path, at, at + SAMPLE_S);
  stopSample();
  playerUrl = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
  const audio = new Audio(playerUrl);
  audio.loop = true;
  audio.currentTime = offset;
  player = audio;
  setCleaning({ compare: which, playing: true });
  if (!(await startPlaying(audio))) stopSample();
}

/** Stops the sample. */
export function stopSample(): void {
  player?.pause();
  player = null;
  if (playerUrl) URL.revokeObjectURL(playerUrl);
  playerUrl = null;
  if (useVinyl.getState().cleaning.playing) setCleaning({ playing: false });
}

/** Switches between before and after; while playing, at the same spot. */
export async function compare(which: "before" | "after"): Promise<void> {
  if (useVinyl.getState().cleaning.playing) await playSample(which);
  else setCleaning({ compare: which });
}

/** Back to the cuts of the current side. */
export function backToCuts(): void {
  stopSample();
  useVinyl.setState({ step: "check" });
}

/** On to saving the current side. */
export function goSave(): void {
  stopSample();
  useVinyl.setState({ step: "save" });
}

/** Back to cleaning from the save step (before saving). */
export function backToClean(): void {
  useVinyl.setState({ step: "clean" });
}

/** The save of a side as its events change it. */
export function applySaveEvent(state: SaveState, e: SaveEvent): SaveState {
  const rows = [...state.rows];
  const row = e.kind === "Finished" ? undefined : rows[e.row];
  if (e.kind === "Progress" && row) rows[e.row] = { ...row, fraction: e.fraction };
  if (e.kind === "TrackDone" && rows[e.row])
    rows[e.row] = { fraction: 1, done: e.problem === null, problem: e.problem };
  if (e.kind === "Finished") return { ...state, rows, running: false, finished: e };
  return { ...state, rows };
}

/** The input recorded from, or the file taken instead, for the notes beside the tracks. */
function sourceName(side: SideName): string {
  const s = useVinyl.getState();
  const state = sideState(s, side);
  const path = state.recorded?.path ?? "";
  if (state.fromFile) return path.split(/[\\/]/).pop() ?? path;
  const input = s.inputs?.find((i) => (s.input ? i.id === s.input : i.default));
  return input?.name ?? "";
}

/** Saves the current side; `untitled(k)` names a track without an album title. */
export async function startSave(untitled: (k: number) => string): Promise<void> {
  const c = checked();
  const settings = useSettings.getState().settings;
  if (!c || !settings || !c.state.recorded) return;
  const { s, check, review } = c;
  const side = s.side;
  const names = sideNames(s.album);
  const counted = Object.fromEntries(
    names.map((n) => [n, (currentCheck(sideState(s, n))?.cuts.length ?? -1) + 1]),
  );
  const bounds = trackBounds(review, check.cuts);
  const before = tracksBefore(s.album, names, side, counted);
  const tracks = sideTracks(s.album, side, bounds, ticksOf(side), before, untitled);
  const rows = tracks.map(() => ({ fraction: 0, done: false, problem: null }));
  setSide(side, { save: { rows, running: true, error: null, finished: null } });
  const rec = c.state.recorded;
  try {
    await vinylSave(
      settings,
      {
        path: rec.path,
        album: saveAlbum(s.album),
        releaseId: s.album?.source === "MusicBrainz" ? s.album.release_id : "",
        tracks,
        numbering: s.numbering,
        clean: chosenClean(),
        notes: {
          side,
          source: sourceName(side),
          rate: rec.rate,
          channels: rec.channels,
          speed: s.album ? review.speed : null,
        },
        keepRaw: s.keepRaw || c.state.fromFile,
      },
      (e) => {
        const now = sideState(useVinyl.getState(), side).save;
        if (now) setSide(side, { save: applySaveEvent(now, e) });
      },
    );
  } catch (e) {
    setSide(side, { save: { rows, running: false, error: String(e), finished: null } });
  }
}

export async function cancelSave(): Promise<void> {
  await vinylCancelSave();
}

/** A side saved completely. */
export function isSaved(side: SideName): boolean {
  const f = sideState(useVinyl.getState(), side).save?.finished;
  return !!f && !f.cancelled && f.failed === 0;
}

/** The next side not saved yet, after the current one; null when every side is saved. */
export function nextOpenSide(): SideName | null {
  const s = useVinyl.getState();
  const names = sideNames(s.album);
  const i = names.indexOf(s.side);
  const after = [...names.slice(i + 1), ...names.slice(0, Math.max(0, i))];
  return after.find((n) => !isSaved(n)) ?? null;
}

/** On to the next side not saved yet, at the step it stands. */
export async function goNextSide(): Promise<void> {
  const open = nextOpenSide();
  if (!open) return;
  const state = sideState(useVinyl.getState(), open);
  if (!state.recorded) useVinyl.setState({ side: open, step: "record" });
  else if (currentCheck(state)?.accepted) {
    useVinyl.setState({ side: open });
    goClean();
  } else {
    useVinyl.setState({ step: "check" });
    await chooseCheckSide(open);
  }
}
