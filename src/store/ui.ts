import { create } from "zustand";

export type Page = "convert" | "batch" | "cd" | "vinyl" | "settings" | "setup" | "whatsnew";

interface Toast {
  id: number;
  text: string;
}

interface UiState {
  page: Page;
  /** The page before the current one: "What's new" closes back to it. */
  previous: Page;
  toast: Toast | null;
  /** Files are being dragged over the window. */
  dragging: boolean;
  setPage: (page: Page) => void;
  setDragging: (dragging: boolean) => void;
  /** A short message at the bottom of the window (4 s), as in the egui version. */
  notify: (text: string) => void;
}

let next = 1;

export const useUi = create<UiState>((set) => ({
  page: "convert",
  previous: "convert",
  toast: null,
  dragging: false,
  setPage: (page) => set((s) => (page === s.page ? {} : { page, previous: s.page })),
  setDragging: (dragging) => set({ dragging }),
  notify: (text) => {
    next += 1;
    set({ toast: { id: next, text } });
  },
}));
