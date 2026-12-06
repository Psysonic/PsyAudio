import { describe, expect, it } from "vitest";
import { blocks, inline, releaseLine, section } from "./notes";

const FILE = `# What's New

Preamble.

## [1.2.0] - 2026-12-12

## Highlights

### Several drives at once

- One tab per **drive**, see [the guide](https://example.org/guide).

## Fixed

- The window stays filled.

## [1.1.0]

- Older.
`;

describe("the section of a version", () => {
  it("is the text under its header, with the date", () => {
    const s = section(FILE, "1.2.0");
    expect(s?.date).toBe("2026-12-12");
    expect(s?.body.startsWith("## Highlights")).toBe(true);
    expect(s?.body).toContain("The window stays filled.");
    expect(s?.body).not.toContain("Older.");
    expect(section(FILE, "1.1.0")).toEqual({ date: null, body: "- Older." });
  });

  it("a release candidate or a dev build reads its release line", () => {
    expect(releaseLine("1.2.0-rc.3")).toBe("1.2.0");
    expect(releaseLine("1.2.0")).toBe("1.2.0");
    expect(section(FILE, "1.2.0-rc.3")?.date).toBe("2026-12-12");
  });

  it("is missing for an unknown version or an empty section", () => {
    expect(section(FILE, "1.3.0")).toBeNull();
    expect(section("## [1.3.0]\n\n## [1.2.0]\n- a\n", "1.3.0")).toBeNull();
    // dots are not wildcards
    expect(section("## [1x2x0]\n- a\n", "1.2.0")).toBeNull();
  });
});

describe("markdown in blocks", () => {
  it("headings, lists and paragraphs", () => {
    expect(blocks("## Highlights\n\n### Drives\n\n- one\n- two\n\nText\nmore\n* three")).toEqual([
      { kind: "heading", level: 2, text: "Highlights" },
      { kind: "heading", level: 3, text: "Drives" },
      { kind: "list", items: ["one", "two"] },
      { kind: "para", text: "Text more" },
      { kind: "list", items: ["three"] },
    ]);
  });

  it("a list item may run over several lines", () => {
    expect(blocks("- one\n  goes on\n- two")).toEqual([
      { kind: "list", items: ["one goes on", "two"] },
    ]);
  });

  it("inline: bold kept, links become their text, code marks dropped", () => {
    expect(inline("A **bold** [link](https://x) and `code`")).toEqual([
      { text: "A ", bold: false },
      { text: "bold", bold: true },
      { text: " link and code", bold: false },
    ]);
  });
});
