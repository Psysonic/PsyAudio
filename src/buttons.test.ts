import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, resolve } from "node:path";
import { describe, expect, it } from "vitest";

// vitest runs from the project folder; under jsdom import.meta.url is not a file URL
const src = resolve(process.cwd(), "src");

function cssFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return cssFiles(path);
    return name.endsWith(".css") ? [path] : [];
  });
}

/** Every rule of the app's stylesheets: selector and body, comments left out. */
const rules = cssFiles(src).flatMap((file) =>
  [
    ...readFileSync(file, "utf8")
      .replace(/\/\*[\s\S]*?\*\//g, "")
      .matchAll(/([^{}]+)\{([^{}]*)\}/g),
  ].map(([, selector, body]) => ({ file, selector: (selector ?? "").trim(), body: body ?? "" })),
);

describe("buttons in a row are even", () => {
  it("every kind of button takes its height from one token", () => {
    const base = rules.find((r) => r.selector === ".btn");
    expect(base?.body).toMatch(/height:\s*var\(--btn-height\)/);
    const tokens = readFileSync(join(src, "styles", "tokens.css"), "utf8");
    expect(tokens).toMatch(/--btn-height:\s*\d+px/);
  });

  it("no button kind sets a height of its own (a text link styled as a button aside)", () => {
    const own = rules.filter(
      (r) =>
        r.selector !== ".btn" &&
        r.selector.split(",").some((s) => /\.btn\b(?![-\w])/.test(s) && !/\.btn\.link\b/.test(s)) &&
        /(^|[;\s])(min-|max-)?height\s*:/.test(r.body),
    );
    expect(own.map((r) => `${r.file}: ${r.selector}`)).toEqual([]);
  });
});
