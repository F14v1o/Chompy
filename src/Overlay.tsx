import { emitTo, listen } from "@tauri-apps/api/event";
import { StrictMode, useEffect, useRef, useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/figtree";
import { control, formatTime, resizeOverlay } from "./api";
import Icon from "./Icons";
import { OVERLAY_PLACE, type OverlayCommand, type OverlayState } from "./overlayState";
import { targetKey } from "./player";
import { Cover } from "./Songs";
import "./styles.css";
import "./overlay.css";

const send = (command: OverlayCommand) =>
  void emitTo("main", "overlay-command", command).catch(console.warn);

const SHRINK_AFTER = 300;

function applyTheme() {
  const { dataset } = document.documentElement;
  dataset.theme = localStorage.getItem("theme") ?? "system";
  dataset.accent = localStorage.getItem("accent") ?? "blue";
}

/** The small player that floats above other windows. The main window tells it what plays. */
function Overlay() {
  const [state, setState] = useState<OverlayState | null>(null);
  const [expanded, setExpanded] = useState(false);
  /** In the lower half of the screen it grows upwards, and the song stays in place. */
  const [upwards, setUpwards] = useState(false);
  const [dragged, setDragged] = useState<number | null>(null);
  const seekTimer = useRef<number>(undefined);

  useEffect(() => {
    applyTheme();
    window.addEventListener("storage", applyTheme);
    const listener = listen<OverlayState>("overlay-state", ({ payload }) => setState(payload));
    void listener.then(() => send("ready"));
    return () => {
      window.removeEventListener("storage", applyTheme);
      void listener.then((unlisten) => unlisten());
    };
  }, []);

  const isExpanded = useRef(false);
  // Changing the size can make it look as if the pointer had left for a moment,
  // so the player waits a little before it gets smaller.
  useEffect(() => {
    const page = document.documentElement;
    let timer: number | undefined;
    const grow = () => {
      clearTimeout(timer);
      if (!isExpanded.current) {
        const { screen, screenY, innerHeight } = window;
        const top = (screen as Screen & { availTop?: number }).availTop ?? 0;
        setUpwards(screenY + innerHeight / 2 > top + screen.availHeight / 2);
      }
      isExpanded.current = true;
      setExpanded(true);
    };
    const shrink = () => {
      clearTimeout(timer);
      timer = window.setTimeout(() => {
        isExpanded.current = false;
        setExpanded(false);
      }, SHRINK_AFTER);
    };
    page.addEventListener("mouseenter", grow);
    page.addEventListener("mousemove", grow);
    page.addEventListener("mouseleave", shrink);
    return () => {
      clearTimeout(timer);
      page.removeEventListener("mouseenter", grow);
      page.removeEventListener("mousemove", grow);
      page.removeEventListener("mouseleave", shrink);
    };
  }, []);

  const moved = useRef(false);
  const resizing = useRef(Promise.resolve());
  const started = useRef(false);
  useEffect(() => {
    // It starts small, so there is nothing to do at first.
    if (!started.current && !expanded) return;
    started.current = true;
    // One after the other, because each step builds on where the last one ended.
    resizing.current = resizing.current.then(async () => {
      const wasMoved = moved.current;
      moved.current = false;
      const place = await resizeOverlay(expanded, wasMoved).catch(console.warn);
      if (place) localStorage.setItem(OVERLAY_PLACE, JSON.stringify(place));
    });
  }, [expanded]);

  if (!state) return null;
  const { title, artist, song, paused, ready, failed, locked, duration } = state;
  const position = Math.min(dragged ?? state.position, duration || 1);
  const button = (label: string, icon: "previous" | "next", enabled: boolean) => (
    <button
      type="button"
      title={label}
      aria-label={label}
      disabled={!enabled}
      onClick={() => send(icon)}
    >
      <Icon name={icon} />
    </button>
  );

  return (
    <main
      className="overlay"
      data-upwards={upwards}
      data-tauri-drag-region="deep"
      onMouseDown={() => void (moved.current = true)}
    >
      <div className="row">
        <Cover key={targetKey(song)} song={song} size={120} />
        <div className="text">
          <span className="title">{title}</span>
          <span className="meta">{failed ? "Could not be played" : artist}</span>
        </div>
        {expanded && (
          <button
            type="button"
            title="Open Chompy"
            aria-label="Open Chompy"
            onClick={() => send("open")}
          >
            <Icon name="expand" />
          </button>
        )}
        {!expanded && !paused && ready && <span className="pulse" aria-hidden="true" />}
      </div>
      {expanded && (
        <div className="row controls">
          {button("Previous song", "previous", state.hasPrevious)}
          <button
            type="button"
            className="main"
            title={paused ? "Play" : "Pause"}
            aria-label={paused ? "Play" : "Pause"}
            disabled={!ready || locked}
            onClick={() => send("toggle")}
          >
            <Icon name={paused ? "play" : "pause"} />
          </button>
          {button("Next song", "next", state.hasNext)}
          <input
            type="range"
            aria-label="Position"
            aria-valuetext={formatTime(position)}
            min={0}
            max={duration || 1}
            step="any"
            value={position}
            disabled={!ready || !duration || locked}
            style={
              {
                "--value": `${duration ? (position / duration) * 100 : 0}%`,
                "--buffered": "0%",
              } as CSSProperties
            }
            onChange={(event) => {
              const seconds = event.target.valueAsNumber;
              setDragged(seconds);
              clearTimeout(seekTimer.current);
              seekTimer.current = window.setTimeout(() => {
                control({ type: "seekTo", seconds });
                setDragged(null);
              }, 120);
            }}
          />
          <span className="time">{formatTime(position)}</span>
        </div>
      )}
    </main>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Overlay />
  </StrictMode>,
);
