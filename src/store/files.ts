import { create } from "zustand";
import type { Info } from "../ipc/bindings/Info";
import { type CueMode, type CueTrack, fileKey } from "./cueTracks";

/** One file in the converter list; tags and info arrive later from Rust. */
export interface FileRow {
  id: number;
  path: string;
  /** The folder the file was found in when a folder was added (for "keep path"). */
  root: string | null;
  size: number;
  tags: Record<string, string> | undefined;
  info: Info | undefined;
  cover: boolean;
  /** Set for a track of an album kept as one file; `path` is then the one it would have as a
   * file of its own. */
  cue?: CueTrack;
}

/** An album kept as one file: shown as its tracks or as the file. */
export interface CueAlbum {
  whole: FileRow;
  tracks: FileRow[];
}

interface FilesState {
  files: FileRow[];
  /** Selected row indices, as in the egui list. */
  selected: Set<number>;
  /** Albums with a CUE file, by the path of their audio file. */
  albums: Record<string, CueAlbum>;
  /** How tracks from CUE files are written, once chosen. */
  cueMode: CueMode | null;
  /** Adds files not in the list yet; returns the ones added. */
  add: (rows: FileRow[], albums?: Record<string, CueAlbum>) => FileRow[];
  /** Shows an album as its tracks or as one file, in its place in the list. */
  showAlbum: (audio: string, as: "tracks" | "file") => void;
  setCueMode: (mode: CueMode) => void;
  /** Tags and info of several files in one update (they arrive one by one from Rust). */
  setInfos: (
    infos: { id: number; tags: Record<string, string>; info: Info; cover: boolean }[],
  ) => void;
  setSelected: (selected: Set<number>) => void;
  removeSelected: () => void;
  clear: () => void;
}

export const useFiles = create<FilesState>((set, get) => ({
  files: [],
  selected: new Set(),
  albums: {},
  cueMode: null,
  add: (rows, albums = {}) => {
    const { files } = get();
    const known = new Set(files.map(fileKey));
    const split = new Set(files.flatMap((f) => (f.cue ? [f.cue.audio] : [])));
    const fresh = rows.filter((r) => {
      const key = fileKey(r);
      // an album already listed as one file, or a file already listed as its tracks
      if (known.has(key) || (r.cue ? known.has(r.cue.audio) : split.has(r.path))) return false;
      known.add(key);
      return true;
    });
    if (fresh.length) {
      const added = new Set(fresh.map((f) => f.cue?.audio ?? f.path));
      const entries = Object.entries(albums).filter(([audio]) => added.has(audio));
      set({
        files: [...files, ...fresh],
        albums: { ...get().albums, ...Object.fromEntries(entries) },
      });
    }
    return fresh;
  },
  showAlbum: (audio, as) => {
    const { files, albums } = get();
    const album = albums[audio];
    if (!album) return;
    const own = (f: FileRow) => (f.cue?.audio ?? f.path) === audio;
    const at = files.findIndex(own);
    if (at < 0) return;
    const rows = as === "tracks" ? album.tracks : [album.whole];
    const rest = files.slice(at).filter((f) => !own(f));
    set({ files: [...files.slice(0, at), ...rows, ...rest], selected: new Set() });
  },
  setCueMode: (cueMode) => set({ cueMode }),
  setInfos: (infos) => {
    if (infos.length === 0) return;
    const byId = new Map(infos.map((i) => [i.id, i]));
    set({
      files: get().files.map((f) => {
        const i = byId.get(f.id);
        return i ? { ...f, tags: i.tags, info: i.info, cover: i.cover } : f;
      }),
    });
  },
  setSelected: (selected) => set({ selected }),
  removeSelected: () => {
    const { files, selected } = get();
    set({ files: files.filter((_, i) => !selected.has(i)), selected: new Set() });
  },
  clear: () => set({ files: [], selected: new Set(), albums: {}, cueMode: null }),
}));
