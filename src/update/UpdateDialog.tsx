import { ExternalLink } from "lucide-react";
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { openReleasePage } from "../ipc/update";
import { runningRips, useCd } from "../store/cd";
import { useRun } from "../store/run";
import { useUpdate } from "../store/update";
import { Disclosure } from "../ui/controls";
import { Markdown } from "../whatsnew/Markdown";
import "../whatsnew/whatsnew.css";
import { afterWork, installNow, installWhenFree, later, restartNow, skip } from "./updateFlow";
import "./update.css";

/** On Windows the installer closes PsyAudio and starts it again by itself. */
const WINDOWS = typeof navigator !== "undefined" && /Windows/i.test(navigator.userAgent);

const mb = (bytes: number) => String(Math.round(bytes / 1e6));

/** "New version available": what is new, then download, check and restart in three steps. */
export function UpdateDialog() {
  const { t } = useTranslation();
  const open = useUpdate((s) => s.open);
  const offer = useUpdate((s) => s.offer);
  const phase = useUpdate((s) => s.phase);
  const got = useUpdate((s) => s.got);
  const total = useUpdate((s) => s.total);
  const error = useUpdate((s) => s.error);
  const queued = useUpdate((s) => s.queued);
  const converting = useRun((s) => s.run !== null && s.run.elapsed === null);
  const ripping = useCd((s) => runningRips(s).length > 0);
  const busy = converting || ripping;

  // a rip or conversion just ended: an update waiting for it starts now
  useEffect(() => {
    if (!busy) afterWork();
  }, [busy]);

  if (!open || !offer) return null;
  const working = phase === "downloading" || phase === "checking";
  const step = (n: number, title: string, share: number, text: string) => (
    <div className="update-step">
      <small>{t("Step {0} of {1}", { 0: String(n), 1: "3" })}</small>
      <b>{title}</b>
      <div
        className="update-bar"
        role="progressbar"
        aria-label={title}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(share * 100)}
      >
        <i style={{ width: `${share * 100}%` }} />
      </div>
      <p className="dialog-text muted">{text}</p>
    </div>
  );

  let body = null;
  let actions = null;
  if (phase === "idle") {
    body = (
      <>
        {offer.notes.trim() && (
          <Disclosure title={t("What's new")} defaultOpen>
            <div className="update-notes">
              <Markdown md={offer.notes} />
            </div>
          </Disclosure>
        )}
        <button
          type="button"
          className="btn link"
          onClick={() => void openReleasePage(offer.version)}
        >
          <ExternalLink size={14} aria-hidden="true" />
          {t("Full changelog on GitHub")}
        </button>
        {busy && (
          <p className="dialog-text muted" role="status">
            {queued
              ? t("The update starts as soon as the rip or conversion is finished.")
              : t("A rip or conversion is running: the update waits until it is finished.")}
          </p>
        )}
      </>
    );
    actions = (
      <>
        <button type="button" className="btn" onClick={skip}>
          {t("Skip this version")}
        </button>
        <span className="update-gap" />
        <button type="button" className="btn" onClick={later}>
          {t("Later")}
        </button>
        <button
          type="button"
          className="btn primary"
          disabled={queued}
          // biome-ignore lint/a11y/noAutofocus: the dialog's main answer, as in Psysonic
          autoFocus
          onClick={installWhenFree}
        >
          {busy ? t("Update when finished") : t("Update now")}
        </button>
      </>
    );
  } else if (phase === "downloading") {
    body = step(
      1,
      t("Downloading the update"),
      total > 0 ? got / total : 0,
      total > 0 ? t("{0} of {1} MB", { 0: mb(got), 1: mb(total) }) : t("Starting the download …"),
    );
  } else if (phase === "checking") {
    body = step(
      2,
      t("Checking the update"),
      1,
      t("Checking that the file really comes from PsyAudio …"),
    );
  } else if (phase === "done") {
    body = step(
      3,
      t("PsyAudio restarts"),
      1,
      WINDOWS
        ? t("The installer finishes the update and starts PsyAudio again.")
        : t("The update is installed. Restart PsyAudio to use it."),
    );
    actions = WINDOWS ? null : (
      <button type="button" className="btn primary" onClick={() => void restartNow()}>
        {t("Restart now")}
      </button>
    );
  } else {
    body = (
      <>
        <p className="dialog-text">
          {t("The update could not be installed. PsyAudio stays as it is; try again later.")}
        </p>
        {error && (
          <Disclosure title={t("Details")}>
            <p className="dialog-text mono">{error}</p>
          </Disclosure>
        )}
      </>
    );
    actions = (
      <>
        <button type="button" className="btn" onClick={later}>
          {t("Later")}
        </button>
        <button type="button" className="btn primary" onClick={() => void installNow()}>
          {t("Try again")}
        </button>
      </>
    );
  }

  return (
    <div className="overlay">
      <div
        className="picker update-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="update-title"
        aria-describedby="update-version"
        onKeyDown={(e) => {
          if (e.key === "Escape" && !working) later();
        }}
      >
        <header className="update-head">
          <h2 id="update-title">{t("New version available")}</h2>
          <small id="update-version">
            {t("PsyAudio {0} · you have {1}", { 0: offer.version, 1: offer.current })}
          </small>
        </header>
        {body}
        {actions && <div className="dialog-actions">{actions}</div>}
      </div>
    </div>
  );
}
