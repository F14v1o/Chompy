import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { control, play, stop, type Mode, type PlayerStatus, type Video } from "./api";
import type { Playback } from "./Controls";
import { useStored } from "./settings";

/** Everything but the ID is unknown at first when a link was pasted. */
export type Target = Partial<Omit<Video, "id">> & {
  id: string;
  /** Set for files from the folder. */
  file?: string;
  /** A preview of such a file. */
  picture?: string | null;
  /** Set for videos of a session of watching together. */
  shared?: string;
};

/** What is known once the video has loaded. */
export type Details = {
  title: string | null;
  channel: string | null;
  channelId: string | null;
  published: number | null;
};

/** The same key means that the same thing keeps playing. */
export const targetKey = (target: Target) => target.shared ?? target.file ?? target.id;

/**
 * Follows the player. Playback belongs to the view that uses this: it stops with it.
 * `onMessage` hears about clicks and keys that land on the video.
 */
export function usePlayer(target: Target, mode: Mode, onMessage?: (message: string) => void) {
  const [status, setStatus] = useState<PlayerStatus>({ state: "loading" });
  const [playback, setPlayback] = useState<Playback>({});
  const [details, setDetails] = useState<Details | null>(null);
  /** Files only exist in one quality. */
  const [stored, setStored] = useState(false);
  const [volume, setVolume] = useStored<number>("volume", 100);
  const speed = mode === "video" ? (playback.speed ?? 1) : 1;

  // The listeners are set up only once.
  const message = useRef(onMessage);
  useLayoutEffect(() => void (message.current = onMessage));

  const start = useCallback(
    async (maxHeight: number, seconds: number) => {
      setStatus({ state: "loading" });
      const options = { maxHeight, volume, speed, start: seconds, audio: mode === "music" };
      try {
        setStored(await play(target, options));
      } catch (error) {
        setStatus({ state: "error", message: String(error) });
      }
    },
    [target, mode, volume, speed],
  );

  const ready = useRef<Promise<unknown>>(undefined);
  useEffect(() => {
    const listeners = [
      listen<PlayerStatus>("player-status", ({ payload }) => {
        setStatus(payload);
        // Whatever arrived before belongs to the previous song.
        if (payload.state === "loading" && mode === "music") setPlayback({});
      }),
      listen<Details>("player-details", (event) => setDetails(event.payload)),
      listen<{ name: string; value: unknown }>("player-property", ({ payload }) => {
        setPlayback((current) => ({ ...current, [payload.name]: payload.value ?? undefined }));
      }),
      listen<string>("player-message", ({ payload }) => message.current?.(payload)),
    ];
    ready.current = Promise.all(listeners);
    return () => {
      for (const listener of listeners) void listener.then((unlisten) => unlisten());
      void stop();
    };
  }, [mode]);

  /** Runs `action` as soon as no news from the player can be missed. */
  const whenReady = useCallback((action: () => void) => {
    let wanted = true;
    void ready.current?.then(() => wanted && action());
    return () => void (wanted = false);
  }, []);

  useEffect(() => {
    if (playback.volume !== undefined) setVolume(playback.volume);
  }, [playback.volume, setVolume]);

  const paused = playback.pause === true || playback["eof-reached"] === true;
  const reset = useCallback(() => {
    setPlayback({});
    setDetails(null);
  }, []);
  return {
    status,
    playback,
    details,
    stored,
    volume: playback.volume ?? volume,
    paused,
    start,
    reset,
    whenReady,
  };
}

/** Plays, pauses, or starts again at the end. */
export function togglePlay(playback: Playback) {
  if (playback["eof-reached"]) control({ type: "seekTo", seconds: 0 });
  if (!playback["eof-reached"] || playback.pause) control({ type: "togglePause" });
}
