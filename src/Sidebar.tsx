import { useState, type ReactNode } from "react";
import type { Channel, Mode, Playlist, Profile } from "./api";
import type { Page } from "./App";
import { Avatar } from "./Channels";
import { ProfilePicture } from "./Profile";
import Icon, { type IconName } from "./Icons";
import { Cover } from "./Songs";

type Props = {
  page: Page;
  mode: Mode;
  onMode: (mode: Mode) => void;
  channels: Channel[];
  /** The playlists of ChompyMusic. */
  playlists: Playlist[];
  profile: Profile;
  /** Marks "Watch together", for example while a session is running. */
  session: "active" | "asking" | null;
  /** Otherwise only icons are shown. */
  expanded: boolean;
  onNavigate: (page: Page, newTab?: boolean) => void;
};

type Entry = { page: Page; label: string; icon: IconName; includes?: Page["name"] };

const HOME: Entry = { page: { name: "home" }, label: "Home", icon: "home" };
const DOWNLOADS: Entry = { page: { name: "downloads" }, label: "Downloads", icon: "download" };
const PLAYLISTS: Entry = {
  page: { name: "playlists" },
  label: "Playlists",
  icon: "playlist",
  includes: "playlist",
};
const CHANNELS: Entry = { page: { name: "channels" }, label: "Channels", icon: "channels" };
const MAIN: Record<Mode, Entry[]> = {
  video: [
    HOME,
    PLAYLISTS,
    CHANNELS,
    DOWNLOADS,
    { page: { name: "together" }, label: "Watch together", icon: "together" },
  ],
  music: [
    HOME,
    PLAYLISTS,
    DOWNLOADS,
    { page: { name: "together" }, label: "Listen together", icon: "together" },
  ],
};

export default function Sidebar(props: Props) {
  const { page, mode, channels, playlists, profile, session, expanded, onNavigate } = props;
  const [list, setList] = useState<"playlists" | "channels">("playlists");
  const music = mode === "music";

  const entry = (target: Page, label: string, icon: ReactNode, current: boolean) => (
    <button
      type="button"
      className="entry"
      aria-current={current ? "page" : undefined}
      aria-label={label}
      title={expanded ? undefined : label}
      onClick={(event) => onNavigate(target, event.ctrlKey || event.metaKey)}
      onAuxClick={(event) => event.button === 1 && onNavigate(target, true)}
    >
      {icon}
      <span className="label">{label}</span>
    </button>
  );

  return (
    <nav className="sidebar glass" id="sidebar" aria-label="Main">
      <button
        type="button"
        role="switch"
        className="entry mode"
        aria-checked={music}
        aria-label="ChompyMusic"
        title={expanded ? undefined : "ChompyMusic"}
        onClick={() => props.onMode(music ? "video" : "music")}
      >
        <Icon name="music" />
        <span className="label">ChompyMusic</span>
        <span className="switch" aria-hidden="true" />
      </button>
      {MAIN[mode].map(({ page: target, label, icon, includes }) => (
        <div key={label}>
          {entry(
            target,
            label,
            <span className="mark" data-mark={target.name === "together" ? session : null}>
              <Icon name={icon} />
            </span>,
            page.name === target.name || page.name === includes,
          )}
        </div>
      ))}
      {music && expanded && (
        <div className="segments" role="group" aria-label="List below">
          <button
            type="button"
            aria-pressed={list === "playlists"}
            onClick={() => setList("playlists")}
          >
            Playlists
          </button>
          <button
            type="button"
            aria-pressed={list === "channels"}
            onClick={() => setList("channels")}
          >
            Channels
          </button>
        </div>
      )}
      {music && list === "playlists" ? (
        <ul className="subscribed" aria-label="Your playlists">
          {playlists.map((playlist) => (
            <li key={playlist.id}>
              {entry(
                { name: "playlist", playlist },
                playlist.name,
                <Cover song={{ id: playlist.cover ?? "", cover: playlist.picture }} size={120} />,
                page.name === "playlist" && page.playlist.id === playlist.id,
              )}
            </li>
          ))}
        </ul>
      ) : (
        <ul className="subscribed" aria-label="Your channels">
          {channels.map((channel) => (
            <li key={channel.id}>
              {entry(
                { name: "channel", channel },
                channel.name,
                <Avatar channel={channel} />,
                page.name === "channel" && page.channel.id === channel.id,
              )}
            </li>
          ))}
        </ul>
      )}
      {entry(
        { name: "profile" },
        profile.name.trim() || "Profile",
        <ProfilePicture profile={profile} />,
        page.name === "profile",
      )}
      {entry(
        { name: "settings" },
        "Settings",
        <Icon name="settings" />,
        page.name === "settings" || page.name === "legal",
      )}
    </nav>
  );
}
