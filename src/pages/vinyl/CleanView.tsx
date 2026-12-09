import { ChevronLeft, ChevronRight, Info, Play, Repeat, Shuffle, Square } from "lucide-react";
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { fmtLen } from "../../format";
import type { CleanSettings } from "../../ipc/vinyl";
import { FooterBar } from "../../shell/FooterBar";
import { currentCheck, type SideName, sideState, useVinyl } from "../../store/vinyl";
import { Check, Segmented, Select } from "../../ui/controls";
import { trackName } from "./CheckView";
import {
  backToCuts,
  changeClean,
  chosenClean,
  compare,
  findSample,
  goSave,
  playSample,
  stopSample,
  ticksOf,
  toggleTick,
} from "./cleanFlow";
import { MAX_DENOISE_DB, SAMPLE_S, STRENGTHS, type Strength, trackBounds } from "./cleanSave";
import { remember } from "./vinylFlow";
import { Waveform } from "./Waveform";

type T = (key: string, vars?: Record<string, string>) => string;

function strengthName(s: Strength, t: T): string {
  return s === "off"
    ? t("Off")
    : s === "mild"
      ? t("Mild")
      : s === "medium"
        ? t("Medium")
        : t("Strong");
}

/** What the cleaning does, in one sentence. */
export function cleanText(c: CleanSettings, t: T): string {
  if (c.declick === 0 && c.denoise_db === 0) return t("The tracks are saved as recorded.");
  if (c.denoise_db === 0) return t("Removes clicks; the hiss stays.");
  if (c.declick === 0)
    return t("Lowers the hiss by {0} dB; clicks stay.", { 0: String(c.denoise_db) });
  return t("Removes clicks and lowers the hiss by {0} dB.", { 0: String(c.denoise_db) });
}

/** The track a second of the side lies in. */
function trackAt(side: SideName, at: number): number {
  const check = currentCheck(sideState(useVinyl.getState(), side));
  if (!check?.review) return 0;
  const k = trackBounds(check.review, check.cuts).findIndex((b) => at >= b.from && at < b.to);
  return Math.max(0, k);
}

/** Cleaning a side: the strength, the listening sample before and after, and "Advanced". */
export function CleanView() {
  const { t } = useTranslation();
  const side = useVinyl((s) => s.side);
  const album = useVinyl((s) => s.album);
  const check = useVinyl((s) => currentCheck(sideState(s, s.side)));
  const c = useVinyl((s) => s.cleaning);
  const review = check?.review;
  useEffect(() => () => stopSample(), []);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      if (el?.closest("input, select, textarea, button") || e.ctrlKey || e.metaKey || e.altKey)
        return;
      const now = useVinyl.getState().cleaning;
      const off = (() => {
        const x = chosenClean();
        return x.declick === 0 && x.denoise_db === 0;
      })();
      if (e.key === " ") {
        e.preventDefault();
        if (now.playing) stopSample();
        else void playSample(off ? "before" : now.compare);
      } else if ((e.key === "b" || e.key === "B") && !off) {
        e.preventDefault();
        void compare(now.compare === "after" ? "before" : "after");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  if (!check || !review) return null;
  const clean = chosenClean();
  const off = clean.declick === 0 && clean.denoise_db === 0;
  const at = c.sample;
  const where =
    at === null
      ? null
      : t("{0}, {1}–{2}", {
          0: trackName(album, side, trackAt(side, at)),
          1: fmtLen(at),
          2: fmtLen(at + SAMPLE_S),
        });
  const after = !off && c.after !== null;
  return (
    <div className="vinyl-check vinyl-clean">
      <div className="field">
        <h2 id="clean-strength">{t("How strongly to clean?")}</h2>
        <Segmented
          hiddenLabel={t("Strength")}
          value={c.advanced ? ("" as Strength) : c.strength}
          options={STRENGTHS.map((s): [Strength, string] => [s, strengthName(s, t)])}
          onChange={(strength) => {
            changeClean({ strength, advanced: false });
            remember((x) => {
              x.strength = strength;
            });
          }}
        />
        <p className="muted">
          {c.advanced ? t("Set under “Advanced”.") : cleanText(clean, t)}{" "}
          {t("Holds for every ticked track.")}
        </p>
      </div>

      <section className="vinyl-sample" aria-labelledby="clean-sample">
        <div className="vinyl-sample-head">
          <h3 id="clean-sample">
            {where
              ? t("Listening sample · {0} (most clicks)", { 0: where })
              : t("Listening sample")}
          </h3>
          {after && (
            <span className="vinyl-legend" aria-hidden="true">
              <span className="on">{t("After")}</span>
              <span>{t("Before (peaks = clicks)")}</span>
            </span>
          )}
        </div>
        {at === null ? (
          <p className="muted">{t("Tick a track of at least 10 s to hear a sample.")}</p>
        ) : (
          <>
            <Waveform
              className="vinyl-sample-wave"
              peaks={after && c.after ? c.after : review.peaks}
              behind={after ? review.peaks : undefined}
              step={review.step}
              from={at}
              to={at + SAMPLE_S}
              lit={after ? [at, at + SAMPLE_S] : undefined}
            />
            <div className="vinyl-sample-bar">
              <button
                type="button"
                className="icon-btn round"
                aria-label={c.playing ? t("Stop") : t("Play the sample")}
                onClick={() =>
                  c.playing ? stopSample() : void playSample(off ? "before" : c.compare)
                }
              >
                {c.playing ? <Square size={16} /> : <Play size={16} />}
              </button>
              <Segmented
                hiddenLabel={t("Compare")}
                value={off ? "before" : c.compare}
                options={[
                  ["before", t("Before")],
                  ["after", t("After")],
                ]}
                disabled={off}
                onChange={(w) => void compare(w)}
              />
              {c.busy && <span className="muted">{t("Cleaning the sample …")}</span>}
              <span className="chip muted vinyl-loop">
                <Repeat size={12} aria-hidden="true" />
                {t("Loop")}
              </span>
              <button type="button" className="btn ghost" onClick={() => findSample(true)}>
                <Shuffle size={16} />
                {t("Another spot")}
              </button>
            </div>
            <p className="hint-line muted">
              <Info size={12} aria-hidden="true" /> {t("Space: listen · B: before or after")}
            </p>
          </>
        )}
      </section>

      <div className={c.advanced ? "more open" : "more"}>
        <button
          type="button"
          aria-expanded={c.advanced}
          onClick={() =>
            changeClean(c.advanced ? { advanced: false } : { advanced: true, own: chosenClean() })
          }
        >
          <ChevronRight size={16} />
          <span>{t("Advanced: set clicks and hiss on their own")}</span>
        </button>
        {c.advanced && (
          <div className="more-body vinyl-own">
            <Check
              label={t("Remove clicks")}
              checked={c.own.declick > 0}
              onChange={(v) => changeClean({ own: { ...c.own, declick: v ? 2 : 0 } })}
            />
            <Select
              label={t("How many")}
              value={c.own.declick || 2}
              disabled={c.own.declick === 0}
              options={[
                [1, t("Only loud clicks")],
                [2, t("Most clicks")],
                [3, t("Also faint clicks")],
              ]}
              onChange={(declick) => changeClean({ own: { ...c.own, declick } })}
            />
            <Check
              label={t("Lower the hiss")}
              checked={c.own.denoise_db > 0}
              onChange={(v) => changeClean({ own: { ...c.own, denoise_db: v ? 12 : 0 } })}
            />
            <label className="vinyl-range">
              <span className="lbl">{t("By")}</span>
              <input
                type="range"
                min={3}
                max={MAX_DENOISE_DB}
                step={3}
                value={c.own.denoise_db || 12}
                disabled={c.own.denoise_db === 0}
                aria-valuetext={`${c.own.denoise_db} dB`}
                onChange={(e) =>
                  changeClean({ own: { ...c.own, denoise_db: Number(e.currentTarget.value) } })
                }
              />
              <span className="mono">{c.own.denoise_db || 12} dB</span>
            </label>
            <p className="hint-line muted">
              <Info size={12} aria-hidden="true" />{" "}
              {t("Strong settings can soften drums and cymbals. Compare with the sample.")}
            </p>
          </div>
        )}
      </div>
    </div>
  );
}

/** The tracks of the side in the right column, ticked when they are cleaned. */
export function CleanTracks() {
  const { t } = useTranslation();
  const side = useVinyl((s) => s.side);
  const album = useVinyl((s) => s.album);
  const check = useVinyl((s) => currentCheck(sideState(s, s.side)));
  useVinyl((s) => sideState(s, s.side).ticks);
  if (!check?.review) return null;
  const bounds = trackBounds(check.review, check.cuts);
  const ticks = ticksOf(side);
  const titles = album?.sides.find((x) => x.name === side)?.tracks ?? [];
  return (
    <div className="vinyl-cutlist">
      <ul className="vinyl-ticks">
        {bounds.map((b, k) => {
          const name = trackName(album, side, k);
          const title = titles[k]?.title || t("Track {0}", { 0: String(k + 1) });
          return (
            // biome-ignore lint/suspicious/noArrayIndexKey: a track is known by its number
            <li key={k}>
              <label>
                <input type="checkbox" checked={ticks[k] ?? true} onChange={() => toggleTick(k)} />
                <span className="mono muted">{name}</span>
                <span className="vinyl-tick-title">{title}</span>
                <span className="mono">{fmtLen(b.to - b.from)}</span>
              </label>
            </li>
          );
        })}
      </ul>
      <p className="hint-line muted vinyl-cutlist-hint">
        <Info size={12} aria-hidden="true" />{" "}
        {t(
          "A track without a tick is saved as recorded, for example a quiet piece the cleaning would disturb.",
        )}
      </p>
    </div>
  );
}

/** The footer of the cleaning: back to the cuts, on to saving. */
export function CleanFooter() {
  const { t } = useTranslation();
  return (
    <FooterBar summary="">
      <button type="button" className="btn" onClick={backToCuts}>
        <ChevronLeft size={16} />
        {t("Back to the cuts")}
      </button>
      <button type="button" className="btn primary" onClick={goSave}>
        <ChevronRight size={16} />
        {t("Next: save")}
      </button>
    </FooterBar>
  );
}
