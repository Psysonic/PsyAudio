import type { UpdateSettings } from "../ipc/bindings/UpdateSettings";
import { findUpdate, install, restart } from "../ipc/update";
import { runningRips, useCd } from "../store/cd";
import { useRun } from "../store/run";
import { useSettings } from "../store/settings";
import { useUpdate } from "../store/update";

/** The local day, "YYYY-MM-DD". */
export function today(now: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}`;
}

/** Whether the start should look for a new version: switched on, not yet today. */
export function dueAtStart(u: UpdateSettings, now: Date): boolean {
  return u.auto_check && u.last_check !== today(now);
}

/** The release notes as short lines: the list items of the changelog section, without links. */
export function noteLines(notes: string, max = 8): string[] {
  return notes
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => /^[-*] /.test(l))
    .map((l) =>
      l
        .slice(2)
        .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
        .replace(/[*_`]/g, ""),
    )
    .slice(0, max);
}

/** A rip (on any drive) or a conversion is running: nothing is installed until it is over. */
export function workRunning(): boolean {
  const run = useRun.getState().run;
  return (run !== null && run.elapsed === null) || runningRips(useCd.getState()).length > 0;
}

async function look(): Promise<boolean> {
  const offer = await findUpdate();
  useSettings.getState().update((s) => {
    s.update.last_check = today(new Date());
  });
  if (!offer) return false;
  useUpdate.setState({ offer, phase: "idle", error: null });
  return true;
}

/** At the start, at most once a day: a newer version that was not skipped opens the dialog.
 * Without internet or on any failure it stays silent and tries again the next day. */
export async function checkAtStart(now = new Date()): Promise<void> {
  const u = useSettings.getState().settings?.update;
  if (!u || !dueAtStart(u, now)) return;
  try {
    if (!(await look())) return;
    const offer = useUpdate.getState().offer;
    if (offer && offer.version !== u.skipped) useUpdate.setState({ open: true });
  } catch {
    // no network or GitHub not reachable: the next start tries again
  }
}

/** "Check now" in the settings: also offers a skipped version, and says what it found. */
export async function checkNow(): Promise<void> {
  useUpdate.setState({ checking: true, result: null });
  try {
    const found = await look();
    useUpdate.setState(found ? { open: true } : { result: { kind: "current" } });
  } catch (e) {
    useUpdate.setState({ result: { kind: "failed", reason: String(e) } });
  } finally {
    useUpdate.setState({ checking: false });
  }
}

/** "Later": the dialog closes; the next day's start asks again. */
export function later(): void {
  useUpdate.setState({ open: false });
}

/** "Skip this version": this version is never offered again at the start. */
export function skip(): void {
  const version = useUpdate.getState().offer?.version;
  if (!version) return;
  useSettings.getState().update((s) => {
    s.update.skipped = version;
  });
  useUpdate.setState({ open: false });
}

/** "Update now": download, check, install; never while a rip or a conversion runs. */
export async function installNow(): Promise<void> {
  const offer = useUpdate.getState().offer;
  if (!offer || workRunning()) return;
  useUpdate.setState({ phase: "downloading", got: 0, total: 0, error: null });
  try {
    await install(offer, (e) => {
      if (e.kind === "Started") useUpdate.setState({ total: e.total });
      else if (e.kind === "Progress") useUpdate.setState((s) => ({ got: s.got + e.bytes }));
      else useUpdate.setState({ phase: "checking" });
    });
    useUpdate.setState({ phase: "done" });
  } catch (e) {
    // the dialog says it in words; the plugin's own text goes behind "Details"
    useUpdate.setState({ phase: "failed", error: String(e) });
  }
}

/** "Update when finished": installs as soon as the rip or conversion is over. */
export function installWhenFree(): void {
  if (workRunning()) useUpdate.setState({ queued: true });
  else void installNow();
}

/** Called whenever a rip or a conversion ends: a waiting update starts now. */
export function afterWork(): void {
  if (!useUpdate.getState().queued || workRunning()) return;
  useUpdate.setState({ queued: false });
  void installNow();
}

export function restartNow(): Promise<void> {
  return restart();
}
