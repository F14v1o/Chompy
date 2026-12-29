import { emitTo, listen } from "@tauri-apps/api/event";
import {
  memo,
  useCallback,
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type MouseEvent,
  type ReactNode,
} from "react";
import {
  closeOverlay,
  control,
  formatTime,
  rememberVideo,
  showOverlay,
  type Place,
  type Video,
} from "./api";
import { useAway } from "./away";
import { DownloadButton } from "./Downloads";
import Icon from "./Icons";
import LargeSong from "./LargeSong";
import { OVERLAY_PLACE, type OverlayCommand, type OverlayState } from "./overlayState";
import { targetKey, togglePlay, usePlayer, type Target } from "./player";
import { Cover, songKey } from "./Songs";

function storedPlace(): Place | null {
  try {
    const { x, y } = JSON.parse(localStorage.getItem(OVERLAY_PLACE) ?? "null");
    return Number.isInteger(x) && Number.isInteger(y) ? { x, y } : null;
  } catch {
    return null;
  }
}

type Props = {
  target: Target;
  queue: Target[];
  /** Whether this song may count for recommendations. */
  remember: boolean;
  /** Whether the small player floats above other windows once Chompy is minimized. */
  overlay: boolean;
  /** Whether it also does while another window is in use. */
  overlayInBackground: boolean;
  /** Whether somebody else controls the song. */
  locked: boolean;
  /** Shown above the queue while listening together. */
  together: ReactNode;
  similar: boolean;
  onSimilar: (on: boolean) => void;
  /** Whether the song fills the window, above the bar. */
  large: boolean;
  onLarge: (large: boolean) => void;
  queueOpen: boolean;
  onQueue: (open: boolean) => void;
  /** Missing at the ends of the queue. */
  onPrevious?: () => void;
  onNext?: () => void;
  onJump: (song: Target) => void;
  onArtist: (name: string) => void;
  onSave: (song: Video) => void;
  /** Shows the main window with the song. */
  onOpen: () => void;
  onClose: () => void;
};

/** After this many seconds, going back starts the same song again. */
const RESTART_AFTER = 4;

/** Plays songs in a bar below the page, whichever tab is open. */
export default function MusicPlayer(props: Props) {
  const { target, queue, overlay, locked, large, queueOpen, onNext, onPrevious } = props;
  const player = usePlayer(target, "music");
  const { status, playback, details, volume, paused, start, reset, whenReady } = player;
  const ready = status.state === "ready";
  const failed = status.state === "error";
  const key = targetKey(target);

  // Songs follow each other without closing the player in between.
  useEffect(() => {
    reset();
    return whenReady(() => void start(0, 0));
    // Runs once per song.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  const ended = playback["eof-reached"] === true;
  const hasNext = Boolean(onNext);
  useEffect(() => {
    if (ended && !locked) onNext?.();
    // Once per song. Similar songs may only be found after it has ended.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ended, hasNext]);

  const title = target.title || details?.title || "Loading…";
  const artist = target.channel ?? details?.channel ?? "";
  const duration = playback.duration ?? target.duration ?? 0;
  const [dragged, setDragged] = useState<number | null>(null);
  const position = dragged ?? playback["time-pos"] ?? 0;

  const song: Video | null = target.id
    ? {
        id: target.id,
        title: target.title || details?.title || "",
        channel: artist || null,
        channelId: target.channelId ?? details?.channelId ?? null,
        duration: target.duration ?? playback.duration ?? null,
        live: target.live ?? false,
        published: null,
        cover: target.cover ?? null,
      }
    : null;

  const known = Boolean(song?.title);
  useEffect(() => {
    if (props.remember && ready && song && known) rememberVideo(song, true).catch(console.warn);
    // Once per song, as soon as it plays and has a title.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [props.remember, ready, known, key]);

  const onJump = useRef(props.onJump);
  useEffect(() => void (onJump.current = props.onJump));
  const jump = useCallback((song: Target) => onJump.current(song), []);

  const seekTimer = useRef<number>(undefined);
  function seek(seconds: number) {
    setDragged(seconds);
    clearTimeout(seekTimer.current);
    // Wait briefly so dragging does not send a seek for every pixel.
    seekTimer.current = window.setTimeout(() => {
      control({ type: "seekTo", seconds });
      setDragged(null);
    }, 120);
  }
  const canGoBack = !locked && (Boolean(onPrevious) || (ready && position > 0));
  function goBack() {
    if (onPrevious && position < RESTART_AFTER) onPrevious();
    else control({ type: "seekTo", seconds: 0 });
  }
  const canGoOn = !locked && Boolean(onNext);

  const [away, comeBack] = useAway(overlay, props.overlayInBackground);
  // One after the other. Otherwise hiding could overtake the start of the player.
  const overlayChange = useRef(Promise.resolve());
  const changeOverlay = (change: () => Promise<unknown>) => {
    overlayChange.current = overlayChange.current.then(change).then(() => {}, console.warn);
  };
  useEffect(() => {
    if (!away) return;
    changeOverlay(() => showOverlay(storedPlace()));
    return () => changeOverlay(closeOverlay);
  }, [away]);

  const state: OverlayState = {
    title,
    artist,
    song: target,
    paused,
    ready,
    failed,
    locked,
    position: Math.floor(position),
    duration,
    hasPrevious: canGoBack,
    hasNext: canGoOn,
  };
  const news = away ? JSON.stringify(state) : null;
  const tell = () => void emitTo("overlay", "overlay-state", state).catch(console.warn);
  useEffect(() => {
    if (news) tell();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [news]);

  const commands: Record<OverlayCommand, () => void> = {
    ready: tell,
    toggle: () => ready && togglePlay(playback),
    previous: () => canGoBack && goBack(),
    next: () => canGoOn && onNext?.(),
    open: () => {
      comeBack();
      props.onOpen();
    },
  };
  const latest = useRef(commands);
  useEffect(() => void (latest.current = commands));
  const setLarge = useRef<(large?: boolean) => void>(undefined);
  useEffect(() => void (setLarge.current = (wanted = !large) => props.onLarge(wanted)));
  useEffect(() => {
    const listener = listen<OverlayCommand>("overlay-command", ({ payload }) =>
      latest.current[payload]?.(),
    );
    return () => void listener.then((unlisten) => unlisten());
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.altKey || event.metaKey) return;
      const { target } = event;
      if (event.key === "Escape" && !document.querySelector("dialog[open]")) {
        return setLarge.current?.(false);
      }
      if (target instanceof HTMLInputElement || target instanceof HTMLSelectElement) return;
      if (document.querySelector("dialog[open]")) return;
      const actions: Record<string, () => void> = {
        k: () => latest.current.toggle(),
        j: () => control({ type: "seekBy", seconds: -10 }),
        l: () => control({ type: "seekBy", seconds: 10 }),
        m: () => control({ type: "toggleMute" }),
        f: () => setLarge.current?.(),
        N: () => latest.current.next(),
        P: () => latest.current.previous(),
      };
      // Space activates a focused button on its own.
      if (!(target instanceof HTMLButtonElement)) actions[" "] = actions.k;
      const action = actions[event.key];
      if (!action) return;
      event.preventDefault();
      action();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const largeLabel = large ? "Close the large view" : "Large view";
  function toggleLarge(event: MouseEvent<HTMLElement>) {
    // After a click, the space bar should pause the song instead of pressing this again.
    if (event.detail > 0) event.currentTarget.blur();
    props.onLarge(!large);
  }

  const heard = playback.mute ? 0 : volume;
  const fill = (share: number) => ({ "--value": `${share * 100}%`, "--buffered": "0%" });
  return (
    <>
      {large && (
        <LargeSong
          key={key}
          song={target}
          title={title}
          artist={artist}
          beside={queueOpen}
          onArtist={props.onArtist}
        />
      )}
      <section className="music-bar glass" aria-label="Music player">
        <div className="now">
          <button
            type="button"
            className="enlarge"
            title={`${largeLabel} (F)`}
            aria-label={largeLabel}
            onClick={toggleLarge}
          >
            <Cover key={key} song={target} size={120} />
            <Icon name={large ? "down" : "up"} />
          </button>
          <div className="text">
            <span className="title" title={title}>
              {title}
            </span>
            {failed ? (
              <span className="error meta" title={status.message} role="alert">
                {status.message}
              </span>
            ) : artist ? (
              <button type="button" className="artist" onClick={() => props.onArtist(artist)}>
                {artist}
              </button>
            ) : null}
          </div>
          {song && known && (
            <>
              <button
                type="button"
                className="round"
                title="Save to a playlist"
                aria-label="Save to a playlist"
                onClick={() => props.onSave(song)}
              >
                <Icon name="plus" />
              </button>
              <DownloadButton video={song} music maxHeight={0} small />
            </>
          )}
        </div>

        <div className="transport">
          <div className="buttons">
            <button
              type="button"
              title="Previous song"
              aria-label="Previous song"
              disabled={!canGoBack}
              onClick={goBack}
            >
              <Icon name="previous" />
            </button>
            <button
              type="button"
              className="main"
              title={failed ? "Try again" : paused ? "Play" : "Pause"}
              aria-label={failed ? "Try again" : paused ? "Play" : "Pause"}
              disabled={(!ready && !failed) || locked}
              onClick={() => (failed ? void start(0, 0) : togglePlay(playback))}
            >
              <Icon name={failed ? "replay" : paused ? "play" : "pause"} />
            </button>
            <button
              type="button"
              title="Next song"
              aria-label="Next song"
              disabled={!canGoOn}
              onClick={onNext}
            >
              <Icon name="next" />
            </button>
          </div>
          <div className="progress">
            <span className="time">{formatTime(position)}</span>
            <input
              type="range"
              aria-label="Position"
              aria-valuetext={formatTime(position)}
              min={0}
              max={duration || 1}
              step="any"
              value={Math.min(position, duration || 1)}
              disabled={!ready || !duration || locked}
              style={fill(duration ? Math.min(1, position / duration) : 0) as CSSProperties}
              onChange={(event) => seek(event.target.valueAsNumber)}
              onPointerUp={(event) => event.currentTarget.blur()}
            />
            <span className="time">{formatTime(duration)}</span>
          </div>
        </div>

        <div className="extras">
          <button
            type="button"
            className="round"
            title={`${largeLabel} (F)`}
            aria-label={largeLabel}
            aria-pressed={large}
            onClick={toggleLarge}
          >
            <Icon name="expand" />
          </button>
          <button
            type="button"
            className="round"
            title="Up next"
            aria-label="Up next"
            aria-pressed={queueOpen}
            onClick={() => props.onQueue(!queueOpen)}
          >
            <Icon name="queue" />
          </button>
          <button
            type="button"
            className="round"
            title={playback.mute ? "Unmute" : "Mute"}
            aria-label={playback.mute ? "Unmute" : "Mute"}
            disabled={!ready}
            onClick={() => control({ type: "toggleMute" })}
          >
            <Icon name={heard === 0 ? "muted" : "volume"} />
          </button>
          <input
            type="range"
            className="volume"
            aria-label="Volume"
            min={0}
            max={100}
            value={heard}
            disabled={!ready}
            style={fill(heard / 100) as CSSProperties}
            onChange={(event) => {
              if (playback.mute) control({ type: "toggleMute" });
              control({ type: "volume", value: event.target.valueAsNumber });
            }}
            onPointerUp={(event) => event.currentTarget.blur()}
          />
          <button
            type="button"
            className="round"
            title="Stop and close"
            aria-label="Stop and close"
            onClick={props.onClose}
          >
            <Icon name="close" />
          </button>
        </div>
      </section>

      {queueOpen && (
        <aside className="queue glass" aria-label="Up next">
          <header>
            <h2>Up next</h2>
            <button
              type="button"
              className="round"
              aria-label="Close the list"
              onClick={() => props.onQueue(false)}
            >
              <Icon name="close" />
            </button>
          </header>
          {props.together}
          {!locked && (
            <Queue songs={queue} current={songKey(target)} title={title} onJump={jump} />
          )}
          {!locked && (
            <div className="switch-row">
              <span id="similar">Keep playing similar songs</span>
              <button
                type="button"
                role="switch"
                className="switch"
                aria-checked={props.similar}
                aria-labelledby="similar"
                onClick={() => props.onSimilar(!props.similar)}
              />
            </div>
          )}
        </aside>
      )}
    </>
  );
}

type QueueProps = {
  songs: Target[];
  current: string;
  /** Of the current song, which may have come without one. */
  title: string;
  onJump: (song: Target) => void;
};

/** Kept as it is while only the position changes, because it can be long. */
const Queue = memo(function Queue({ songs, current, title, onJump }: QueueProps) {
  return (
    <ul className="songs">
      {songs.map((song) => {
        const playing = songKey(song) === current;
        return (
          <li key={songKey(song)}>
            <button
              type="button"
              className="song"
              aria-current={playing ? "true" : undefined}
              onClick={() => !playing && onJump(song)}
            >
              <Cover song={song} size={120} />
              <span className="text">
                {playing && <span className="playing">Now playing</span>}
                <span className="title">{song.title || (playing ? title : "Unavailable song")}</span>
                <span className="meta">{song.channel}</span>
              </span>
            </button>
          </li>
        );
      })}
    </ul>
  );
});
