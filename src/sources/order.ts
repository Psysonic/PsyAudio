import type { SourceSettings } from "../ipc/bindings/SourceSettings";

/** The track-info sources, as in PsyTags: asked in the user's order, the first that finds the disc
 * wins. The same rules as `crates/core/src/sources/mod.rs`, which does the asking. */

export type SourceName = "MusicBrainz" | "gnudb" | "Discogs";
export const SOURCES: SourceName[] = ["MusicBrainz", "gnudb", "Discogs"];

/** Settings from before the sources: MusicBrainz alone. */
export const NO_SOURCES: SourceSettings = {
  order: [],
  off: [],
  discogs_token: "",
  gnudb_email: "",
};

export interface Arranged {
  name: SourceName;
  on: boolean;
}

/** An address that looks like one: something@host.tld, no spaces. */
export function validEmail(email: string): boolean {
  return /^[^\s@]+@[^\s@.][^\s@]*\.[^\s@]*[^\s@.]$/.test(email.trim());
}

/** Whether the source has what it needs: Discogs a token, gnudb an e-mail address. */
export function setUp(name: SourceName, s: SourceSettings): boolean {
  if (name === "Discogs") return s.discogs_token.trim() !== "";
  if (name === "gnudb") return validEmail(s.gnudb_email);
  return true;
}

export function arranged(s: SourceSettings): Arranged[] {
  const out: SourceName[] = [];
  for (const n of s.order)
    if ((SOURCES as string[]).includes(n) && !out.includes(n as SourceName))
      out.push(n as SourceName);
  for (const n of SOURCES) if (!out.includes(n)) out.push(n);
  return out.map((name) => ({ name, on: !s.off.includes(name) }));
}

function saved(s: SourceSettings, list: Arranged[]): SourceSettings {
  return {
    ...s,
    order: list.map((x) => x.name),
    off: list.filter((x) => !x.on).map((x) => x.name),
  };
}

/** The sources a lookup asks, in order; MusicBrainz when none is on and set up. */
export function ready(s: SourceSettings): SourceName[] {
  const list = arranged(s)
    .filter((x) => x.on && setUp(x.name, s))
    .map((x) => x.name);
  return list.length > 0 ? list : ["MusicBrainz"];
}

/** One place up (-1) or down (+1). */
export function moved(s: SourceSettings, name: SourceName, by: -1 | 1): SourceSettings {
  const list = arranged(s);
  const i = list.findIndex((x) => x.name === name);
  const j = i + by;
  if (i < 0 || j < 0 || j >= list.length) return saved(s, list);
  const [item] = list.splice(i, 1);
  if (item) list.splice(j, 0, item);
  return saved(s, list);
}

export function switched(s: SourceSettings, name: SourceName, on: boolean): SourceSettings {
  return saved(
    s,
    arranged(s).map((x) => (x.name === name ? { ...x, on } : x)),
  );
}

/** `name` to the top and on; the others keep their order. */
export function putFirst(s: SourceSettings, name: SourceName): SourceSettings {
  return saved(s, [{ name, on: true }, ...arranged(s).filter((x) => x.name !== name)]);
}
