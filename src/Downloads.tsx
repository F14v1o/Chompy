import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import {
  addFiles,
  cancelDownload,
  count,
  download,
  listDownloads,
  listLocalVideos,
  makePreviews,
  openFolder,
  removeFile,
  type Download,
  type LocalVideo,
  type Video,
} from "./api";
import Videos from "./Videos";

let current: Download[] = [];
const listeners = new Set<() => void>();
let watching = false;

function subscribe(listener: () => void) {
  listeners.add(listener);
  if (!watching) {
    watching = true;
    const update = async () => {
      current = await listDownloads();
      for (const listener of listeners) listener();
    };
    void listen("downloads-changed", update).then(update);
  }
  return () => void listeners.delete(listener);
}

/** Everything that is still waiting, running or has failed. */
const useDownloads = () => useSyncExternalStore(subscribe, () => current);

function useStoredFile(id: string, downloads: Download[]) {
  const [stored, setStored] = useState(false);
  const active = downloads.some((download) => download.video.id === id);
  useEffect(() => {
    let current = true;
    void listLocalVideos().then((videos) => {
      if (current) setStored(videos.some((video) => video.id === id));
    });
    return () => void (current = false);
  }, [id, active]);
  return stored;
}

/** Starts a download and shows how far it is. */
export function DownloadButton({ video, maxHeight }: { video: Video; maxHeight: number }) {
  const downloads = useDownloads();
  const stored = useStoredFile(video.id, downloads);
  const active = downloads.find((download) => download.video.id === video.id);
  const [error, setError] = useState<string | null>(null);

  if (stored && !active) return <span className="muted">Downloaded</span>;
  const running = active && active.state !== "failed";
  const failure = error ?? (active?.state === "failed" ? active.message : null);
  return (
    <button
      type="button"
      className="quiet"
      title={failure ?? (running ? "Click to cancel" : undefined)}
      onClick={() => {
        setError(null);
        const change = running ? cancelDownload(video.id) : download(video, maxHeight);
        change.catch((error) => setError(String(error)));
      }}
    >
      {!active && (error ? "Try again" : "Download")}
      {active && <Status download={active} />}
    </button>
  );
}

function Status({ download }: { download: Download }) {
  switch (download.state) {
    case "waiting":
      return "Waiting…";
    case "running":
      return download.percent < 100 ? `Downloading ${download.percent}%` : "Finishing…";
    case "failed":
      return "Try again";
  }
}

const formatSize = (bytes: number) =>
  bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(bytes / 1e6))} MB`;

type Props = { onOpen: (video: Video) => void; onSave: (video: Video) => void };

/** Downloaded videos and the user's own ones, straight from the folder. */
export function DownloadPage({ onOpen, onSave }: Props) {
  const downloads = useDownloads();
  const [videos, setVideos] = useState<LocalVideo[] | null>(null);
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<LocalVideo | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => setVideos(await listLocalVideos()), []);
  const run = useCallback(async (change: () => Promise<unknown>) => {
    setError(null);
    try {
      await change();
    } catch (error) {
      setError(String(error));
    }
  }, []);
  const refresh = useCallback(async () => {
    await load();
    await makePreviews();
  }, [load]);

  const unfinished = downloads.length;
  useEffect(() => void run(refresh), [run, refresh, unfinished]);
  useEffect(() => {
    const listener = listen("preview-made", () => void run(load));
    // Files may have been changed in the file manager.
    const onFocus = () => void run(refresh);
    window.addEventListener("focus", onFocus);
    return () => {
      void listener.then((unlisten) => unlisten());
      window.removeEventListener("focus", onFocus);
    };
  }, [run, load, refresh]);

  const size = videos?.reduce((total, video) => total + video.size, 0) ?? 0;
  return (
    <section>
      <div className="toolbar">
        <h1>Downloads</h1>
        <span className="muted">
          {videos && videos.length > 0 && `${count(videos.length, "video")}, ${formatSize(size)}`}
        </span>
        <button type="button" className="quiet" onClick={() => void run(openFolder)}>
          Open folder
        </button>
        <button
          type="button"
          disabled={adding}
          onClick={async () => {
            setAdding(true);
            await run(async () => (await addFiles()) && (await refresh()));
            setAdding(false);
          }}
        >
          {adding ? "Adding…" : "Add videos"}
        </button>
      </div>
      {error && <p className="error">{error}</p>}
      {downloads.length > 0 && (
        <ul className="downloads">
          {downloads.map((download) => (
            <li key={download.video.id}>
              <div>
                <span className="title">{download.video.title}</span>
                {download.state === "failed" ? (
                  <span className="error">{download.message}</span>
                ) : (
                  <progress
                    aria-label="Progress"
                    max={100}
                    value={download.state === "running" ? download.percent : 0}
                  />
                )}
              </div>
              {download.state === "failed" ? (
                <DownloadButton video={download.video} maxHeight={1080} />
              ) : (
                <span className="muted">
                  <Status download={download} />
                </span>
              )}
              <button
                type="button"
                className="quiet"
                onClick={() => void run(() => cancelDownload(download.video.id))}
              >
                {download.state === "failed" ? "Dismiss" : "Cancel"}
              </button>
            </li>
          ))}
        </ul>
      )}
      {videos?.length === 0 && downloads.length === 0 && (
        <p className="muted">
          Nothing here yet. Download a video from its page, or add your own videos here or directly
          in the folder.
        </p>
      )}
      {removing && (
        <div className="notice">
          <p>
            Move <strong>{removing.title}</strong> to the trash?
          </p>
          <button
            type="button"
            className="danger"
            onClick={() =>
              void run(async () => {
                setRemoving(null);
                await removeFile(removing.file);
                await load();
              })
            }
          >
            Move to trash
          </button>
          <button type="button" className="quiet" onClick={() => setRemoving(null)}>
            Keep
          </button>
        </div>
      )}
      {videos && (
        <Videos
          layout="grid"
          videos={videos}
          onOpen={onOpen}
          onSave={onSave}
          removeLabel="Move to trash"
          onRemove={(video) => {
            setRemoving(video as LocalVideo);
            window.scrollTo({ top: 0 });
          }}
        />
      )}
    </section>
  );
}
