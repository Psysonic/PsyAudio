import type { CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { fmtDb } from "../../format";
import type { LevelState } from "../../store/vinyl";

/** The meter shows −60 … 0 dBFS. */
const FLOOR_DB = -60;
/** Up to here the level is good, then loud, from TOO_LOUD_DB on too loud (as the core's advice). */
const LOUD_DB = -6;
const TOO_LOUD_DB = -1;
const TICKS = [0, -3, -6, -12, -24, -48];

/** Height share (0..1) of a level on the meter. */
export function meterPos(db: number): number {
  return Math.min(1, Math.max(0, (db - FLOOR_DB) / -FLOOR_DB));
}

function pct(db: number): string {
  return `${(meterPos(db) * 100).toFixed(1)}%`;
}

/**
 * Two upright meters (left, right), the zones "good / loud / too loud" written beside them and
 * the held peak of each channel as a number under it. Colour is never the only sign: zones are
 * words, the peak is a number, clipping is said in the status line of the page.
 */
export function LevelMeter({ level }: { level: LevelState | null }) {
  const { t, i18n } = useTranslation();
  const channels = level?.peak.length ?? 2;
  const names = channels === 1 ? [t("Mono")] : [t("Left"), t("Right")];
  const short = channels === 1 ? ["M"] : [t("L"), t("R")];
  return (
    <div
      className="lvl"
      style={{ "--lvl-loud": pct(LOUD_DB), "--lvl-over": pct(TOO_LOUD_DB) } as CSSProperties}
    >
      <div className="lvl-ticks" aria-hidden="true">
        {TICKS.map((d) => (
          <span key={d} style={{ bottom: pct(d) }}>
            {fmtDb(d, i18n.language).replace(",0", "").replace(".0", "")}
          </span>
        ))}
      </div>
      {names.map((name, i) => {
        const peak = level?.peak[i] ?? -120;
        const hold = level?.hold[i] ?? -120;
        const holdText = fmtDb(hold, i18n.language);
        return (
          <div key={name} className="lvl-ch">
            {/* biome-ignore lint/a11y/useSemanticElements: <meter> cannot draw the zones and the held peak */}
            <div
              className="lvl-bar"
              role="meter"
              aria-label={t("Level {0}", { 0: name })}
              aria-valuemin={FLOOR_DB}
              aria-valuemax={0}
              aria-valuenow={Math.max(FLOOR_DB, Math.round(peak * 10) / 10)}
              aria-valuetext={t("Peak {0} dBFS", { 0: holdText })}
            >
              <div className="lvl-fill" style={{ height: pct(peak) }} />
              {level && <div className="lvl-hold" style={{ bottom: pct(hold) }} />}
            </div>
            <span className="lvl-num">{level ? holdText : "–"}</span>
            <span className="lvl-unit">dBFS · {short[i]}</span>
          </div>
        );
      })}
      <div className="lvl-zones" aria-hidden="true">
        <span style={{ bottom: pct(-30) }}>{t("good")}</span>
        <span style={{ bottom: pct(-5) }}>{t("loud")}</span>
        <span style={{ bottom: pct(0) }}>{t("too loud")}</span>
      </div>
    </div>
  );
}
