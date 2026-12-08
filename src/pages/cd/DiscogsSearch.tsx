import { Check, EqualNot, ExternalLink, TriangleAlert } from "lucide-react";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { fmtLen } from "../../format";
import { type DiscogsHit, type DiscogsResults, openDiscogsRelease } from "../../ipc/cd";
import { useCd } from "../../store/cd";
import { discogsSearch, takeDiscogs } from "./cdFlow";

/** A track may be this many seconds off and still fit (TOLERANCE_S in sources/discogs.rs). */
const TOLERANCE_S = 3;

/** "Search Discogs …", as in PsyTags: first artist and album (filled in from the page) or the
 * address of a release or master page, then the releases found in a list. A click shows a
 * release's tracks beside the disc's lengths; "Use this release" (or a double click, or Enter)
 * takes its track info. A release with another number of tracks is marked; taken all the same,
 * its titles go onto the disc in order. */
export function DiscogsSearch({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const meta = useCd((s) => s.meta);
  const [artist, setArtist] = useState(meta.artist);
  const [album, setAlbum] = useState(meta.album);
  const [address, setAddress] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [found, setFound] = useState<{ results: DiscogsResults; query: string } | null>(null);
  const empty = !artist.trim() && !album.trim() && !address.trim();

  const search = async () => {
    if (empty || busy) return;
    setBusy(true);
    setError(null);
    try {
      const results = await discogsSearch(artist, album, address);
      if (results.hits.length === 0) {
        setError(
          t("Nothing found on Discogs. Check the names, or paste the address of the release."),
        );
      } else {
        const query = address.trim() || [artist.trim(), album.trim()].filter(Boolean).join(" · ");
        setFound({ results, query });
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const take = async (hit: DiscogsHit) => {
    if (!found || !hit.meta) return;
    await takeDiscogs(found.results.hits, hit);
    onClose();
  };

  return (
    <div className="overlay">
      {found ? (
        <Results
          results={found.results}
          query={found.query}
          onBack={() => setFound(null)}
          onClose={onClose}
          onTake={(hit) => void take(hit)}
        />
      ) : (
        <form
          className="picker discogs-search"
          role="dialog"
          aria-modal="true"
          aria-label={t("Search Discogs")}
          onKeyDown={(e) => {
            if (e.key === "Escape") onClose();
          }}
          onSubmit={(e) => {
            e.preventDefault();
            void search();
          }}
        >
          <header className="picker-head">
            <h2>{t("Search Discogs")}</h2>
          </header>
          <p className="dialog-text muted">
            {t(
              "Discogs has no disc IDs: it is searched by name. The releases found are listed with their tracks beside this disc's.",
            )}
          </p>
          <div className="field">
            <label className="lbl" htmlFor="discogs-artist">
              {t("Artist")}
            </label>
            <input
              id="discogs-artist"
              className="text-field"
              value={artist}
              // biome-ignore lint/a11y/noAutofocus: the first field of a dialog opened on purpose
              autoFocus
              onChange={(e) => setArtist(e.target.value)}
            />
          </div>
          <div className="field">
            <label className="lbl" htmlFor="discogs-album">
              {t("Album")}
            </label>
            <input
              id="discogs-album"
              className="text-field"
              value={album}
              onChange={(e) => setAlbum(e.target.value)}
            />
          </div>
          <div className="or-rule" aria-hidden="true">
            {t("or")}
          </div>
          <div className="field">
            <label className="lbl" htmlFor="discogs-address">
              {t("Discogs address or number")}
            </label>
            <input
              id="discogs-address"
              className="text-field"
              value={address}
              placeholder="https://www.discogs.com/release/…"
              aria-describedby="discogs-address-hint"
              onChange={(e) => setAddress(e.target.value)}
            />
            <span id="discogs-address-hint" className="hint-line muted">
              {t("A release or master page from discogs.com. The address wins over the name.")}
            </span>
          </div>
          {error && (
            <p className="discogs-note" role="alert">
              <TriangleAlert size={14} aria-hidden="true" />
              <span>{error}</span>
            </p>
          )}
          <div className="dialog-actions">
            <button type="button" className="btn" onClick={onClose}>
              {t("Cancel")}
            </button>
            <button type="submit" className="btn primary" disabled={empty || busy}>
              {busy ? t("Searching …") : t("Search")}
            </button>
          </div>
        </form>
      )}
    </div>
  );
}

/** The releases found, and the tracks of the one chosen beside the disc's lengths. */
function Results({
  results,
  query,
  onBack,
  onClose,
  onTake,
}: {
  results: DiscogsResults;
  query: string;
  onBack: () => void;
  onClose: () => void;
  onTake: (hit: DiscogsHit) => void;
}) {
  const { t } = useTranslation();
  const { hits, disc } = results;
  const [index, setIndex] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const hit = hits[index];

  const move = (to: number) => {
    const i = Math.max(0, Math.min(hits.length - 1, to));
    setIndex(i);
    list.current?.querySelectorAll<HTMLElement>("[role=option]")[i]?.focus();
  };

  return (
    <div
      className="picker discogs-results"
      role="dialog"
      aria-modal="true"
      aria-labelledby="discogs-results-title"
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
      }}
    >
      <header className="picker-head discogs-results-head">
        <h2 id="discogs-results-title">{t("Discogs results")}</h2>
        <span className="muted">
          {[
            query,
            t("Matches: {0}", { 0: String(hits.length) }),
            t("Tracks on this disc: {0}", { 0: String(disc.length) }),
          ].join(" · ")}
        </span>
      </header>
      <div className="discogs-split">
        <div ref={list} className="discogs-list" role="listbox" aria-label={t("Releases")}>
          <div className="discogs-row discogs-row-head" aria-hidden="true">
            <span>{t("Album")}</span>
            <span>{t("Year")}</span>
            <span>{t("Country")}</span>
            <span>{t("Format")}</span>
            <span className="num">{t("Tracks")}</span>
          </div>
          {hits.map((h, i) => (
            <div
              key={h.url}
              role="option"
              aria-selected={i === index}
              tabIndex={i === index ? 0 : -1}
              className={`discogs-row${h.fits ? "" : " off"}`}
              onClick={() => setIndex(i)}
              onDoubleClick={() => onTake(h)}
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
                  move(hits.length - 1);
                } else if (e.key === "Enter") {
                  e.preventDefault();
                  onTake(h);
                }
              }}
            >
              <span className="discogs-album">
                <b>{h.album}</b>
                <span className="muted">{h.artist}</span>
              </span>
              <span>{h.year}</span>
              <span>{h.country}</span>
              <span>{h.format}</span>
              <span className="num">
                {h.fits ? h.tracks.length : <span className="chip warn">{h.tracks.length}</span>}
              </span>
            </div>
          ))}
        </div>
        {hit && <Preview hit={hit} disc={disc} />}
      </div>
      <div className="dialog-actions">
        <button type="button" className="btn" onClick={onBack}>
          {t("Back")}
        </button>
        <button type="button" className="btn" onClick={onClose}>
          {t("Cancel")}
        </button>
        <button
          type="button"
          className="btn primary"
          disabled={!hit?.meta}
          onClick={() => hit && onTake(hit)}
        >
          {t("Use this release")}
        </button>
      </div>
    </div>
  );
}

/** A release's tracks beside the disc's lengths, and whether it fits the disc. */
function Preview({ hit, disc }: { hit: DiscogsHit; disc: number[] }) {
  const { t } = useTranslation();
  const facts = [
    hit.artist,
    hit.year,
    hit.country,
    hit.format,
    [hit.label, hit.catalog].filter(Boolean).join(" "),
  ];
  const rows = Math.max(hit.tracks.length, disc.length);
  return (
    <section className="discogs-preview" aria-label={hit.album}>
      <header>
        <h3>{hit.album}</h3>
        <p className="muted">{facts.filter(Boolean).join(" · ")}</p>
      </header>
      {!hit.fits && (
        <p className="discogs-note" role="status">
          <TriangleAlert size={14} aria-hidden="true" />
          <span>
            {t("This release has {0} tracks, the disc has {1}. It is probably another edition.", {
              0: String(hit.tracks.length),
              1: String(disc.length),
            })}{" "}
            {t("“Use this release” takes its titles in order; check them in the track list.")}
          </span>
        </p>
      )}
      <table className="discogs-tracks">
        <thead>
          <tr>
            <th className="num">#</th>
            <th>{t("Title")}</th>
            <th className="num">Discogs</th>
            <th className="num">{t("Disc")}</th>
            <th>
              <span className="sr-only">{t("Length")}</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {Array.from({ length: rows }, (_, i) => {
            const tr = hit.tracks[i];
            const own = disc[i];
            const secs = tr?.seconds ?? null;
            const known = secs !== null && own !== undefined;
            const fits = known && Math.abs(secs - own) <= TOLERANCE_S;
            return (
              // biome-ignore lint/suspicious/noArrayIndexKey: the rows are the positions on the disc
              <tr key={i}>
                <td className="num muted">{i + 1}</td>
                <td>{tr?.title ?? ""}</td>
                <td className="num">{secs !== null ? fmtLen(secs) : "–"}</td>
                <td className="num">{own !== undefined ? fmtLen(own) : "–"}</td>
                <td>
                  {known &&
                    (fits ? (
                      <Check size={13} className="fits" aria-label={t("Length fits")} />
                    ) : (
                      <EqualNot size={13} className="differs" aria-label={t("Length differs")} />
                    ))}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <button
        type="button"
        className="link-btn discogs-open"
        onClick={() => void openDiscogsRelease(hit.url)}
      >
        <ExternalLink size={13} aria-hidden="true" />
        {t("Open on Discogs")}
      </button>
    </section>
  );
}
