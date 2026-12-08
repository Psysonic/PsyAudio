import { i18n } from "../../i18n";
import {
  cancelRip,
  chooseRelease,
  type DiscInfo,
  type DiscMetaView,
  type DiscogsHit,
  type DiscogsResults,
  ejectDisc,
  type LookupEvent,
  listDrives,
  lookupDisc,
  pickCoverOnCov,
  type RipEvent,
  readDisc,
  removeCover as removeCoverIpc,
  searchDiscogs,
  setOwnCover,
  startRip,
} from "../../ipc/cd";
import { NO_SOURCES, putFirst, type SourceName } from "../../sources/order";
import {
  afterRemove,
  allDiscs,
  type DriveDisc,
  discOf,
  emptyMeta,
  emptyRow,
  noCoverChoice,
  patchDisc,
  showDrive,
  useCd,
} from "../../store/cd";
import { useSettings } from "../../store/settings";
import { useUi } from "../../store/ui";
import { driveKey } from "./driveProfile";
import { measure } from "./measure";

const t = (key: string, values?: Record<string, string>) => i18n.t(key, values);
const notify = (e: unknown) => useUi.getState().notify(String(e));

/** The album data of a freshly read disc: "Titel 01" … until MusicBrainz knows better. */
function defaultMeta(disc: DiscInfo) {
  return {
    ...emptyMeta(),
    tracks: disc.tracks.map((tr) => ({
      title: t("Track {0}", { 0: String(tr.number).padStart(2, "0") }),
      artist: "",
      isrc: "",
    })),
  };
}

/** A candidate fitted to the disc: as many track rows as the disc has. */
function fitted(meta: DiscMetaView, disc: DiscInfo): DiscMetaView {
  const base = defaultMeta(disc).tracks;
  return { ...meta, tracks: base.map((b, i) => meta.tracks[i] ?? b) };
}

export async function scanDrives(): Promise<void> {
  try {
    const drives = await listDrives();
    const current = useCd.getState().drive;
    useCd.setState({ drives, scanned: true });
    const keep = drives.some((d) => d.id === current) ? current : (drives[0]?.id ?? null);
    if (keep && keep !== current) showDrive(keep);
    if (!keep) useCd.setState({ drive: null });
  } catch (e) {
    useCd.setState({ scanned: true });
    notify(e);
  }
}

/** Counts the discs read (and ejects) per drive: answers of a lookup for an older disc in the
 * same drive are dropped. */
const discNumbers: Record<string, number> = {};

export function nextDisc(drive: string): number {
  discNumbers[drive] = (discNumbers[drive] ?? 0) + 1;
  return discNumbers[drive];
}

/** Applies the lookup answers for disc `generation` of `drive`, while it is still that drive's disc. */
export function lookupHandler(drive: string, generation: number) {
  return (e: LookupEvent) => {
    if (generation === discNumbers[drive]) applyLookup(drive, e);
  };
}

function applyLookup(drive: string, e: LookupEvent) {
  switch (e.kind) {
    case "Candidates": {
      const first = e.list[0];
      patchDisc(drive, (d) => ({
        candidates: e.list,
        lookup: "done",
        lookupError: null,
        meta: first && d.disc ? fitted(first, d.disc) : d.meta,
      }));
      break;
    }
    case "Cover":
      // the first match's cover; another match chosen meanwhile brings its own
      patchDisc(drive, (d) =>
        !d.candidates[0] || sameRelease(d.candidates[0], d.meta)
          ? { cover: `data:${e.mime};base64,${e.data_base64}` }
          : {},
      );
      break;
    case "Ctdb":
      patchDisc(drive, { ctdb: { state: "done", total: e.total, url: e.url, reason: null } });
      measureIfUnknown(drive, e.total);
      break;
    case "Failed":
      if (e.source === "tracks") patchDisc(drive, { lookup: "failed", lookupError: e.reason });
      else patchDisc(drive, { ctdb: { state: "failed", total: 0, url: null, reason: e.reason } });
      break;
  }
}

const shown = () => useCd.getState().drive;

/** "Look up track info" for the shown drive (the sources in the user's order), after reading also
 * the CUETools database. */
export async function searchInfo(ctdb = false, drive = shown()): Promise<void> {
  if (!drive) return;
  patchDisc(drive, (d) => ({
    lookup: "busy",
    ctdb: ctdb ? { state: "busy", total: 0, url: null, reason: null } : d.ctdb,
  }));
  try {
    const sources = useSettings.getState().settings?.sources ?? NO_SOURCES;
    await lookupDisc(drive, true, ctdb, sources, lookupHandler(drive, discNumbers[drive] ?? 0));
  } catch (e) {
    patchDisc(drive, { lookup: "failed", lookupError: String(e) });
  }
}

/** "Read CD": drives again, the table of contents of the shown drive, then the lookups. */
export async function readCd(): Promise<void> {
  await scanDrives();
  const drive = shown();
  if (!drive) return;
  patchDisc(drive, {
    reading: true,
    error: null,
    disc: null,
    cover: null,
    ...noCoverChoice,
    candidates: [],
    rip: null,
  });
  nextDisc(drive);
  try {
    const disc = await readDisc(drive);
    patchDisc(drive, {
      disc,
      meta: defaultMeta(disc),
      selected: disc.tracks.map(() => true),
      rows: disc.tracks.map(emptyRow),
      lookup: "idle",
      ctdb: { state: "idle", total: 0, url: null, reason: null },
    });
    void searchInfo(useSettings.getState().settings?.rip.ctdb ?? true, drive);
  } catch (e) {
    patchDisc(drive, { error: String(e) });
  } finally {
    patchDisc(drive, { reading: false });
  }
}

export async function ejectCd(): Promise<void> {
  const drive = shown();
  if (!drive) return;
  try {
    await ejectDisc(drive);
    nextDisc(drive);
    patchDisc(drive, {
      disc: null,
      cover: null,
      ...noCoverChoice,
      candidates: [],
      rows: [],
      rip: null,
    });
  } catch (e) {
    notify(e);
  }
}

/** The source field on the CD page, as in PsyTags: `name` is asked first from now on (and kept),
 * then the disc is looked up again. */
export async function askFirst(name: SourceName): Promise<void> {
  useSettings.getState().update((s) => {
    s.sources = putFirst(s.sources, name);
  });
  await searchInfo(false);
}

/** "Search Discogs …" by hand: what the results window lists. Errors come as words. */
export async function discogsSearch(
  artist: string,
  album: string,
  address = "",
  drive = shown(),
): Promise<DiscogsResults> {
  if (!drive) throw new Error("no drive");
  const token = useSettings.getState().settings?.sources.discogs_token ?? "";
  return searchDiscogs(drive, artist, album, address, token);
}

/** A release taken in the results window: the fitting releases become the matches, the taken
 * one is shown (and brings no cover from Discogs, as when it is chosen from the list). Another
 * edition taken all the same joins the matches too, its tracks in order. */
export async function takeDiscogs(hits: DiscogsHit[], taken: DiscogsHit, drive = shown()) {
  if (!drive || !taken.meta) return;
  const candidates = hits.flatMap((h) => (h.meta && (h.fits || h === taken) ? [h.meta] : []));
  patchDisc(drive, { candidates, lookup: "done", lookupError: null });
  await chooseCandidate(candidates.indexOf(taken.meta));
}

/** Whether a match is the one the page shows. */
export function sameRelease(a: DiscMetaView, b: DiscMetaView): boolean {
  if (a.release_id || b.release_id) return a.release_id === b.release_id;
  return a.source === b.source && a.artist === b.artist && a.album === b.album && a.disc === b.disc;
}

/** A match chosen from the list: its titles at once, then its own cover (the lookup brought
 * only the first match's). The cover lands only while that match is still the chosen one. */
export async function chooseCandidate(i: number) {
  const s = useCd.getState();
  const c = s.candidates[i];
  const drive = s.drive;
  if (!c || !s.disc || !drive) return;
  useCd.setState({ meta: fitted(c, s.disc) });
  const id = c.source === "MusicBrainz" ? c.release_id : null;
  try {
    const cover = await chooseRelease(drive, id);
    patchDisc(drive, (d) =>
      sameRelease(c, d.meta)
        ? { cover: cover ? `data:${cover.mime};base64,${cover.data_base64}` : null }
        : {},
    );
  } catch {
    // the disc changed meanwhile: its own lookup brings its cover
  }
}

export function setMeta(change: (m: DiscMetaView) => void) {
  const meta = structuredClone(useCd.getState().meta);
  change(meta);
  useCd.setState({ meta });
}

let queued: { drive: string; e: RipEvent }[] = [];
let scheduled = false;

export function applyRip(s: DriveDisc, e: RipEvent): Partial<DriveDisc> {
  const rows = s.rows.slice();
  switch (e.kind) {
    case "Progress": {
      const row = rows[e.row];
      if (row) rows[e.row] = { ...row, fraction: e.fraction, phase: e.phase };
      return { rows };
    }
    case "TrackDone": {
      const row = rows[e.row];
      if (row) rows[e.row] = { fraction: 1, phase: null, status: e.status, ctdb: e.ctdb };
      return { rows };
    }
    case "Log":
      return s.rip ? { rip: { ...s.rip, log: [...s.rip.log, e.line] } } : {};
    case "Finished":
      return s.rip ? { rip: { ...s.rip, running: false, summary: e.summary } } : {};
  }
}

/** Events come in bursts: applied once per frame, each to its own drive. */
function enqueue(drive: string) {
  return (e: RipEvent) => {
    queued.push({ drive, e });
    if (scheduled) return;
    scheduled = true;
    requestAnimationFrame(() => {
      scheduled = false;
      const events = queued;
      queued = [];
      for (const ev of events) patchDisc(ev.drive, (d) => applyRip(d, ev.e));
    });
  };
}

/** Whether `disc` can be ripped now: read, tracks ticked, not ripping. */
export function ripReady(disc: DriveDisc): boolean {
  return !!disc.disc && !disc.rip?.running && disc.selected.some(Boolean);
}

/** "Rip N tracks" for the shown drive (or `drive`). */
export async function rip(drive = shown()): Promise<void> {
  const settings = useSettings.getState().settings;
  if (!settings || !drive) return;
  const s = discOf(useCd.getState(), drive);
  if (!s.disc) return;
  const tracks = s.disc.tracks.map((tr, i) => ({
    number: tr.number,
    title: s.meta.tracks[i]?.title ?? "",
    artist: s.meta.tracks[i]?.artist ?? "",
    isrc: s.meta.tracks[i]?.isrc ?? "",
    selected: s.selected[i] ?? false,
  }));
  patchDisc(drive, {
    rows: s.disc.tracks.map(emptyRow),
    rip: { running: true, startedAt: Date.now(), summary: null, log: [] },
  });
  try {
    await startRip(drive, settings, tracks, s.meta, enqueue(drive));
  } catch (e) {
    patchDisc(drive, { rip: null });
    notify(e);
  }
}

/** "Rip all": every drive with a disc ready starts its own rip. */
export async function ripAll(): Promise<void> {
  const ready = allDiscs(useCd.getState()).filter(({ disc }) => ripReady(disc));
  await Promise.all(ready.map(({ drive }) => rip(drive.id)));
}

export function cancel(drive = shown()) {
  if (drive) void cancelRip(drive);
}

/** A drive without a measured offset is measured with the first disc the CUETools database knows;
 * with a disc it does not know, the next disc is tried. */
function measureIfUnknown(drive: string, total: number): void {
  const settings = useSettings.getState().settings;
  const state = useCd.getState();
  const current = state.drives.find((d) => d.id === drive);
  if (!settings?.rip.ctdb || !current || state.offset.busy || discOf(state, drive).rip?.running)
    return;
  if (settings.rip.drives.some((p) => p.model === driveKey(current))) return;
  if (total > 0) void measure(drive, true);
  else notify(t("CTDB does not know this CD – PsyAudio measures the offset with the next CD"));
}

/** File names offered as a cover: what every tag format can hold. */
export const COVER_EXTENSIONS = ["jpg", "jpeg", "jfif", "png"];

export function isCoverPath(path: string): boolean {
  const dot = path.lastIndexOf(".");
  return dot > 0 && COVER_EXTENSIONS.includes(path.slice(dot + 1).toLowerCase());
}

/** A picture dropped on the CD page while a disc is shown becomes its cover: the first one. */
export function coverDrop(paths: string[]): string | null {
  if (!useCd.getState().disc) return null;
  return paths.length === 1 && isCoverPath(paths[0] ?? "") ? (paths[0] ?? null) : null;
}

/** Takes the picture at `path` as the disc's cover (chosen or dropped). */
export async function takeCoverFile(path: string): Promise<void> {
  const drive = shown();
  if (!drive || !useCd.getState().disc) return;
  try {
    const c = await setOwnCover(drive, path);
    patchDisc(drive, { ownCover: `data:${c.mime};base64,${c.data_base64}`, ownFrom: null });
  } catch (e) {
    notify(e);
  }
}

/** "Choose cover on COV …": the cover the user clicks on COV becomes the disc's cover. Resolves
 * when it is taken, cancelled or the tab was closed. */
export async function takeCovCover(): Promise<void> {
  const drive = shown();
  const { disc, meta } = useCd.getState();
  if (!drive || !disc) return;
  try {
    const picked = await pickCoverOnCov(drive, meta.artist, meta.album);
    if (!picked) return;
    const c = picked.cover;
    patchDisc(drive, {
      ownCover: `data:${c.mime};base64,${c.data_base64}`,
      ownFrom: picked.source ? `COV (${picked.source})` : "COV",
    });
  } catch (e) {
    notify(e);
  }
}

/** "Remove cover". */
export async function removeCover(): Promise<void> {
  const drive = shown();
  if (!drive) return;
  try {
    await removeCoverIpc(drive);
    patchDisc(drive, (d) => afterRemove(d));
  } catch (e) {
    notify(e);
  }
}
