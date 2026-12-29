import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  completePlaylist,
  count,
  createPlaylist,
  deletePlaylist,
  listPlaylists,
  loadPlaylist,
  movePlaylist,
  removeFromPlaylist,
  renamePlaylist,
  type Playlist,
  type Video,
} from "./api";
import Icon from "./Icons";
import { picture, shuffled, Songs } from "./Songs";
import Videos from "./Videos";

type ListProps = {
  music: boolean;
  onOpen: (playlist: Playlist) => void;
  onChanged: () => void;
};

export function PlaylistList({ music, onOpen, onChanged }: ListProps) {
  const [playlists, setPlaylists] = useState<Playlist[] | null>(null);
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(
    () => listPlaylists(music).then(setPlaylists, (error) => setError(String(error))),
    [music],
  );
  useEffect(() => void load(), [load]);

  async function create(event: FormEvent) {
    event.preventDefault();
    setError(null);
    try {
      await createPlaylist(name, music);
      setName("");
      await load();
      onChanged();
    } catch (error) {
      setError(String(error));
    }
  }

  return (
    <section>
      <div className="toolbar">
        <h1>Playlists</h1>
        <form className="inline" onSubmit={create}>
          <input
            type="text"
            aria-label="Name of a new playlist"
            placeholder="New playlist"
            value={name}
            onChange={(event) => setName(event.target.value)}
            autoComplete="off"
          />
          <button type="submit" disabled={!name.trim()}>
            Create
          </button>
        </form>
      </div>
      {error && <p className="error">{error}</p>}
      {playlists?.length === 0 && (
        <p className="muted">
          {music
            ? "No playlists yet. Create one, or move one over from Chompy."
            : "No playlists yet. Create one, or import yours in the settings."}
        </p>
      )}
      <ul className={music ? "videos cards" : "videos grid"}>
        {playlists?.map((playlist) => (
          <li key={playlist.id}>
            <button type="button" className="video stack" onClick={() => onOpen(playlist)}>
              <span className="thumbnail">
                {playlist.cover ? (
                  <img
                    src={picture({ id: playlist.cover, cover: playlist.picture }, 320)}
                    alt=""
                    loading="lazy"
                  />
                ) : (
                  <Icon name="playlist" />
                )}
                <span className="badge">{count(playlist.count, music ? "song" : "video")}</span>
              </span>
              <span className="text">
                <span className="title">{playlist.name}</span>
              </span>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

type PageProps = {
  playlist: Playlist;
  /** Counts changes made elsewhere, for example in the save dialog. */
  version: number;
  onOpen: (video: Video, queue: Video[]) => void;
  onSave: (video: Video) => void;
  /** After the playlist itself was renamed, moved or deleted. */
  onChanged: () => void;
  onLeave: () => void;
};

export function PlaylistPage(props: PageProps) {
  const { playlist, version, onOpen, onSave, onChanged, onLeave } = props;
  const { id, music } = playlist;
  const [name, setName] = useState(playlist.name);
  const [draft, setDraft] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [videos, setVideos] = useState<Video[] | null>(null);
  const [completing, setCompleting] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => setVideos(await loadPlaylist(id)), [id]);
  const run = async (change: () => Promise<unknown>) => {
    setError(null);
    try {
      await change();
    } catch (error) {
      setError(String(error));
    }
  };

  useEffect(() => void load().catch((error) => setError(String(error))), [load, version]);

  // Imported videos come without titles, so they are looked up step by step.
  useEffect(() => {
    let current = true;
    void (async () => {
      try {
        while (current && (await completePlaylist(id)) > 0) if (current) await load();
      } catch (error) {
        if (current) setError(String(error));
      }
      if (current) setCompleting(false);
    })();
    return () => void (current = false);
  }, [id, load]);

  function rename(event: FormEvent) {
    event.preventDefault();
    const wanted = (draft ?? "").trim();
    void run(async () => {
      if (wanted !== name) await renamePlaylist(id, wanted);
      setName(wanted);
      setDraft(null);
      onChanged();
    });
  }

  const List = music ? Songs : Videos;
  return (
    <section>
      <div className="toolbar">
        {draft === null ? (
          <>
            <h1>{name}</h1>
            <span className="muted">
              {videos && count(videos.length, music ? "song" : "video")}
            </span>
            {music && videos && videos.length > 0 && (
              <>
                <button type="button" onClick={() => onOpen(videos[0], videos)}>
                  Play
                </button>
                <button
                  type="button"
                  className="quiet"
                  onClick={() => {
                    const mixed = shuffled(videos);
                    onOpen(mixed[0], mixed);
                  }}
                >
                  Shuffle
                </button>
              </>
            )}
            <button
              type="button"
              className="quiet"
              onClick={() =>
                void run(async () => {
                  await movePlaylist(id, !music);
                  onChanged();
                  onLeave();
                })
              }
            >
              {music ? "Move to Chompy" : "Move to ChompyMusic"}
            </button>
            <button type="button" className="quiet" onClick={() => setDraft(name)}>
              Rename
            </button>
            <button
              type="button"
              className={deleting ? "danger" : "quiet"}
              onBlur={() => setDeleting(false)}
              onClick={() => {
                if (!deleting) return setDeleting(true);
                void run(async () => {
                  await deletePlaylist(id);
                  onChanged();
                  onLeave();
                });
              }}
            >
              {deleting ? "Really delete?" : "Delete"}
            </button>
          </>
        ) : (
          <form className="inline" onSubmit={rename}>
            <input
              type="text"
              aria-label="Playlist name"
              value={draft}
              onChange={(event) => setDraft(event.target.value)}
              autoFocus
              autoComplete="off"
            />
            <button type="submit" disabled={!draft.trim()}>
              Save
            </button>
            <button type="button" className="quiet" onClick={() => setDraft(null)}>
              Cancel
            </button>
          </form>
        )}
      </div>
      {error && <p className="error">{error}</p>}
      {videos?.length === 0 && (
        <p className="muted">This playlist is empty. Use the plus on a {music ? "song" : "video"} to add it.</p>
      )}
      {videos && (
        <List
          layout="rows"
          videos={videos}
          untitled={completing ? "Loading title…" : undefined}
          onOpen={(video) => onOpen(video, videos)}
          onSave={onSave}
          onRemove={(video) =>
            void run(async () => {
              await removeFromPlaylist(id, video.id);
              await load();
            })
          }
        />
      )}
    </section>
  );
}
