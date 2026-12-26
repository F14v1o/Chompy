import { invoke } from "@tauri-apps/api/core";

export type Tool = { name: string; purpose: string; found: boolean; version: string | null };
export type ToolReport = { tools: Tool[]; ready: boolean; installHint: string };

export type Video = {
  id: string;
  title: string;
  channel: string | null;
  duration: number | null;
  live: boolean;
};

/** Mirrors `PlayerStatus` in src-tauri/src/player.rs */
export type PlayerStatus =
  | { state: "idle" }
  | { state: "loading" }
  | { state: "ready" }
  | { state: "error"; message: string };

/** Mirrors `Control` in src-tauri/src/player.rs */
export type Control =
  | { type: "togglePause" }
  | { type: "toggleMute" }
  | { type: "seekTo"; seconds: number }
  | { type: "seekBy"; seconds: number }
  | { type: "volume"; value: number }
  | { type: "speed"; value: number }
  | { type: "subtitles"; track: number | null };

export type PlayOptions = { maxHeight: number; volume: number; speed: number; start: number };

export type Bounds = { x: number; y: number; width: number; height: number; clipBottom: number };

export const checkTools = () => invoke<ToolReport>("check_tools");
export const videoId = (link: string) => invoke<string>("video_id", { link });
export const searchVideos = (query: string) => invoke<Video[]>("search_videos", { query });
export const play = (id: string, options: PlayOptions) => invoke("play", { id, options });
export const stop = () => invoke("stop");
export const control = (control: Control) => void invoke("control", { control }).catch(console.warn);
export const setVideoBounds = (bounds: Bounds) => invoke("set_video_bounds", { bounds });

export function formatTime(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const pad = (value: number) => String(value).padStart(2, "0");
  const [hours, minutes] = [Math.floor(total / 3600), Math.floor(total / 60) % 60];
  return hours > 0
    ? `${hours}:${pad(minutes)}:${pad(total % 60)}`
    : `${minutes}:${pad(total % 60)}`;
}
