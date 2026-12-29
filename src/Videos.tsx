import { useState } from "react";
import { formatAge, formatTime, type LocalVideo, type Video } from "./api";
import Icon from "./Icons";

export type ListProps = {
  videos: (Video | LocalVideo)[];
  /** A grid fits as many videos in a row as the window allows, rows show one each. */
  layout: "grid" | "rows";
  /** Shown while a title is not known. */
  untitled?: string;
  onOpen: (video: Video) => void;
  onSave: (video: Video) => void;
  /** Only where videos can be taken out again. */
  onRemove?: (video: Video) => void;
  removeLabel?: string;
};

export const thumbnail = (id: string) => `https://i.ytimg.com/vi/${id}/hqdefault.jpg`;
/** Smaller, but without black bars, which would show in a square. */
export const barlessThumbnail = (id: string) => `https://i.ytimg.com/vi/${id}/mqdefault.jpg`;

/** Without a connection, downloads fall back to a frame of the video. */
function Thumbnail({ video }: { video: Video | LocalVideo }) {
  const [offline, setOffline] = useState(false);
  const picture = "file" in video && (offline || !video.id) ? video.picture : null;
  if (!picture && (offline || !video.id)) return null;
  return (
    <img
      src={picture || thumbnail(video.id)}
      alt=""
      loading="lazy"
      onError={() => setOffline(true)}
    />
  );
}

export default function Videos(props: ListProps) {
  const { videos, layout, untitled, onOpen, onSave, onRemove } = props;
  const removeLabel = props.removeLabel ?? "Remove from playlist";
  return (
    <ul className={`videos ${layout}`}>
      {videos.map((video) => {
        const title = video.title || untitled || "Unavailable video";
        return (
          <li key={"file" in video ? video.file : video.id}>
            <button type="button" className="video" onClick={() => onOpen(video)}>
              <span className="thumbnail">
                <Thumbnail video={video} />
                {video.live ? (
                  <span className="badge live">Live</span>
                ) : (
                  video.duration !== null && (
                    <span className="badge">{formatTime(video.duration)}</span>
                  )
                )}
              </span>
              <span className="text">
                <span className="title">{title}</span>
                <span className="meta">
                  {[
                    video.channel,
                    video.published !== null && !video.live && formatAge(video.published),
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </span>
              </span>
            </button>
            <span className="actions">
              {onRemove && (
                <button
                  type="button"
                  className="round glass"
                  title={removeLabel}
                  aria-label={`${removeLabel}: ${title}`}
                  onClick={() => onRemove(video)}
                >
                  <Icon name="close" />
                </button>
              )}
              {video.id && (
                <button
                  type="button"
                  className="round glass"
                  title="Save or download"
                  aria-label={`Save or download ${title}`}
                  onClick={() => onSave(video)}
                >
                  <Icon name="plus" />
                </button>
              )}
            </span>
          </li>
        );
      })}
    </ul>
  );
}
