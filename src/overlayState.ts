import type { Target } from "./player";

/** What the main window tells the floating player. */
export type OverlayState = {
  title: string;
  artist: string;
  song: Target;
  paused: boolean;
  ready: boolean;
  failed: boolean;
  /** Whether somebody else controls the song. */
  locked: boolean;
  position: number;
  duration: number;
  hasPrevious: boolean;
  hasNext: boolean;
};

/** What the floating player asks the main window for. */
export type OverlayCommand = "ready" | "toggle" | "previous" | "next" | "open";

/** Where its position is stored. */
export const OVERLAY_PLACE = "overlay-place";
