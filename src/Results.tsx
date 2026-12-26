import { formatAge, formatTime, type Video } from "./api";

type Props = { videos: Video[]; onOpen: (video: Video) => void };

export default function Results({ videos, onOpen }: Props) {
  return (
    <ul className="results">
      {videos.map((video) => (
        <li key={video.id}>
          <button type="button" onClick={() => onOpen(video)}>
            <span className="thumbnail">
              <img src={`https://i.ytimg.com/vi/${video.id}/mqdefault.jpg`} alt="" loading="lazy" />
              {video.live ? (
                <span className="badge">Live</span>
              ) : (
                video.duration !== null && <span className="badge">{formatTime(video.duration)}</span>
              )}
            </span>
            <span className="text">
              <span className="title">{video.title}</span>
              <span className="muted">{video.channel}</span>
              {video.published !== null && !video.live && (
                <span className="age">{formatAge(video.published)}</span>
              )}
            </span>
          </button>
        </li>
      ))}
    </ul>
  );
}
