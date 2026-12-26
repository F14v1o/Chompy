import { invoke } from "@tauri-apps/api/core";

export type Tool = { name: string; purpose: string; found: boolean; version: string | null };
export type ToolReport = { tools: Tool[]; ready: boolean; installHint: string };

export type Video = {
  id: string;
  title: string;
  channel: string | null;
  channelId: string | null;
  duration: number | null;
  live: boolean;
  /** Unix time in seconds, often only approximate. */
  published: number | null;
};

export type Channel = { id: string; name: string };
export type Progress = { done: number; total: number };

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
export const listChannels = () => invoke<Channel[]>("channels");
export const subscribe = (channel: Channel) => invoke("subscribe", { channel });
export const unsubscribe = (id: string) => invoke("unsubscribe", { id });
export const loadFeed = () => invoke<Video[]>("feed");

let runningRefresh: Promise<string[]> | null = null;
/**
 * Resolves to the names of channels that could not be checked.
 * Joins a refresh that is still running, for example after watching a video.
 */
export function refreshFeed(): Promise<string[]> {
  runningRefresh ??= invoke<string[]>("refresh_feed").finally(() => (runningRefresh = null));
  return runningRefresh;
}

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

const AGE_UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ["year", 365.25 * 86400],
  ["month", 30.44 * 86400],
  ["week", 7 * 86400],
  ["day", 86400],
  ["hour", 3600],
  ["minute", 60],
];
const relativeTime = new Intl.RelativeTimeFormat("en", { numeric: "always" });

/** "3 months ago". Lists use this because their dates are often approximate. */
export function formatAge(published: number): string {
  const age = Date.now() / 1000 - published;
  // The tolerance keeps "12 months ago" from an approximate date at "1 year ago".
  const [unit, length] = AGE_UNITS.find(([, length]) => age >= length * 0.97) ?? ["minute", 60];
  return relativeTime.format(-Math.max(1, Math.round(age / length)), unit);
}

/** "24 Dec 2026" */
export const formatDate = (published: number) =>
  new Date(published * 1000).toLocaleDateString("en-GB", {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
