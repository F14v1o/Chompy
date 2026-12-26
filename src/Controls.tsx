import { useRef, useState, type CSSProperties, type Ref, type SyntheticEvent } from "react";
import { control, formatTime } from "./api";
import Icon from "./Icons";

type Track = { id: number; type: string; title?: string; lang?: string };

/** mpv properties by their mpv names. Missing until mpv reports them. */
export type Playback = {
  "time-pos"?: number;
  duration?: number;
  "demuxer-cache-time"?: number;
  pause?: boolean;
  "paused-for-cache"?: boolean;
  "eof-reached"?: boolean;
  volume?: number;
  mute?: boolean;
  speed?: number;
  height?: number;
  sid?: number | false;
  "track-list"?: Track[];
};

type Props = {
  ref: Ref<HTMLDivElement>;
  playback: Playback;
  ready: boolean;
  /** Missing if there is nothing to choose. */
  quality: number | null;
  fullscreen: boolean;
  /** Whether somebody else controls the video. */
  locked: boolean;
  onQuality: (height: number) => void;
  onFullscreen: () => void;
  /** Only while playing a playlist. */
  onPrevious?: () => void;
  onNext?: () => void;
};

const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2];
const QUALITIES = [2160, 1440, 1080, 720, 480, 360];

/** Drops the focus after use. Otherwise the focus ring stays, and menus swallow shortcuts. */
const release = (event: SyntheticEvent<HTMLElement>) => event.currentTarget.blur();

const fill = (...parts: number[]) =>
  Object.fromEntries(
    ["--value", "--buffered"].map((name, i) => [name, `${(parts[i] ?? 0) * 100}%`]),
  ) as CSSProperties;

export default function Controls(props: Props) {
  const { playback, ready, quality, fullscreen, locked } = props;
  // While dragging, the slider follows the pointer instead of the video.
  const [dragged, setDragged] = useState<number | null>(null);
  const seekTimer = useRef<number>(undefined);

  const duration = playback.duration ?? 0;
  const position = dragged ?? playback["time-pos"] ?? 0;
  const ended = playback["eof-reached"] === true;
  const paused = playback.pause === true;
  const volume = playback.mute ? 0 : (playback.volume ?? 100);
  const subtitles = playback["track-list"]?.filter((track) => track.type === "sub") ?? [];
  const share = (seconds = 0) => (duration > 0 ? Math.min(1, seconds / duration) : 0);

  function seek(seconds: number) {
    setDragged(seconds);
    clearTimeout(seekTimer.current);
    // Wait briefly so dragging does not send a seek for every pixel.
    seekTimer.current = window.setTimeout(() => {
      control({ type: "seekTo", seconds });
      setDragged(null);
    }, 120);
  }

  function togglePlay() {
    if (ended) control({ type: "seekTo", seconds: 0 });
    if (!ended || paused) control({ type: "togglePause" });
  }

  const playLabel = ended ? "Replay" : paused ? "Play" : "Pause";

  return (
    <div className="controls" ref={props.ref}>
      <input
        type="range"
        className="timeline"
        aria-label="Position"
        aria-valuetext={formatTime(position)}
        min={0}
        max={duration || 1}
        step="any"
        value={Math.min(position, duration || 1)}
        disabled={!ready || !duration || locked}
        style={fill(share(position), share(playback["demuxer-cache-time"]))}
        onChange={(event) => seek(event.target.valueAsNumber)}
        onPointerUp={release}
        tabIndex={-1}
      />
      <div className="buttons">
        {(props.onPrevious || props.onNext) && (
          <button
            type="button"
            title="Previous video"
            aria-label="Previous video"
            disabled={!props.onPrevious}
            onClick={props.onPrevious}
          >
            <Icon name="previous" />
          </button>
        )}
        <button
          type="button"
          title={playLabel}
          aria-label={playLabel}
          disabled={!ready || locked}
          onClick={togglePlay}
        >
          <Icon name={ended ? "replay" : paused ? "play" : "pause"} />
        </button>
        {(props.onPrevious || props.onNext) && (
          <button
            type="button"
            title="Next video"
            aria-label="Next video"
            disabled={!props.onNext}
            onClick={props.onNext}
          >
            <Icon name="next" />
          </button>
        )}
        <button
          type="button"
          title={playback.mute ? "Unmute" : "Mute"}
          aria-label={playback.mute ? "Unmute" : "Mute"}
          disabled={!ready}
          onClick={() => control({ type: "toggleMute" })}
        >
          <Icon name={volume === 0 ? "muted" : "volume"} />
        </button>
        <input
          type="range"
          className="volume"
          aria-label="Volume"
          min={0}
          max={100}
          value={volume}
          disabled={!ready}
          style={fill(volume / 100)}
          onChange={(event) => {
            if (playback.mute) control({ type: "toggleMute" });
            control({ type: "volume", value: event.target.valueAsNumber });
          }}
          onPointerUp={release}
          tabIndex={-1}
        />
        <span className="time">
          {formatTime(position)}
          {duration > 0 && <span className="muted"> / {formatTime(duration)}</span>}
        </span>
        <span className="spacer" />
        {playback["paused-for-cache"] && <span className="muted">Buffering…</span>}
        {subtitles.length > 0 && (
          <select
            aria-label="Subtitles"
            title="Subtitles"
            value={playback.sid || ""}
            onChange={(event) => {
              control({ type: "subtitles", track: Number(event.target.value) || null });
              release(event);
            }}
          >
            <option value="">Subtitles off</option>
            {subtitles.map((track) => (
              <option key={track.id} value={track.id}>
                {track.title ?? track.lang ?? `Track ${track.id}`}
              </option>
            ))}
          </select>
        )}
        <select
          aria-label="Speed"
          title="Speed"
          value={locked ? Math.round((playback.speed ?? 1) * 4) / 4 : (playback.speed ?? 1)}
          disabled={!ready || locked}
          onChange={(event) => {
            control({ type: "speed", value: Number(event.target.value) });
            release(event);
          }}
        >
          {SPEEDS.map((speed) => (
            <option key={speed} value={speed}>
              {speed}×
            </option>
          ))}
        </select>
        {quality !== null && (
          <select
            aria-label="Quality"
            title={playback.height ? `Playing in ${playback.height}p` : "Quality"}
            value={quality}
            disabled={!ready}
            onChange={(event) => {
              props.onQuality(Number(event.target.value));
              release(event);
            }}
          >
            {QUALITIES.map((height) => (
              <option key={height} value={height}>
                {/* A video may not exist in the chosen quality, so show what is playing. */}
                {height === quality && ready && playback.height ? playback.height : height}p
              </option>
            ))}
          </select>
        )}
        <button
          type="button"
          title={fullscreen ? "Exit full screen" : "Full screen"}
          aria-label={fullscreen ? "Exit full screen" : "Full screen"}
          onClick={props.onFullscreen}
        >
          <Icon name={fullscreen ? "exit" : "enter"} />
        </button>
      </div>
    </div>
  );
}
