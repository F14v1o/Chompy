import { useEffect, useRef, useState } from "react";
import { loadChannel, loadFeed, subscribe, unsubscribe, type Channel, type Video } from "./api";
import { Songs } from "./Songs";
import Videos from "./Videos";

/** The channel picture, or the first letter until there is one. */
export function Avatar({ channel }: { channel: Channel }) {
  const [broken, setBroken] = useState<string | null>(null);
  const { avatar } = channel;
  return (
    <span className="avatar" aria-hidden="true">
      {avatar && avatar !== broken ? (
        <img src={avatar} alt="" loading="lazy" onError={() => setBroken(avatar)} />
      ) : (
        ([...channel.name.trim()][0] ?? "?").toUpperCase()
      )}
    </span>
  );
}

type SubscribeProps = { channel: Channel; subscribed: boolean; onChanged: () => void };

export function SubscribeButton({ channel, subscribed, onChanged }: SubscribeProps) {
  return (
    <button
      type="button"
      className={subscribed ? "quiet" : undefined}
      aria-label={`${subscribed ? "Unsubscribe from" : "Subscribe to"} ${channel.name}`}
      onClick={async () => {
        await (subscribed ? unsubscribe(channel.id) : subscribe(channel));
        onChanged();
      }}
    >
      {subscribed ? "Unsubscribe" : "Subscribe"}
    </button>
  );
}

type ListProps = {
  channels: Channel[];
  onChanged: () => void;
  onOpen: (channel: Channel) => void;
  onImport: () => void;
};

export function ChannelList({ channels, onChanged, onOpen, onImport }: ListProps) {
  return (
    <section>
      <div className="toolbar">
        <h1>Channels</h1>
        <button type="button" className="quiet" onClick={onImport}>
          Import
        </button>
      </div>
      {channels.length === 0 && (
        <p className="muted">No channels yet. Subscribe below a video, or import your list.</p>
      )}
      <ul className="channels">
        {channels.map((channel) => (
          <li key={channel.id}>
            <button type="button" className="entry" onClick={() => onOpen(channel)}>
              <Avatar channel={channel} />
              <span className="label">
                {channel.name}
                {channel.gone && <span className="gone">No longer available</span>}
              </span>
            </button>
            <SubscribeButton channel={channel} subscribed onChanged={onChanged} />
          </li>
        ))}
      </ul>
    </section>
  );
}

type PageProps = {
  music: boolean;
  channel: Channel;
  subscribed: boolean;
  onChanged: () => void;
  onOpen: (video: Video, queue: Video[]) => void;
  onSave: (video: Video) => void;
};

export function ChannelPage(props: PageProps) {
  const { music, channel, subscribed, onChanged, onOpen, onSave } = props;
  const [videos, setVideos] = useState<Video[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // The page may be hidden in a tab and come back. It does not load again then.
  const complete = useRef(false);
  useEffect(() => {
    if (complete.current) return;
    let current = true;
    // Known videos appear at once, the full list follows.
    void loadFeed(channel.id).then((known) => current && !complete.current && setVideos(known));
    loadChannel(channel.id)
      .then((videos) => {
        if (!current) return;
        complete.current = true;
        setVideos(videos);
      })
      .catch((error) => current && setError(String(error)))
      .finally(() => current && setLoading(false));
    return () => void (current = false);
  }, [channel.id]);

  const List = music ? Songs : Videos;
  return (
    <section>
      <div className="toolbar">
        <Avatar channel={channel} />
        <h1>{channel.name}</h1>
        <span className="muted" aria-live="polite">
          {loading && "Loading…"}
        </span>
        <SubscribeButton channel={channel} subscribed={subscribed} onChanged={onChanged} />
      </div>
      {error && <p className="error">{error}</p>}
      {!loading && !error && videos.length === 0 && <p className="muted">No videos found.</p>}
      <List
        layout="grid"
        videos={videos}
        onOpen={(video) => onOpen(video, music ? videos : [])}
        onSave={onSave}
      />
    </section>
  );
}
