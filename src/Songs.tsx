import { useState } from "react";
import { formatTime, type LocalVideo, type Video } from "./api";
import Icon from "./Icons";
import { barlessThumbnail, type ListProps } from "./Videos";

/** The square picture of a song in about the size it is shown. Others use their thumbnail. */
export const picture = ({ id, cover }: Pick<Video, "id" | "cover">, size: number) =>
  cover ? `${cover}=w${size}-h${size}-l90-rj` : barlessThumbnail(id);

/** Tells songs apart. Own files have no ID. */
export const songKey = (song: { id: string; file?: string }) => song.file ?? song.id;

export function shuffled<T>(items: T[]): T[] {
  const mixed = [...items];
  for (let last = mixed.length - 1; last > 0; last--) {
    const other = Math.floor(Math.random() * (last + 1));
    [mixed[last], mixed[other]] = [mixed[other], mixed[last]];
  }
  return mixed;
}

type CoverProps = {
  song: Pick<Video, "id" | "cover"> & Partial<Pick<LocalVideo, "picture">>;
  size: number;
};

export function Cover({ song, size }: CoverProps) {
  const source = song.id ? picture(song, size) : song.picture;
  const [broken, setBroken] = useState<string | null>(null);
  return (
    <span className="cover">
      {source && source !== broken ? (
        <img src={source} alt="" loading="lazy" onError={() => setBroken(source)} />
      ) : (
        <Icon name="music" />
      )}
    </span>
  );
}

/** Like `Videos`, with square covers: a grid of cards, or one song per row. */
export function Songs(props: ListProps) {
  const { videos, layout, untitled, onOpen, onSave, onRemove } = props;
  const removeLabel = props.removeLabel ?? "Remove from playlist";
  const rows = layout === "rows";
  return (
    <ul className={rows ? "songs" : "videos cards"}>
      {videos.map((song) => {
        const title = song.title || untitled || "Unavailable song";
        return (
          <li key={"file" in song ? song.file : song.id}>
            <button
              type="button"
              className={rows ? "song" : "video"}
              onClick={() => onOpen(song)}
            >
              <Cover song={song} size={rows ? 120 : 320} />
              <span className="text">
                <span className="title">{title}</span>
                <span className="meta">{song.channel}</span>
              </span>
              {rows && song.duration !== null && (
                <span className="length">{formatTime(song.duration)}</span>
              )}
            </button>
            <span className="actions">
              {onRemove && (
                <button
                  type="button"
                  className="round"
                  title={removeLabel}
                  aria-label={`${removeLabel}: ${title}`}
                  onClick={() => onRemove(song)}
                >
                  <Icon name="close" />
                </button>
              )}
              {song.id && (
                <button
                  type="button"
                  className="round"
                  title="Save or download"
                  aria-label={`Save or download ${title}`}
                  onClick={() => onSave(song)}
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
