import { allKept, type CueMode, cueMode } from "../../store/cueTracks";
import { useFiles } from "../../store/files";

/** How the list's tracks from CUE files are written, and whether nothing is converted at all. */
export function useCueMode(): { mode: CueMode | null; split: boolean } {
  const files = useFiles((s) => s.files);
  const chosen = useFiles((s) => s.cueMode);
  const mode = cueMode(files, chosen);
  return { mode, split: allKept(files, mode) };
}
