import { useState } from "react";
import { picture } from "./Songs";
import type { Target } from "./player";
import Icon from "./Icons";
import { thumbnail } from "./Videos";

const SIZE = 720;

/** Pictures of a song, best first. Not every song has all of them. */
function pictures({ id, cover, picture: own }: Target): string[] {
  const online = cover
    ? [picture({ id, cover }, SIZE)]
    : id
      ? [`https://i.ytimg.com/vi/${id}/hq720.jpg`, thumbnail(id)]
      : [];
  return own ? [...online, own] : online;
}

type Props = {
  song: Target;
  title: string;
  artist: string;
  /** Whether the queue is open and needs its space. */
  beside: boolean;
  onArtist: (name: string) => void;
};

/** The current song with a large, still picture. The bar below keeps the controls. */
export default function LargeSong({ song, title, artist, beside, onArtist }: Props) {
  const [failed, setFailed] = useState(0);
  const source = pictures(song)[failed];
  const next = () => setFailed((failed) => failed + 1);

  // The bar already shows the small one, so it fills the time until the large one is there.
  const small = song.id ? picture({ id: song.id, cover: song.cover }, 120) : song.picture;
  const preview = small ? { backgroundImage: `url(${JSON.stringify(small)})` } : undefined;

  return (
    <section className={beside ? "large-song beside" : "large-song"} aria-label="Current song">
      <div className="glow" style={preview} aria-hidden="true" />
      <div className={song.cover || !source ? "art" : "art wide"} style={preview}>
        {source ? (
          <img
            key={source}
            src={source}
            alt=""
            // Instead of a missing thumbnail comes a tiny gray one.
            onLoad={({ currentTarget }) => currentTarget.naturalWidth <= 120 && next()}
            onError={next}
          />
        ) : (
          <Icon name="music" />
        )}
      </div>
      <div className="text">
        <h1>{title}</h1>
        {artist && (
          <button type="button" className="artist" onClick={() => onArtist(artist)}>
            {artist}
          </button>
        )}
      </div>
    </section>
  );
}
