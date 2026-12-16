import type { CueAlbum, FileRow } from "../../store/files";

export type Row =
  | {
      kind: "group";
      key: string;
      title: string;
      year: string;
      count: number;
      /** Every file of the run has a title tag. */
      tagged: boolean;
      /** Every file of the run has a cover. */
      cover: boolean;
      /** The audio file of an album with a CUE file, and whether its tracks are shown. */
      album?: { audio: string; split: boolean };
    }
  | { kind: "file"; index: number; file: FileRow };

function parentParts(path: string): { dir: string; name: string } {
  const parts = path.split(/[\\/]/);
  parts.pop();
  return { dir: parts.join("/"), name: parts[parts.length - 1] ?? "" };
}

function album(f: FileRow): { key: string; title: string } {
  const t = f.tags ?? {};
  const artist = t["album artist"] || t.artist || "";
  const name = t.album || "";
  if (name)
    return { key: `a\u0000${artist}\u0000${name}`, title: artist ? `${artist} – ${name}` : name };
  const { dir, name: folder } = parentParts(f.path);
  return { key: `d\u0000${dir}`, title: folder };
}

/** An album with a CUE file is a group of its own, named alike as tracks and as one file. */
function cueAlbum(f: FileRow, albums: Record<string, CueAlbum>) {
  const audio = f.cue?.audio ?? f.path;
  const first = albums[audio]?.tracks[0];
  if (!first) return null;
  return { key: `c\u0000${audio}`, title: album(first).title, audio, year: first.tags?.year ?? "" };
}

/**
 * The list as shown: a group row wherever a file belongs to another album than the one before.
 * Display only; the order of the files never changes. Album = album artist (else artist) plus
 * album from the tags; without them the folder.
 */
export function groupRuns(files: FileRow[], albums: Record<string, CueAlbum> = {}): Row[] {
  const rows: Row[] = [];
  let group: Extract<Row, { kind: "group" }> | null = null;
  files.forEach((file, index) => {
    const cue = cueAlbum(file, albums);
    const { key, title } = cue ?? album(file);
    if (!group || group.key !== key) {
      group = {
        kind: "group",
        key,
        title,
        year: cue?.year ?? file.tags?.year ?? "",
        count: 0,
        tagged: true,
        cover: true,
        ...(cue && { album: { audio: cue.audio, split: Boolean(file.cue) } }),
      };
      rows.push(group);
    }
    group.count += 1;
    group.tagged &&= Boolean(file.tags?.title);
    group.cover &&= file.cover;
    rows.push({ kind: "file", index, file });
  });
  return rows;
}
