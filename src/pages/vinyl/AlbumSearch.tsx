import { Check, Info, Search, TriangleAlert, X } from "lucide-react";
import { useRef } from "react";
import { useTranslation } from "react-i18next";
import { fmtLen } from "../../format";
import type { Album, AlbumSide, MediaFilter } from "../../ipc/vinyl";
import { useVinyl } from "../../store/vinyl";
import { Segmented } from "../../ui/controls";
import { searchAlbum, takeAlbum } from "./vinylFlow";
import "../cd/cd.css";

type T = (key: string, values?: Record<string, string>) => string;

/** Running time of a side from the lengths it has. */
export function sideSecs(side: AlbumSide): number {
  return side.tracks.reduce((sum, t) => sum + (t.secs ?? 0), 0);
}

/** "Side A · 21:32", with the tracks that have no length: "Side B · 14:03 without B3". */
export function sideHeading(side: AlbumSide, t: T): string {
  const head = t("Side {0} · {1}", { 0: side.name, 1: fmtLen(sideSecs(side)) });
  const missing = side.tracks.filter((tr) => tr.secs === null).map((tr) => tr.position);
  return missing.length > 0 ? `${head} ${t("without {0}", { 0: missing.join(", ") })}` : head;
}

/** How complete the lengths of a hit are, as a chip. */
function LengthsChip({ album }: { album: Album }) {
  const { t } = useTranslation();
  const total = album.sides.reduce((n, s) => n + s.tracks.length, 0);
  if (album.missing_lengths === 0)
    return (
      <span className="chip ok">
        <Check size={12} aria-hidden="true" />
        {t("all lengths")}
      </span>
    );
  if (album.missing_lengths >= total)
    return (
      <span className="chip bad">
        <X size={12} aria-hidden="true" />
        {t("no lengths")}
      </span>
    );
  return (
    <span className="chip warn">
      <TriangleAlert size={12} aria-hidden="true" />
      {t("lengths missing: {0}", { 0: String(album.missing_lengths) })}
    </span>
  );
}

/** An album's tracks per side, with their lengths. */
function Preview({ album }: { album: Album }) {
  const { t } = useTranslation();
  const facts = [
    album.artist,
    album.year,
    album.country,
    album.format,
    [album.label, album.catalog].filter(Boolean).join(" "),
    album.source,
  ];
  return (
    <section className="discogs-preview vinyl-preview" aria-label={album.album}>
      <header>
        <h3>{album.album}</h3>
        <p className="muted">{facts.filter(Boolean).join(" · ")}</p>
      </header>
      {album.sides.some((s) => s.guessed) && (
        <p className="discogs-note" role="status">
          <Info size={14} aria-hidden="true" />
          <span>
            {t(
              "The source has no side letters; PsyAudio split the tracks by running time. Check the sides.",
            )}
          </span>
        </p>
      )}
      {album.sides.map((side) => (
        <table key={side.name} className="discogs-tracks">
          <caption>{sideHeading(side, t)}</caption>
          <thead>
            <tr>
              <th>
                <span className="sr-only">{t("Position")}</span>
              </th>
              <th>{t("Title")}</th>
              <th className="num">{t("Length")}</th>
            </tr>
          </thead>
          <tbody>
            {side.tracks.map((tr) => (
              <tr key={`${side.name}-${tr.position}-${tr.title}`}>
                <td className="mono muted">{tr.position}</td>
                <td>{tr.title}</td>
                <td className="num">
                  {tr.secs !== null ? (
                    fmtLen(tr.secs)
                  ) : (
                    <span className="chip warn">
                      <TriangleAlert size={12} aria-hidden="true" />
                      {t("missing")}
                    </span>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      ))}
    </section>
  );
}

/** The first step: search the album by barcode, catalogue number or names and take one. */
export function AlbumSearch() {
  const { t } = useTranslation();
  const search = useVinyl((s) => s.search);
  const list = useRef<HTMLDivElement>(null);
  const albums = search.found?.albums ?? [];
  const set = (change: Partial<typeof search>) =>
    useVinyl.setState((s) => ({ search: { ...s.search, ...change } }));
  const move = (to: number) => {
    const i = Math.max(0, Math.min(albums.length - 1, to));
    set({ index: i });
    list.current?.querySelectorAll<HTMLElement>("[role=option]")[i]?.focus();
  };
  const shown = albums[search.index];

  return (
    <div className="vinyl-album">
      <form
        className="vinyl-search"
        onSubmit={(e) => {
          e.preventDefault();
          void searchAlbum();
        }}
      >
        <div className="field vinyl-search-text">
          <label className="lbl" htmlFor="vinyl-search">
            {t("Search album")}
          </label>
          <input
            id="vinyl-search"
            className="text-field"
            value={search.text}
            placeholder={t("Barcode, catalogue number or artist and album")}
            aria-describedby="vinyl-search-hint"
            onChange={(e) => set({ text: e.target.value })}
          />
        </div>
        <Segmented<MediaFilter>
          hiddenLabel={t("Medium")}
          value={search.media}
          options={[
            ["vinyl", t("Vinyl")],
            ["cassette", t("Cassette")],
            ["both", t("Both")],
          ]}
          onChange={(media) => set({ media })}
        />
        <button type="submit" className="btn" disabled={search.busy || !search.text.trim()}>
          <Search size={16} />
          {search.busy ? t("Searching …") : t("Search")}
        </button>
      </form>
      <p id="vinyl-search-hint" className="hint-line muted">
        {t(
          "Barcode or catalogue number find the pressing most exactly; they are on the sleeve or the label. MusicBrainz and Discogs are searched.",
        )}
      </p>
      {search.found?.discogs_skipped && (
        <p className="hint-line muted">
          {t("Discogs is asked only with a token (Settings › Sources for track info).")}
        </p>
      )}
      {search.found?.failed.map((why) => (
        <p key={why} className="discogs-note" role="alert">
          <TriangleAlert size={14} aria-hidden="true" />
          <span>{why}</span>
        </p>
      ))}
      {search.found && albums.length === 0 && !search.busy && (
        <p className="vinyl-none" role="status">
          {t("Nothing found. Try the barcode or the catalogue number, or record without an album.")}
        </p>
      )}
      {albums.length > 0 && (
        <div className="discogs-split vinyl-split">
          <div>
            <p className="vinyl-count" role="status">
              {t("Matches: {0}", { 0: String(albums.length) })}
            </p>
            <div ref={list} className="discogs-list" role="listbox" aria-label={t("Albums")}>
              {albums.map((a, i) => (
                <div
                  key={`${a.source}-${a.release_id}`}
                  role="option"
                  aria-selected={i === search.index}
                  tabIndex={i === search.index ? 0 : -1}
                  className="discogs-row vinyl-row"
                  onClick={() => set({ index: i })}
                  onDoubleClick={() => takeAlbum(true)}
                  onKeyDown={(e) => {
                    if (e.key === "ArrowDown") {
                      e.preventDefault();
                      move(i + 1);
                    } else if (e.key === "ArrowUp") {
                      e.preventDefault();
                      move(i - 1);
                    } else if (e.key === "Home") {
                      e.preventDefault();
                      move(0);
                    } else if (e.key === "End") {
                      e.preventDefault();
                      move(albums.length - 1);
                    } else if (e.key === "Enter") {
                      e.preventDefault();
                      takeAlbum(true);
                    }
                  }}
                >
                  <span className="discogs-album">
                    <b>
                      {a.artist} – {a.album}
                    </b>
                    <span className="muted">
                      {[a.year, a.format, a.country, a.catalog, a.source]
                        .filter(Boolean)
                        .join(" · ")}
                    </span>
                  </span>
                  <LengthsChip album={a} />
                </div>
              ))}
            </div>
            <p className="hint-line muted">
              <Info size={12} aria-hidden="true" />{" "}
              {t(
                "Where lengths are missing, PsyAudio cuts at the pauses; you check the cuts afterwards.",
              )}
            </p>
          </div>
          {shown && <Preview album={shown} />}
        </div>
      )}
    </div>
  );
}
