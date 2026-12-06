import { ArrowDown, ArrowUp, CircleAlert, CircleCheck, ExternalLink } from "lucide-react";
import { type KeyboardEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { openDiscogsTokens, verifyDiscogsToken } from "../ipc/cd";
import { useSettings } from "../store/settings";
import { CollapsibleBox } from "../ui/CollapsibleBox";
import { arranged, moved, NO_SOURCES, type SourceName, setUp, switched, validEmail } from "./order";
import "./sources.css";

/** What each source is, in one line. */
const ABOUT: Record<SourceName, string> = {
  MusicBrainz: "By disc ID; with cover. Needs nothing.",
  gnudb: "The free CDDB, by disc ID. Needs your e-mail address.",
  Discogs: "Searched by name; label and catalog number. Needs a token.",
};

/** The order of the sources, as in PsyTags: arrow buttons or Alt+↑/↓ move a source, the check
 * takes it out of the lookup. Used in the settings and in the setup. */
export function SourceOrder() {
  const { t } = useTranslation();
  const s = useSettings((st) => st.settings?.sources) ?? NO_SOURCES;
  const update = useSettings((st) => st.update);
  const list = arranged(s);
  const move = (name: SourceName, by: -1 | 1) => {
    update((st) => {
      st.sources = moved(st.sources, name, by);
    });
    // the moved row keeps the focus at its new place
    requestAnimationFrame(() => document.getElementById(`source-${name}`)?.focus());
  };
  const onKey = (name: SourceName) => (e: KeyboardEvent) => {
    if (!e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    e.preventDefault();
    move(name, e.key === "ArrowUp" ? -1 : 1);
  };

  return (
    <ol className="source-order" aria-label={t("Order of the sources")}>
      {list.map((x, i) => (
        <li key={x.name} className={x.on ? "source-row" : "source-row off"}>
          <span className="source-pos" aria-hidden="true">
            {i + 1}
          </span>
          <label className="check source-name" onKeyDown={onKey(x.name)}>
            <input
              id={`source-${x.name}`}
              type="checkbox"
              checked={x.on}
              aria-describedby={`source-about-${x.name}`}
              onChange={(e) =>
                update((st) => {
                  st.sources = switched(st.sources, x.name, e.target.checked);
                })
              }
            />
            <span>
              <b>{x.name}</b>
              <small id={`source-about-${x.name}`}>
                {t(ABOUT[x.name])}
                {x.on && !setUp(x.name, s) && ` ${t("Not set up yet: it is left out.")}`}
              </small>
            </span>
          </label>
          <span className="source-move">
            <button
              type="button"
              className="icon-btn"
              aria-label={t("Move {0} up", { 0: x.name })}
              title={t("Move up (Alt+↑)")}
              disabled={i === 0}
              onClick={() => move(x.name, -1)}
            >
              <ArrowUp size={15} />
            </button>
            <button
              type="button"
              className="icon-btn"
              aria-label={t("Move {0} down", { 0: x.name })}
              title={t("Move down (Alt+↓)")}
              disabled={i === list.length - 1}
              onClick={() => move(x.name, 1)}
            >
              <ArrowDown size={15} />
            </button>
          </span>
        </li>
      ))}
    </ol>
  );
}

type TokenState =
  | { kind: "idle" }
  | { kind: "busy" }
  | { kind: "ok"; user: string }
  | { kind: "bad"; why: string };

/** Settings › Sources for track info: the order, Discogs' token and gnudb's e-mail address. */
export function SourcesBox() {
  const { t } = useTranslation();
  const s = useSettings((st) => st.settings?.sources) ?? NO_SOURCES;
  const update = useSettings((st) => st.update);
  const [token, setToken] = useState<TokenState>({ kind: "idle" });
  const emailBad = s.gnudb_email.trim() !== "" && !validEmail(s.gnudb_email);
  const summary = arranged(s)
    .filter((x) => x.on && setUp(x.name, s))
    .map((x) => x.name)
    .join(", ");

  const check = async () => {
    setToken({ kind: "busy" });
    try {
      setToken({ kind: "ok", user: await verifyDiscogsToken(s.discogs_token) });
    } catch (e) {
      setToken({ kind: "bad", why: String(e) });
    }
  };

  return (
    <CollapsibleBox id="sources" title={t("Sources for track info")} summary={summary}>
      <p className="hint">
        {t("A CD is looked up in this order; the first source that knows it gives the titles.")}
      </p>
      <SourceOrder />

      <div className="field">
        <label className="lbl" htmlFor="discogs-token">
          {t("Discogs token")}
        </label>
        <div className="row">
          <input
            id="discogs-token"
            className="text-field mono"
            type="password"
            autoComplete="off"
            spellCheck={false}
            value={s.discogs_token}
            aria-describedby="discogs-token-state"
            onChange={(e) => {
              setToken({ kind: "idle" });
              const v = e.target.value;
              update((st) => {
                st.sources.discogs_token = v.trim();
              });
            }}
          />
          <button
            type="button"
            className="btn"
            disabled={!s.discogs_token || token.kind === "busy"}
            onClick={() => void check()}
          >
            {token.kind === "busy" ? t("Checking …") : t("Check")}
          </button>
        </div>
        <p id="discogs-token-state" className="hint" role="status">
          {token.kind === "ok" && (
            <span className="ok-text">
              <CircleCheck size={14} aria-hidden="true" />
              {token.user ? t("Works: signed in as {0}", { 0: token.user }) : t("Works")}
            </span>
          )}
          {token.kind === "bad" && (
            <span className="warn-text">
              <CircleAlert size={14} aria-hidden="true" />
              {token.why}
            </span>
          )}
          {(token.kind === "idle" || token.kind === "busy") && (
            <>
              {t("Free for your Discogs account under Settings › Developers.")}{" "}
              <button type="button" className="link-btn" onClick={() => void openDiscogsTokens()}>
                <ExternalLink size={13} aria-hidden="true" />
                {t("Get a token")}
              </button>
            </>
          )}
        </p>
      </div>

      <div className="field">
        <label className="lbl" htmlFor="gnudb-email">
          {t("E-mail address for gnudb")}
        </label>
        <input
          id="gnudb-email"
          className="text-field"
          type="email"
          autoComplete="email"
          value={s.gnudb_email}
          aria-invalid={emailBad}
          aria-describedby="gnudb-email-hint"
          onChange={(e) => {
            const v = e.target.value;
            update((st) => {
              st.sources.gnudb_email = v.trim();
            });
          }}
        />
        <p id="gnudb-email-hint" className="hint">
          {emailBad
            ? t("This does not look like an e-mail address yet.")
            : !s.gnudb_email
              ? t(
                  "Without an address gnudb is left out when a CD is looked up: gnudb asks every program for the e-mail address of the person using it.",
                )
              : t(
                  "gnudb asks every program for the e-mail address of the person using it. It is sent with each lookup of a CD and nowhere else.",
                )}
        </p>
      </div>
    </CollapsibleBox>
  );
}
