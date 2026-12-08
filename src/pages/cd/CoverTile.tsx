import { open } from "@tauri-apps/plugin-dialog";
import { ImagePlus, Images, Search, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { shownCover, useCd } from "../../store/cd";
import { useUi } from "../../store/ui";
import { CovWait } from "./CovWait";
import { COVER_EXTENSIONS, removeCover, takeCovCover, takeCoverFile } from "./cdFlow";

/** The disc's cover: the tile opens a menu (a picture file, or a cover picked on COV), a picture
 *  dropped on the page is taken at once, the × removes it; below, where the picture comes from. */
export function CoverTile() {
  const { t } = useTranslation();
  // plain values: a selector returning a new object would re-render without end
  const looked = useCd((s) => s.cover);
  const own = useCd((s) => s.ownCover);
  const ownFrom = useCd((s) => s.ownFrom);
  const removed = useCd((s) => s.coverRemoved);
  const meta = useCd((s) => s.meta);
  const cover = shownCover({ cover: looked, ownCover: own, coverRemoved: removed });
  const dragging = useUi((s) => s.dragging);
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [waiting, setWaiting] = useState(false);
  const tile = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!menu) return;
    list.current?.querySelector<HTMLElement>("[role=menuitem]")?.focus();
    const away = (e: MouseEvent) => {
      if (!list.current?.contains(e.target as Node)) setMenu(null);
    };
    document.addEventListener("mousedown", away);
    return () => document.removeEventListener("mousedown", away);
  }, [menu]);

  const close = () => {
    setMenu(null);
    tile.current?.focus();
  };

  const chooseFile = async () => {
    const picked = await open({
      multiple: false,
      directory: false,
      filters: [{ name: t("Pictures (JPEG, PNG)"), extensions: COVER_EXTENSIONS }],
    });
    if (typeof picked === "string") await takeCoverFile(picked);
  };
  const onFile = () => {
    close();
    chooseFile().catch((e: unknown) => useUi.getState().notify(String(e)));
  };
  const onCov = () => {
    close();
    setWaiting(true);
    void takeCovCover().finally(() => setWaiting(false));
  };

  const openMenu = () => {
    const r = tile.current?.getBoundingClientRect();
    if (r) setMenu({ x: r.left + 8, y: r.top + r.height - 12 });
  };

  const caption = dragging
    ? t("Drop the picture to use it")
    : cover?.source === "own"
      ? ownFrom
        ? t("From {0}", { 0: ownFrom })
        : t("Own picture")
      : cover
        ? t("From MusicBrainz")
        : t("or drop it here");

  return (
    <div className="cover-col">
      <div className={`cover${cover ? "" : " no-cover"}${dragging ? " dropping" : ""}`}>
        <button
          ref={tile}
          type="button"
          className="cover-pick"
          aria-label={cover ? t("Replace cover") : t("Add cover")}
          aria-haspopup="menu"
          aria-expanded={menu !== null}
          onClick={() => (menu ? setMenu(null) : openMenu())}
          onContextMenu={(e) => {
            e.preventDefault();
            setMenu({ x: e.clientX, y: e.clientY });
          }}
        >
          {cover ? (
            <>
              <img src={cover.src} alt="" />
              <span className="cover-hint" aria-hidden="true">
                <Images size={18} />
                {t("Replace")}
              </span>
            </>
          ) : (
            <span className="cover-add" aria-hidden="true">
              <ImagePlus size={22} />
              {t("Add cover")}
            </span>
          )}
        </button>
        {cover && (
          <button
            type="button"
            className="cover-remove"
            aria-label={t("Remove cover")}
            title={t("Remove cover")}
            onClick={() => void removeCover()}
          >
            <X size={13} />
          </button>
        )}
      </div>
      <p className="cover-caption" aria-live="polite">
        {caption}
      </p>
      {menu && (
        <div
          ref={list}
          className="menu cover-menu"
          style={{ left: menu.x, top: menu.y }}
          role="menu"
          aria-label={cover ? t("Replace cover") : t("Add cover")}
          onKeyDown={(e) => {
            const items = [
              ...(list.current?.querySelectorAll<HTMLElement>("[role=menuitem]") ?? []),
            ];
            const at = items.indexOf(document.activeElement as HTMLElement);
            if (e.key === "Escape" || e.key === "Tab") {
              e.preventDefault();
              close();
            } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              const step = e.key === "ArrowDown" ? 1 : items.length - 1;
              items[(at + step) % items.length]?.focus();
            }
          }}
        >
          <button type="button" role="menuitem" onClick={onFile}>
            <ImagePlus size={15} aria-hidden="true" />
            {t("Choose picture …")}
          </button>
          <hr className="menu-sep" />
          <button type="button" role="menuitem" onClick={onCov}>
            <Search size={15} aria-hidden="true" />
            {t("Choose cover on COV …")}
          </button>
        </div>
      )}
      {waiting && <CovWait artist={meta.artist} album={meta.album} />}
    </div>
  );
}
