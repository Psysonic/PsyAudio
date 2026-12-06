import { ExternalLink, Sparkles, X } from "lucide-react";
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { openReleasePage } from "../ipc/update";
import { useUi } from "../store/ui";
import { Markdown } from "./Markdown";
import { changelog, highlights, resolveHighlights } from "./news";
import "./whatsnew.css";

type View = "highlights" | "changelog";
const VIEWS: View[] = ["highlights", "changelog"];

/** "What's new" of this version, as in Psysonic: the highlights in plain words, and the
 * changelog. Opened from the hint in the sidebar or Settings › Updates. */
export function WhatsNewPage({ version = __APP_VERSION__ }: { version?: string }) {
  const { t } = useTranslation();
  const [view, setView] = useState<View>("highlights");
  const title = useRef<HTMLHeadingElement>(null);
  const tabs = useRef<Record<View, HTMLButtonElement | null>>({
    highlights: null,
    changelog: null,
  });
  // the built-in text at once; the release's whats-new.md replaces it once it is there
  const [news, setNews] = useState(() => highlights(version));
  const changes = changelog(version);

  useEffect(() => {
    let gone = false;
    void resolveHighlights(version).then((s) => {
      if (!gone && s) setNews(s);
    });
    return () => {
      gone = true;
    };
  }, [version]);
  const shown = view === "highlights" ? news : changes;

  useEffect(() => title.current?.focus(), []);

  const close = () => useUi.getState().setPage(useUi.getState().previous);

  // Escape closes the page, unless a dialog above it takes the key
  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      if (document.querySelector('[aria-modal="true"]')) return;
      useUi.getState().setPage(useUi.getState().previous);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // tablist: arrow keys, Home and End move between the two tabs
  const onTabKey = (e: KeyboardEvent) => {
    const at = VIEWS.indexOf(view);
    const to =
      e.key === "ArrowRight"
        ? VIEWS[(at + 1) % VIEWS.length]
        : e.key === "ArrowLeft"
          ? VIEWS[(at + VIEWS.length - 1) % VIEWS.length]
          : e.key === "Home"
            ? VIEWS[0]
            : e.key === "End"
              ? VIEWS[VIEWS.length - 1]
              : null;
    if (!to) return;
    e.preventDefault();
    setView(to);
    tabs.current[to]?.focus();
  };

  const tab = (v: View, label: string) => (
    <button
      ref={(el) => {
        tabs.current[v] = el;
      }}
      id={`wn-tab-${v}`}
      type="button"
      role="tab"
      aria-selected={view === v}
      aria-controls="wn-panel"
      tabIndex={view === v ? 0 : -1}
      className={view === v ? "wn-tab on" : "wn-tab"}
      onClick={() => setView(v)}
    >
      {label}
    </button>
  );

  return (
    <div className="page">
      <div className="page-main">
        <header className="top wn-top">
          <Sparkles size={20} className="wn-icon" aria-hidden="true" />
          <div className="wn-title">
            <h1 ref={title} tabIndex={-1}>
              {t("What's new")}
            </h1>
            <span className="wn-sub">
              {shown?.date
                ? t("Version {0} · {1}", { 0: version, 1: shown.date })
                : t("Version {0}", { 0: version })}
            </span>
          </div>
          <div className="top-actions">
            <button type="button" className="btn" onClick={() => void openReleasePage(version)}>
              <ExternalLink size={15} aria-hidden="true" />
              {t("On GitHub")}
            </button>
            <button
              type="button"
              className="icon-btn"
              aria-label={t("Close")}
              title={t("Close")}
              onClick={close}
            >
              <X size={18} />
            </button>
          </div>
        </header>
        <div className="wn-tabs" role="tablist" aria-label={t("What's new")} onKeyDown={onTabKey}>
          {tab("highlights", t("Highlights"))}
          {tab("changelog", t("Changelog"))}
        </div>
        <div
          id="wn-panel"
          className="content wn-body"
          role="tabpanel"
          aria-labelledby={`wn-tab-${view}`}
          // biome-ignore lint/a11y/noNoninteractiveTabindex: a tab panel without controls takes the focus (WAI-ARIA tabs)
          tabIndex={0}
        >
          {shown ? (
            <Markdown md={shown.body} />
          ) : (
            <p className="wn-empty">{t("Nothing written down for this version.")}</p>
          )}
        </div>
      </div>
    </div>
  );
}
