import { useCallback, useEffect, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  feedIsOutdated,
  loadFeed,
  refreshFeed,
  type Channel,
  type Progress,
  type Video,
} from "./api";
import Videos from "./Videos";

type Props = {
  channels: Channel[];
  heading: ReactNode;
  onOpen: (video: Video) => void;
  onSave: (video: Video) => void;
};

/** New videos of all subscriptions. */
export default function Feed({ channels, heading, onOpen, onSave }: Props) {
  const [videos, setVideos] = useState<Video[] | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [failed, setFailed] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setRefreshing(true);
    setProgress(null);
    setError(null);
    try {
      setFailed(await refreshFeed(channels));
      setVideos(await loadFeed());
    } catch (error) {
      setError(String(error));
    } finally {
      setRefreshing(false);
    }
  }, [channels]);

  useEffect(() => {
    const listener = listen<Progress>("feed-progress", (event) => setProgress(event.payload));
    return () => void listener.then((unlisten) => unlisten());
  }, []);

  useEffect(() => {
    loadFeed().then(setVideos, (error) => setError(String(error)));
  }, [channels]);

  // Also runs after a refresh, because channels may have been added meanwhile.
  useEffect(() => {
    if (!refreshing && !error && feedIsOutdated(channels)) void refresh();
  }, [channels, refreshing, error, refresh]);

  return (
    <section>
      <div className="toolbar">
        {heading}
        <span className="muted" aria-live="polite">
          {refreshing &&
            (progress ? `Checking ${progress.done} of ${progress.total}` : "Checking…")}
        </span>
        <button
          type="button"
          className="quiet"
          disabled={refreshing}
          onClick={() => void refresh()}
        >
          Refresh
        </button>
      </div>
      {error && <p className="error">{error}</p>}
      {failed.length > 0 && !refreshing && (
        <p className="muted">
          Could not check {failed.slice(0, 3).join(", ")}
          {failed.length > 3 && ` and ${failed.length - 3} more`}. Try again later.
        </p>
      )}
      {videos?.length === 0 && !refreshing && <p className="muted">No videos yet.</p>}
      {videos && <Videos layout="grid" videos={videos} onOpen={onOpen} onSave={onSave} />}
    </section>
  );
}
