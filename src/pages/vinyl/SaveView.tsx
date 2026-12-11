import {
  Check as CheckIcon,
  ChevronLeft,
  ChevronRight,
  Disc,
  FileAudio,
  FolderOpen,
  RotateCcw,
  Square,
  TriangleAlert,
} from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { fmtLen } from "../../format";
import { plural } from "../../i18n";
import { revealFile } from "../../ipc/files";
import { openFolder } from "../../ipc/naming";
import { vinylPreviewName } from "../../ipc/vinyl";
import { FooterBar } from "../../shell/FooterBar";
import { useSettings } from "../../store/settings";
import { useUi } from "../../store/ui";
import { currentCheck, sideState, useVinyl } from "../../store/vinyl";
import { Check, Hint, Select } from "../../ui/controls";
import { RipFolderField, RipFormatPanel, RipSchemeEditor, SavedAs } from "../cd/RipPanels";
import { trackName } from "./CheckView";
import { cleanText } from "./CleanView";
import {
  backToClean,
  cancelSave,
  chosenClean,
  goNextSide,
  isSaved,
  nextOpenSide,
  startSave,
} from "./cleanFlow";
import { isOff, saveAlbum, sideTracks, trackBounds } from "./cleanSave";
import { nextAlbum, remember } from "./vinylFlow";

/** The side being saved: album, tracks with their state, and the result once it came. */
export function SaveView() {
  const { t } = useTranslation();
  const side = useVinyl((s) => s.side);
  const album = useVinyl((s) => s.album);
  const check = useVinyl((s) => currentCheck(sideState(s, s.side)));
  const save = useVinyl((s) => sideState(s, s.side).save);
  const ticks = useVinyl((s) => sideState(s, s.side).ticks);
  if (!check?.review) return null;
  const bounds = trackBounds(check.review, check.cuts);
  const titles = album?.sides.find((x) => x.name === side)?.tracks ?? [];
  const f = save?.finished;
  const clean = chosenClean();
  const facts = [
    album ? [album.artist, album.year, album.format].filter(Boolean).join(" · ") : null,
    t("Side {0}", { 0: side }),
    t(plural(bounds.length, "1 track", "{0} tracks"), { 0: String(bounds.length) }),
  ].filter(Boolean);
  return (
    <div className="vinyl-check vinyl-save">
      <div className="vinyl-save-head">
        <span className="vinyl-cover" aria-hidden="true">
          <Disc size={26} />
        </span>
        <div>
          <h2>{album?.album || t("Without an album")}</h2>
          <p className="muted">{facts.join(" · ")}</p>
        </div>
      </div>
      {f && !f.cancelled && f.failed === 0 && (
        <div className="vinyl-done" role="status">
          <span className="vinyl-done-icon" aria-hidden="true">
            <CheckIcon size={20} />
          </span>
          <div>
            <h3>{t("Side {0} is saved", { 0: side })}</h3>
            <p>
              {[
                t(plural(f.saved, "1 track", "{0} tracks"), { 0: String(f.saved) }),
                isOff(clean) ? t("not cleaned") : cleanText(clean, t),
                f.raw_removed ? t("Recording moved to the recycle bin") : null,
                f.raw_kept ? t("Recording kept") : null,
              ]
                .filter(Boolean)
                .join(" · ")}
            </p>
          </div>
          {f.raw_kept && (
            <button
              type="button"
              className="btn"
              onClick={() =>
                revealFile(f.raw_kept ?? "").catch((e: unknown) =>
                  useUi.getState().notify(String(e)),
                )
              }
            >
              <FileAudio size={16} />
              {t("Show recording")}
            </button>
          )}
          {f.folder && (
            <button
              type="button"
              className="btn"
              onClick={() =>
                openFolder(f.folder ?? "").catch((e: unknown) => useUi.getState().notify(String(e)))
              }
            >
              <FolderOpen size={16} />
              {t("Open folder")}
            </button>
          )}
        </div>
      )}
      {f && f.failed > 0 && (
        <div className="vinyl-problem" role="alert">
          <TriangleAlert size={16} />
          <span>
            {t(
              plural(
                f.failed,
                "1 track could not be saved. The recording stays; details are in the log.",
                "{0} tracks could not be saved. The recording stays; details are in the log.",
              ),
              { 0: String(f.failed) },
            )}
          </span>
        </div>
      )}
      {f?.cancelled && (
        <p className="vinyl-note" role="status">
          {t("Saving was stopped. The recording stays.")}
        </p>
      )}
      {save?.error && (
        <div className="vinyl-problem" role="alert">
          <TriangleAlert size={16} />
          <span>{save.error}</span>
        </div>
      )}
      <table className="tracks vinyl-save-table">
        <caption className="sr-only">{t("Tracks of side {0}", { 0: side })}</caption>
        <thead>
          <tr>
            <th scope="col">#</th>
            <th scope="col">{t("Title")}</th>
            <th scope="col" className="num">
              {t("Length")}
            </th>
            <th scope="col">{t("Status")}</th>
          </tr>
        </thead>
        <tbody>
          {bounds.map((b, k) => {
            const row = save?.rows[k];
            const running = save?.running && row && !row.done && !row.problem && row.fraction > 0;
            return (
              // biome-ignore lint/suspicious/noArrayIndexKey: a track is known by its number
              <tr key={k} className={running ? "sel" : undefined}>
                <td className="mono muted">{trackName(album, side, k)}</td>
                <td>{titles[k]?.title || t("Track {0}", { 0: String(k + 1) })}</td>
                <td className="num mono">{fmtLen(b.to - b.from)}</td>
                <td>
                  {row?.done ? (
                    <span className="chip ok">
                      <CheckIcon size={12} aria-hidden="true" />
                      {t("saved")}
                    </span>
                  ) : row?.problem ? (
                    <span className="chip bad" title={row.problem}>
                      <TriangleAlert size={12} aria-hidden="true" />
                      {t("failed")}
                    </span>
                  ) : running ? (
                    <span className="vinyl-progress">
                      <progress
                        max={1}
                        value={row.fraction}
                        aria-label={t("Track {0}", { 0: String(k + 1) })}
                      />
                      {Math.round(row.fraction * 100)} %
                    </span>
                  ) : (
                    <span className="muted">
                      {save?.running
                        ? t("waiting")
                        : (ticks?.[k] ?? true) && !isOff(clean)
                          ? t("cleaned when saved")
                          : t("saved as recorded")}
                    </span>
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {f && !f.cancelled && f.failed === 0 && (
        <p className="muted">
          {t("A short text file beside the tracks says how the side was recorded.")}
        </p>
      )}
    </div>
  );
}

/** Format, folder, naming and what else is saved, in the right column. */
export function SavePanel() {
  const { t } = useTranslation();
  const s = useSettings((x) => x.settings);
  const update = useSettings((x) => x.update);
  const side = useVinyl((x) => x.side);
  const album = useVinyl((x) => x.album);
  const numbering = useVinyl((x) => x.numbering);
  const keepRaw = useVinyl((x) => x.keepRaw);
  const fromFile = useVinyl((x) => sideState(x, x.side).fromFile);
  const check = useVinyl((x) => currentCheck(sideState(x, x.side)));
  const running = useVinyl((x) => sideState(x, x.side).save?.running ?? false);
  const [path, setPath] = useState<string | null>(null);
  const review = check?.review;
  useEffect(() => {
    if (!s || !review || !check) return;
    const [first] = sideTracks(album, side, trackBounds(review, check.cuts), [true], 0, (k) =>
      t("Track {0}", { 0: String(k + 1) }),
    );
    if (!first) return;
    let live = true;
    const timer = setTimeout(() => {
      vinylPreviewName(s, saveAlbum(album), first, numbering)
        .then((p) => live && setPath(p))
        .catch(() => live && setPath(null));
    }, 150);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [s, album, side, review, check, numbering, t]);
  if (!s) return null;
  return (
    <fieldset className="vinyl-panel vinyl-save-panel" disabled={running}>
      <section className="tile-section">
        <h3>{t("Format")}</h3>
        <RipFormatPanel />
        <Hint>{t("The same as for the CD ripper.")}</Hint>
      </section>
      <section className="tile-section">
        <h3>{t("Save to")}</h3>
        <RipFolderField />
        <Hint>{t("All sides of the album go into the same folder.")}</Hint>
      </section>
      <section className="tile-section">
        <h3>{t("Naming")}</h3>
        <RipSchemeEditor />
        <Select
          label={t("Track numbers in the file name")}
          value={numbering}
          options={[
            ["position", t("As on the record (A1, A2)")],
            ["running", t("Counted through (01, 02)")],
          ]}
          onChange={(n) => {
            useVinyl.setState({ numbering: n });
            remember((x) => {
              x.numbering = n;
            });
          }}
        />
        <SavedAs path={path} />
      </section>
      <section className="tile-section">
        <h3>{t("Cover and recording")}</h3>
        <Check
          label={t("Embed cover in files")}
          checked={s.rip.embed_art}
          onChange={(v) =>
            update((x) => {
              x.rip.embed_art = v;
            })
          }
        />
        <Check
          label={t("Save the cover in the album folder")}
          checked={s.rip.folder_jpg}
          onChange={(v) =>
            update((x) => {
              x.rip.folder_jpg = v;
            })
          }
        />
        {album?.source !== "MusicBrainz" && (
          <Hint>{t("The cover comes from MusicBrainz; this album has none from there.")}</Hint>
        )}
        {!fromFile && (
          <>
            <Check
              label={t("Keep the recording of the side")}
              checked={keepRaw}
              onChange={(v) => {
                useVinyl.setState({ keepRaw: v });
                remember((x) => {
                  x.keep_raw = v;
                });
              }}
            />
            <Hint>
              {t(
                "Otherwise it goes to the recycle bin once every track is saved. A file you took stays in any case.",
              )}
            </Hint>
          </>
        )}
      </section>
    </fieldset>
  );
}

/** The footer of saving: back, save, stop, on to the next side. */
export function SaveFooter() {
  const { t } = useTranslation();
  const side = useVinyl((s) => s.side);
  const save = useVinyl((s) => sideState(s, s.side).save);
  useVinyl((s) => s.sides);
  const untitled = (k: number) => t("Track {0}", { 0: String(k + 1) });
  if (save?.running) {
    const done = save.rows.filter((r) => r.done || r.problem).length;
    return (
      <FooterBar
        summary={t("Track {0} of {1}", {
          0: String(Math.min(done + 1, save.rows.length)),
          1: String(save.rows.length),
        })}
      >
        <button type="button" className="btn" onClick={() => void cancelSave()}>
          <Square size={16} />
          {t("Cancel")}
        </button>
      </FooterBar>
    );
  }
  if (isSaved(side)) {
    const next = nextOpenSide();
    const nextState = next ? sideState(useVinyl.getState(), next) : null;
    return (
      <FooterBar summary={next ? "" : t("Every side is saved.")}>
        {next && (
          <button type="button" className="btn primary" onClick={() => void goNextSide()}>
            <ChevronRight size={16} />
            {nextState?.recorded
              ? t("Next: side {0}", { 0: next })
              : t("Record side {0}", { 0: next })}
          </button>
        )}
        {!next && (
          <button type="button" className="btn primary" onClick={nextAlbum}>
            <Disc size={16} />
            {t("Next album")}
          </button>
        )}
      </FooterBar>
    );
  }
  const failed = !!save?.finished && (save.finished.failed > 0 || save.finished.cancelled);
  return (
    <FooterBar summary={t("The recording stays until saved.")}>
      <button type="button" className="btn" onClick={backToClean}>
        <ChevronLeft size={16} />
        {t("Back to cleaning")}
      </button>
      <button type="button" className="btn primary" onClick={() => void startSave(untitled)}>
        {failed ? <RotateCcw size={16} /> : <CheckIcon size={16} />}
        {failed ? t("Save side {0} again", { 0: side }) : t("Save side {0}", { 0: side })}
      </button>
    </FooterBar>
  );
}
