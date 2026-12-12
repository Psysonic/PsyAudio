import {
  Check,
  ChevronLeft,
  ChevronRight,
  Info,
  Keyboard,
  Play,
  RefreshCw,
  Scissors,
  Square,
  TriangleAlert,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { fmtLen } from "../../format";
import type { Album, VinylGap, VinylReview } from "../../ipc/vinyl";
import { FooterBar } from "../../shell/FooterBar";
import {
  type CheckState,
  currentCheck,
  type SideName,
  setCheck,
  sideState,
  useVinyl,
} from "../../store/vinyl";
import {
  bestPause,
  checkCut,
  cutPoint,
  fitsIn,
  fittingCount,
  gapAt,
  innerGaps,
  moveCut,
  QUIET_S,
  snap,
} from "./cuts";
import { ResetCuts } from "./ResetCuts";
import { SpotChip, SpotList } from "./SpotList";
import { addCut, hasLengths, spotAt, spotNear, spots, toggleSpot } from "./spots";
import { acceptCuts, backToRecording, listen, listenedAt, stopListening } from "./vinylFlow";
import { Waveform, xOf } from "./Waveform";

type T = (key: string, values?: Record<string, string>) => string;

/** Lengths of the magnifier, in seconds. */
export const SPANS = [11, 22, 44, 88, 176];
const START_SPAN = 44;
/** One step of the −/+ buttons and Shift + arrow keys, in seconds. */
const NUDGE = 0.1;

/** "+0.2" in the reader's language, one decimal. */
export function signed(secs: number, lang: string): string {
  return new Intl.NumberFormat(lang || undefined, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
    signDisplay: "exceptZero",
  }).format(Math.round(secs * 10) / 10);
}

/** "2.1" in the reader's language, one decimal. */
export function tenths(secs: number, lang: string): string {
  return new Intl.NumberFormat(lang || undefined, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  }).format(secs);
}

/** "12:55.4": minutes, seconds and tenths, the decimal sign of the reader's language. */
export function atTime(secs: number, lang: string): string {
  const r = Math.round(secs * 10) / 10;
  const whole = Math.floor(r);
  const tenth = tenths(r - whole, lang).slice(-2);
  return `${fmtLen(whole)}${tenth}`;
}

/** The name of track `k` of a side: its position on the album, else its number. */
export function trackName(album: Album | null, side: SideName, k: number): string {
  return album?.sides.find((s) => s.name === side)?.tracks[k]?.position ?? String(k + 1);
}

/** The title of track `k` of a side, empty without an album. */
function trackTitle(album: Album | null, side: SideName, k: number): string {
  return album?.sides.find((s) => s.name === side)?.tracks[k]?.title ?? "";
}

/** "A3 → A4" for cut `i`. */
function cutName(album: Album | null, side: SideName, i: number): string {
  return `${trackName(album, side, i)} → ${trackName(album, side, i + 1)}`;
}

/** What is wrong with a cut in a few words, or null when it fits. */
function cutProblem(
  r: VinylReview,
  cuts: number[],
  i: number,
  name: string,
  t: T,
  lang: string,
): string | null {
  const c = checkCut(r, cuts, i);
  if (c.fits) return null;
  if (c.off !== null) {
    const by = tenths(Math.abs(c.off), lang);
    return c.off < 0
      ? t("{0} would be {1} s too short", { 0: name, 1: by })
      : t("{0} would be {1} s too long", { 0: name, 1: by });
  }
  return c.gap ? t("only a quiet spot") : t("no pause here");
}

/** Seconds between the ticks of a time axis showing `span` seconds. */
function tickEvery(span: number): number {
  return [1, 2, 5, 10, 15, 30, 60, 120, 300].find((s) => span / s <= 9) ?? 600;
}

function useCheck(): { side: SideName; check: CheckState | null; album: Album | null } {
  const side = useVinyl((s) => s.side);
  const check = useVinyl((s) => currentCheck(sideState(s, s.side)));
  const album = useVinyl((s) => s.album);
  return { side, check, album };
}

/** The line that runs through the magnifier while the side is heard, the part heard behind it. */
function Playhead({ from, to }: { from: number; to: number }) {
  const heard = useVinyl((s) => s.listening);
  const line = useRef<HTMLSpanElement>(null);
  const past = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!heard) return;
    // with reduced motion the line steps twice a second instead of gliding
    const calm = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
    let frame = 0;
    const draw = () => {
      const at = listenedAt();
      if (at !== null && line.current && past.current) {
        const x = xOf(at, from, to) * 100;
        const x0 = xOf(heard.from, from, to) * 100;
        line.current.style.left = `${x}%`;
        past.current.style.left = `${x0}%`;
        past.current.style.width = `${Math.max(0, x - x0)}%`;
      }
      if (!calm) frame = requestAnimationFrame(draw);
    };
    draw();
    const timer = calm ? window.setInterval(draw, 500) : 0;
    return () => {
      cancelAnimationFrame(frame);
      clearInterval(timer);
    };
  }, [heard, from, to]);
  if (!heard) return null;
  return (
    <>
      <span ref={past} className="vinyl-heard" aria-hidden="true" />
      <span ref={line} className="vinyl-playhead" aria-hidden="true" />
    </>
  );
}

/** The cuts of the side: overview, magnifier with the mark, buttons. */
export function CheckView() {
  const { t, i18n } = useTranslation();
  const lang = i18n.language;
  const { side, check, album } = useCheck();
  const recorded = useVinyl((s) => sideState(s, s.side).recorded !== null);
  const listening = useVinyl((s) => s.listening !== null);
  // leaving the check ends what is heard
  useEffect(() => stopListening, []);
  const [span, setSpan] = useState(START_SPAN);
  const [center, setCenter] = useState<number | null>(null);
  const [dragging, setDragging] = useState<"zoom" | "overview" | null>(null);
  const review = check?.review ?? null;
  const index = check?.index ?? 0;
  const cuts = check?.cuts ?? [];
  // with the album's lengths the cuts are checked one by one; without, every spot is listed
  const byLength = review === null || hasLengths(review);
  const all = review && !byLength ? spots(review, cuts) : [];
  const spot = byLength ? undefined : all[index];
  const cutIndex = byLength ? index : spot?.on ? cuts.indexOf(spot.at) : -1;
  const at = byLength ? cuts[index] : spot?.at;

  // the magnifier follows the cut chosen
  // biome-ignore lint/correctness/useExhaustiveDependencies: only a new choice moves the view
  useEffect(() => {
    if (!review || at === undefined) return setCenter(null);
    if (!byLength) return setCenter(at);
    // the pause the cut belongs in is shown beside it, when both fit under the magnifier
    const pause = bestPause(review, cuts, index);
    setCenter(pause !== null && Math.abs(pause - at) < span * 0.7 ? (pause + at) / 2 : at);
  }, [index, side, review]);

  if (!recorded)
    return (
      <div className="vinyl-stage">
        <div className="vinyl-text wide">
          <h2>{t("Side {0} is not recorded yet.", { 0: side })}</h2>
          <button type="button" className="btn primary" onClick={backToRecording}>
            {t("Record side {0}", { 0: side })}
          </button>
        </div>
      </div>
    );
  if (check?.failed)
    return (
      <div className="vinyl-problem" role="alert">
        <TriangleAlert size={16} />
        <span>
          {t("Side {0} could not be read. Record it again or take another file.", { 0: side })}
        </span>
      </div>
    );
  if (!review)
    return (
      <p className="vinyl-reading" role="status">
        {t("Reading side {0} …", { 0: side })}
      </p>
    );
  if (at === undefined)
    return (
      <p className="vinyl-reading" role="status">
        {t("This side has one track: nothing to cut.")}
      </p>
    );

  const c = center ?? at;
  const from = Math.max(0, Math.min(review.secs - span, c - span / 2));
  const to = Math.min(review.secs, from + span);
  const title = byLength
    ? t("Cut {0} · {1}", { 0: String(index + 1), 1: cutName(album, side, index) })
    : cutIndex >= 0
      ? t("Cut {0} at {1}", { 0: String(cutIndex + 1), 1: atTime(at, lang) })
      : t("Spot at {0}", { 0: atTime(at, lang) });
  const problem = byLength
    ? cutProblem(review, cuts, index, trackName(album, side, index), t, lang)
    : null;
  const pause = byLength ? bestPause(review, cuts, index) : null;
  const inBest = pause !== null && gapAt(review, at) === gapAt(review, pause);
  const count = byLength ? cuts.length : all.length;

  /** New cuts, with the choice on the spot where cut `moved` now lies. */
  const setCuts = (next: number[], moved = cutIndex) => {
    const n = next[moved];
    setCheck(
      side,
      byLength || n === undefined ? { cuts: next } : { cuts: next, index: spotAt(review, next, n) },
    );
  };
  const moveTo = (to: number, free = false) => {
    if (cutIndex >= 0) setCuts(moveCut(review, cuts, cutIndex, snap(review, to, free)));
  };
  const choose = (i: number) => setCheck(side, { index: Math.max(0, Math.min(count - 1, i)) });
  const nudge = (by: number) => {
    if (cutIndex < 0) return;
    const next = moveCut(review, cuts, cutIndex, at + by);
    setCuts(next);
    const n = next[cutIndex] ?? at;
    if (n < from || n > to) setCenter(n);
  };
  /** Without lengths: cut at the spot chosen, or no longer. */
  const toggle = () => {
    const next = toggleSpot(review, cuts, index);
    setCheck(side, {
      cuts: next,
      index: Math.max(0, Math.min(index, spots(review, next).length - 1)),
    });
  };
  /** Without lengths: a cut of one's own, chosen at once. */
  const add = (s: number, free: boolean) => {
    const next = addCut(review, cuts, s, free);
    const added = next.find((x) => !cuts.includes(x));
    if (added !== undefined) setCuts(next, next.indexOf(added));
  };
  const zoom = (dir: 1 | -1) => {
    const i = SPANS.indexOf(span) + dir;
    const next = SPANS[i];
    if (next !== undefined) setSpan(next);
  };

  const shown = innerGaps(review).filter((g) => g.end >= from && g.start <= to);
  const here = gapAt(review, at);
  const every = tickEvery(to - from);
  const ticks: number[] = [];
  for (let s = Math.ceil(from / every) * every; s <= to; s += every) ticks.push(s);
  const overviewTicks: number[] = [];
  const oe = Math.min(300, tickEvery(review.secs));
  for (let s = 0; s <= review.secs; s += oe) overviewTicks.push(s);

  const label = (g: VinylGap) => {
    const secs = tenths(g.end - g.start, lang);
    const base = g.applause
      ? t("Applause {0} s", { 0: secs })
      : g.end - g.start >= QUIET_S
        ? t("Pause {0} s", { 0: secs })
        : t("quiet spot {0} s", { 0: secs });
    return byLength && g !== here && fitsIn(review, cuts, index, g)
      ? t("{0} · fits", { 0: base })
      : base;
  };
  const near = (s: number, width: number, secs: number) =>
    (Math.abs(s - at) / Math.max(1e-9, secs)) * width < 10;

  return (
    <div className="vinyl-check">
      <div className="vinyl-overview-wrap">
        <Waveform
          className="vinyl-overview"
          peaks={review.peaks}
          step={review.step}
          from={0}
          to={review.secs}
          lit={[from, to]}
          onPointer={(s, phase, e) => {
            if (phase === "down") {
              const grab = cutIndex >= 0 && near(s, e.currentTarget.clientWidth, review.secs);
              setDragging(grab ? "overview" : null);
              if (!grab) setCenter(s);
            } else if (dragging === "overview") moveTo(s, e.altKey);
            if (phase === "up") setDragging(null);
          }}
        >
          <span
            className="vinyl-window"
            style={{
              left: `${xOf(from, 0, review.secs) * 100}%`,
              width: `${((to - from) / review.secs) * 100}%`,
            }}
            aria-hidden="true"
          />
          {cuts.map((x, i) => (
            <span
              // biome-ignore lint/suspicious/noArrayIndexKey: a cut is known by its number
              key={i}
              className={`vinyl-tick${i === cutIndex ? " on" : ""}`}
              style={{ left: `${xOf(x, 0, review.secs) * 100}%` }}
              aria-hidden="true"
            />
          ))}
          {all.map((s, i) =>
            s.on ? null : (
              <span
                key={s.at}
                className={`vinyl-tick offered${i === index ? " on" : ""}`}
                style={{ left: `${xOf(s.at, 0, review.secs) * 100}%` }}
                aria-hidden="true"
              />
            ),
          )}
        </Waveform>
        <div className="vinyl-axis" aria-hidden="true">
          {overviewTicks.map((s) => (
            <span key={s} style={{ left: `${xOf(s, 0, review.secs) * 100}%` }}>
              {fmtLen(s)}
            </span>
          ))}
        </div>
      </div>

      <div className="vinyl-cut-head">
        <h2>{title}</h2>
        {!byLength ? (
          <SpotChip on={cutIndex >= 0} />
        ) : problem ? (
          <span className="chip warn">
            <TriangleAlert size={12} aria-hidden="true" />
            {problem}
          </span>
        ) : (
          <span className="chip ok">
            <Check size={12} aria-hidden="true" />
            {t("fits")}
          </span>
        )}
        <span className="vinyl-zoom">
          <button
            type="button"
            className="icon-btn"
            aria-label={t("Zoom out")}
            disabled={span === SPANS.at(-1)}
            onClick={() => zoom(1)}
          >
            <ZoomOut size={16} />
          </button>
          <span>{t("{0} s", { 0: String(span) })}</span>
          <button
            type="button"
            className="icon-btn"
            aria-label={t("Zoom in")}
            disabled={span === SPANS[0]}
            onClick={() => zoom(-1)}
          >
            <ZoomIn size={16} />
          </button>
        </span>
      </div>

      <div
        className="vinyl-zoom-wrap"
        role="slider"
        tabIndex={0}
        aria-valuemin={0}
        aria-valuemax={Math.round(review.secs)}
        aria-valuenow={Math.round(at * 10) / 10}
        aria-valuetext={atTime(at, lang)}
        aria-label={title}
        aria-describedby="vinyl-check-keys"
        onKeyDown={(e) => {
          if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
            e.preventDefault();
            const dir = e.key === "ArrowLeft" ? -1 : 1;
            if (e.shiftKey) nudge(dir * NUDGE);
            else choose(index + dir);
          } else if (byLength && (e.key === "p" || e.key === "P")) {
            e.preventDefault();
            if (pause !== null) moveTo(pause, true);
          } else if (!byLength && e.key === "Enter") {
            e.preventDefault();
            toggle();
          } else if (!byLength && (e.key === "n" || e.key === "N")) {
            // a cut of one's own in the middle of the magnifier
            e.preventDefault();
            add((from + to) / 2, false);
          } else if (e.key === " ") {
            e.preventDefault();
            void listen(at);
          } else if (e.key === "+") {
            zoom(-1);
          } else if (e.key === "-") {
            zoom(1);
          }
        }}
      >
        <Waveform
          className="vinyl-zoom-wave"
          peaks={review.peaks}
          step={review.step}
          from={from}
          to={to}
          gaps={shown.filter((g) => g !== here)}
          onPointer={(s, phase, e) => {
            if (byLength) {
              setDragging(phase === "up" ? null : "zoom");
              moveTo(s, e.altKey);
            } else if (phase === "down") {
              // without lengths a press only grabs the mark or picks the spot under it
              const w = e.currentTarget.clientWidth;
              if (cutIndex >= 0 && near(s, w, to - from)) setDragging("zoom");
              else {
                const i = spotNear(review, cuts, s, (10 / Math.max(1, w)) * (to - from));
                if (i >= 0) choose(i);
              }
            } else if (dragging === "zoom") {
              moveTo(s, e.altKey);
              if (phase === "up") setDragging(null);
            }
          }}
          onDouble={byLength ? undefined : (s, e) => add(s, e.altKey)}
        >
          <Playhead from={from} to={to} />
          {shown
            // a pause with another cut in it shows that cut's number instead
            .filter((g) => g !== here && !cuts.some((x) => x >= g.start && x <= g.end))
            .map((g) => (
              <span
                key={g.start}
                className={`vinyl-gap-label${byLength && fitsIn(review, cuts, index, g) ? " fits" : ""}`}
                style={{ left: `${xOf(cutPoint(g), from, to) * 100}%` }}
              >
                {label(g)}
              </span>
            ))}
          {cuts.map((x, i) =>
            i === cutIndex || x < from || x > to ? null : (
              <span
                // biome-ignore lint/suspicious/noArrayIndexKey: a cut is known by its number
                key={i}
                className="vinyl-mark other"
                style={{ left: `${xOf(x, from, to) * 100}%` }}
                aria-hidden="true"
              >
                <span className="vinyl-mark-n">{i + 1}</span>
              </span>
            ),
          )}
          <span
            className={`vinyl-mark${dragging === "zoom" ? " dragging" : ""}${cutIndex < 0 ? " offered" : ""}`}
            style={{ left: `${xOf(at, from, to) * 100}%` }}
          >
            <span className="vinyl-mark-n">{cutIndex < 0 ? "+" : cutIndex + 1}</span>
            {here && (
              // applause lies before its cut, so its name stands on that side
              <span className={`vinyl-mark-label${here.applause ? " before" : ""}`}>
                {label(here)}
              </span>
            )}
          </span>
        </Waveform>
        <div className="vinyl-axis" aria-hidden="true">
          {ticks.map((s) => (
            <span key={s} style={{ left: `${xOf(s, from, to) * 100}%` }}>
              {fmtLen(s)}
            </span>
          ))}
        </div>
        <p className="sr-only" aria-live="polite">
          {[
            byLength ? t("Cut {0} at {1}", { 0: String(index + 1), 1: atTime(at, lang) }) : title,
            byLength ? problem : cutIndex >= 0 ? t("cut here") : t("no cut"),
          ]
            .filter(Boolean)
            .join(". ")}
        </p>
      </div>

      <div className="vinyl-check-buttons">
        <button
          type="button"
          className="btn"
          disabled={index === 0}
          onClick={() => choose(index - 1)}
        >
          <ChevronLeft size={16} />
          {t("Previous cut")}
        </button>
        <button type="button" className="btn" disabled={cutIndex < 0} onClick={() => nudge(-NUDGE)}>
          {t("{0} s", { 0: signed(-NUDGE, lang) })}
        </button>
        <button type="button" className="btn" disabled={cutIndex < 0} onClick={() => nudge(NUDGE)}>
          {t("{0} s", { 0: signed(NUDGE, lang) })}
        </button>
        <button type="button" className="btn" onClick={() => void listen(at)}>
          {listening ? <Square size={16} /> : <Play size={16} />}
          {listening ? t("Stop") : t("Listen")}
        </button>
        <button
          type="button"
          className="btn"
          disabled={index + 1 >= count}
          onClick={() => choose(index + 1)}
        >
          {t("Next cut")}
          <ChevronRight size={16} />
        </button>
        {byLength ? (
          <button
            type="button"
            className="btn primary vinyl-into"
            disabled={pause === null || inBest}
            onClick={() => pause !== null && moveTo(pause, true)}
          >
            <Scissors size={16} />
            {t("Into the pause")}
          </button>
        ) : (
          <button
            type="button"
            className={`btn vinyl-into${cutIndex < 0 ? " primary" : ""}`}
            onClick={toggle}
          >
            {cutIndex < 0 ? <Scissors size={16} /> : <X size={16} />}
            {cutIndex < 0 ? t("Cut here") : t("No cut here")}
          </button>
        )}
      </div>
      <div className="vinyl-check-hints">
        <p className="hint-line muted">
          {byLength
            ? t(
                "Drag the mark with the mouse, also in the overview. Alt keeps it from snapping to a pause.",
              )
            : t(
                "Drag the mark with the mouse. Double-click into the waveform for a cut of your own.",
              )}
        </p>
        <p id="vinyl-check-keys" className="hint-line muted vinyl-keys">
          <Keyboard size={14} aria-hidden="true" />
          <span>{t("← → choose")}</span>
          <span>{t("Shift + ← → 0.1 s")}</span>
          <span>{byLength ? t("P: into the pause") : t("Enter: cut on or off")}</span>
          {!byLength && <span>{t("N: new cut in the middle")}</span>}
          <span>{t("Space: listen")}</span>
          <span>{t("+ −: magnifier")}</span>
        </p>
      </div>
    </div>
  );
}

/** The cuts of the side in the right column; the one under the magnifier is marked. */
export function CutList() {
  const { t, i18n } = useTranslation();
  const lang = i18n.language;
  const { side, check, album } = useCheck();
  const review = check?.review;
  if (!check || !review) return null;
  if (!hasLengths(review)) return <SpotList side={side} check={check} review={review} />;
  return (
    <div className="vinyl-cutlist">
      <ResetCuts side={side} check={check} />
      <ol>
        {check.cuts.map((x, i) => {
          const c = checkCut(review, check.cuts, i);
          const facts =
            c.off !== null
              ? t("Length {0} s", { 0: signed(c.off, lang) })
              : c.gap
                ? t(c.gap.applause ? "Applause {0} s" : "Pause {0} s", {
                    0: tenths(c.gap.end - c.gap.start, lang),
                  })
                : t("no pause here");
          return (
            // biome-ignore lint/suspicious/noArrayIndexKey: a cut is known by its number
            <li key={i}>
              <button
                type="button"
                className={`vinyl-cutcard${i === check.index ? " on" : ""}`}
                aria-current={i === check.index ? "true" : undefined}
                onClick={() => setCheck(side, { index: i })}
              >
                <span className="vinyl-cut-n">{i + 1}</span>
                <span className="vinyl-cut-text">
                  <b
                    title={`${trackName(album, side, i + 1)} ${trackTitle(album, side, i + 1)}`.trim()}
                  >
                    <span className="vinyl-cut-pos">{trackName(album, side, i + 1)}</span>{" "}
                    {trackTitle(album, side, i + 1)}
                  </b>
                  <span className="muted">
                    {atTime(x, lang)} · {facts}
                  </span>
                </span>
                {c.fits ? (
                  <span className="chip ok">
                    <Check size={12} aria-hidden="true" />
                    {t("fits")}
                  </span>
                ) : (
                  <span className="chip warn">
                    <TriangleAlert size={12} aria-hidden="true" />
                    {t("check")}
                  </span>
                )}
              </button>
            </li>
          );
        })}
      </ol>
      <p className="hint-line muted vinyl-cutlist-hint">
        <Info size={12} aria-hidden="true" />{" "}
        {t("The list opens at the first cut that does not fit.")}
      </p>
    </div>
  );
}

/** The footer of the check: how many cuts fit, record again, take the cuts. */
export function CheckFooter() {
  const { t } = useTranslation();
  const { check } = useCheck();
  const review = check?.review;
  const summary =
    review && check
      ? hasLengths(review)
        ? t("{0} of {1} cuts fit", {
            0: String(fittingCount(review, check.cuts)),
            1: String(check.cuts.length),
          })
        : t("Cuts: {0} · tracks: {1}", {
            0: String(check.cuts.length),
            1: String(check.cuts.length + 1),
          })
      : "";
  return (
    <FooterBar summary={check?.accepted ? t("Cuts taken") : summary}>
      <button type="button" className="btn" onClick={backToRecording}>
        <RefreshCw size={16} />
        {t("Record again")}
      </button>
      <button type="button" className="btn primary" disabled={!review} onClick={() => acceptCuts()}>
        <Check size={16} />
        {t("Take the cuts")}
      </button>
    </FooterBar>
  );
}
