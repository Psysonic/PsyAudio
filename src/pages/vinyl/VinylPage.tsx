import {
  Check,
  ChevronRight,
  Circle,
  FileAudio,
  RefreshCw,
  RotateCcw,
  Square,
  TriangleAlert,
  X,
} from "lucide-react";
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { fmtLen } from "../../format";
import type { LevelAdvice, VinylProblem } from "../../ipc/vinyl";
import { FooterBar } from "../../shell/FooterBar";
import { PageHeader } from "../../shell/PageHeader";
import { SidePanel } from "../../shell/SidePanel";
import { type LevelState, type SideName, type SideState, useVinyl } from "../../store/vinyl";
import { Hint, Segmented, Select } from "../../ui/controls";
import { LevelMeter } from "./LevelMeter";
import {
  loadInputs,
  record,
  recordAgain,
  resetPeaks,
  sideFromFile,
  startLevel,
  stop,
} from "./vinylFlow";
import "./vinyl.css";

type T = (key: string, values?: Record<string, string>) => string;

/** The steps of a side in the order they are done. */
const FLOW = ["Choose album", "Record", "Check cuts", "Clean", "Save"] as const;
/** The step this page shows; the album is not chosen yet, so no step counts as done. */
const NOW = 1;
const DONE = 0;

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

function FlowSteps() {
  const { t } = useTranslation();
  return (
    <nav className="flow" aria-label={t("Steps")}>
      <ol>
        {FLOW.map((step, i) => (
          <li
            key={step}
            className={i < DONE ? "done" : i === NOW ? "now" : undefined}
            aria-current={i === NOW ? "step" : undefined}
          >
            {i < DONE ? <Check size={14} /> : i === NOW ? <Circle size={14} /> : null}
            {t(step)}
            {i + 1 < FLOW.length && (
              <ChevronRight size={14} className="flow-sep" aria-hidden="true" />
            )}
          </li>
        ))}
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

function RecordPanel() {
  const { t } = useTranslation();
  const inputs = useVinyl((s) => s.inputs);
  const input = useVinyl((s) => s.input);
  const rate = useVinyl((s) => s.rate);
  const phase = useVinyl((s) => s.sides[s.side].phase);
  const recording = phase === "recording";
  const restart = () => {
    if (useVinyl.getState().sides[useVinyl.getState().side].phase === "level") void startLevel();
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
      <Select
        label={t("Input")}
        value={input ?? ""}
        options={options}
        disabled={recording}
        onChange={(v) => {
          useVinyl.setState({ input: v === "" ? null : v });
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
        disabled={recording}
        onChange={(v) => {
          useVinyl.setState({ rate: v });
          restart();
        }}
      />
      <Hint>
        {t(
          "PsyAudio does not set the level itself. Turn the preamp, the audio interface or the system's sound settings until the peaks lie in the range “good” to “loud”.",
        )}
      </Hint>
    </div>
  );
}

export function VinylPage() {
  const { t } = useTranslation();
  const side = useVinyl((s) => s.side);
  const state = useVinyl((s) => s.sides[s.side]);
  const level = useVinyl((s) => s.level);
  const problem = useVinyl((s) => s.problem);
  const inputs = useVinyl((s) => s.inputs);

  // the inputs are listed and the test run starts when the page opens; it stops on leaving
  useEffect(() => {
    void (async () => {
      if (useVinyl.getState().inputs === null) await loadInputs();
      const s = useVinyl.getState();
      if (s.sides[s.side].phase === "idle" && s.problem !== "no_device") await startLevel();
    })();
    return () => {
      const s = useVinyl.getState();
      if (s.sides[s.side].phase === "level") {
        void stop();
      }
    };
  }, []);

  const recording = state.phase === "recording";
  const done = state.phase === "done";
  const chooseSide = (next: SideName) => {
    if (next === side || recording) return;
    void (async () => {
      await stop();
      useVinyl.setState({ side: next, level: null, problem: null });
      if (useVinyl.getState().sides[next].phase !== "done") await startLevel();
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
        <button type="button" className="btn primary" disabled>
          <ChevronRight size={16} />
          {t("Next: check cuts")}
        </button>
      </>
    );

  return (
    <div className="page">
      <div className="page-main">
        <PageHeader title={t("Vinyl & cassette")} page="vinyl" firstTile="record">
          <Segmented
            hiddenLabel={t("Side")}
            value={side}
            options={[
              ["A", t("Side {0}", { 0: "A" })],
              ["B", t("Side {0}", { 0: "B" })],
            ]}
            disabled={recording}
            onChange={chooseSide}
          />
        </PageHeader>
        <FlowSteps />
        <div className="content vinyl-content">
          {problem && (
            <div className="vinyl-problem" role="alert">
              <X size={16} />
              <span>{problemText(problem, t)}</span>
            </div>
          )}
          {body}
        </div>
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
      </div>
      <SidePanel page="vinyl" titles={{ record: t("Recording") }}>
        {() => <RecordPanel />}
      </SidePanel>
    </div>
  );
}
