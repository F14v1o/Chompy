import { useEffect, useState, type CSSProperties } from "react";
import {
  count,
  listLocalVideos,
  listPlaylists,
  loadHistory,
  type Playlist,
  type Video,
} from "./api";
import type { Page } from "./App";
import Icon, { type IconName } from "./Icons";
import { useRecommendations } from "./Recommended";
import { Cover, shuffled, Songs } from "./Songs";

/** How many songs stand on each side of "Surprise me". */
const SIDE = 3;

type Props = {
  recommendations: boolean;
  onRecommendations: () => void;
  channels: number;
  /** Counts changes to playlists. */
  version: number;
  onOpen: (song: Video, queue: Video[]) => void;
  onSave: (song: Video) => void;
  onNavigate: (page: Page) => void;
};

export default function MusicHome(props: Props) {
  const { recommendations, onOpen, onNavigate, version } = props;
  const { videos, refreshing, message, refresh } = useRecommendations("music", recommendations);
  const [recent, setRecent] = useState<Video[]>([]);
  const [playlists, setPlaylists] = useState<Playlist[] | null>(null);
  const [stored, setStored] = useState<Video[] | null>(null);

  useEffect(() => {
    let current = true;
    void loadHistory(true).then((songs) => current && setRecent(songs), console.warn);
    void listPlaylists(true).then((lists) => current && setPlaylists(lists), console.warn);
    void listLocalVideos().then((files) => {
      if (current) setStored(files.filter((file) => file.music));
    }, console.warn);
    return () => void (current = false);
  }, [version]);

  const songs = (recommendations && videos) || [];
  const first = songs.slice(0, SIDE * 2);
  const more = songs.slice(SIDE * 2);

  const card = (song: Video, distance: number) => (
    <li key={song.id} style={{ "--distance": distance } as CSSProperties}>
      <button type="button" onClick={() => onOpen(song, songs)}>
        <Cover song={song} size={544} />
        <span className="text">
          <span className="title">{song.title}</span>
          <span className="meta">{song.channel}</span>
        </span>
      </button>
    </li>
  );
  const tile = (label: string, detail: string, icon: IconName, page: Page) => (
    <button type="button" className="tile" onClick={() => onNavigate(page)}>
      <span className="symbol">
        <Icon name={icon} />
      </span>
      <span className="text">
        <span className="title">{label}</span>
        <span className="meta">{detail}</span>
      </span>
    </button>
  );

  return (
    <section>
      <div className="toolbar">
        <h1>{recommendations ? "Made for you" : "Your music"}</h1>
        {recommendations && (
          <>
            <span className="muted" aria-live="polite">
              {refreshing && "Looking for songs…"}
            </span>
            <button
              type="button"
              className="quiet"
              disabled={refreshing}
              onClick={() => void refresh()}
            >
              Refresh
            </button>
          </>
        )}
      </div>

      {first.length > 0 && (
        <ul className="showcase">
          {first.slice(0, SIDE).map((song, index) => card(song, SIDE - index))}
          <li style={{ "--distance": 0 } as CSSProperties}>
            <button
              type="button"
              onClick={() => {
                const mixed = shuffled(songs);
                onOpen(mixed[0], mixed);
              }}
            >
              <Cover song={first[Math.min(SIDE, first.length - 1)]} size={544} />
              <span className="shuffle">
                <Icon name="shuffle" />
              </span>
              <span className="text">
                <span className="title">Surprise me</span>
                <span className="meta">Play these in any order</span>
              </span>
            </button>
          </li>
          {first.slice(SIDE).map((song, index) => card(song, index + 1))}
        </ul>
      )}
      {recommendations && songs.length === 0 && !refreshing && (
        <p className="muted">
          Search for a song and play it. Suggestions that go with it appear here.
        </p>
      )}
      {message && songs.length > 0 && <p className="muted">{message}</p>}
      {!recommendations && (
        <div className="notice">
          <p>
            Search for a song to start. Recommendations are turned off, so nothing is suggested or
            remembered.
          </p>
          <button type="button" className="quiet" onClick={props.onRecommendations}>
            Turn on recommendations
          </button>
        </div>
      )}

      <div className="tiles">
        {tile("Playlists", playlists ? count(playlists.length, "playlist") : "", "playlist", {
          name: "playlists",
        })}
        {tile("Downloads", stored ? count(stored.length, "song") : "", "download", {
          name: "downloads",
        })}
        {tile("Channels", count(props.channels, "subscription"), "channels", { name: "channels" })}
        {tile("Listen together", "Up to five people", "together", { name: "together" })}
      </div>

      {recommendations && recent.length > 0 && (
        <>
          <h2>Recently played</h2>
          <ul className="recent">
            {recent.slice(0, 8).map((song) => (
              <li key={song.id}>
                <button type="button" className="song" onClick={() => onOpen(song, [])}>
                  <Cover song={song} size={120} />
                  <span className="text">
                    <span className="title">{song.title}</span>
                    <span className="meta">{song.channel}</span>
                  </span>
                  <Icon name="play" />
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      {more.length > 0 && (
        <>
          <h2>More recommendations</h2>
          <Songs
            layout="grid"
            videos={more}
            onOpen={(song) => onOpen(song, songs)}
            onSave={props.onSave}
          />
        </>
      )}
    </section>
  );
}
