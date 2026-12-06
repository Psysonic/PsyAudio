import { Check, LoaderCircle, Search, TriangleAlert } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { fmtLen } from "../../format";
import { plural } from "../../i18n";
import { openCtdbPage } from "../../ipc/cd";
import { arranged, NO_SOURCES, ready, SOURCES, type SourceName, setUp } from "../../sources/order";
import { useCd } from "../../store/cd";
import { useSettings } from "../../store/settings";
import { useUi } from "../../store/ui";
import { InlineText } from "../../ui/InlineText";
import { CoverTile } from "./CoverTile";
import { askFirst, chooseCandidate, sameRelease, setMeta } from "./cdFlow";
import { DiscogsSearch } from "./DiscogsSearch";

/** Settings with the sources box open: where gnudb's address and Discogs' token are entered. */
function openSourceSettings(): void {
  useSettings.getState().update((s) => {
    s.ui.boxes_open.sources = true;
  });
  useUi.getState().setPage("settings");
}

function num(v: string, fallback: number): number {
  const n = Number.parseInt(v, 10);
  return Number.isFinite(n) && n > 0 ? Math.min(n, 99) : fallback;
}

/** Cover (chosen by hand or from MusicBrainz), album data (edited where it stands), CUETools
 * database state, the matches of the track-info sources and which one is asked first, disc IDs. */
export function DiscHeader() {
  const { t } = useTranslation();
  const disc = useCd((s) => s.disc);
  const meta = useCd((s) => s.meta);
  const ctdb = useCd((s) => s.ctdb);
  const lookup = useCd((s) => s.lookup);
  const lookupError = useCd((s) => s.lookupError);
  const candidates = useCd((s) => s.candidates);
  const sources = useSettings((s) => s.settings?.sources) ?? NO_SOURCES;
  const [searching, setSearching] = useState(false);
  if (!disc) return null;

  // the database's count, linked to the disc's public page so anyone can check it
  const known = ctdb.state === "done" && ctdb.total > 0;
  const ctdbChip = {
    idle: { tone: "muted", text: t("CTDB: not looked up") },
    busy: { tone: "muted", text: t("CTDB: looking up…") },
    done: known
      ? {
          tone: "ok",
          text: t(plural(ctdb.total, "CTDB · 1 rip", "CTDB · {0} rips"), { 0: String(ctdb.total) }),
        }
      : { tone: "muted", text: t("CTDB: disc not in the database") },
    failed: { tone: "warn", text: `CTDB: ${ctdb.reason ?? ""}` },
  }[ctdb.state];
  const openPage = () =>
    openCtdbPage(useCd.getState().drive ?? "").catch((e: unknown) =>
      useUi.getState().notify(String(e)),
    );
  const current = candidates.findIndex((c) => sameRelease(c, meta));
  const source = candidates[0]?.source ?? "";
  const matches = t(plural(candidates.length, "{1}: 1 match", "{1}: {0} matches"), {
    0: String(candidates.length),
    1: source,
  });
  const first = ready(sources)[0] ?? "MusicBrainz";
  // switched on but missing what it needs: left out of the lookup, which the reader must see
  const skipped =
    (lookup !== "done" && lookup !== "failed") || candidates.length > 0
      ? []
      : arranged(sources)
          .filter((x) => x.on && !setUp(x.name, sources))
          .map((x) => x.name);

  return (
    <section className="disc">
      {searching && <DiscogsSearch onClose={() => setSearching(false)} />}
      <CoverTile />
      <div className="disc-text">
        <InlineText
          id="cd-album"
          nextId="cd-artist"
          className="album"
          label={t("Album")}
          value={meta.album}
          placeholder={t("Album")}
          onCommit={(v) =>
            setMeta((m) => {
              m.album = v;
            })
          }
        />
        <p className="disc-meta">
          <InlineText
            id="cd-artist"
            nextId="cd-year"
            label={t("Artist")}
            value={meta.artist}
            placeholder={t("Artist")}
            onCommit={(v) =>
              setMeta((m) => {
                m.artist = v;
              })
            }
          />
          <span aria-hidden="true">·</span>
          <InlineText
            id="cd-year"
            nextId="cd-genre"
            label={t("Year")}
            value={meta.year}
            placeholder={t("Year")}
            onCommit={(v) =>
              setMeta((m) => {
                m.year = v;
              })
            }
          />
          <span aria-hidden="true">·</span>
          <InlineText
            id="cd-genre"
            nextId="cd-disc"
            label={t("Genre")}
            value={meta.genre}
            placeholder={t("Genre")}
            onCommit={(v) =>
              setMeta((m) => {
                m.genre = v;
              })
            }
          />
          <span aria-hidden="true">·</span>
          <span>{t("Disc")}</span>
          <InlineText
            id="cd-disc"
            nextId="cd-disc-total"
            className="short"
            label={t("Disc number")}
            value={String(meta.disc)}
            onCommit={(v) =>
              setMeta((m) => {
                m.disc = num(v, m.disc);
              })
            }
          />
          <span>{t("of")}</span>
          <InlineText
            id="cd-disc-total"
            nextId="cd-title-0"
            className="short"
            label={t("Number of discs")}
            value={String(meta.disc_total)}
            onCommit={(v) =>
              setMeta((m) => {
                m.disc_total = num(v, m.disc_total);
              })
            }
          />
        </p>
        <div className="ids">
          {known ? (
            <button
              type="button"
              className={`chip ${ctdbChip.tone} chip-link`}
              title={t("Open the disc's entry in the CUETools database")}
              onClick={() => void openPage()}
            >
              <Check size={12} />
              {ctdbChip.text}
            </button>
          ) : (
            <span className={`chip ${ctdbChip.tone}`}>
              {ctdb.state === "failed" ? <TriangleAlert size={12} /> : null}
              {ctdbChip.text}
            </span>
          )}
          {lookup === "busy" && (
            <span className="chip muted">
              <LoaderCircle size={12} className="spin" />
              {t("Looking up track info…")}
            </span>
          )}
          {lookup === "failed" && (
            <span className="chip warn" title={lookupError ?? ""}>
              <TriangleAlert size={12} />
              {t("Track info not reachable")}
            </span>
          )}
          {lookup === "done" && candidates.length === 0 && (
            <span className="chip warn">{t("No track info found")}</span>
          )}
          {skipped.map((n) => (
            <button
              key={n}
              type="button"
              className="chip warn chip-link"
              title={t("Open Settings › Sources for track info")}
              onClick={openSourceSettings}
            >
              <TriangleAlert size={12} />
              {n === "gnudb"
                ? t("gnudb left out: no e-mail address")
                : t("Discogs left out: no token")}
            </button>
          ))}
          {candidates.length === 1 && <span className="chip ok">{matches}</span>}
          {candidates.length > 1 && (
            <select
              className="dd sm"
              aria-label={t("Matches")}
              value={current < 0 ? "" : String(current)}
              onChange={(e) => void chooseCandidate(Number(e.target.value))}
            >
              {current < 0 && <option value="">{matches}</option>}
              {candidates.map((c, i) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: gnudb and Discogs matches have no id; the list is replaced, never reordered
                <option key={`${c.release_id ?? ""}-${i}`} value={String(i)}>
                  {`${c.artist} – ${c.album}${c.year ? ` (${c.year})` : ""}${c.format ? ` · ${c.format}` : ""}`}
                </option>
              ))}
            </select>
          )}
          {/* as the source field in PsyTags: the chosen source is asked first from now on */}
          <select
            className="dd sm"
            aria-label={t("Ask first")}
            title={t("Ask first")}
            value={first}
            disabled={lookup === "busy"}
            onChange={(e) => void askFirst(e.target.value as SourceName)}
          >
            {SOURCES.map((n) => (
              <option key={n} value={n} disabled={!setUp(n, sources)}>
                {setUp(n, sources) ? n : t("{0} (set up in Settings)", { 0: n })}
              </option>
            ))}
          </select>
          {setUp("Discogs", sources) && (
            <button
              type="button"
              className="btn sm"
              disabled={lookup === "busy"}
              onClick={() => setSearching(true)}
            >
              <Search size={13} aria-hidden="true" />
              {t("Search Discogs …")}
            </button>
          )}
        </div>
        <p className="mono">
          {t(
            plural(
              disc.tracks.length,
              "1 track · {1} · MusicBrainz {2} · freedb {3}",
              "{0} tracks · {1} · MusicBrainz {2} · freedb {3}",
            ),
            {
              0: String(disc.tracks.length),
              1: fmtLen(disc.total_seconds),
              2: disc.musicbrainz_id,
              3: disc.freedb_id,
            },
          )}
        </p>
      </div>
    </section>
  );
}
