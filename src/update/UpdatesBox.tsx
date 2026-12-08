import { useTranslation } from "react-i18next";
import { PSYAUDIO_MOTTO } from "../config/brand";
import { useSettings } from "../store/settings";
import { useUpdate } from "../store/update";
import { CollapsibleBox } from "../ui/CollapsibleBox";
import { Check } from "../ui/controls";
import { openNews } from "../whatsnew/news";
import { checkNow } from "./updateFlow";

/** "2026-12-06" in the reader's language, "" for never. */
export function lastCheckText(day: string, lang: string): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
  if (!m) return "";
  const d = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  return new Intl.DateTimeFormat(lang || undefined, { dateStyle: "medium" }).format(d);
}

/** Settings: look for new versions at the start, or now; what is new in this version. */
export function UpdatesBox() {
  const { t, i18n } = useTranslation();
  const u = useSettings((s) => s.settings?.update);
  const update = useSettings((s) => s.update);
  const offer = useUpdate((s) => s.offer);
  const checking = useUpdate((s) => s.checking);
  const result = useUpdate((s) => s.result);
  if (!u) return null;

  const last = lastCheckText(u.last_check, i18n.language);
  let line = last ? t("Last looked: {0}", { 0: last }) : t("Not looked yet");
  if (result?.kind === "current") line = t("PsyAudio {0} is up to date", { 0: __APP_VERSION__ });
  if (result?.kind === "failed")
    line = t("GitHub could not be reached. Check the internet connection and try again.");
  if (offer)
    line = t("PsyAudio {0} is available, you have {1}", { 0: offer.version, 1: offer.current });
  const summary = [
    u.auto_check ? t("Automatic") : t("Off"),
    offer ? offer.version : __APP_VERSION__,
  ].join(" · ");

  return (
    <CollapsibleBox id="updates" title={t("Updates")} summary={summary}>
      <div className="update-about">
        <p className="motto">{PSYAUDIO_MOTTO}</p>
        <p className="update-version">{t("Version {0}", { 0: __APP_VERSION__ })}</p>
      </div>
      <Check
        label={t("Look for new versions at every start")}
        checked={u.auto_check}
        onChange={(on) =>
          update((s) => {
            s.update.auto_check = on;
          })
        }
      />
      <Check
        label={t("Show what is new after an update")}
        checked={u.show_news}
        onChange={(on) =>
          update((s) => {
            s.update.show_news = on;
          })
        }
      />
      <div className="update-row">
        <span role="status">{line}</span>
        <button type="button" className="btn" onClick={() => openNews()}>
          {t("What's new")}
        </button>
        {offer ? (
          <button
            type="button"
            className="btn primary"
            onClick={() => useUpdate.setState({ open: true })}
          >
            {t("Update now")}
          </button>
        ) : (
          <button type="button" className="btn" disabled={checking} onClick={() => void checkNow()}>
            {checking ? t("Looking …") : t("Check now")}
          </button>
        )}
      </div>
    </CollapsibleBox>
  );
}
