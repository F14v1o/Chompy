import { listen } from "@tauri-apps/api/event";
import { getVersion } from "@tauri-apps/api/app";
import { useEffect, useState } from "react";
import { canUpdate, checkUpdate, installUpdate, type NewVersion } from "./api";

const LOOK_EVERY = 6 * 3600_000;

/** A new version, once there is one. Looks for it only while `enabled`. */
export function useNewVersion(enabled: boolean): NewVersion | null {
  const [found, setFound] = useState<NewVersion | null>(null);
  useEffect(() => {
    if (!enabled) return setFound(null);
    // Being offline is not worth a message.
    const look = () => void checkUpdate().then(setFound, console.warn);
    look();
    const timer = window.setInterval(look, LOOK_EVERY);
    return () => clearInterval(timer);
  }, [enabled]);
  return found;
}

function InstallButton() {
  const [state, setState] = useState<number | "idle" | "installing">("idle");
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const listener = listen<number>("update-progress", ({ payload }) =>
      setState(payload < 100 ? payload : "installing"),
    );
    return () => void listener.then((unlisten) => unlisten());
  }, []);
  return (
    <>
      <button
        type="button"
        disabled={state !== "idle"}
        onClick={() => {
          setError(null);
          setState(0);
          // The app restarts at the end, so only failures come back.
          installUpdate().catch((error) => {
            setError(String(error));
            setState("idle");
          });
        }}
      >
        {state === "idle" && "Update"}
        {state === "installing" && "Installing…"}
        {typeof state === "number" && `Downloading ${state}%`}
      </button>
      {error && <p className="error">{error}</p>}
    </>
  );
}

/** Shown on top of the pages, never over a video. */
export function UpdateNotice({ found }: { found: NewVersion | null }) {
  const [later, setLater] = useState<string | null>(null);
  if (!found || found.version === later) return null;
  return (
    <div className="notice" role="status">
      <p>
        <strong>Chompy {found.version}</strong> is available. The app restarts after the update.
      </p>
      <InstallButton />
      <button type="button" className="quiet" onClick={() => setLater(found.version)}>
        Later
      </button>
    </div>
  );
}

type Props = { enabled: boolean; onEnabled: (enabled: boolean) => void };

export function UpdateSettings({ enabled, onEnabled }: Props) {
  const [version, setVersion] = useState("");
  const [supported, setSupported] = useState(true);
  const [result, setResult] = useState<NewVersion | string | null>(null);
  useEffect(() => {
    void getVersion().then(setVersion);
    void canUpdate().then(setSupported);
  }, []);
  return (
    <div className="card">
      <div className="switch-row">
        <h2 id="updates">Updates</h2>
        {supported && (
          <button
            type="button"
            role="switch"
            className="switch"
            aria-checked={enabled}
            aria-labelledby="updates"
            onClick={() => onEnabled(!enabled)}
          />
        )}
      </div>
      <p className="muted">
        {supported
          ? "Tells you when there is a new version. It is only installed when you choose to."
          : "This copy was built from source, so it does not update itself."}{" "}
        yt-dlp, which finds the videos, always stays up to date.
      </p>
      <div className="inline">
        <span>Version {version}</span>
        {supported && (
          <button
            type="button"
            className="quiet"
            disabled={result === "Looking…"}
            onClick={() => {
              setResult("Looking…");
              checkUpdate().then(
                (found) => setResult(found ?? "You have the newest version."),
                (error) => setResult(String(error)),
              );
            }}
          >
            Check now
          </button>
        )}
      </div>
      {typeof result === "string" && <p>{result}</p>}
      {result && typeof result === "object" && (
        <div className="inline">
          <span>Chompy {result.version} is available.</span>
          <InstallButton />
        </div>
      )}
    </div>
  );
}
