import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { loadFeed, refreshFeed, unsubscribe, type Channel, type Progress, type Video } from "./api";
import Results from "./Results";

const REFRESH_AFTER_MINUTES = 15;

/** Which channels were checked last, and when. Kept even if the page closes meanwhile. */
const lastRefresh = {
  load: () => ({
    time: Number(localStorage.getItem("feed-refreshed")),
    channels: (localStorage.getItem("feed-channels") ?? "").split(","),
  }),
  save(channels: Channel[]) {
    localStorage.setItem("feed-refreshed", String(Date.now()));
    localStorage.setItem("feed-channels", channels.map((channel) => channel.id).join());
  },
};

type Props = {
  channels: Channel[];
  onChannelsChanged: () => void;
  onOpen: (video: Video) => void;
};

export default function Subscriptions({ channels, onChannelsChanged, onOpen }: Props) {
  const [videos, setVideos] = useState<Video[] | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [failed, setFailed] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [managing, setManaging] = useState(false);

  const show = useCallback(async () => setVideos(await loadFeed()), []);

  const refresh = useCallback(async () => {
    setRefreshing(true);
    setProgress(null);
    setError(null);
    try {
      setFailed(await refreshFeed());
      lastRefresh.save(channels);
      await show();
    } catch (error) {
      setError(String(error));
    } finally {
      setRefreshing(false);
    }
  }, [channels, show]);

  useEffect(() => {
    const listener = listen<Progress>("feed-progress", (event) => setProgress(event.payload));
    return () => void listener.then((unlisten) => unlisten());
  }, []);

  useEffect(() => {
    show().catch((error) => setError(String(error)));
    const last = lastRefresh.load();
    const isNew = channels.some((channel) => !last.channels.includes(channel.id));
    const isOld = Date.now() - last.time > REFRESH_AFTER_MINUTES * 60_000;
    if (isNew || isOld) void refresh();
    // Runs when the page opens. Later refreshes are up to the user.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function remove(channel: Channel) {
    await unsubscribe(channel.id);
    onChannelsChanged();
    await show();
  }

  return (
    <section className="subscriptions">
      <div className="toolbar">
        <h2>{managing ? "Channels" : "Subscriptions"}</h2>
        <span className="muted" aria-live="polite">
          {refreshing && (progress ? `Checking ${progress.done} of ${progress.total}` : "Checking…")}
        </span>
        <button type="button" className="quiet" disabled={refreshing} onClick={() => void refresh()}>
          Refresh
        </button>
        <button type="button" className="quiet" onClick={() => setManaging(!managing)}>
          {managing ? "Done" : "Channels"}
        </button>
      </div>

      {error && <p className="error">{error}</p>}
      {failed.length > 0 && !refreshing && (
        <p className="muted">Could not check {failed.join(", ")}. Try again later.</p>
      )}

      {managing ? (
        <ul className="channels">
          {channels.map((channel) => (
            <li key={channel.id}>
              <span>{channel.name}</span>
              <button
                type="button"
                className="quiet"
                aria-label={`Unsubscribe from ${channel.name}`}
                onClick={() => void remove(channel)}
              >
                Unsubscribe
              </button>
            </li>
          ))}
        </ul>
      ) : (
        videos &&
        (videos.length > 0 ? (
          <Results videos={videos} onOpen={onOpen} />
        ) : (
          !refreshing && <p className="muted">No videos yet.</p>
        ))
      )}
    </section>
  );
}
