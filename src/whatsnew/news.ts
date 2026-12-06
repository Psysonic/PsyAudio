import changelogMd from "../../CHANGELOG.md?raw";
import whatsNewMd from "../../WHATS_NEW.md?raw";
import type { UpdateSettings } from "../ipc/bindings/UpdateSettings";
import { fetchHighlights } from "../ipc/update";
import { useSettings } from "../store/settings";
import { useUi } from "../store/ui";
import { type Section, section } from "./notes";

/** The highlights of this version (WHATS_NEW.md), built into the app. */
export function highlights(version = __APP_VERSION__): Section | null {
  return section(whatsNewMd, version);
}

/** The highlights shown on the page, as in Psysonic: from the release's whats-new.md asset
 * (fetched once per version, then cached), else the text built into the app. A development build
 * reads the working copy only. The date comes from the built-in header. */
export async function resolveHighlights(
  version = __APP_VERSION__,
  { dev = import.meta.env.DEV, fetch = fetchHighlights } = {},
): Promise<Section | null> {
  const built = highlights(version);
  if (dev) return built;
  const remote = (await fetch(version))?.trim();
  return remote ? { date: built?.date ?? null, body: remote } : built;
}

/** The changelog section of this version (CHANGELOG.md), built into the app. */
export function changelog(version = __APP_VERSION__): Section | null {
  return section(changelogMd, version);
}

/** The sidebar points to what is new: switched on, there is something for this version, and it
 * was neither opened nor dismissed. */
export function newsDue(u: UpdateSettings, version: string, hasNews: boolean): boolean {
  return u.show_news && hasNews && u.news_seen !== version;
}

/** Opened or dismissed: the hint goes until the next version. */
export function markSeen(version = __APP_VERSION__): void {
  useSettings.getState().update((s) => {
    s.update.news_seen = version;
  });
}

/** Opens the page "What's new"; the hint has done its job. */
export function openNews(version = __APP_VERSION__): void {
  markSeen(version);
  useUi.getState().setPage("whatsnew");
}

/** A fresh install has nothing new to tell: only an update shows the hint. */
export function firstStart(setupDone: boolean, version = __APP_VERSION__): void {
  if (setupDone) return;
  const u = useSettings.getState().settings?.update;
  if (u && u.news_seen !== version) markSeen(version);
}
