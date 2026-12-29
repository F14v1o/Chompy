import { emitTo, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { StrictMode, useEffect, useRef, useState, type CSSProperties, type MouseEvent } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/figtree";
import { control, expandOverlay, formatTime } from "./api";
import Icon from "./Icons";
import { OVERLAY_PLACE, type OverlayCommand, type OverlayState } from "./overlayState";
import { targetKey } from "./player";
import { Cover } from "./Songs";
import "./styles.css";
import "./overlay.css";

const send = (command: OverlayCommand) =>
  void emitTo("main", "overlay-command", command).catch(console.warn);

/** Pixels the pointer moves before a click becomes a drag. */
const DRAG_AFTER = 4;

function applyTheme() {
  const { dataset } = document.documentElement;
  dataset.theme = localStorage.getItem("theme") ?? "system";
  dataset.accent = localStorage.getItem("accent") ?? "blue";
}

/** The small player that floats above other windows. The main window tells it what plays. */
function Overlay() {
  const [state, setState] = useState<OverlayState | null>(null);
  const [expanded, setExpanded] = useState(false);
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

  // After the content has changed, so there is never an empty place. One after
  // the other, because otherwise a quick change can overtake the one before it.
  const outline = useRef(Promise.resolve<unknown>(undefined));
  useEffect(() => {
    outline.current = outline.current.then(() => expandOverlay(expanded)).catch(console.warn);
  }, [expanded]);

  const dragging = useRef(false);
  const pressed = useRef<{ x: number; y: number } | null>(null);
  useEffect(() => {
    // Only the user moves the player. If the system does, that is not remembered.
    const listener = getCurrentWindow().onMoved(({ payload: { x, y } }) => {
      if (dragging.current) localStorage.setItem(OVERLAY_PLACE, JSON.stringify({ x, y }));
    });
    return () => void listener.then((unlisten) => unlisten());
  }, []);

  /** Dragging works everywhere except on the slider, also when it starts on a button. */
  function drag(event: MouseEvent) {
    if (event.buttons === 0) {
      dragging.current = false;
      pressed.current = null;
    }
    const start = pressed.current;
    if (!start) return;
    if (Math.hypot(event.screenX - start.x, event.screenY - start.y) < DRAG_AFTER) return;
    pressed.current = null;
    dragging.current = true;
    getCurrentWindow().startDragging().catch(console.warn);
  }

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
      data-expanded={expanded}
      onMouseEnter={() => setExpanded(true)}
      onMouseLeave={(event) => {
        // While it is dragged, the pointer can get ahead of it.
        if (dragging.current && event.buttons !== 0) return;
        dragging.current = false;
        setExpanded(false);
      }}
      onMouseDown={(event) => {
        if (event.button !== 0 || event.target instanceof HTMLInputElement) return;
        pressed.current = { x: event.screenX, y: event.screenY };
      }}
      onMouseMove={drag}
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

// Nothing can be dropped anywhere. Text and pictures would only get in the way of
// moving the window.
document.addEventListener("dragstart", (event) => event.preventDefault());

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Overlay />
  </StrictMode>,
);
