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
  /** Address of a square picture without its size. Only songs have one. */
  cover?: string | null;
};

/** The two halves of the app: Chompy and ChompyMusic. */
export type Mode = "video" | "music";

/** A video in the folder of the app. Its ID is empty unless it was downloaded. */
export type LocalVideo = Video & {
  file: string;
  picture: string | null;
  size: number;
  music: boolean;
};

/** Mirrors `Download` in src-tauri/src/downloads.rs */
export type Download = { video: Video; music: boolean } & (
  | { state: "waiting" }
  | { state: "running"; percent: number }
  | { state: "failed"; message: string }
);

export type Channel = { id: string; name: string; avatar?: string | null; gone?: boolean };
export type Playlist = {
  id: number;
  name: string;
  count: number;
  /** The ID of the first video. */
  cover: string | null;
  /** The square picture of the first song. */
  picture: string | null;
  music: boolean;
};
/** How much an import added. */
export type ImportSummary = { channels: number; playlists: number; videos: number };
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

export type PlayOptions = {
  maxHeight: number;
  volume: number;
  speed: number;
  start: number;
  /** Plays only the sound. */
  audio: boolean;
};

export type Bounds = { x: number; y: number; width: number; height: number; clipBottom: number };

export const canBlur = () => invoke<boolean>("can_blur");
export const checkTools = () => invoke<ToolReport>("check_tools");
/** Fetches yt-dlp or a newer version of it. Resolves to whether anything changed. */
export const preparePrograms = () => invoke<boolean>("prepare_programs");
export type NewVersion = { version: string; notes: string | null };
export const canUpdate = () => invoke<boolean>("can_update");
export const checkUpdate = () => invoke<NewVersion | null>("check_update");
/** Restarts the app when it is done. */
export const installUpdate = () => invoke("install_update");
export const videoId = (link: string) => invoke<string>("video_id", { link });
export const searchVideos = (query: string) => invoke<Video[]>("search_videos", { query });
export const listChannels = () => invoke<Channel[]>("channels");
export const subscribe = (channel: Channel) => invoke("subscribe", { channel });
export const unsubscribe = (id: string) => invoke("unsubscribe", { id });
/** Looks up missing channel pictures. Each one found sends "avatar-found". */
export const loadAvatars = () => invoke("load_avatars");
/** Videos that are already known, of one or all subscriptions. */
export const loadFeed = (channel?: string) => invoke<Video[]>("feed", { channel });
export const loadChannel = (id: string) => invoke<Video[]>("channel_videos", { id });

export const searchSongs = (query: string) => invoke<Video[]>("search_songs", { query });
export const similarSongs = (id: string) => invoke<Video[]>("similar_songs", { id });

export const rememberVideo = (video: Video, music: boolean) =>
  invoke("remember_video", { video, music });
export const rememberSearch = (query: string, music: boolean) =>
  invoke("remember_search", { query, music });
/** What was played last, newest first. */
export const loadHistory = (music: boolean) => invoke<Video[]>("history", { music });
export const clearHistory = () => invoke("clear_history");
/** The suggestions from the last refresh. */
export const loadRecommendations = (music: boolean) =>
  invoke<Video[]>("recommendations", { music });
/** Resolves to whether there is anything new to show. */
export const refreshRecommendations = (music: boolean) =>
  invoke<boolean>("refresh_recommendations", { music });

/** Mirrors `Comment` in src-tauri/src/comments.rs */
export type Comment = {
  id: string;
  author: string;
  creator: boolean;
  text: string;
  age: string;
  likes: string;
  replyCount: string;
  replies: string | null;
};
export type CommentPage = { comments: Comment[]; next: string | null; total: string | null };
/** The first comments of a video, or the part that `token` stands for. */
export const loadComments = (id: string, token?: string) =>
  invoke<CommentPage>("comments", { id, token });

export const listDownloads = () => invoke<Download[]>("downloads");
export const download = (video: Video, music: boolean, maxHeight: number) =>
  invoke("download", { video, music, maxHeight });
export const cancelDownload = (id: string, music: boolean) =>
  invoke("cancel_download", { id, music });
export const listLocalVideos = () => invoke<LocalVideo[]>("local_videos");
export const makePreviews = () => invoke("make_previews");
/** Resolves to whether any files were chosen. */
export const addFiles = (music: boolean) => invoke<boolean>("add_files", { music });
export const removeFile = (file: string) => invoke("remove_file", { file });
export const openFolder = (music: boolean) => invoke("open_folder", { music });

export type Profile = { name: string; picture: string | null };
export type Member = Profile & { id: number };

/** Mirrors `Media` in src-tauri/src/together.rs. Without an ID it is somebody's own video. */
export type Media = {
  key: string;
  owner: number;
  id: string;
  title: string;
  channel: string | null;
  channelId: string | null;
  live: boolean;
  /** Whether everyone only listens. */
  music: boolean;
  cover: string | null;
};

/** Mirrors `View` in src-tauri/src/company.rs */
export type Session = {
  state: "off" | "connecting" | "open" | "reconnecting";
  code: string;
  you: number;
  hosting: boolean;
  room: { members: Member[]; leader: number; requests: number[]; media: Media | null };
  message: string | null;
};

export const loadSession = () => invoke<Session>("together");
/** Joins a session if there is a code, or starts one. */
export const startTogether = (profile: Profile, code?: string) =>
  invoke("start_together", { profile, code });
export const leaveTogether = () => invoke("leave_together");
export const askToLead = (wanted: boolean) => invoke("ask_to_lead", { wanted });
export const answerRequest = (member: number, accept: boolean) =>
  invoke("answer_request", { member, accept });
/** Shows a video to everyone in the session. Has no effect unless this computer leads. */
export const shareVideo = (media: Omit<Media, "key" | "owner"> | null, file?: string) =>
  invoke("share_video", { media, file });

let runningRefresh: Promise<string[]> | null = null;
/**
 * Resolves to the names of channels that could not be checked.
 * Joins a refresh that is still running, for example after leaving and reopening the page.
 */
export function refreshFeed(channels: Channel[]): Promise<string[]> {
  runningRefresh ??= invoke<string[]>("refresh_feed")
    .then((failed) => {
      localStorage.setItem("feed-refreshed", String(Date.now()));
      localStorage.setItem("feed-channels", channels.map((channel) => channel.id).join());
      return failed;
    })
    .finally(() => (runningRefresh = null));
  return runningRefresh;
}

/** Whether a channel was never checked, or the last check was long ago. */
export function feedIsOutdated(channels: Channel[]): boolean {
  const checked = new Set((localStorage.getItem("feed-channels") ?? "").split(","));
  const age = Date.now() - Number(localStorage.getItem("feed-refreshed"));
  return age > 15 * 60_000 || channels.some((channel) => !checked.has(channel.id));
}

export const listPlaylists = (music: boolean) => invoke<Playlist[]>("playlists", { music });
export const createPlaylist = (name: string, music: boolean) =>
  invoke<number>("create_playlist", { name, music });
/** Moves a playlist to ChompyMusic or back. */
export const movePlaylist = (id: number, music: boolean) => invoke("move_playlist", { id, music });
export const renamePlaylist = (id: number, name: string) => invoke("rename_playlist", { id, name });
export const deletePlaylist = (id: number) => invoke("delete_playlist", { id });
export const loadPlaylist = (id: number) => invoke<Video[]>("playlist_videos", { id });
export const playlistsWith = (video: string) => invoke<number[]>("playlists_with", { video });
export const addToPlaylist = (id: number, video: Video) => invoke("add_to_playlist", { id, video });
export const removeFromPlaylist = (id: number, video: string) =>
  invoke("remove_from_playlist", { id, video });
/** Looks up some missing titles. Resolves to how many it settled. */
export const completePlaylist = (id: number) => invoke<number>("complete_playlist", { id });

export const openExportPage = () => invoke("open_export_page");
/** Resolves to null if the user picked no file. */
export const importLibrary = () => invoke<ImportSummary | null>("import_library");

/** Resolves to whether the video only exists in one quality. */
export const play = (
  { id, file, shared }: { id: string; file?: string; shared?: string },
  options: PlayOptions,
) => invoke<boolean>("play", { id, file, shared, options });
export const stop = () => invoke("stop");
export const control = (control: Control) =>
  void invoke("control", { control }).catch(console.warn);
export const setVideoBounds = (bounds: Bounds) => invoke("set_video_bounds", { bounds });

/** Upper left corner of the floating player, in pixels of the screen. */
export type Place = { x: number; y: number };
export const showOverlay = (place: Place | null) => invoke("show_overlay", { place });
export const hideOverlay = () => invoke("hide_overlay");
export const closeOverlay = () => invoke("close_overlay");
export const expandOverlay = (expanded: boolean) => invoke("expand_overlay", { expanded });

export function formatTime(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const pad = (value: number) => String(value).padStart(2, "0");
  const [hours, minutes] = [Math.floor(total / 3600), Math.floor(total / 60) % 60];
  return hours > 0
    ? `${hours}:${pad(minutes)}:${pad(total % 60)}`
    : `${minutes}:${pad(total % 60)}`;
}

/** "1 video", "3 videos" */
export const count = (amount: number, noun: string) =>
  `${amount} ${noun}${amount === 1 ? "" : "s"}`;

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
