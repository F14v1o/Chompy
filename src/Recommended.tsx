import { useCallback, useEffect, useState, type ReactNode } from "react";
import { loadRecommendations, refreshRecommendations, type Video } from "./api";
import Videos from "./Videos";

const REFRESH_AFTER_MINUTES = 60;
const LAST_REFRESH = "recommendations-refreshed";

/** Also works if the page was closed in the meantime. */
let running: Promise<boolean> | null = null;
function refreshOnce(): Promise<boolean> {
  running ??= refreshRecommendations()
    .then((found) => {
      if (found) localStorage.setItem(LAST_REFRESH, String(Date.now()));
      return found;
    })
    .finally(() => (running = null));
  return running;
}

type Props = {
  heading: ReactNode;
  onOpen: (video: Video) => void;
  onSave: (video: Video) => void;
};

/** Suggestions based on what was watched and searched on this computer. */
export default function Recommended({ heading, onOpen, onSave }: Props) {
  const [videos, setVideos] = useState<Video[] | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setRefreshing(true);
    setMessage(null);
    try {
      const found = await refreshOnce();
      setVideos(await loadRecommendations());
      if (!found) setMessage("Nothing found. Watch a few videos first, or try again later.");
    } catch (error) {
      setMessage(String(error));
    } finally {
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    void loadRecommendations().then((known) => {
      setVideos(known);
      const age = Date.now() - Number(localStorage.getItem(LAST_REFRESH));
      if (known.length === 0 || age > REFRESH_AFTER_MINUTES * 60_000) void refresh();
    });
  }, [refresh]);

  return (
    <section>
      <div className="toolbar">
        {heading}
        <span className="muted" aria-live="polite">
          {refreshing && "Looking for videos…"}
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
      {message && <p className="muted">{message}</p>}
      {videos && <Videos layout="grid" videos={videos} onOpen={onOpen} onSave={onSave} />}
    </section>
  );
}
