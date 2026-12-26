import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  control,
  formatDate,
  play,
  setVideoBounds,
  stop,
  type Channel,
  type PlayerStatus,
} from "./api";
import { SubscribeButton } from "./Channels";
import Controls, { type Playback } from "./Controls";
import Icon from "./Icons";
import { SavePanel } from "./Save";
import { useStored } from "./settings";

/** Everything but the ID is unknown at first when a link was pasted. */
export type WatchTarget = {
  id: string;
  title?: string;
  channel?: string | null;
  channelId?: string | null;
  duration?: number | null;
  published?: number | null;
};
/** What is known once the video has loaded. */
type Details = {
  title: string | null;
  channel: string | null;
  channelId: string | null;
  published: number | null;
};

type Props = {
  target: WatchTarget;
  isSubscribed: (channelId: string) => boolean;
  onChannelsChanged: () => void;
  onOpenChannel: (channel: Channel) => void;
  /** Missing outside of playlists and at their ends. */
  onPrevious?: () => void;
  onNext?: () => void;
  onBack: () => void;
};

const HIDE_CONTROLS_AFTER = 2500;

export default function Watch(props: Props) {
  const { target, onBack } = props;
  const [status, setStatus] = useState<PlayerStatus>({ state: "loading" });
  const [playback, setPlayback] = useState<Playback>({});
  const [details, setDetails] = useState<Details | null>(null);
  const [fullscreen, setFullscreen] = useState(false);
  const [controlsVisible, setControlsVisible] = useState(true);
  const [saving, setSaving] = useState(false);
  const [volume, setVolume] = useStored<number>("volume", 100);
  const [quality, setQuality] = useStored<number>("quality", 1080);

  const stage = useRef<HTMLDivElement>(null);
  const bar = useRef<HTMLDivElement>(null);
  const hideTimer = useRef<number>(undefined);
  const speed = playback.speed ?? 1;

  const start = useCallback(
    async (maxHeight: number, seconds: number) => {
      setStatus({ state: "loading" });
      try {
        await play(target.id, { maxHeight, volume, speed, start: seconds });
      } catch (error) {
        setStatus({ state: "error", message: String(error) });
      }
    },
    [target.id, volume, speed],
  );

  const toggleFullscreen = useCallback(async () => {
    const appWindow = getCurrentWindow();
    await appWindow.setFullscreen(!(await appWindow.isFullscreen()));
  }, []);

  const showControls = useCallback(() => {
    setControlsVisible(true);
    clearTimeout(hideTimer.current);
    hideTimer.current = window.setTimeout(() => setControlsVisible(false), HIDE_CONTROLS_AFTER);
  }, []);

  // Playback belongs to this view: it starts and stops with it.
  useEffect(() => {
    const listeners = [
      listen<PlayerStatus>("player-status", (event) => setStatus(event.payload)),
      listen<Details>("player-details", (event) => setDetails(event.payload)),
      listen<{ name: string; value: unknown }>("player-property", ({ payload }) => {
        setPlayback((current) => ({ ...current, [payload.name]: payload.value ?? undefined }));
      }),
      listen<string>("player-message", async ({ payload }) => {
        if (payload === "mouse") showControls();
        if (payload === "fullscreen") void toggleFullscreen();
        if (payload === "escape") void getCurrentWindow().setFullscreen(false);
      }),
      // Fullscreen can also end through the window manager.
      getCurrentWindow().onResized(async () => {
        setFullscreen(await getCurrentWindow().isFullscreen());
      }),
    ];
    void Promise.all(listeners).then(() => start(quality, 0));
    return () => {
      for (const listener of listeners) void listener.then((unlisten) => unlisten());
      clearTimeout(hideTimer.current);
      void stop();
      void getCurrentWindow().setFullscreen(false);
    };
    // Runs once per video. `App` remounts this view for another one.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (playback.volume !== undefined) setVolume(playback.volume);
  }, [playback.volume, setVolume]);

  // The video is a native window on top of the page, so it has to follow the layout.
  const videoVisible = status.state === "ready";
  useLayoutEffect(() => {
    const element = stage.current!;
    const update = () => {
      const box = element.getBoundingClientRect();
      const scale = window.devicePixelRatio;
      const covered = fullscreen && controlsVisible ? (bar.current?.offsetHeight ?? 0) : 0;
      const moved = setVideoBounds({
        x: Math.round(box.x * scale),
        y: Math.round(box.y * scale),
        width: videoVisible ? Math.round(box.width * scale) : 0,
        height: Math.round(box.height * scale),
        clipBottom: Math.round(covered * scale),
      });
      // The page does not notice that the video uncovered the controls, and leaves
      // that area blank. A short fade makes it paint them again.
      if (covered > 0) {
        void moved.then(() => bar.current?.animate([{ opacity: 0.4 }, { opacity: 1 }], 150));
      }
    };
    update();
    const observer = new ResizeObserver(update);
    observer.observe(element);
    return () => observer.disconnect();
  }, [videoVisible, fullscreen, controlsVisible]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.altKey || event.metaKey) return;
      if (event.target instanceof HTMLSelectElement) return;
      if (event.target instanceof HTMLInputElement && event.target.type === "text") return;
      const onButton = event.target instanceof HTMLButtonElement;
      const actions: Record<string, () => void> = {
        k: () => control({ type: "togglePause" }),
        j: () => control({ type: "seekBy", seconds: -10 }),
        l: () => control({ type: "seekBy", seconds: 10 }),
        m: () => control({ type: "toggleMute" }),
        f: () => void toggleFullscreen(),
        ArrowLeft: () => control({ type: "seekBy", seconds: -5 }),
        ArrowRight: () => control({ type: "seekBy", seconds: 5 }),
        ArrowUp: () => control({ type: "volume", value: volume + 5 }),
        ArrowDown: () => control({ type: "volume", value: volume - 5 }),
        Escape: () => (fullscreen ? void getCurrentWindow().setFullscreen(false) : onBack()),
      };
      // Space activates a focused button on its own.
      if (!onButton) actions[" "] = actions.k;
      const action = actions[event.key];
      if (!action) return;
      event.preventDefault();
      showControls();
      action();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [fullscreen, volume, onBack, showControls, toggleFullscreen]);

  // Imported videos can lack details until they are loaded.
  const title = target.title || details?.title;
  const channelName = target.channel ?? details?.channel;
  const channelId = target.channelId ?? details?.channelId;
  const channel = channelName && channelId ? { id: channelId, name: channelName } : null;
  const published = details?.published ?? target.published ?? null;

  return (
    <main className={fullscreen ? "watch fullscreen" : "watch"} onMouseMove={showControls}>
      {!fullscreen && (
        <div className="watchbar">
          <button type="button" className="back" onClick={onBack}>
            <Icon name="back" /> Back
          </button>
        </div>
      )}
      <div className="stage" ref={stage}>
        {status.state === "loading" && <p>Loading video…</p>}
        {status.state === "error" && (
          <>
            <p>{status.message}</p>
            <button type="button" onClick={() => void start(quality, playback["time-pos"] ?? 0)}>
              Try again
            </button>
          </>
        )}
      </div>
      <Controls
        ref={bar}
        playback={playback}
        ready={videoVisible}
        quality={quality}
        fullscreen={fullscreen}
        onPrevious={props.onPrevious}
        onNext={props.onNext}
        onQuality={(height) => {
          setQuality(height);
          void start(height, playback["time-pos"] ?? 0);
        }}
        onFullscreen={() => void toggleFullscreen()}
      />
      {!fullscreen && (
        <div className="about">
          <div className="heading">
            <h1>{title ?? "\u00a0"}</h1>
            <p className="muted">
              {channel ? (
                <button type="button" className="link" onClick={() => props.onOpenChannel(channel)}>
                  {channel.name}
                </button>
              ) : (
                (channelName ?? "\u00a0")
              )}
              {details?.published && <span className="age">{formatDate(details.published)}</span>}
            </p>
          </div>
          {title && (
            <button
              type="button"
              className="quiet"
              aria-expanded={saving}
              onClick={() => setSaving(!saving)}
            >
              Save
            </button>
          )}
          {channel && (
            <SubscribeButton
              channel={channel}
              subscribed={props.isSubscribed(channel.id)}
              onChanged={props.onChannelsChanged}
            />
          )}
          {/* A menu on top of the page would disappear behind the video, so this opens below. */}
          {saving && title && (
            <SavePanel
              video={{
                id: target.id,
                title,
                channel: channelName ?? null,
                channelId: channelId ?? null,
                duration: target.duration ?? playback.duration ?? null,
                live: false,
                published,
              }}
            />
          )}
        </div>
      )}
    </main>
  );
}
