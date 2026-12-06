import { Disc3 } from "lucide-react";
import { type KeyboardEvent, useRef } from "react";
import { useTranslation } from "react-i18next";
import { plural } from "../../i18n";
import {
  allDiscs,
  type DriveDisc,
  ripProgress,
  showDrive,
  shownCover,
  useCd,
} from "../../store/cd";

/** What a drive's tab says, also to the screen reader. */
export function tabLabel(
  name: string,
  d: DriveDisc,
  t: (k: string, v?: Record<string, string>) => string,
): { title: string; detail: string; label: string } {
  const title = d.disc ? d.meta.album || t("Unknown album") : t("No CD read");
  const n = d.disc?.tracks.length ?? 0;
  let detail = d.disc ? t(plural(n, "1 track", "{0} tracks"), { 0: String(n) }) : "";
  if (d.reading) detail = t("Reading the CD …");
  if (d.rip?.running) {
    const ticked = d.selected.filter(Boolean).length;
    const done = d.rows.filter((r, i) => d.selected[i] && r.status).length;
    const track = t("Track {0} of {1}", {
      0: String(Math.min(ticked, done + 1)),
      1: String(ticked),
    });
    detail = `${track} · ${Math.round(ripProgress(d) * 100)} %`;
  } else if (d.rip?.summary) {
    detail = t("Rip finished");
  }
  const label = [t("Drive {d}", { d: name }), title, detail].filter(Boolean).join(", ");
  return { title, detail, label };
}

/** One tab per drive (shown from two drives on): album and progress; the arrow keys move
 *  between them. Each drive keeps its own disc, cover, titles and rip. */
export function DriveTabs() {
  const { t } = useTranslation();
  // a new array on every change is fine here: the tabs re-render with the disc anyway
  const state = useCd();
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const list = allDiscs(state);
  if (list.length < 2) return null;
  const current = list.findIndex(({ drive }) => drive.id === state.drive);

  const onKey = (e: KeyboardEvent, i: number) => {
    const last = list.length - 1;
    const next =
      e.key === "ArrowRight"
        ? (i + 1) % list.length
        : e.key === "ArrowLeft"
          ? (i - 1 + list.length) % list.length
          : e.key === "Home"
            ? 0
            : e.key === "End"
              ? last
              : -1;
    if (next < 0) return;
    e.preventDefault();
    const id = list[next]?.drive.id;
    if (id) showDrive(id);
    refs.current[next]?.focus();
  };

  return (
    <div className="drive-tabs" role="tablist" aria-label={t("CD drives")}>
      {list.map(({ drive, disc }, i) => {
        const on = i === current;
        const { title, detail, label } = tabLabel(drive.name, disc, t);
        const cover = shownCover(disc);
        const progress = disc.rip?.running ? ripProgress(disc) : null;
        return (
          <button
            key={drive.id}
            ref={(el) => {
              refs.current[i] = el;
            }}
            type="button"
            role="tab"
            id={`drive-tab-${drive.id}`}
            aria-selected={on}
            aria-controls="cd-drive-panel"
            aria-label={label}
            tabIndex={on ? 0 : -1}
            className={on ? "drive-tab on" : "drive-tab"}
            onClick={() => showDrive(drive.id)}
            onKeyDown={(e) => onKey(e, i)}
          >
            <span className="drive-thumb" aria-hidden="true">
              {cover ? <img src={cover.src} alt="" /> : <Disc3 size={18} />}
            </span>
            <span className="drive-text" aria-hidden="true">
              <b>
                {drive.name} {title}
              </b>
              <small>
                {progress !== null && (
                  <span className="prog tiny">
                    <i style={{ width: `${progress * 100}%` }} />
                  </span>
                )}
                {detail}
              </small>
            </span>
          </button>
        );
      })}
    </div>
  );
}
