import { open } from "@tauri-apps/plugin-dialog";
import { ImagePlus, Images, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { shownCover, useCd } from "../../store/cd";
import { useUi } from "../../store/ui";
import { COVER_EXTENSIONS, removeCover, takeCoverFile } from "./cdFlow";

/** The disc's cover: the tile itself chooses a picture (click, Enter, or drop one on the page),
 *  the × removes it; below, where the picture comes from. */
export function CoverTile() {
  const { t } = useTranslation();
  // three plain values: a selector returning a new object would re-render without end
  const looked = useCd((s) => s.cover);
  const own = useCd((s) => s.ownCover);
  const removed = useCd((s) => s.coverRemoved);
  const cover = shownCover({ cover: looked, ownCover: own, coverRemoved: removed });
  const dragging = useUi((s) => s.dragging);

  const choose = async () => {
    const picked = await open({
      multiple: false,
      directory: false,
      filters: [{ name: t("Pictures (JPEG, PNG)"), extensions: COVER_EXTENSIONS }],
    });
    if (typeof picked === "string") await takeCoverFile(picked);
  };
  const onChoose = () => {
    choose().catch((e: unknown) => useUi.getState().notify(String(e)));
  };

  const caption = dragging
    ? t("Drop the picture to use it")
    : cover?.source === "own"
      ? t("Own picture")
      : cover
        ? t("From MusicBrainz")
        : t("or drop it here");

  return (
    <div className="cover-col">
      <div className={`cover${cover ? "" : " no-cover"}${dragging ? " dropping" : ""}`}>
        <button
          type="button"
          className="cover-pick"
          aria-label={cover ? t("Replace cover") : t("Add cover")}
          onClick={onChoose}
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
    </div>
  );
}
