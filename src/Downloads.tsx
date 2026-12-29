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
import Icon from "./Icons";
import { Songs } from "./Songs";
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

function useStoredFile(id: string, music: boolean, downloads: Download[]) {
  const [stored, setStored] = useState(false);
  const active = downloads.some(
    (download) => download.video.id === id && download.music === music,
  );
  useEffect(() => {
    let current = true;
    void listLocalVideos().then((videos) => {
      if (current) setStored(videos.some((video) => video.id === id && video.music === music));
    });
    return () => void (current = false);
  }, [id, music, active]);
  return stored;
}

type ButtonProps = {
  video: Video;
  /** Whether only the sound is wanted, for ChompyMusic. */
  music?: boolean;
  maxHeight: number;
  /** Shows an icon while there is nothing to report. */
  small?: boolean;
};

/** Starts a download and shows how far it is. */
export function DownloadButton({ video, music = false, maxHeight, small }: ButtonProps) {
  const downloads = useDownloads();
  const stored = useStoredFile(video.id, music, downloads);
  const active = downloads.find(
    (download) => download.video.id === video.id && download.music === music,
  );
  const [error, setError] = useState<string | null>(null);

  if (stored && !active) {
    return small ? (
      <span className="done" role="img" title="Downloaded" aria-label="Downloaded">
        <Icon name="check" />
      </span>
    ) : (
      <span className="muted">Downloaded</span>
    );
  }
  const running = active && active.state !== "failed";
  const failure = error ?? (active?.state === "failed" ? active.message : null);
  const icon = small && !active && !error;
  return (
    <button
      type="button"
      className={icon ? "round" : "quiet"}
      title={failure ?? (running ? "Click to cancel" : icon ? "Download" : undefined)}
      aria-label={icon ? `Download ${video.title}` : undefined}
      onClick={() => {
        setError(null);
        const change = running
          ? cancelDownload(video.id, music)
          : download(video, music, maxHeight);
        change.catch((error) => setError(String(error)));
      }}
    >
      {icon && <Icon name="download" />}
      {!active && !icon && (error ? "Try again" : "Download")}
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

type Props = {
  music: boolean;
  onOpen: (video: Video, queue: Video[]) => void;
  onSave: (video: Video) => void;
};

/** Downloaded videos or songs and the user's own ones, straight from the folder. */
export function DownloadPage({ music, onOpen, onSave }: Props) {
  const downloads = useDownloads().filter((download) => download.music === music);
  const noun = music ? "song" : "video";
  const [videos, setVideos] = useState<LocalVideo[] | null>(null);
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<LocalVideo | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setVideos((await listLocalVideos()).filter((video) => video.music === music));
  }, [music]);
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

  const List = music ? Songs : Videos;
  const size = videos?.reduce((total, video) => total + video.size, 0) ?? 0;
  return (
    <section>
      <div className="toolbar">
        <h1>Downloads</h1>
        <span className="muted">
          {videos && videos.length > 0 && `${count(videos.length, noun)}, ${formatSize(size)}`}
        </span>
        <button type="button" className="quiet" onClick={() => void run(() => openFolder(music))}>
          Open folder
        </button>
        <button
          type="button"
          disabled={adding}
          onClick={async () => {
            setAdding(true);
            await run(async () => (await addFiles(music)) && (await refresh()));
            setAdding(false);
          }}
        >
          {adding ? "Adding…" : `Add ${noun}s`}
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
                <DownloadButton video={download.video} music={music} maxHeight={1080} />
              ) : (
                <span className="muted">
                  <Status download={download} />
                </span>
              )}
              <button
                type="button"
                className="quiet"
                onClick={() => void run(() => cancelDownload(download.video.id, music))}
              >
                {download.state === "failed" ? "Dismiss" : "Cancel"}
              </button>
            </li>
          ))}
        </ul>
      )}
      {videos?.length === 0 && downloads.length === 0 && (
        <p className="muted">
          Nothing here yet. Download a {noun} with its plus, or add your own {noun}s here or
          directly in the folder.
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
        <List
          layout="grid"
          videos={videos}
          onOpen={(video) => onOpen(video, music ? videos : [])}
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
