import { invoke } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

/** A newer version on GitHub: its number, the running version, its release notes and the handle
 * that installs it. */
export interface Offer {
  version: string;
  current: string;
  notes: string;
  update: Update;
}

/** The release's latest.json, read by the updater plugin; null when this version is current. */
export async function findUpdate(): Promise<Offer | null> {
  const update = await check();
  return update
    ? { version: update.version, current: update.currentVersion, notes: update.body ?? "", update }
    : null;
}

export type InstallEvent =
  | { kind: "Started"; total: number }
  | { kind: "Progress"; bytes: number }
  | { kind: "Finished" };

/** Downloads, checks the signature against the built-in public key and installs. On Windows the
 * installer closes PsyAudio and starts it again; elsewhere `restart` does that. */
export function install(offer: Offer, on: (e: InstallEvent) => void): Promise<void> {
  return offer.update.downloadAndInstall((ev) => {
    if (ev.event === "Started") on({ kind: "Started", total: ev.data.contentLength ?? 0 });
    else if (ev.event === "Progress") on({ kind: "Progress", bytes: ev.data.chunkLength });
    else on({ kind: "Finished" });
  });
}

export function restart(): Promise<void> {
  return relaunch();
}

/** The release page of `version` on GitHub, in the browser. */
export function openReleasePage(version: string): Promise<void> {
  return invoke<void>("open_release_page", { version });
}

/** The highlights of `version` from its release's whats-new.md (cached per version); null without
 * a connection or without the file. */
export async function fetchHighlights(version: string): Promise<string | null> {
  try {
    return (await invoke<string | null>("whats_new_highlights", { version })) ?? null;
  } catch {
    return null;
  }
}
