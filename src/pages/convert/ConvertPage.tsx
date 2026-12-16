import { Play, Scissors, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { fmtLen } from "../../format";
import { plural } from "../../i18n";
import { useNaming } from "../../ipc/naming";
import { FooterBar } from "../../shell/FooterBar";
import { PageHeader } from "../../shell/PageHeader";
import { SidePanel } from "../../shell/SidePanel";
import { StepTiles, type Tile } from "../../shell/StepTiles";
import { toItem } from "../../store/cueTracks";
import { type EffectEntry, useEffects } from "../../store/effects";
import { useEncode } from "../../store/encode";
import { useFiles } from "../../store/files";
import { useRun } from "../../store/run";
import { useSettings } from "../../store/settings";
import { DropZone } from "./DropZone";
import "./convert.css";
import { EffectsPanel } from "./EffectsPanel";
import { FileList } from "./FileList";
import { FormatPanel } from "./FormatPanel";
import { NamingPanel } from "./NamingPanel";
import { OpenMenu, pickCue, pickFiles } from "./OpenMenu";
import { RunView } from "./RunView";
import { convert } from "./runFlow";
import { SavePanel } from "./SavePanel";
import { codecSummary, effectsSummary, namingSummary, saveSummary } from "./summary";
import { useCueMode } from "./useCueMode";

/** Stable empty list while the effect catalogue loads (a new [] each render would re-render). */
const NO_ENTRIES: EffectEntry[] = [];

export function ConvertPage() {
  const { t } = useTranslation();
  const files = useFiles((s) => s.files);
  const selected = useFiles((s) => s.selected);
  const removeSelected = useFiles((s) => s.removeSelected);
  const clear = useFiles((s) => s.clear);
  const settings = useSettings((s) => s.settings);
  const { mode, split } = useCueMode();
  const run = useRun((s) => s.run);
  const options = useEncode((s) => s.options);
  const naming = useNaming((s) => s.options);
  const effectEntries = useEffects((s) => s.catalogue?.entries ?? NO_ENTRIES);
  if (!settings) return null;
  if (run) {
    return (
      <div className="page">
        <RunView run={run} />
      </div>
    );
  }

  const tiles: Tile[] = [
    {
      id: "format",
      title: t("Format"),
      summary: split
        ? t("Without re-encoding")
        : codecSummary(settings.codec, settings.enc, options, t),
    },
    { id: "save", title: t("Save to"), summary: saveSummary(settings, t) },
    { id: "naming", title: t("Naming"), summary: namingSummary(settings, naming, t) },
    {
      id: "effects",
      title: t("Effects"),
      summary: effectsSummary(settings.effects, effectEntries, t),
    },
  ];
  const titles = Object.fromEntries(tiles.map((x) => [x.id, x.title]));
  const seconds = files.reduce((sum, f) => sum + (f.info?.seconds ?? 0), 0);

  const count =
    files.length > 0 && files.every((f) => f.cue)
      ? plural(files.length, "1 track · {1}", "{0} tracks · {1}")
      : plural(files.length, "{0} file · {1}", "{0} files · {1}");

  return (
    <div className="page">
      <div className="page-main">
        <PageHeader title={t("Convert")} page="convert" firstTile="format">
          <OpenMenu />
          <button
            type="button"
            className="btn"
            disabled={selected.size === 0}
            onClick={removeSelected}
          >
            <X size={16} />
            {t("Remove")}
          </button>
          <button type="button" className="btn" disabled={files.length === 0} onClick={clear}>
            {t("Clear list")}
          </button>
        </PageHeader>
        <StepTiles page="convert" tiles={tiles} />
        <div className="content">
          {files.length > 0 ? (
            <FileList />
          ) : (
            <DropZone onPick={() => void pickFiles()} onPickCue={() => void pickCue()} />
          )}
        </div>
        <FooterBar
          summary={
            <b>
              {t(count, {
                0: String(files.length),
                1: fmtLen(seconds),
              })}
            </b>
          }
        >
          <button
            type="button"
            className="btn primary"
            disabled={files.length === 0}
            onClick={() => {
              const items = files.map((f) => toItem(f, mode));
              void convert(items, settings.codec);
            }}
          >
            {split ? <Scissors size={16} /> : <Play size={16} />}
            {split ? t("Split") : t("Convert")}
          </button>
        </FooterBar>
      </div>
      <SidePanel page="convert" titles={titles}>
        {(tile) => {
          if (tile === "format") return <FormatPanel field="codec" />;
          if (tile === "save") return <SavePanel />;
          if (tile === "naming") return <NamingPanel />;
          if (tile === "effects") return <EffectsPanel />;
          return <p className="empty">{titles[tile]}</p>;
        }}
      </SidePanel>
    </div>
  );
}
