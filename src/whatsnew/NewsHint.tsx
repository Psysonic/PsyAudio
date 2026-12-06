import { Sparkles, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useSettings } from "../store/settings";
import { highlights, markSeen, newsDue, openNews } from "./news";
import "./whatsnew.css";

/** Above the version in the sidebar after an update, as in Psysonic: opens "What's new"; the ×
 * hides it until the next version. Collapsed, only the sparkle stays. */
export function NewsHint({
  collapsed,
  version = __APP_VERSION__,
}: {
  collapsed: boolean;
  version?: string;
}) {
  const { t } = useTranslation();
  const u = useSettings((s) => s.settings?.update);
  if (!u || !newsDue(u, version, highlights(version) !== null)) return null;
  const label = t("New in PsyAudio {0}", { 0: version });

  if (collapsed)
    return (
      <button
        type="button"
        className="news-hint compact"
        aria-label={label}
        title={label}
        onClick={() => openNews(version)}
      >
        <Sparkles size={16} aria-hidden="true" />
      </button>
    );

  return (
    <div className="news-hint">
      <button type="button" className="news-open" onClick={() => openNews(version)}>
        <Sparkles size={15} aria-hidden="true" />
        <span className="news-text">
          <span>{t("New in PsyAudio")}</span>
          <small>{t("Version {0}", { 0: version })}</small>
        </span>
      </button>
      <button
        type="button"
        className="news-dismiss"
        aria-label={t("Hide the hint")}
        title={t("Hide the hint")}
        onClick={() => markSeen(version)}
      >
        <X size={13} />
      </button>
    </div>
  );
}
