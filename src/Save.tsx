import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import {
  addToPlaylist,
  createPlaylist,
  listPlaylists,
  playlistsWith,
  removeFromPlaylist,
  type Playlist,
  type Video,
} from "./api";
import { DownloadButton } from "./Downloads";
import Icon from "./Icons";
import { useStored } from "./settings";

/** Puts a video into playlists or takes it out again. */
export function SavePanel({ video }: { video: Video }) {
  const [playlists, setPlaylists] = useState<Playlist[] | null>(null);
  const [saved, setSaved] = useState<number[]>([]);
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    const [playlists, saved] = await Promise.all([listPlaylists(), playlistsWith(video.id)]);
    setPlaylists(playlists);
    setSaved(saved);
  }, [video.id]);

  /** Runs a change and shows the result, or why it failed. */
  const run = useCallback(
    async (change: () => Promise<unknown>) => {
      setError(null);
      try {
        await change();
        await load();
      } catch (error) {
        setError(String(error));
      }
    },
    [load],
  );
  useEffect(() => void run(async () => {}), [run]);

  function create(event: FormEvent) {
    event.preventDefault();
    void run(async () => {
      await addToPlaylist(await createPlaylist(name), video);
      setName("");
    });
  }

  return (
    <div className="save">
      {playlists && playlists.length > 0 && (
        <ul className="chips">
          {playlists.map((playlist) => {
            const isSaved = saved.includes(playlist.id);
            return (
              <li key={playlist.id}>
                <button
                  type="button"
                  className="chip"
                  aria-pressed={isSaved}
                  onClick={() =>
                    void run(() =>
                      isSaved
                        ? removeFromPlaylist(playlist.id, video.id)
                        : addToPlaylist(playlist.id, video),
                    )
                  }
                >
                  <Icon name={isSaved ? "check" : "plus"} />
                  <span>{playlist.name}</span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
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
      {error && <p className="error">{error}</p>}
    </div>
  );
}

/** The same as a dialog, for lists of videos. */
export function SaveDialog({ video, onClose }: { video: Video; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [quality] = useStored<number>("quality", 1080);
  useEffect(() => dialog.current?.showModal(), []);
  return (
    <dialog
      ref={dialog}
      className="glass"
      aria-labelledby="save-title"
      onClose={onClose}
      onClick={(event) => event.target === dialog.current && dialog.current.close()}
    >
      <div className="dialog">
        <header>
          <h2 id="save-title">Save video</h2>
          <button
            type="button"
            className="round"
            aria-label="Close"
            onClick={() => dialog.current?.close()}
          >
            <Icon name="close" />
          </button>
        </header>
        <p className="muted">{video.title}</p>
        <SavePanel video={video} />
        {!video.live && (
          <div className="inline">
            <DownloadButton video={video} maxHeight={quality} />
          </div>
        )}
      </div>
    </dialog>
  );
}
