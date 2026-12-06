import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useCd } from "../../store/cd";
import { discogsSearch } from "./cdFlow";

/** "Search Discogs …", as in PsyTags: artist and album (filled in from the page) or the address of
 * a release or master page; the releases with the disc's number of tracks become the matches. */
export function DiscogsSearch({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const meta = useCd((s) => s.meta);
  const [artist, setArtist] = useState(meta.artist);
  const [album, setAlbum] = useState(meta.album);
  const [address, setAddress] = useState("");
  const [busy, setBusy] = useState(false);
  const empty = !artist.trim() && !album.trim() && !address.trim();

  const search = async () => {
    if (empty || busy) return;
    setBusy(true);
    await discogsSearch(artist, album, address);
    setBusy(false);
    onClose();
  };

  return (
    <div className="overlay">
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
            "Discogs has no disc IDs: it is searched by name, and only releases with as many tracks as this disc are offered.",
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
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={onClose}>
            {t("Cancel")}
          </button>
          <button type="submit" className="btn primary" disabled={empty || busy}>
            {busy ? t("Searching …") : t("Search")}
          </button>
        </div>
      </form>
    </div>
  );
}
