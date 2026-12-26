import type { Channel, Profile } from "./api";
import type { Page } from "./App";
import { Avatar } from "./Channels";
import { ProfilePicture } from "./Profile";
import Icon, { type IconName } from "./Icons";

type Props = {
  page: Page;
  channels: Channel[];
  profile: Profile;
  /** Marks "Watch together", for example while a session is running. */
  session: "active" | "asking" | null;
  /** Otherwise only icons are shown. */
  expanded: boolean;
  onNavigate: (page: Page) => void;
};

const MAIN: { page: Page; label: string; icon: IconName; includes?: Page["name"] }[] = [
  { page: { name: "home" }, label: "Home", icon: "home" },
  { page: { name: "playlists" }, label: "Playlists", icon: "playlist", includes: "playlist" },
  { page: { name: "channels" }, label: "Channels", icon: "channels" },
  { page: { name: "downloads" }, label: "Downloads", icon: "download" },
  { page: { name: "together" }, label: "Watch together", icon: "together" },
];

export default function Sidebar({ page, channels, profile, session, expanded, onNavigate }: Props) {
  const entry = (target: Page, label: string, icon: React.ReactNode, current: boolean) => (
    <button
      type="button"
      className="entry"
      aria-current={current ? "page" : undefined}
      aria-label={label}
      title={expanded ? undefined : label}
      onClick={() => onNavigate(target)}
    >
      {icon}
      <span className="label">{label}</span>
    </button>
  );

  return (
    <nav className="sidebar glass" id="sidebar" aria-label="Main">
      {MAIN.map(({ page: target, label, icon, includes }) => (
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
