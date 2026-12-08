import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { demoBatch, demoCd, demoFiles } from "./demo";
import { plural, resolveLanguage, setLanguage } from "./i18n";
import { demoState, loadSettings } from "./ipc/commands";
import { refreshEncode } from "./ipc/encode";
import { frontendReady, onDragState, onFilesAdded } from "./ipc/events";
import { loadNamingOptions } from "./ipc/naming";
import { BatchPage } from "./pages/batch/BatchPage";
import { CdPage } from "./pages/cd/CdPage";
import { coverDrop, takeCoverFile } from "./pages/cd/cdFlow";
import { addFiles } from "./pages/convert/addFiles";
import { ConvertPage } from "./pages/convert/ConvertPage";
import { OverwriteQuestion } from "./pages/convert/OverwriteQuestion";
import { SettingsPage } from "./pages/settings/SettingsPage";
import { firstPage, SetupPage } from "./pages/setup/SetupPage";
import { VinylPage } from "./pages/vinyl/VinylPage";
import { CloseDialog } from "./shell/CloseDialog";
import { Sidebar } from "./shell/Sidebar";
import { Toast } from "./shell/Toast";
import { firstFolder, useBatch } from "./store/batch";
import { runningRips, useCd } from "./store/cd";
import { loadEffectCatalogue } from "./store/effects";
import { useEncode } from "./store/encode";
import { useFiles } from "./store/files";
import { useRun } from "./store/run";
import "./shell/shell.css";
import { useSettings } from "./store/settings";
import { type Page, useUi } from "./store/ui";
import { applyTheme } from "./theme";
import { UpdateDialog } from "./update/UpdateDialog";
import { checkAtStart } from "./update/updateFlow";
import { firstStart } from "./whatsnew/news";
import { WhatsNewPage } from "./whatsnew/WhatsNewPage";

/** `--demo=<page>` names (German, as on the command line) to pages. */
const DEMO_PAGES: Record<string, Page> = {
  konverter: "convert",
  stapel: "batch",
  cd: "cd",
  einstellungen: "settings",
  einrichtung: "setup",
};

export function App() {
  const { t } = useTranslation();
  const settings = useSettings((s) => s.settings);
  const page = useUi((s) => s.page);
  const fileCount = useFiles((s) => s.files.length);
  const ffmpeg = useEncode((s) => s.ffmpeg);
  // the running conversion in the sidebar, as a line with a bar
  const runTitle = useRun((s) =>
    s.run && s.run.elapsed === null ? s.run.title || t("Converting …") : null,
  );
  const runProgress = useRun((s) => s.run?.maxOverall ?? 0);
  const runJob = runTitle ? { label: runTitle, progress: runProgress } : null;
  // the rip in the sidebar too (it may run during a conversion)
  // (every drive's rip as one line; plain numbers, so the selectors stay stable)
  const ripCount = useCd((s) => runningRips(s).length);
  const ripDone = useCd((s) => {
    const rips = runningRips(s);
    return rips.length ? rips.reduce((sum, r) => sum + r.progress, 0) / rips.length : 0;
  });
  const ripLabel = t(plural(ripCount, "Ripping CD", "Ripping {0} CDs"), { 0: String(ripCount) });
  const jobs = [
    ...(runJob ? [runJob] : []),
    ...(ripCount > 0 ? [{ label: ripLabel, progress: ripDone }] : []),
  ];
  const lang = settings?.lang;
  const tools = settings ? JSON.stringify(settings.tools) : undefined;

  useEffect(() => {
    // listen first, then load the settings, then show the window with its theme and language
    const listeners = [
      onFilesAdded((e) => {
        // a folder dropped on the batch page becomes its source, a picture on the CD page the
        // disc's cover; everything else goes to the converter
        void (async () => {
          if (e.source === "drop" && useUi.getState().page === "cd") {
            const picture = coverDrop(e.paths);
            if (picture) {
              await takeCoverFile(picture);
              return;
            }
          }
          if (e.source === "drop" && useUi.getState().page === "batch") {
            const folder = await firstFolder(e.paths);
            if (folder) {
              useBatch.setState({ folder });
              return;
            }
          }
          useUi.getState().setPage("convert");
          await addFiles(e.paths);
        })();
      }),
      onDragState((e) => useUi.getState().setDragging(e.active)),
    ];
    loadNamingOptions().catch((e: unknown) => useUi.getState().notify(String(e)));
    let demoPage: Page | undefined;
    demoState()
      .then((demo) => {
        const target = demo ? DEMO_PAGES[demo.page] : undefined;
        demoPage = target;
        if (target) useUi.getState().setPage(target);
        const en = (demo?.lang ?? "de") !== "de";
        if (target === "convert")
          useFiles.setState({ files: demoFiles(en), selected: new Set([2]) });
        if (target === "batch") useBatch.setState(demoBatch(en));
        if (target === "cd") useCd.setState(demoCd(en));
      })
      .then(loadSettings)
      .then(({ settings, warning }) => {
        useSettings.getState().load(settings);
        // a fresh install has nothing new to point to; an update does
        firstStart(settings.setup_done);
        // the first start opens the setup (a demo shows the page it names)
        const first = demoPage ? null : firstPage(settings.setup_done);
        if (first) useUi.getState().setPage(first);
        if (warning) useUi.getState().notify(warning);
        // a new version: looked for a few seconds after the start, never in the sample mode
        if (!demoPage) setTimeout(() => void checkAtStart(), 4000);
      })
      .catch((e: unknown) => useUi.getState().notify(String(e)))
      .finally(() => {
        void frontendReady().then((paths) => addFiles(paths));
      });
    return () => {
      for (const l of listeners) void l.then((un) => un());
    };
  }, []);

  useEffect(() => {
    if (!settings) return;
    applyTheme(settings.dark);
    void setLanguage(resolveLanguage(settings.lang));
  }, [settings]);

  // format lists in the current language, FFmpeg's state and missing programs; again when the
  // language or a program path changes
  // biome-ignore lint/correctness/useExhaustiveDependencies: lang and tools stand for the settings parts that matter
  useEffect(() => {
    const s = useSettings.getState().settings;
    if (!s) return;
    // Rust's language first: format and effect names come from there
    refreshEncode(s)
      .then(loadEffectCatalogue)
      .catch((e: unknown) => useUi.getState().notify(String(e)));
  }, [lang, tools]);

  if (!settings) return null;

  const pages = {
    convert: <ConvertPage />,
    batch: <BatchPage />,
    cd: <CdPage />,
    vinyl: <VinylPage />,
    settings: <SettingsPage />,
    setup: <SetupPage />,
    whatsnew: <WhatsNewPage />,
  };

  return (
    <div className="app">
      <Sidebar
        counts={{ convert: fileCount }}
        jobs={jobs}
        ffmpeg={ffmpeg === undefined ? undefined : ffmpeg !== null}
      />
      <main>{pages[page]}</main>
      <OverwriteQuestion />
      <CloseDialog />
      <UpdateDialog />
      <Toast />
    </div>
  );
}
