import { describe, expect, it } from "vitest";
import type { SourceSettings } from "../ipc/bindings/SourceSettings";
import { arranged, moved, putFirst, ready, setUp, switched, validEmail } from "./order";

const none: SourceSettings = { order: [], off: [], discogs_token: "", gnudb_email: "" };
const all: SourceSettings = { ...none, discogs_token: "token", gnudb_email: "someone@example.org" };

describe("the order of the sources", () => {
  it("MusicBrainz, gnudb, Discogs out of the box; only MusicBrainz is set up", () => {
    expect(arranged(none)).toEqual([
      { name: "MusicBrainz", on: true },
      { name: "gnudb", on: true },
      { name: "Discogs", on: true },
    ]);
    expect(ready(none)).toEqual(["MusicBrainz"]);
    expect(ready(all)).toEqual(["MusicBrainz", "gnudb", "Discogs"]);
  });

  it("a saved order: unknown names out, missing ones at the end", () => {
    const s = { ...all, order: ["Discogs", "Napster", "Discogs"], off: ["gnudb"] };
    expect(arranged(s).map((x) => `${x.name}:${x.on}`)).toEqual([
      "Discogs:true",
      "MusicBrainz:true",
      "gnudb:false",
    ]);
    expect(ready(s)).toEqual(["Discogs", "MusicBrainz"]);
  });

  it("moving, switching and putting first", () => {
    const up = moved(all, "Discogs", -1);
    expect(up.order).toEqual(["MusicBrainz", "Discogs", "gnudb"]);
    expect(moved(up, "MusicBrainz", -1).order).toEqual(up.order);
    const off = switched(up, "MusicBrainz", false);
    expect(off.off).toEqual(["MusicBrainz"]);
    const first = putFirst(off, "MusicBrainz");
    expect(first.order).toEqual(["MusicBrainz", "Discogs", "gnudb"]);
    expect(first.off).toEqual([]);
    // everything off: MusicBrainz still answers
    expect(ready({ ...all, off: ["MusicBrainz", "gnudb", "Discogs"] })).toEqual(["MusicBrainz"]);
  });

  it("what a source needs", () => {
    expect(setUp("Discogs", { ...none, discogs_token: "  " })).toBe(false);
    expect(setUp("gnudb", all)).toBe(true);
    expect(validEmail("someone@example.org")).toBe(true);
    for (const bad of [
      "",
      "someone",
      "@example.org",
      "someone@example",
      "some one@example.org",
      "a@b@c.d",
    ])
      expect(validEmail(bad)).toBe(false);
  });
});
