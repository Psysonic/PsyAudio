/** Reading WHATS_NEW.md and CHANGELOG.md: the section of a version, and its Markdown in blocks.
 * Only what the two files use: headings, lists, paragraphs, bold and links (shown as their text). */

export interface Section {
  /** "2026-12-12" from the header, if it has one. */
  date: string | null;
  /** The Markdown under the header, trimmed. */
  body: string;
}

export type Block =
  | { kind: "heading"; level: number; text: string }
  | { kind: "list"; items: string[] }
  | { kind: "para"; text: string };

export interface Span {
  text: string;
  bold: boolean;
}

/** "1.2.0" for "1.2.0", "1.2.0-rc.3" or "1.2.0-dev": a release candidate shows its release's text. */
export function releaseLine(version: string): string {
  return version.split("-")[0] ?? version;
}

const literal = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** The section `## [version]` (with an optional ` - date`), up to the next version; null when the
 * file has none or it is empty. */
export function section(md: string, version: string): Section | null {
  const header = new RegExp(`^## \\[${literal(releaseLine(version))}\\](?: - (\\S+))?\\s*$`, "m");
  const m = header.exec(md);
  if (!m) return null;
  const rest = md.slice(m.index + m[0].length);
  const next = /^## \[/m.exec(rest);
  const body = (next ? rest.slice(0, next.index) : rest).trim();
  return body ? { date: m[1] ?? null, body } : null;
}

/** The Markdown as headings, lists and paragraphs. */
export function blocks(md: string): Block[] {
  const out: Block[] = [];
  let list: string[] | null = null;
  let para: string[] | null = null;
  const close = () => {
    if (list) out.push({ kind: "list", items: list });
    if (para) out.push({ kind: "para", text: para.join(" ") });
    list = null;
    para = null;
  };
  for (const raw of md.split(/\r?\n/)) {
    const line = raw.trim();
    const heading = /^(#{1,6})\s+(.*)$/.exec(line);
    const item = /^[-*]\s+(.*)$/.exec(line);
    if (!line) {
      close();
    } else if (heading) {
      close();
      out.push({ kind: "heading", level: (heading[1] ?? "").length, text: heading[2] ?? "" });
    } else if (item) {
      if (para) close();
      list ??= [];
      list.push(item[1] ?? "");
    } else if (list && list.length > 0 && /^\s/.test(raw)) {
      // an item that goes on in the next, indented line
      list[list.length - 1] = `${list[list.length - 1]} ${line}`;
    } else {
      if (list) close();
      para ??= [];
      para.push(line);
    }
  }
  close();
  return out;
}

/** A line's text in runs of plain and bold; links keep their text, code marks go. */
export function inline(text: string): Span[] {
  const plain = text.replace(/\[([^\]]+)\]\([^)]*\)/g, "$1").replace(/`/g, "");
  const spans: Span[] = [];
  plain.split(/\*\*/).forEach((part, i) => {
    if (!part) return;
    const bold = i % 2 === 1;
    const last = spans[spans.length - 1];
    if (last && last.bold === bold) last.text += part;
    else spans.push({ text: part, bold });
  });
  return spans;
}
