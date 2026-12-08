import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { cancelCov } from "../../ipc/cd";

/** COV's site address, named in full while the browser shows it. */
const COV_SITE = "covers.musichoarders.xyz";

/** While the browser shows COV: what to do there, and "Cancel" (as in PsyTags). The window
 *  closes by itself once a cover is taken or the tab is closed. */
export function CovWait({ artist, album }: { artist: string; album: string }) {
  const { t } = useTranslation();
  const cancel = useRef<HTMLButtonElement>(null);
  useEffect(() => cancel.current?.focus(), []);
  return (
    <div className="overlay">
      <div
        className="picker cov-wait"
        role="dialog"
        aria-modal="true"
        aria-labelledby="cov-wait-title"
        aria-describedby="cov-wait-text"
        onKeyDown={(e) => {
          if (e.key === "Escape") void cancelCov();
        }}
      >
        <header className="picker-head">
          <h2 id="cov-wait-title">{t("Choose cover on COV")}</h2>
        </header>
        <p id="cov-wait-text" className="dialog-text">
          {t("The browser shows the matches for “{0}” by {1}. A click on a cover takes it.", {
            0: album.trim() || "–",
            1: artist.trim() || "–",
          })}
        </p>
        <span className="prog waiting" role="progressbar" aria-label={t("Choose cover on COV")}>
          <i />
        </span>
        <p className="hint-line muted">{t("Cover search by COV · {0}", { 0: COV_SITE })}</p>
        <div className="dialog-actions">
          <button ref={cancel} type="button" className="btn" onClick={() => void cancelCov()}>
            {t("Cancel")}
          </button>
        </div>
      </div>
    </div>
  );
}
