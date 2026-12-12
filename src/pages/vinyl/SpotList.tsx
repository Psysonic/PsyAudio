import { Check, Info } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { VinylReview } from "../../ipc/vinyl";
import { type CheckState, type SideName, setCheck } from "../../store/vinyl";
import { atTime, tenths } from "./CheckView";
import { ResetCuts } from "./ResetCuts";
import { isClear, spots, toggleSpot } from "./spots";

/** "cut here" or "no cut" for a spot of a side without an album. */
export function SpotChip({ on }: { on: boolean }) {
  const { t } = useTranslation();
  return on ? (
    <span className="chip ok">
      <Check size={12} aria-hidden="true" />
      {t("cut here")}
    </span>
  ) : (
    <span className="chip muted">{t("no cut")}</span>
  );
}

/** Every spot of a side without an album, ticked where the side is cut. */
export function SpotList({
  side,
  check,
  review,
}: {
  side: SideName;
  check: CheckState;
  review: VinylReview;
}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language;
  return (
    <div className="vinyl-cutlist">
      <ResetCuts side={side} check={check} />
      <ol>
        {spots(review, check.cuts).map((s, i) => {
          const time = atTime(s.at, lang);
          const why = s.gap
            ? s.gap.applause
              ? t("Applause {0} s", { 0: tenths(s.gap.end - s.gap.start, lang) })
              : isClear(s.gap)
                ? t("Pause {0} s", { 0: tenths(s.gap.end - s.gap.start, lang) })
                : t("quiet spot {0} s", { 0: tenths(s.gap.end - s.gap.start, lang) })
            : t("set by hand");
          return (
            <li
              key={s.at}
              className={`vinyl-cutcard vinyl-spot${i === check.index ? " on" : ""}${s.on ? "" : " offered"}`}
            >
              <input
                type="checkbox"
                checked={s.on}
                aria-label={t("Cut at {0}", { 0: time })}
                onChange={() => {
                  const cuts = toggleSpot(review, check.cuts, i);
                  setCheck(side, {
                    cuts,
                    index: Math.max(0, Math.min(i, spots(review, cuts).length - 1)),
                  });
                }}
              />
              <button
                type="button"
                className="vinyl-spot-pick"
                aria-current={i === check.index ? "true" : undefined}
                onClick={() => setCheck(side, { index: i })}
              >
                <span className="vinyl-cut-text">
                  <b>{time}</b>
                  <span className="muted">{why}</span>
                </span>
                <SpotChip on={s.on} />
              </button>
            </li>
          );
        })}
      </ol>
      <p className="hint-line muted vinyl-cutlist-hint">
        <Info size={12} aria-hidden="true" />{" "}
        {t(
          "PsyAudio cuts at clear pauses by itself. Quiet spots are only offered: tick one where a new track begins.",
        )}
      </p>
    </div>
  );
}
