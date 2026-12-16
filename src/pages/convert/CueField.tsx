import { useTranslation } from "react-i18next";
import { codecInfo, useEncode } from "../../store/encode";
import { useFiles } from "../../store/files";
import { Hint, Segmented } from "../../ui/controls";
import { useCueMode } from "./useCueMode";

/** Whether tracks from a CUE file keep their format; shown only while the list has such tracks. */
export function CueField() {
  const { t } = useTranslation();
  const files = useFiles((s) => s.files);
  const choose = useFiles((s) => s.setCueMode);
  const options = useEncode((s) => s.options);
  const { mode } = useCueMode();
  if (!mode) return null;
  const lossy = files.some((f) => f.cue?.keep && f.cue.lossy);
  const codecs = new Set(files.flatMap((f) => (f.cue?.keep ? [f.cue.keep] : [])));
  const formats = [...codecs].map((c) => codecInfo(options, c)?.short ?? c).join(", ");
  return (
    <div className="cue-field">
      <Segmented
        label={t("Tracks from CUE")}
        value={mode}
        options={[
          ["keep", t("Without re-encoding")],
          ["convert", t("Convert")],
        ]}
        onChange={choose}
      />
      {mode === "keep" && (
        <Hint>
          {t("Stays {0}, with no loss of quality. Effects do not apply.", { 0: formats })}
        </Hint>
      )}
      {mode === "convert" && lossy && (
        <Hint>{t("Converting compressed files again costs some quality.")}</Hint>
      )}
    </div>
  );
}
