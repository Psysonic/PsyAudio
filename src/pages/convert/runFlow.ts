import { i18n } from "../../i18n";
import type { Codec } from "../../ipc/bindings/Codec";
import { readFileInfo } from "../../ipc/files";
import { checkExisting, clearRunTitle, type Items, startConversion } from "../../ipc/run";
import { fileKey } from "../../store/cueTracks";
import { useFiles } from "../../store/files";
import { applyEvent, failedItems, newRun, type RunEvent, useRun } from "../../store/run";
import { useSettings } from "../../store/settings";
import { useUi } from "../../store/ui";
import { addFiles, queueInfo } from "./addFiles";

let queued: RunEvent[] = [];
let scheduled = false;

/** Events arrive in bursts: they are applied once per frame, not one render each. */
function enqueue(e: RunEvent) {
  queued.push(e);
  if (scheduled) return;
  scheduled = true;
  requestAnimationFrame(() => {
    scheduled = false;
    const events = queued;
    queued = [];
    const run = useRun.getState().run;
    if (!run) return;
    const next = events.reduce(applyEvent, run);
    useRun.setState({ run: next });
    if (events.some((x) => x.kind === "Finished")) refreshInfo();
  });
}

/** After a run, tags and lengths may have changed (tag tools, ReplayGain): read them again. */
function refreshInfo() {
  // tracks from a CUE file have their tags from there, and a run does not change them
  const files = useFiles.getState().files.filter((f) => !f.cue);
  if (files.length === 0) return;
  void readFileInfo(
    files.map((f) => [f.id, f.path]),
    queueInfo,
  );
}

/** Starts the run right away (the overwrite question is answered or not needed). */
export async function launch(
  items: Items,
  codec: Codec,
  keepStructure: boolean,
  overwrite: string[],
): Promise<void> {
  const settings = useSettings.getState().settings;
  if (!settings) return;
  if (useRun.getState().run?.elapsed === null) {
    useUi.getState().notify(i18n.t("A conversion is already running – wait for it or cancel it"));
    return;
  }
  const seconds = new Map(useFiles.getState().files.map((f) => [fileKey(f), f.info?.seconds ?? 0]));
  const audioSecs = items.reduce((sum, i) => sum + (seconds.get(fileKey(i)) ?? 0), 0);
  // the run view (on the converter page) shows at once; title and threads follow from Rust
  useRun.setState({
    run: newRun({ title: "", target: "", threads: 1, split: false }, items, audioSecs),
  });
  useUi.getState().setPage("convert");
  try {
    const info = await startConversion(settings, items, codec, keepStructure, overwrite, enqueue);
    const run = useRun.getState().run;
    if (run) useRun.setState({ run: { ...run, ...info } });
  } catch (e) {
    useRun.setState({ run: null });
    useUi.getState().notify(String(e));
  }
}

/** "Convert": checks first, asks about existing targets (useRun.ask), then starts. */
export async function convert(items: Items, codec: Codec, keepStructure = false): Promise<void> {
  const settings = useSettings.getState().settings;
  if (!settings) return;
  try {
    const paths = await checkExisting(settings, items, codec, keepStructure);
    if (paths.length > 0) {
      useRun.setState({ ask: { items, codec, keepStructure, paths } });
      return;
    }
  } catch (e) {
    useUi.getState().notify(String(e));
    return;
  }
  await launch(items, codec, keepStructure, []);
}

/** "Done": back to the list. */
export function closeRun() {
  useRun.setState({ run: null });
  void clearRunTitle();
}

/** "Convert failed files again": the list holds the failed files only. */
export async function retryFailed(t: (key: string) => string) {
  const run = useRun.getState().run;
  if (!run) return;
  const failed = failedItems(run);
  closeRun();
  const keep = new Set(failed.map(fileKey));
  const files = useFiles.getState();
  useFiles.setState({
    files: files.files.filter((f) => keep.has(fileKey(f))),
    selected: new Set(),
  });
  // files that left the list meanwhile come back, with their batch folder
  const present = new Set(useFiles.getState().files.map(fileKey));
  const missing = failed.filter((i) => !present.has(fileKey(i)));
  for (const root of new Set(missing.map((i) => i.root))) {
    const paths = missing.filter((i) => i.root === root).map((i) => i.cue?.sheet ?? i.path);
    await addFiles([...new Set(paths)], root);
  }
  useUi
    .getState()
    .notify(t("Failed files are back in the list – adjust the settings and convert again"));
}
