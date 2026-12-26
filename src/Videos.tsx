import { formatAge, formatTime, type Video } from "./api";
import Icon from "./Icons";

type Props = {
  videos: Video[];
  /** A grid fits as many videos in a row as the window allows, rows show one each. */
  layout: "grid" | "rows";
  /** Shown while a title is not known. */
  untitled?: string;
  onOpen: (video: Video) => void;
  onSave: (video: Video) => void;
  /** Only in playlists. */
  onRemove?: (video: Video) => void;
};

export const thumbnail = (id: string) => `https://i.ytimg.com/vi/${id}/hqdefault.jpg`;

export default function Videos({ videos, layout, untitled, onOpen, onSave, onRemove }: Props) {
  return (
    <ul className={`videos ${layout}`}>
      {videos.map((video) => {
        const title = video.title || untitled || "Unavailable video";
        return (
          <li key={video.id}>
            <button type="button" className="video" onClick={() => onOpen(video)}>
              <span className="thumbnail">
                <img src={thumbnail(video.id)} alt="" loading="lazy" />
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
                  title="Remove from playlist"
                  aria-label={`Remove ${title} from playlist`}
                  onClick={() => onRemove(video)}
                >
                  <Icon name="close" />
                </button>
              )}
              <button
                type="button"
                className="round glass"
                title="Save to playlist"
                aria-label={`Save ${title} to a playlist`}
                onClick={() => onSave(video)}
              >
                <Icon name="plus" />
              </button>
            </span>
          </li>
        );
      })}
    </ul>
  );
}
