import { addPaths, type FileEntry, type FileInfo, readFileInfo } from "../../ipc/files";
import { type CueAlbum, type FileRow, useFiles } from "../../store/files";
import { useUi } from "../../store/ui";

let queued: FileInfo[] = [];
let scheduled = false;

/** Infos arrive one per file: they are applied once per frame, so a long list renders once per frame. */
export function queueInfo(i: FileInfo) {
  queued.push(i);
  if (scheduled) return;
  scheduled = true;
  requestAnimationFrame(() => {
    scheduled = false;
    const batch = queued;
    queued = [];
    useFiles.getState().setInfos(batch);
  });
}

/** The rows of an added file: an album with a CUE file shows as its tracks. */
function toRows({ album, ...file }: FileEntry): { rows: FileRow[]; album?: CueAlbum } {
  const whole: FileRow = { ...file, tags: undefined, info: undefined, cover: false };
  if (!album) return { rows: [whole] };
  const { sheet, keep, lossy } = album;
  const tracks = album.tracks.map((t, track) => ({
    ...t,
    root: file.root,
    cue: { sheet, audio: file.path, track, keep, lossy },
  }));
  return { rows: tracks, album: { whole, tracks } };
}

async function readInfo(files: FileRow[]): Promise<void> {
  if (files.length === 0) return;
  await readFileInfo(
    files.map((f) => [f.id, f.path]),
    queueInfo,
  );
}

/** Adds files, folders and CUE files to the converter list and reads tags in the background. */
export async function addFiles(paths: string[], root: string | null = null): Promise<void> {
  if (paths.length === 0) return;
  const { files, problems } = await addPaths(paths, root);
  if (problems.length > 0) useUi.getState().notify([...new Set(problems)].join(" "));
  const entries = files.map(toRows);
  const albums = Object.fromEntries(
    entries.flatMap(({ album }) => (album ? [[album.whole.path, album]] : [])),
  );
  const rows = entries.flatMap((e) => e.rows);
  const added = useFiles.getState().add(rows, albums);
  await readInfo(added.filter((f) => !f.cue));
}

/** Switches an album between its tracks and the one file it is. */
export function showAlbum(audio: string, as: "tracks" | "file") {
  useFiles.getState().showAlbum(audio, as);
  if (as === "file")
    void readInfo(useFiles.getState().files.filter((f) => !f.cue && f.path === audio));
}
