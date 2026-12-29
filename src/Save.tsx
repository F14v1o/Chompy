import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import {
  addToPlaylist,
  createPlaylist,
  listPlaylists,
  playlistsWith,
  removeFromPlaylist,
  type Mode,
  type Playlist,
  type Video,
} from "./api";
import { DownloadButton } from "./Downloads";
import Icon from "./Icons";
import { useStored } from "./settings";

type PanelProps = {
  video: Video;
  /** Where it was opened. Chompy asks each time whether it is meant for ChompyMusic. */
  mode: Mode;
  /** Whether to offer the video as a download. Its page has a button for that already. */
  withVideo?: boolean;
};

/** Puts a video into playlists or takes it out again. */
export function SavePanel({ video, mode, withVideo = false }: PanelProps) {
  const [place, setPlace] = useState<Mode | null>(mode === "music" ? "music" : null);
  const [quality] = useStored<number>("quality", 1080);
  const music = place === "music";
  return (
    <div className="save">
      {place === null ? (
        <>
          <p id="save-place">Where do you want to save it?</p>
          <div className="places" role="group" aria-labelledby="save-place">
            <button type="button" className="quiet" onClick={() => setPlace("video")}>
              <span className="logo" aria-hidden="true" />
              Chompy
            </button>
            <button type="button" className="quiet" onClick={() => setPlace("music")}>
              <Icon name="music" />
              ChompyMusic
            </button>
          </div>
        </>
      ) : (
        <>
          {mode === "video" && (
            <p className="muted">
              Playlists in {music ? "ChompyMusic" : "Chompy"}{" "}
              <button type="button" className="link" onClick={() => setPlace(null)}>
                Change
              </button>
            </p>
          )}
          <Choices key={place} video={video} music={music} />
        </>
      )}
      {!video.live && (music || withVideo) && (
        <div className="inline">
          <DownloadButton key={String(music)} video={video} music={music} maxHeight={quality} />
        </div>
      )}
    </div>
  );
}

function Choices({ video, music }: { video: Video; music: boolean }) {
  const [playlists, setPlaylists] = useState<Playlist[] | null>(null);
  const [saved, setSaved] = useState<number[]>([]);
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    const [playlists, saved] = await Promise.all([listPlaylists(music), playlistsWith(video.id)]);
    setPlaylists(playlists);
    setSaved(saved);
  }, [video.id, music]);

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
      await addToPlaylist(await createPlaylist(name, music), video);
      setName("");
    });
  }

  return (
    <>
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
    </>
  );
}

type DialogProps = { video: Video; mode: Mode; onClose: () => void };

/** The same as a dialog, for lists of videos. */
export function SaveDialog({ video, mode, onClose }: DialogProps) {
  const dialog = useRef<HTMLDialogElement>(null);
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
          <h2 id="save-title">Save {mode === "music" ? "song" : "video"}</h2>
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
        <SavePanel video={video} mode={mode} withVideo />
      </div>
    </dialog>
  );
}
