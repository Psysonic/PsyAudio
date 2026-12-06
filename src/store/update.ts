import { create } from "zustand";
import type { Offer } from "../ipc/update";

/** idle: the offer is shown; downloading → checking → done (or failed). */
export type UpdatePhase = "idle" | "downloading" | "checking" | "done" | "failed";

export interface UpdateState {
  /** A newer version, once found (also while the dialog is closed). */
  offer: Offer | null;
  /** The dialog is shown. */
  open: boolean;
  phase: UpdatePhase;
  /** Bytes loaded and the download's size (0 when unknown). */
  got: number;
  total: number;
  /** Why the last install failed, in words. */
  error: string | null;
  /** "Update when finished" was clicked during a rip or conversion: installs once it is over. */
  queued: boolean;
  /** "Check now" in the settings is running. */
  checking: boolean;
  /** What "Check now" found: up to date, or a failure in words. */
  result: { kind: "current" } | { kind: "failed"; reason: string } | null;
}

export const initialUpdate = (): UpdateState => ({
  offer: null,
  open: false,
  phase: "idle",
  got: 0,
  total: 0,
  error: null,
  queued: false,
  checking: false,
  result: null,
});

export const useUpdate = create<UpdateState>(initialUpdate);
