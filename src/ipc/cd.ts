import { Channel, invoke } from "@tauri-apps/api/core";
import type { DriveProfile } from "./bindings/DriveProfile";
import type { Settings } from "./bindings/Settings";
import type { SourceSettings } from "./bindings/SourceSettings";

/** The CD ripper's commands (src-tauri/src/cd_cmd.rs) and what they answer. */

export interface DriveInfo {
  id: string;
  name: string;
  /** Vendor and product, when the system tells them. */
  model: string | null;
}

export interface DiscInfo {
  tracks: { number: number; seconds: number }[];
  total_seconds: number;
  musicbrainz_id: string;
  freedb_id: string;
}

export interface TrackMeta {
  title: string;
  artist: string;
  isrc: string;
}

export interface DiscMetaView {
  /** "MusicBrainz", "gnudb" or "Discogs"; missing for data typed in. */
  source?: string;
  album: string;
  artist: string;
  year: string;
  genre: string;
  disc: number;
  disc_total: number;
  label: string;
  /** The catalog number (Discogs, MusicBrainz). */
  catalog?: string;
  /** The medium when it is not a CD ("Vinyl", "Cassette"; Discogs); "" for a CD. */
  format?: string;
  release_id: string | null;
  tracks: TrackMeta[];
}

export type LookupEvent =
  | { kind: "Candidates"; list: DiscMetaView[] }
  | { kind: "Cover"; mime: string; data_base64: string }
  /** How many rips of the disc the CUETools database knows, and its public page. */
  | { kind: "Ctdb"; total: number; url: string }
  /** "tracks": no source could be asked (the reasons joined); "ctdb": the CUETools database. */
  | { kind: "Failed"; source: "tracks" | "ctdb"; reason: string };

/** Measuring a drive: progress, then its profile to store (and how many tracks agreed). */
export type MeasureEvent =
  | { kind: "Progress"; fraction: number }
  | { kind: "Done"; profile: DriveProfile; agreeing_tracks: number }
  | { kind: "Failed"; reason: string };

export type RipPhase = { kind: "Reading"; done: number } | { kind: "Encoding" };

export type TrackStatus =
  | { kind: "Secure"; passes: number; rereads: number; verified_first_pass: boolean }
  | { kind: "Burst" }
  | { kind: "Insecure"; sectors: number }
  | { kind: "Marked"; unconfirmed: boolean; was: TrackStatus }
  | { kind: "Failed"; reason: string; encoding: boolean }
  | { kind: "Cancelled" };

/** What the CUETools database says about one ripped track (rip::CtdbResult). */
export interface CtdbResult {
  confirmed: boolean;
  /** Rips with the same checksum for this track. */
  confidence: number;
  /** Rips of the disc the database knows. */
  total: number;
  in_db: boolean;
  unavailable: string | null;
}

export type RipSummary =
  | { kind: "Done"; files: number; accurate: number; insecure: number; folder: string | null }
  | { kind: "Cancelled" }
  | { kind: "Failed"; reason: string };

export type RipEvent =
  | { kind: "Progress"; row: number; fraction: number; phase: RipPhase }
  | { kind: "TrackDone"; row: number; status: TrackStatus; ctdb: CtdbResult | null }
  | { kind: "Log"; line: string }
  | { kind: "Finished"; summary: RipSummary };

export interface RipTrack {
  number: number;
  title: string;
  artist: string;
  isrc: string;
  selected: boolean;
}

export function listDrives(): Promise<DriveInfo[]> {
  return invoke<DriveInfo[]>("list_drives");
}

export function readDisc(drive: string): Promise<DiscInfo> {
  return invoke<DiscInfo>("read_disc", { drive });
}

export function lookupDisc(
  drive: string,
  musicbrainz: boolean,
  ctdb: boolean,
  sources: SourceSettings,
  onEvent: (e: LookupEvent) => void,
): Promise<void> {
  const on = new Channel<LookupEvent>();
  on.onmessage = onEvent;
  return invoke<void>("lookup_disc", { drive, musicbrainz, ctdb, sources, on });
}

/** One release found on Discogs, as the results window lists it. */
export interface DiscogsHit {
  /** Its page on discogs.com. */
  url: string;
  artist: string;
  album: string;
  year: string;
  country: string;
  /** "CD", "2×CD + DVD", "Vinyl"; "" when Discogs names none. */
  format: string;
  label: string;
  catalog: string;
  /** The tracks of the medium closest to the disc; seconds null when Discogs has no length. */
  tracks: { title: string; seconds: number | null }[];
  /** The track info for the disc; null when the release has no tracks. */
  meta: DiscMetaView | null;
  /** Whether its number of tracks fits the disc; if not, `meta` takes its tracks in order. */
  fits: boolean;
}

export interface DiscogsResults {
  /** The lengths of the disc's tracks in seconds. */
  disc: number[];
  hits: DiscogsHit[];
}

/** "Search Discogs …" by hand: a pasted release or master address, else artist and album;
 * every release found, the ones that fit the disc first. */
export function searchDiscogs(
  drive: string,
  artist: string,
  album: string,
  address: string,
  token: string,
): Promise<DiscogsResults> {
  return invoke<DiscogsResults>("search_discogs", { drive, artist, album, address, token });
}

/** Opens a release's page on discogs.com. */
export function openDiscogsRelease(url: string): Promise<void> {
  return invoke<void>("open_discogs_release", { url });
}

/** Opens Discogs' page where an account makes its personal token. */
export function openDiscogsTokens(): Promise<void> {
  return invoke<void>("open_discogs_tokens");
}

/** Whether Discogs takes the token: its user name, or an error in words. */
export function verifyDiscogsToken(token: string): Promise<string> {
  return invoke<string>("verify_discogs_token", { token });
}

/** Opens the CUETools database's page of the disc in `drive` in the browser. */
export function openCtdbPage(drive: string): Promise<void> {
  return invoke<void>("open_ctdb_page", { drive });
}

/** A picture as the backend hands it over. */
export interface CoverView {
  mime: string;
  data_base64: string;
}

/** Uses the picture at `path` as the disc's cover instead of the one from MusicBrainz. */
export function setOwnCover(drive: string, path: string): Promise<CoverView> {
  return invoke<CoverView>("set_own_cover", { drive, path });
}

/** A cover picked on COV, and where COV found it ("Amazon Music"; empty if it does not say). */
export interface CovPicked {
  cover: CoverView;
  source: string;
}

/** "Choose cover on COV …": opens COV in the browser and waits for the cover clicked there; null
 * when the user cancelled or closed the tab. */
export function pickCoverOnCov(
  drive: string,
  artist: string,
  album: string,
): Promise<CovPicked | null> {
  return invoke<CovPicked | null>("pick_cover_on_cov", { drive, artist, album });
}

/** Ends a waiting "Choose cover on COV …". */
export function cancelCov(): Promise<void> {
  return invoke<void>("cancel_cov");
}

/** A match chosen from the list: the cover of that release (MusicBrainz only), null when it has none. */
export function chooseRelease(drive: string, releaseId: string | null): Promise<CoverView | null> {
  return invoke<CoverView | null>("choose_release", { drive, releaseId });
}

/** "Remove cover": an own picture gives way to MusicBrainz' one, that one goes entirely. */
export function removeCover(drive: string): Promise<void> {
  return invoke<void>("remove_cover", { drive });
}

export function ejectDisc(drive: string): Promise<void> {
  return invoke<void>("eject", { drive });
}

/** Measures the drive's read offset (disc in it, CUETools database) and its buffer. */
export function measureDrive(drive: string, onEvent: (e: MeasureEvent) => void): Promise<void> {
  const on = new Channel<MeasureEvent>();
  on.onmessage = onEvent;
  return invoke<void>("measure_drive", { drive, on });
}

export function startRip(
  drive: string,
  settings: Settings,
  tracks: RipTrack[],
  meta: DiscMetaView,
  onEvent: (e: RipEvent) => void,
): Promise<void> {
  const on = new Channel<RipEvent>();
  on.onmessage = onEvent;
  return invoke<void>("start_rip", { drive, settings, tracks, meta, on });
}

export function cancelRip(drive: string): Promise<void> {
  return invoke<void>("cancel_rip", { drive });
}

export function previewRipName(
  settings: Settings,
  meta: DiscMetaView,
  row: number,
  number: number,
  total: number,
): Promise<string | null> {
  return invoke<string | null>("preview_rip_name", { settings, meta, row, number, total });
}
