import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  control,
  formatDate,
  play,
  rememberVideo,
  setVideoBounds,
  stop,
  type Channel,
  type PlayerStatus,
} from "./api";
import { SubscribeButton } from "./Channels";
import Comments from "./Comments";
import Controls, { type Playback } from "./Controls";
import { DownloadButton } from "./Downloads";
import Icon from "./Icons";
import { SavePanel } from "./Save";
import { useStored } from "./settings";
import WindowControls from "./WindowControls";

/** Everything but the ID is unknown at first when a link was pasted. */
export type WatchTarget = {
  id: string;
  /** Set for videos from the folder. */
  file?: string;
  /** Set for videos of a session of watching together. */
  shared?: string;
  title?: string;
  channel?: string | null;
  channelId?: string | null;
  duration?: number | null;
  live?: boolean;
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
  /** Whether this video may count for recommendations. */
  remember: boolean;
  isSubscribed: (channelId: string) => boolean;
  onChannelsChanged: () => void;
  onOpenChannel: (channel: Channel) => void;
  /** Shown below the video while watching together. */
  together: ReactNode;
  /** Whether somebody else controls the video. */
  locked: boolean;
  /** Missing outside of playlists and at their ends. */
  onPrevious?: () => void;
  onNext?: () => void;
  onBack: () => void;
  /** Whether the video plays in a corner of the page. */
  mini: boolean;
  /** Whether a dialog needs the space. The video would lie on top of it. */
  covered: boolean;
  onMini: () => void;
  onExpand: () => void;
};

const HIDE_CONTROLS_AFTER = 2500;

export default function Watch(props: Props) {
  const { target, mini, covered, locked, onBack, onMini, onExpand } = props;
  const [status, setStatus] = useState<PlayerStatus>({ state: "loading" });
  const [playback, setPlayback] = useState<Playback>({});
  const [details, setDetails] = useState<Details | null>(null);
  const [fullscreen, setFullscreen] = useState(false);
  const [controlsVisible, setControlsVisible] = useState(true);
  const [saving, setSaving] = useState(false);
  /** Off for every new video, so nothing is loaded unasked. */
  const [comments, setComments] = useState(false);
  /** Files only exist in one quality. */
  const [stored, setStored] = useState(false);
  const [volume, setVolume] = useStored<number>("volume", 100);
  const [quality, setQuality] = useStored<number>("quality", 1080);

  const stage = useRef<HTMLDivElement>(null);
  const bar = useRef<HTMLDivElement>(null);
  const hideTimer = useRef<number>(undefined);
  const speed = playback.speed ?? 1;
  // Clicks on the video arrive through listeners that are set up only once.
  const onDoubleClick = useRef<() => void>(undefined);

  const start = useCallback(
    async (maxHeight: number, seconds: number) => {
      setStatus({ state: "loading" });
      try {
        const local = await play(target, { maxHeight, volume, speed, start: seconds });
        setStored(local);
      } catch (error) {
        setStatus({ state: "error", message: String(error) });
      }
    },
    [target, volume, speed],
  );

  const toggleFullscreen = useCallback(async () => {
    const appWindow = getCurrentWindow();
    await appWindow.setFullscreen(!(await appWindow.isFullscreen()));
  }, []);

  useEffect(() => {
    onDoubleClick.current = mini ? onExpand : () => void toggleFullscreen();
  });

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
        if (payload === "fullscreen") onDoubleClick.current?.();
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
  const ready = status.state === "ready";
  const videoVisible = ready && !covered;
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
    // In the corner, the window can move the video without resizing it.
    window.addEventListener("resize", update);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", update);
    };
  }, [videoVisible, fullscreen, controlsVisible, mini]);

  useEffect(() => {
    // The keys belong to the page while the video plays in a corner.
    if (mini) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.altKey || event.metaKey) return;
      if (event.target instanceof HTMLSelectElement) return;
      if (event.target instanceof HTMLInputElement && event.target.type === "text") return;
      // These keys scroll the comments while they have the focus.
      const inComments = event.target instanceof Element && event.target.closest(".comments");
      if (inComments && ["ArrowUp", "ArrowDown"].includes(event.key)) return;
      const onButton = event.target instanceof HTMLButtonElement;
      const actions: Record<string, () => void> = {
        k: () => control({ type: "togglePause" }),
        j: () => control({ type: "seekBy", seconds: -10 }),
        l: () => control({ type: "seekBy", seconds: 10 }),
        m: () => control({ type: "toggleMute" }),
        f: () => void toggleFullscreen(),
        i: () => !fullscreen && onMini(),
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
  }, [mini, fullscreen, volume, onBack, onMini, showControls, toggleFullscreen]);

  // Imported videos can lack details until they are loaded.
  const title = target.title || details?.title;
  const channelName = target.channel ?? details?.channel;
  const channelId = target.channelId ?? details?.channelId;
  const channel = channelName && channelId ? { id: channelId, name: channelName } : null;
  const published = details?.published ?? target.published ?? null;

  /** Only videos with an ID can be saved. */
  const video = title &&
    target.id && {
      id: target.id,
      title,
      channel: channelName ?? null,
      channelId: channelId ?? null,
      duration: target.duration ?? playback.duration ?? null,
      live: target.live ?? false,
      published,
    };

  const layout = mini ? "watch mini glass" : fullscreen ? "watch fullscreen" : "watch";
  const commentsVisible = comments && !mini && !fullscreen;
  const paused = playback.pause === true || playback["eof-reached"] === true;

  const isKnown = Boolean(title);
  useEffect(() => {
    if (!props.remember || !target.id || !ready || !title) return;
    rememberVideo({
      id: target.id,
      title,
      channel: channelName ?? null,
      channelId: channelId ?? null,
      duration: null,
      live: false,
      published: null,
    }).catch(console.warn);
    // Once per video, as soon as it plays and has a title.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [props.remember, ready, isKnown]);

  return (
    <main
      className={commentsVisible ? `${layout} with-comments` : layout}
      aria-label="Video"
      onMouseMove={showControls}
    >
      {!fullscreen && !mini && (
        <div className="watchbar" data-tauri-drag-region="deep">
          <button type="button" className="back" onClick={onBack}>
            <Icon name="back" /> Back
          </button>
          <button
            type="button"
            className="back"
            title="Mini player (I)"
            aria-label="Mini player"
            onClick={onMini}
          >
            <Icon name="mini" />
          </button>
          <WindowControls />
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
      {mini && (
        <div className="mini-bar">
          <button
            type="button"
            className="round"
            aria-label={paused ? "Play" : "Pause"}
            disabled={!ready || locked}
            onClick={() => {
              if (playback["eof-reached"]) control({ type: "seekTo", seconds: 0 });
              if (!playback["eof-reached"] || playback.pause) control({ type: "togglePause" });
            }}
          >
            <Icon name={paused ? "play" : "pause"} />
          </button>
          <span className="title" title={title ?? undefined}>
            {title}
          </span>
          <button
            type="button"
            className="round"
            title="Expand"
            aria-label="Expand"
            onClick={onExpand}
          >
            <Icon name="expand" />
          </button>
          <button
            type="button"
            className="round"
            title="Close video"
            aria-label="Close video"
            onClick={onBack}
          >
            <Icon name="close" />
          </button>
        </div>
      )}
      {!mini && (
        <Controls
          ref={bar}
          playback={playback}
          ready={ready}
          quality={stored ? null : quality}
          fullscreen={fullscreen}
          locked={locked}
          onPrevious={props.onPrevious}
          onNext={props.onNext}
          onQuality={(height) => {
            setQuality(height);
            void start(height, playback["time-pos"] ?? 0);
          }}
          onFullscreen={() => void toggleFullscreen()}
        />
      )}
      {!fullscreen && !mini && props.together}
      {!fullscreen && !mini && (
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
          {target.id && (
            <div className="comments-switch">
              <span id="comments-label">Comments</span>
              <button
                type="button"
                role="switch"
                className="switch"
                aria-checked={comments}
                aria-labelledby="comments-label"
                onClick={() => setComments(!comments)}
              />
            </div>
          )}
          {video && (
            <button
              type="button"
              className="quiet"
              aria-expanded={saving}
              onClick={() => setSaving(!saving)}
            >
              Save
            </button>
          )}
          {video && !video.live && <DownloadButton video={video} maxHeight={quality} />}
          {channel && (
            <SubscribeButton
              channel={channel}
              subscribed={props.isSubscribed(channel.id)}
              onChanged={props.onChannelsChanged}
            />
          )}
          {/* A menu on top of the page would disappear behind the video, so this opens below. */}
          {saving && video && <SavePanel video={video} />}
        </div>
      )}
      {/* Only hidden in the corner and in fullscreen, so the place in the list is kept. */}
      {comments && <Comments video={target.id} hidden={!commentsVisible} />}
    </main>
  );
}
