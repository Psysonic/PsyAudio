import {
  Check,
  ChevronRight,
  Circle,
  Disc,
  FileAudio,
  RefreshCw,
  RotateCcw,
  Square,
  TriangleAlert,
  X,
} from "lucide-react";
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { useShallow } from "zustand/react/shallow";
import { fmtLen } from "../../format";
import type { LevelAdvice, VinylProblem } from "../../ipc/vinyl";
import { FooterBar } from "../../shell/FooterBar";
import { PageHeader } from "../../shell/PageHeader";
import { SidePanel } from "../../shell/SidePanel";
import { useSettings } from "../../store/settings";
import {
  type LevelState,
  type SideName,
  type SideState,
  setSide,
  sideNames,
  sideState,
  useVinyl,
  type VinylStep,
} from "../../store/vinyl";
import { Hint, Segmented, Select } from "../../ui/controls";
import { AlbumSearch, sideHeading } from "./AlbumSearch";
import { CheckFooter, CheckView, CutList } from "./CheckView";
import { CleanFooter, CleanTracks, CleanView } from "./CleanView";
import { LevelMeter } from "./LevelMeter";
import { SaveFooter, SavePanel, SaveView } from "./SaveView";
import { goToStep, reachableSteps } from "./steps";
import {
  changeAlbum,
  checkCuts,
  chooseCheckSide,
  fitRate,
  loadInputs,
  nativeRate,
  record,
  recordAgain,
  remember,
  resetPeaks,
  restoreChoices,
  sideFromFile,
  startLevel,
  stop,
  takeAlbum,
} from "./vinylFlow";
import "./vinyl.css";

type T = (key: string, values?: Record<string, string>) => string;

/** The steps of a side in the order they are done, with their names. */
const FLOW: [VinylStep, string][] = [
  ["album", "Choose album"],
  ["record", "Record"],
  ["check", "Check cuts"],
  ["clean", "Clean"],
  ["save", "Save"],
];

/** The place of every step of the page in {@link FLOW}. */
const FLOW_STEP: Record<VinylStep, number> = { album: 0, record: 1, check: 2, clean: 3, save: 4 };

/** The heading of the right column in a step. */
function panelTitle(step: VinylStep, side: SideName, t: T): string {
  if (step === "check") return t("Cuts · Side {0}", { 0: side });
  if (step === "clean") return t("Which tracks to clean?");
  if (step === "save") return t("Save side {0}", { 0: side });
  return t("Recording");
}

export function problemText(p: VinylProblem, t: T): string {
  switch (p) {
    case "no_device":
      return t(
        "No input found. Connect the turntable, the deck or the audio interface and click “Search again”.",
      );
    case "denied":
      return t(
        "PsyAudio may not use the input. Allow it under System Settings › Privacy & Security › Microphone.",
      );
    case "busy":
      return t("Another program is using the input. Close it and try again.");
    case "unsupported":
      return t("The input offers no format PsyAudio can record.");
    case "unreadable":
      return t("The file could not be read as audio.");
    case "lossy":
      return t(
        "The file is compressed with loss (for example MP3). Take a WAV, FLAC or AIFF recording.",
      );
    case "running":
      return t("A recording is already running.");
    default:
      return t("Recording did not work. Details are in the log.");
  }
}

export function adviceText(level: LevelState | null, t: T): string {
  if (!level) return t("Waiting for the input …");
  const a: LevelAdvice = level.advice;
  if (a === "over")
    return t(
      "Clipped: {0}×. Turn down a little, the peaks should lie around −12 dB. If it clips later during the recording, PsyAudio shows the spot and offers to record the side again.",
      { 0: String(level.clips.length) },
    );
  if (a === "too_quiet") return t("Quite quiet: turn up until the peaks reach about −12 dB.");
  if (a === "loud") return t("Loud: turn down a little, the peaks should lie around −12 dB.");
  return t("Good level.");
}

/** The steps in a row: done, now, still to come; a step that can be gone to is a button. */
function FlowSteps({ now }: { now: number }) {
  const { t } = useTranslation();
  const open = useVinyl(useShallow((s) => [...reachableSteps(s)]));
  return (
    <nav className="flow" aria-label={t("Steps")}>
      <ol>
        {FLOW.map(([step, name], i) => {
          const icon = i < now ? <Check size={14} /> : i === now ? <Circle size={14} /> : null;
          return (
            <li
              key={step}
              className={i < now ? "done" : i === now ? "now" : undefined}
              aria-current={i === now ? "step" : undefined}
            >
              {open.includes(step) ? (
                <button type="button" className="flow-go" onClick={() => void goToStep(step)}>
                  {icon}
                  {t(name)}
                </button>
              ) : (
                <>
                  {icon}
                  {t(name)}
                </>
              )}
              {i + 1 < FLOW.length && (
                <ChevronRight size={14} className="flow-sep" aria-hidden="true" />
              )}
            </li>
          );
        })}
      </ol>
    </nav>
  );
}

function LevelView({ side, level }: { side: SideName; level: LevelState | null }) {
  const { t } = useTranslation();
  const over = level?.advice === "over";
  return (
    <div className="vinyl-stage">
      <LevelMeter level={level} />
      <div className="vinyl-text">
        <h2>{t("Set the level")}</h2>
        <p>
          {t(
            "Play a passage of the side; a strong chorus is enough. Turn the preamp until the peaks lie around −12 dB. That leaves headroom for louder passages; recording a little quieter does no harm at 24 bit. Nothing is recorded yet.",
          )}
        </p>
        <div className={over ? "vinyl-note bad" : "vinyl-note"} role="status">
          {over && <TriangleAlert size={16} />}
          <span>{adviceText(level, t)}</span>
        </div>
        <div>
          <button type="button" className="btn" onClick={() => void resetPeaks()}>
            <RefreshCw size={16} />
            {t("Reset peaks")}
          </button>
        </div>
        <p className="vinyl-sub">{t("Then: needle on the start of side {0}", { 0: side })}</p>
      </div>
    </div>
  );
}

function RecordingView({ side, level }: { side: SideName; level: LevelState | null }) {
  const { t } = useTranslation();
  const clips = level?.clips ?? [];
  return (
    <div className="vinyl-stage">
      <LevelMeter level={level} />
      <div className="vinyl-text">
        <h2>{t("Recording side {0}", { 0: side })}</h2>
        <p className="vinyl-time" aria-live="off">
          {fmtLen(level?.secs ?? 0)}
        </p>
        <p>{t("The side ends by itself after 10 s of silence after the music.")}</p>
        <div className={clips.length > 0 ? "vinyl-note bad" : "vinyl-note"} role="status">
          {clips.length > 0 && <TriangleAlert size={16} />}
          <span>
            {clips.length > 0
              ? t("Clipped at {0}.", { 0: clips.map(fmtLen).join(", ") })
              : t("No clipping so far.")}
          </span>
        </div>
      </div>
    </div>
  );
}

function DoneView({ side, state }: { side: SideName; state: SideState }) {
  const { t, i18n } = useTranslation();
  const rec = state.recorded;
  if (!rec) return null;
  const facts = [
    fmtLen(rec.secs),
    t("{0} kHz", { 0: (rec.rate / 1000).toLocaleString(i18n.language || undefined) }),
    rec.channels === 1 ? t("Mono") : t("Stereo"),
  ].join(" · ");
  return (
    <div className="vinyl-stage">
      <div className="vinyl-text wide">
        <h2>
          {state.fromFile
            ? t("Side {0} taken from a file", { 0: side })
            : t("Side {0} recorded", { 0: side })}
        </h2>
        <p className="vinyl-facts">{facts}</p>
        {state.fromFile && <p className="vinyl-sub">{rec.path}</p>}
        {state.clips.length > 0 ? (
          <div className="vinyl-note bad" role="status">
            <TriangleAlert size={16} />
            <span>
              {t("The recording clipped at {0}. Listen there, or record the side again.", {
                0: state.clips.map(fmtLen).join(", "),
              })}
            </span>
          </div>
        ) : (
          !state.fromFile && (
            <div className="vinyl-note" role="status">
              <Check size={16} />
              <span>{t("No clipping.")}</span>
            </div>
          )
        )}
      </div>
    </div>
  );
}

/** The album taken and the tracks of the side being recorded, as in the right column of the draft. */
function AlbumBox() {
  const { t } = useTranslation();
  const album = useVinyl((s) => s.album);
  const side = useVinyl((s) => s.side);
  const recording = useVinyl((s) => sideState(s, s.side).phase === "recording");
  const tracks = album?.sides.find((x) => x.name === side);
  return (
    <section className="vinyl-albumbox" aria-label={t("Album")}>
      {album ? (
        <>
          <h3>{album.album}</h3>
          <p className="muted">
            {[album.artist, album.year, album.format, album.catalog, album.source]
              .filter(Boolean)
              .join(" · ")}
          </p>
          {tracks && (
            <table className="discogs-tracks">
              <caption>{sideHeading(tracks, t)}</caption>
              <tbody>
                {tracks.tracks.map((tr) => (
                  <tr key={`${tr.position}-${tr.title}`}>
                    <td className="mono muted">{tr.position}</td>
                    <td>{tr.title}</td>
                    <td className="num">{tr.secs !== null ? fmtLen(tr.secs) : t("missing")}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </>
      ) : (
        <p className="muted">
          {t("Recording without an album: the sides are cut at their pauses.")}
        </p>
      )}
      <button
        type="button"
        className="btn ghost"
        disabled={recording}
        onClick={() => void changeAlbum()}
      >
        <Disc size={16} />
        {album ? t("Change album") : t("Choose album")}
      </button>
    </section>
  );
}

function RecordPanel() {
  const { t, i18n } = useTranslation();
  const inputs = useVinyl((s) => s.inputs);
  const input = useVinyl((s) => s.input);
  const wanted = useVinyl((s) => s.rate);
  const native = useVinyl(nativeRate);
  const rate = fitRate(wanted, native);
  const capped = rate !== wanted || (native !== null && native < 96_000);
  const recording = useVinyl((s) => sideState(s, s.side).phase === "recording");
  const restart = () => {
    const s = useVinyl.getState();
    if (sideState(s, s.side).phase === "level") void startLevel();
  };
  const options: [string, string][] = [
    ["", t("System default")],
    ...(inputs ?? []).map((i): [string, string] => [
      i.id,
      i.default ? t("{0} (default)", { 0: i.name }) : i.name,
    ]),
  ];
  return (
    <div className="vinyl-panel">
      <AlbumBox />
      <Select
        label={t("Input")}
        value={input ?? ""}
        options={options}
        disabled={recording}
        onChange={(v) => {
          useVinyl.setState({ input: v === "" ? null : v });
          remember((x) => {
            x.input = v;
          });
          restart();
        }}
      />
      <button
        type="button"
        className="btn ghost"
        disabled={recording}
        onClick={() => void loadInputs()}
      >
        <RefreshCw size={16} />
        {t("Search again")}
      </button>
      <Segmented
        label={t("Format of the recording")}
        value={rate}
        options={[
          [48_000, t("24 bit · 48 kHz")],
          [96_000, t("24 bit · 96 kHz")],
        ]}
        disabled={recording || capped}
        onChange={(v) => {
          useVinyl.setState({ rate: v });
          remember((x) => {
            x.rate = v;
          });
          restart();
        }}
      />
      {capped && native !== null && (
        <Hint>
          {t(
            "This input runs at {0} kHz, so PsyAudio records at 48 kHz: 96 kHz would only make the file twice as large.",
            { 0: (native / 1000).toLocaleString(i18n.language) },
          )}
        </Hint>
      )}
      <Hint>
        {t(
          "PsyAudio does not set the level itself. Turn the preamp, the audio interface or the system's sound settings until the peaks lie in the range “good” to “loud”.",
        )}
      </Hint>
    </div>
  );
}

/** The footer of the album step: what is shown, record without it, or take it. */
function AlbumFooter() {
  const { t } = useTranslation();
  const search = useVinyl((s) => s.search);
  const shown = search.found?.albums[search.index];
  const summary = shown
    ? [
        `${shown.artist} – ${shown.album}`,
        shown.format,
        t("{0} tracks on {1} sides", {
          0: String(shown.sides.reduce((n, x) => n + x.tracks.length, 0)),
          1: String(shown.sides.length),
        }),
      ].join(" · ")
    : "";
  return (
    <FooterBar summary={summary}>
      <button type="button" className="btn" onClick={() => takeAlbum(false)}>
        {t("Record without an album")}
      </button>
      <button
        type="button"
        className="btn primary"
        disabled={!shown}
        onClick={() => takeAlbum(true)}
      >
        <Check size={16} />
        {t("Take this album")}
      </button>
    </FooterBar>
  );
}

export function VinylPage() {
  const { t } = useTranslation();
  const step = useVinyl((s) => s.step);
  const album = useVinyl((s) => s.album);
  const settingsLoaded = useSettings((s) => s.settings !== null);
  const side = useVinyl((s) => s.side);
  const state = useVinyl((s) => sideState(s, s.side));
  const level = useVinyl((s) => s.level);
  const problem = useVinyl((s) => s.problem);
  const inputs = useVinyl((s) => s.inputs);

  // on the recording step the inputs are listed and the test run starts; it stops on leaving
  useEffect(() => {
    if (settingsLoaded) restoreChoices();
  }, [settingsLoaded]);
  useEffect(() => {
    if (step !== "record") return;
    void (async () => {
      if (useVinyl.getState().inputs === null) await loadInputs();
      const s = useVinyl.getState();
      if (sideState(s, s.side).phase === "idle" && s.problem !== "no_device") await startLevel();
    })();
    return () => {
      const s = useVinyl.getState();
      if (sideState(s, s.side).phase === "level") void stop();
    };
  }, [step]);

  const recording = state.phase === "recording";
  const done = state.phase === "done";
  const chooseSide = (next: SideName) => {
    if (next === side || recording) return;
    void (async () => {
      await stop();
      if (sideState(useVinyl.getState(), side).phase === "level") setSide(side, { phase: "idle" });
      useVinyl.setState({ side: next, level: null, problem: null });
      if (sideState(useVinyl.getState(), next).phase !== "done") await startLevel();
    })();
  };

  let body = <LevelView side={side} level={level} />;
  if (recording) body = <RecordingView side={side} level={level} />;
  else if (done) body = <DoneView side={side} state={state} />;

  let foot = (
    <>
      <button
        type="button"
        className="btn"
        onClick={() => void sideFromFile(t("Sides (WAV, FLAC, AIFF)"))}
      >
        <FileAudio size={16} />
        {t("Side from file …")}
      </button>
      <button
        type="button"
        className="btn primary"
        disabled={inputs?.length === 0}
        onClick={() => void record()}
      >
        <Circle size={16} />
        {t("Record side {0}", { 0: side })}
      </button>
    </>
  );
  if (recording)
    foot = (
      <button type="button" className="btn primary" onClick={() => void stop()}>
        <Square size={16} />
        {t("Stop side {0}", { 0: side })}
      </button>
    );
  else if (done)
    foot = (
      <>
        <button type="button" className="btn" onClick={() => void recordAgain()}>
          <RotateCcw size={16} />
          {t("Record again")}
        </button>
        <button type="button" className="btn primary" onClick={() => void checkCuts()}>
          <ChevronRight size={16} />
          {t("Next: check cuts")}
        </button>
      </>
    );

  return (
    <div className="page">
      <div className="page-main">
        <PageHeader
          title={t("Vinyl & cassette")}
          page={step !== "album" ? "vinyl" : undefined}
          firstTile="record"
        >
          {step !== "album" && (
            <Segmented
              hiddenLabel={t("Side")}
              value={side}
              options={sideNames(album).map((n): [string, string] => [n, t("Side {0}", { 0: n })])}
              disabled={recording}
              onChange={step === "check" ? (n) => void chooseCheckSide(n) : chooseSide}
            />
          )}
        </PageHeader>
        <FlowSteps now={FLOW_STEP[step]} />
        <div className="content vinyl-content">
          {problem && step === "record" && (
            <div className="vinyl-problem" role="alert">
              <X size={16} />
              <span>{problemText(problem, t)}</span>
            </div>
          )}
          {step === "album" ? (
            <AlbumSearch />
          ) : step === "check" ? (
            <CheckView />
          ) : step === "clean" ? (
            <CleanView />
          ) : step === "save" ? (
            <SaveView />
          ) : (
            body
          )}
        </div>
        {step === "album" ? (
          <AlbumFooter />
        ) : step === "check" ? (
          <CheckFooter />
        ) : step === "clean" ? (
          <CleanFooter />
        ) : step === "save" ? (
          <SaveFooter />
        ) : (
          <FooterBar
            summary={
              recording ? (
                <span className="vinyl-rec">
                  <span className="vinyl-dot" aria-hidden="true" />
                  {t("Recording")} · {fmtLen(level?.secs ?? 0)}
                </span>
              ) : (
                ""
              )
            }
          >
            {foot}
          </FooterBar>
        )}
      </div>
      {step !== "album" && (
        <SidePanel page="vinyl" titles={{ record: panelTitle(step, side, t) }}>
          {() =>
            step === "check" ? (
              <CutList />
            ) : step === "clean" ? (
              <CleanTracks />
            ) : step === "save" ? (
              <SavePanel />
            ) : (
              <RecordPanel />
            )
          }
        </SidePanel>
      )}
    </div>
  );
}
