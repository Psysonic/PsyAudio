import { FileDown } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useUi } from "../../store/ui";

/** The empty converter list: drop files here or pick them (as in the egui version). */
export function DropZone({ onPick, onPickCue }: { onPick: () => void; onPickCue: () => void }) {
  const { t } = useTranslation();
  const dragging = useUi((s) => s.dragging);
  return (
    <div className="drop-wrap">
      <div className={dragging ? "drop over" : "drop"}>
        <FileDown size={44} strokeWidth={1.6} />
        <h2>{t("Drag music files or folders here")}</h2>
        <p>
          {t("MP3, FLAC, WAV, AAC/M4A, ALAC, Opus, Ogg, WMA, AIFF, APE, WavPack, DSD and more")}
        </p>
        <div className="drop-actions">
          <button type="button" className="btn primary" onClick={onPick}>
            {t("Choose files")}
          </button>
          <button type="button" className="btn" onClick={onPickCue}>
            {t("Open CUE file")}
          </button>
        </div>
      </div>
    </div>
  );
}
