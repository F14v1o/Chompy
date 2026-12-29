import { useCallback, useEffect, useState, type ReactNode } from "react";
import { loadRecommendations, refreshRecommendations, type Mode, type Video } from "./api";
import Videos from "./Videos";

const REFRESH_AFTER_MINUTES = 60;
/** When each half of the app last got new suggestions. */
export const LAST_REFRESH = {
  video: "recommendations-refreshed",
  music: "music-recommendations-refreshed",
};

/** Also works if the page was closed in the meantime. */
const running: { [mode in Mode]?: Promise<boolean> } = {};
function refreshOnce(mode: Mode): Promise<boolean> {
  return (running[mode] ??= refreshRecommendations(mode === "music")
    .then((found) => {
      if (found) localStorage.setItem(LAST_REFRESH[mode], String(Date.now()));
      return found;
    })
    .finally(() => delete running[mode]));
}

/** Suggestions that renew themselves when they are old. */
export function useRecommendations(mode: Mode, enabled = true) {
  const [videos, setVideos] = useState<Video[] | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setRefreshing(true);
    setMessage(null);
    try {
      const found = await refreshOnce(mode);
      setVideos(await loadRecommendations(mode === "music"));
      if (!found) {
        const some = mode === "music" ? "Play a few songs" : "Watch a few videos";
        setMessage(`Nothing found. ${some} first, or try again later.`);
      }
    } catch (error) {
      setMessage(String(error));
    } finally {
      setRefreshing(false);
    }
  }, [mode]);

  useEffect(() => {
    if (!enabled) return;
    void loadRecommendations(mode === "music").then((known) => {
      setVideos(known);
      const age = Date.now() - Number(localStorage.getItem(LAST_REFRESH[mode]));
      // After the first songs, the list is still short and gets better quickly.
      const few = mode === "music" ? 20 : 1;
      if (known.length < few || age > REFRESH_AFTER_MINUTES * 60_000) void refresh();
    });
  }, [mode, enabled, refresh]);

  return { videos, refreshing, message, refresh };
}

type Props = {
  heading: ReactNode;
  onOpen: (video: Video) => void;
  onSave: (video: Video) => void;
};

/** Suggestions based on what was watched and searched on this computer. */
export default function Recommended({ heading, onOpen, onSave }: Props) {
  const { videos, refreshing, message, refresh } = useRecommendations("video");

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
