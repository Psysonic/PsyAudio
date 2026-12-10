import { RotateCcw } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { SideName } from "../../store/vinyl";
import { cutsMoved, resetCuts } from "./vinylFlow";

/** Above the list of cuts: puts every cut back where the check suggested it. */
export function ResetCuts({
  side,
  check,
}: {
  side: SideName;
  check: Parameters<typeof cutsMoved>[0];
}) {
  const { t } = useTranslation();
  return (
    <div className="vinyl-cutlist-tools">
      <button
        type="button"
        className="btn"
        disabled={!cutsMoved(check)}
        title={t("Every cut back to the suggestion")}
        onClick={() => resetCuts(side)}
      >
        <RotateCcw size={16} aria-hidden="true" />
        {t("Reset")}
      </button>
    </div>
  );
}
