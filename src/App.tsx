import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Activity,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type FormEvent,
} from "react";
import {
  canBlur,
  checkTools,
  listChannels,
  listPlaylists,
  loadAvatars,
  preparePrograms,
  rememberSearch,
  searchSongs,
  searchVideos,
  shareVideo,
  similarSongs,
  videoId,
  type Channel,
  type Media,
  type Mode,
  type Playlist,
  type ToolReport,
  type Video,
} from "./api";
import { ChannelList, ChannelPage } from "./Channels";
import { DownloadPage } from "./Downloads";
import Feed from "./Feed";
import Icon from "./Icons";
import Legal from "./Legal";
import MusicHome from "./MusicHome";
import MusicPlayer from "./MusicPlayer";
import { targetKey, type Target } from "./player";
import { PlaylistList, PlaylistPage } from "./Playlists";
import ProfilePage from "./Profile";
import Recommended from "./Recommended";
import { SaveDialog } from "./Save";
import { useMediaQuery, useProfile, useStored, type Accent, type Theme } from "./settings";
import SettingsPage from "./SettingsPage";
import Setup from "./Setup";
import Sidebar from "./Sidebar";
import { Songs, songKey } from "./Songs";
import TitleBar from "./Tabs";
import { SessionBar, SessionPage, useSession } from "./Together";
import { UpdateNotice, useNewVersion } from "./Updates";
import Videos from "./Videos";
import Watch from "./Watch";
import WindowControls from "./WindowControls";

export type Page =
  | {
      name:
        | "home"
        | "search"
        | "playlists"
        | "channels"
        | "downloads"
        | "together"
        | "profile"
        | "settings"
        | "legal";
    }
  | { name: "playlist"; playlist: Playlist }
  | { name: "channel"; channel: Channel };

type SearchState =
  { state: "searching" } | { state: "done"; videos: Video[] } | { state: "error"; message: string };

type Tab = {
  id: number;
  /** Whether it belongs to Chompy or ChompyMusic. */
  mode: Mode;
  page: Page;
  /** Counts page changes, so reopening a page starts it afresh. */
  visit: number;
  query: string;
  /** What the shown results were searched with. */
  searched: string;
  search: SearchState;
  /** Whether Home shows suggestions. It always starts with the subscriptions. */
  recommended: boolean;
};

/** One thing plays at a time, whichever tab it was opened in. */
type Playing = {
  mode: Mode;
  target: Target;
  queue: Target[];
  /** How many songs of the queue were chosen. Similar ones follow them. */
  chosen: number;
  tab: number;
  /** Only for videos: it was sent to the corner by hand. */
  mini: boolean;
};

let lastTab = 0;
const newTab = (mode: Mode, page: Page = { name: "home" }): Tab => ({
  id: ++lastTab,
  mode,
  page,
  visit: 0,
  query: "",
  searched: "",
  search: { state: "searching" },
  recommended: false,
});

const looksLikeLink = (text: string) => /^(https?:\/\/\S+|[\w.-]+\.[a-z]{2,}\/\S+)$/i.test(text);

/** Whether a video is the one of the session, wherever it was opened. */
const isShared = (target: Target, media: Media) =>
  target.shared === media.key ||
  (media.id ? target.id === media.id : !target.shared && target.title === media.title);

function titleOf({ mode, page, searched }: Tab): string {
  switch (page.name) {
    case "search":
      return searched || "Search";
    case "playlist":
      return page.playlist.name;
    case "channel":
      return page.channel.name;
    case "together":
      return mode === "music" ? "Listen together" : "Watch together";
    default:
      return page.name[0].toUpperCase() + page.name.slice(1);
  }
}

export default function App() {
  const [storedMode, setStoredMode] = useStored<Mode>("mode", "video");
  const [tabs, setTabs] = useState<Tab[]>(() => [newTab(storedMode)]);
  const [active, setActive] = useState(() => tabs[0].id);
  const tab = tabs.find((tab) => tab.id === active) ?? tabs[0];
  const { mode, page } = tab;
  useEffect(() => setStoredMode(mode), [mode, setStoredMode]);
  const change = useCallback((id: number, changes: Partial<Tab>) => {
    setTabs((tabs) => tabs.map((tab) => (tab.id === id ? { ...tab, ...changes } : tab)));
  }, []);

  const [playing, setPlaying] = useState<Playing | null>(null);
  const [saving, setSaving] = useState<{ video: Video; mode: Mode } | null>(null);
  const [libraryVersion, setLibraryVersion] = useState(0);
  const libraryChanged = useCallback(() => setLibraryVersion((version) => version + 1), []);
  const [report, setReport] = useState<ToolReport | null>(null);
  const [channels, setChannels] = useState<Channel[] | null>(null);
  const [musicPlaylists, setMusicPlaylists] = useState<Playlist[]>([]);
  /** Whether the app may still be fetching yt-dlp, and why that failed. */
  const [preparing, setPreparing] = useState(true);
  const [preparation, setPreparation] = useState<string | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [theme, setTheme] = useStored<Theme>("theme", "system");
  const [profile, setProfile] = useProfile();
  const [accent, setAccent] = useStored<Accent>("accent", "blue");
  const [recommendations, setRecommendations] = useStored<"on" | "off">("recommendations", "off");
  const [similar, setSimilar] = useStored<"on" | "off">("similar-songs", "on");
  const [overlay, setOverlay] = useStored<"on" | "off">("overlay", "off");
  const [background, setBackground] = useStored<"on" | "off">("overlay-background", "off");
  const [queueOpen, setQueueOpen] = useState(false);
  /** Whether the current song fills the window. Only the layout for music does that. */
  const [large, setLarge] = useState(false);

  // Wide windows make room for the sidebar. In narrow ones it covers the page.
  const narrow = useMediaQuery("(max-width: 860px)");
  const [sidebar, setSidebar] = useStored<"open" | "closed">("sidebar", "open");
  const [drawer, setDrawer] = useState(false);
  const expanded = narrow ? drawer : sidebar === "open";

  const [updates, setUpdates] = useStored<"on" | "off">("updates", "on");
  const newVersion = useNewVersion(updates === "on");

  const session = useSession();
  const { room } = session;
  const inSession = session.state === "open";
  const leads = inSession && session.you === room.leader;
  const [notice, setNotice] = useState<string | null>(null);
  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), 5000);
    return () => clearTimeout(timer);
  }, [notice]);

  /** The latest search of each tab. */
  const searches = useRef(new Map<number, number>());
  const scrollPositions = useRef(new Map<number, number>());

  const refreshTools = () => void checkTools().then(setReport);
  const refreshChannels = useCallback(
    () => void listChannels().then(setChannels, (error) => setFailure(String(error))),
    [],
  );
  useEffect(() => {
    void canBlur().then((blur) => (document.documentElement.dataset.blur = blur ? "on" : "off"));
    refreshTools();
    refreshChannels();
    preparePrograms()
      .then((changed) => changed && refreshTools())
      .catch((error) => setPreparation(String(error)))
      .finally(() => setPreparing(false));
  }, [refreshChannels]);
  useEffect(() => {
    void listPlaylists(true).then(setMusicPlaylists, console.warn);
  }, [libraryVersion]);

  // Pictures are decoration, so a failure only means that letters stay in their place.
  const channelIds = channels?.map((channel) => channel.id).join();
  useEffect(() => {
    if (channelIds) loadAvatars().catch(console.warn);
  }, [channelIds]);
  useEffect(() => {
    // Pictures arrive in quick succession, so this collects some before it updates.
    let timer: number | undefined;
    const listener = listen("avatar-found", () => {
      timer ??= window.setTimeout(() => {
        timer = undefined;
        refreshChannels();
      }, 500);
    });
    return () => {
      clearTimeout(timer);
      void listener.then((unlisten) => unlisten());
    };
  }, [refreshChannels]);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.dataset.accent = accent;
  }, [theme, accent]);

  useEffect(() => {
    if (!drawer) return;
    const onKey = (event: KeyboardEvent) => event.key === "Escape" && setDrawer(false);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [drawer]);

  const video = playing?.mode === "video" ? playing : null;
  const song = playing?.mode === "music" ? playing : null;
  /** The video keeps playing in a corner while pages or other tabs are in use. */
  const mini = video !== null && (video.mini || video.tab !== tab.id);
  // The page stays in place behind a video or the large view of a song, but hiding it
  // loses the scroll position.
  const watching = video !== null && !mini;
  const listening = large && song !== null && mode === "music";
  const pageHidden = watching || listening;
  useLayoutEffect(() => {
    if (!pageHidden) window.scrollTo(0, scrollPositions.current.get(tab.id) ?? 0);
  }, [pageHidden, tab.id]);
  // The next song after a break starts in the bar again.
  const hasSong = song !== null;
  useEffect(() => {
    if (!hasSong) setLarge(false);
  }, [hasSong]);

  // Follows what the leader shows. Leading starts with what is already playing.
  const shared = room.media;
  const wasLeading = useRef(false);
  const lastShared = useRef<string | null>(null);
  useEffect(() => {
    const tookOver = leads && !wasLeading.current;
    wasLeading.current = leads;
    const before = lastShared.current;
    lastShared.current = shared?.key ?? null;
    if (!inSession) return;
    if (shared && (tookOver || (!leads && shared.key !== before))) {
      showShared(shared);
    } else if (!shared && before && !leads) {
      setPlaying(null);
    } else if (!shared && tookOver && playing) {
      share(playing.target, playing.mode);
    }
    // Only changes of the session matter here.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [inSession, leads, shared?.key]);

  function keepScrollPosition() {
    if (!pageHidden) scrollPositions.current.set(tab.id, window.scrollY);
  }

  function select(id: number) {
    setLarge(false);
    if (id === tab.id) return;
    keepScrollPosition();
    setDrawer(false);
    setActive(id);
  }

  function openTab(mode: Mode, page?: Page) {
    const opened = newTab(mode, page);
    keepScrollPosition();
    setLarge(false);
    setDrawer(false);
    setTabs((tabs) => [...tabs, opened]);
    setActive(opened.id);
    return opened.id;
  }

  /** The tab of a half of the app that was used last. */
  const lastUsed = useRef<Partial<Record<Mode, number>>>({});
  useEffect(() => void (lastUsed.current[mode] = tab.id), [mode, tab.id]);

  function switchMode(wanted: Mode): number {
    if (wanted === mode) return tab.id;
    const known = tabs.filter((tab) => tab.mode === wanted);
    const last = known.find((tab) => tab.id === lastUsed.current[wanted]) ?? known[0];
    if (!last) return openTab(wanted);
    select(last.id);
    return last.id;
  }

  function closeTab(id: number) {
    const index = tabs.findIndex((tab) => tab.id === id);
    if (tabs.length === 1) return navigate({ name: "home" });
    if (id === tab.id) {
      setLarge(false);
      // Stays among tabs of the same kind where possible.
      const others = tabs.filter((other) => other.id !== id);
      const alike = others.filter((other) => other.mode === tab.mode);
      const near = (alike.length > 0 ? alike : others).sort(
        (a, b) => Math.abs(tabs.indexOf(a) - index) - Math.abs(tabs.indexOf(b) - index),
      );
      setActive(near[0].id);
    }
    setTabs((tabs) => tabs.filter((tab) => tab.id !== id));
    scrollPositions.current.delete(id);
    searches.current.delete(id);
    // A video goes with its tab. Songs have the bar below every tab.
    if (video?.tab === id) stopPlaying();
  }

  function navigate(target: Page, inNewTab = false) {
    if (inNewTab) return void openTab(mode, target);
    searches.current.set(tab.id, (searches.current.get(tab.id) ?? 0) + 1);
    scrollPositions.current.set(tab.id, 0);
    window.scrollTo(0, 0);
    setDrawer(false);
    setLarge(false);
    change(tab.id, {
      page: target,
      visit: tab.visit + 1,
      ...(target.name !== "search" && { query: "" }),
    });
  }

  function showLarge(wanted: boolean) {
    if (wanted) {
      keepScrollPosition();
      switchMode("music");
      setDrawer(false);
    }
    setLarge(wanted);
  }

  function share(target: Target | null, mode: Mode) {
    const media = target && {
      id: target.id,
      title: target.title ?? "",
      channel: target.channel ?? null,
      channelId: target.channelId ?? null,
      live: target.live ?? false,
      music: mode === "music",
      cover: target.cover ?? null,
    };
    shareVideo(media, target?.file).catch(console.warn);
  }

  /** Whether this computer may choose what plays. Explains it otherwise. */
  function mayChoose() {
    if (!inSession || leads) return true;
    setNotice("Only the leader chooses what plays. You can ask to lead on the page for sessions.");
    return false;
  }

  function watch(target: Target, queue: Target[] = []) {
    if (!mayChoose()) return;
    if (leads) share(target, "video");
    show(target, queue);
  }

  /** Without a queue, similar songs follow. */
  function listenTo(target: Target, queue: Target[] = []) {
    if (!mayChoose()) return;
    if (leads) share(target, "music");
    // The player goes by the key, so choosing the same song again would do nothing.
    if (song && targetKey(song.target) === targetKey(target)) {
      if (queue.length > 0) setPlaying({ ...song, queue, chosen: queue.length });
      return;
    }
    setPlaying({
      mode: "music",
      target,
      queue: queue.length > 0 ? queue : [target],
      chosen: Math.max(1, queue.length),
      tab: tab.id,
      mini: false,
    });
  }

  /** Opens what everyone in the session is watching or listening to. */
  const showShared = (media: Media) => {
    const mode = media.music ? "music" : "video";
    const target: Target = { ...media, shared: media.key };
    setPlaying((playing) =>
      playing && playing.mode === mode && isShared(playing.target, media)
        ? { ...playing, mini: false }
        : { mode, target, queue: [target], chosen: 1, tab: tab.id, mini: false },
    );
    if (!media.music) keepScrollPosition();
  };

  function show(target: Target, queue: Target[]) {
    keepScrollPosition();
    setPlaying({ mode: "video", target, queue, chosen: queue.length, tab: tab.id, mini: false });
  }

  function stopPlaying() {
    setPlaying(null);
    if (leads) share(null, "video");
  }

  function leaveVideo(keepPlaying: boolean) {
    // The video may have been put into a playlist.
    libraryChanged();
    if (keepPlaying) setPlaying((playing) => playing && { ...playing, mini: true });
    else stopPlaying();
  }

  // Before the queue ends, songs like its last one are added.
  const queue = song?.queue ?? [];
  const songPosition = song ? queue.findIndex((s) => songKey(s) === songKey(song.target)) : -1;
  const lastSong = queue.at(-1);
  const wantsSimilar =
    similar === "on" && (!inSession || leads) && songPosition === queue.length - 1;
  const similarTo = wantsSimilar && lastSong?.id ? lastSong.id : null;
  useEffect(() => {
    if (!similarTo) return;
    let current = true;
    similarSongs(similarTo)
      .then((found) => {
        if (!current) return;
        setPlaying((playing) => {
          if (playing?.mode !== "music" || playing.queue.at(-1)?.id !== similarTo) return playing;
          const known = new Set(playing.queue.map((song) => song.id));
          const added = found.filter((song) => !known.has(song.id));
          return { ...playing, queue: [...playing.queue, ...added] };
        });
      })
      .catch(console.warn);
    return () => void (current = false);
  }, [similarTo]);

  function changeSimilar(on: boolean) {
    setSimilar(on ? "on" : "off");
    if (on) return;
    // Takes back what was added, but not what has already played.
    const kept = (playing: Playing) => Math.max(playing.chosen, songPosition + 1);
    setPlaying((playing) =>
      playing?.mode === "music"
        ? { ...playing, queue: playing.queue.slice(0, kept(playing)) }
        : playing,
    );
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    const text = tab.query.trim();
    if (text) await search(text);
  }

  async function search(text: string) {
    const { id } = tab;
    const music = mode === "music";
    navigate({ name: "search" });
    change(id, { query: text, searched: text, search: { state: "searching" } });
    // A slow earlier search must not overwrite a newer one.
    const number = (searches.current.get(id) ?? 0) + 1;
    searches.current.set(id, number);
    const isCurrent = () => searches.current.get(id) === number;
    try {
      if (looksLikeLink(text)) {
        const video = await videoId(text);
        if (!isCurrent()) return;
        change(id, { page: { name: "home" }, query: "" });
        if (music) listenTo({ id: video });
        else watch({ id: video });
        return;
      }
      if (recommendations === "on") rememberSearch(text, music).catch(console.warn);
      const videos = await (music ? searchSongs(text) : searchVideos(text));
      if (isCurrent()) change(id, { search: { state: "done", videos } });
    } catch (error) {
      if (isCurrent()) change(id, { search: { state: "error", message: String(error) } });
    }
  }

  // Shortcuts for tabs, as in a browser.
  const onTabKey = useRef<(event: KeyboardEvent) => void>(undefined);
  useEffect(() => {
    onTabKey.current = (event) => {
      if (!event.ctrlKey || event.altKey || event.metaKey) return;
      const step = event.shiftKey ? -1 : 1;
      const ordered = [...tabs].sort((a, b) => Number(a.mode === "music") - Number(b.mode === "music"));
      const index = ordered.findIndex((other) => other.id === tab.id);
      const actions: Record<string, () => void> = {
        t: () => openTab(mode),
        w: () => closeTab(tab.id),
        Tab: () => select(ordered[(index + step + ordered.length) % ordered.length].id),
      };
      const action = actions[event.key];
      if (!action || saving) return;
      event.preventDefault();
      action();
    };
  });
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => onTabKey.current?.(event);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // Wait for the channels, so the empty start page does not flash before the feed.
  if (!channels) {
    return (
      <>
        <header className="titlebar" data-tauri-drag-region="deep">
          <WindowControls />
        </header>
        {failure && <p className="error page">{failure}</p>}
      </>
    );
  }

  const isSubscribed = (id: string) => channels.some((channel) => channel.id === id);

  const content = (tab: Tab) => {
    const { page, search, recommended } = tab;
    const music = tab.mode === "music";
    const open = music ? listenTo : watch;
    const save = (video: Video) => setSaving({ video, mode: tab.mode });

    const homeHeading =
      recommendations === "on" ? (
        <div className="segments" role="group" aria-label="Videos on Home">
          <button
            type="button"
            aria-pressed={!recommended}
            onClick={() => change(tab.id, { recommended: false })}
          >
            Subscriptions
          </button>
          <button
            type="button"
            aria-pressed={recommended}
            onClick={() => change(tab.id, { recommended: true })}
          >
            Recommended
          </button>
        </div>
      ) : (
        <h1>Home</h1>
      );

    switch (page.name) {
      case "home":
        if (music) {
          return (
            <MusicHome
              recommendations={recommendations === "on"}
              onRecommendations={() => setRecommendations("on")}
              channels={channels.length}
              version={libraryVersion}
              onOpen={listenTo}
              onSave={save}
              onNavigate={navigate}
            />
          );
        }
        if (recommendations === "on" && recommended) {
          return <Recommended heading={homeHeading} onOpen={watch} onSave={save} />;
        }
        return channels.length > 0 ? (
          <Feed channels={channels} heading={homeHeading} onOpen={watch} onSave={save} />
        ) : (
          <section className="welcome">
            {recommendations === "on" && homeHeading}
            <span className="logo" aria-hidden="true" />
            <h1>Your videos, nothing else</h1>
            <p className="muted">
              Search for a video and subscribe to its channel, or bring your subscriptions with you.
            </p>
            <button type="button" onClick={() => navigate({ name: "settings" })}>
              Import subscriptions
            </button>
          </section>
        );
      case "search":
        return (
          <section className="narrow">
            <div aria-live="polite">
              {search.state === "searching" && <p className="muted">Searching…</p>}
              {search.state === "error" && <p className="error">{search.message}</p>}
              {search.state === "done" && search.videos.length === 0 && (
                <p className="muted">No {music ? "songs" : "videos"} found.</p>
              )}
            </div>
            {search.state === "done" &&
              (music ? (
                <Songs
                  layout="rows"
                  videos={search.videos}
                  onOpen={(song) => listenTo(song)}
                  onSave={save}
                />
              ) : (
                <Videos layout="rows" videos={search.videos} onOpen={watch} onSave={save} />
              ))}
          </section>
        );
      case "playlists":
        return (
          <PlaylistList
            music={music}
            onOpen={(playlist) => navigate({ name: "playlist", playlist })}
            onChanged={libraryChanged}
          />
        );
      case "playlist":
        return (
          <PlaylistPage
            playlist={page.playlist}
            version={libraryVersion}
            onOpen={open}
            onSave={save}
            onChanged={libraryChanged}
            onLeave={() => navigate({ name: "playlists" })}
          />
        );
      case "channels":
        return (
          <ChannelList
            channels={channels}
            onChanged={refreshChannels}
            onOpen={(channel) => navigate({ name: "channel", channel })}
            onImport={() => navigate({ name: "settings" })}
          />
        );
      case "channel":
        return (
          <ChannelPage
            music={music}
            channel={channels.find((known) => known.id === page.channel.id) ?? page.channel}
            subscribed={isSubscribed(page.channel.id)}
            onChanged={refreshChannels}
            onOpen={open}
            onSave={save}
          />
        );
      case "downloads":
        return <DownloadPage music={music} onOpen={open} onSave={save} />;
      case "together":
        return (
          <SessionPage
            session={session}
            profile={profile}
            music={music}
            onProfile={() => navigate({ name: "profile" })}
            onWatch={showShared}
          />
        );
      case "profile":
        return <ProfilePage profile={profile} onChange={setProfile} />;
      case "settings":
        return (
          <SettingsPage
            theme={theme}
            onTheme={setTheme}
            accent={accent}
            onAccent={setAccent}
            recommendations={recommendations === "on"}
            onRecommendations={(on) => setRecommendations(on ? "on" : "off")}
            overlay={overlay === "on"}
            onOverlay={(on) => setOverlay(on ? "on" : "off")}
            overlayInBackground={background === "on"}
            onOverlayInBackground={(on) => setBackground(on ? "on" : "off")}
            similar={similar === "on"}
            onSimilar={changeSimilar}
            updates={updates === "on"}
            onUpdates={(on) => setUpdates(on ? "on" : "off")}
            onImported={() => {
              refreshChannels();
              libraryChanged();
            }}
            onLegal={() => navigate({ name: "legal" })}
          />
        );
      case "legal":
        return <Legal onBack={() => navigate({ name: "settings" })} />;
    }
  };

  const position =
    video?.queue.findIndex((other) => songKey(other) === songKey(video.target)) ?? -1;
  const neighbour = (offset: number) => {
    const next = position < 0 ? undefined : video?.queue[position + offset];
    return next && (() => watch(next, video!.queue));
  };
  const nextSong = (offset: number) => {
    const next = songPosition < 0 ? undefined : queue[songPosition + offset];
    return next && (() => jump(next));
  };
  /** Another song of the queue. The tab it was started in stays the same. */
  function jump(target: Target) {
    if (!mayChoose()) return;
    if (leads) share(target, "music");
    setPlaying((playing) => playing && { ...playing, target });
  }
  const isLocked = (target: Target) =>
    inSession && !leads && room.media !== null && isShared(target, room.media);

  const toggleSidebar = () =>
    narrow ? setDrawer(!drawer) : setSidebar(sidebar === "open" ? "closed" : "open");

  return (
    <>
      <TitleBar
        tabs={tabs.map((tab) => ({
          id: tab.id,
          mode: tab.mode,
          title: (video?.tab === tab.id && !video.mini && video.target.title) || titleOf(tab),
          playing: playing?.tab === tab.id,
        }))}
        active={tab.id}
        onSelect={select}
        onClose={closeTab}
        onNew={() => openTab(mode)}
      >
        {listening ? (
          <button type="button" className="back" onClick={() => setLarge(false)}>
            <Icon name="back" /> Back
          </button>
        ) : watching ? (
          <>
            <button type="button" className="back" onClick={() => leaveVideo(false)}>
              <Icon name="back" /> Back
            </button>
            <button
              type="button"
              className="round"
              title="Mini player (I)"
              aria-label="Mini player"
              onClick={() => leaveVideo(true)}
            >
              <Icon name="mini" />
            </button>
          </>
        ) : (
          <>
            <button
              type="button"
              className="round"
              aria-label={expanded ? "Collapse sidebar" : "Expand sidebar"}
              aria-expanded={expanded}
              aria-controls="sidebar"
              onClick={toggleSidebar}
            >
              <Icon name="menu" />
            </button>
            <button type="button" className="home" onClick={() => navigate({ name: "home" })}>
              <span className="logo" aria-hidden="true" />
              <span className="name">
                Chompy{mode === "music" && <span className="accent">Music</span>}
              </span>
            </button>
          </>
        )}
      </TitleBar>

      {video && (
        <Watch
          key={targetKey(video.target)}
          target={video.target}
          remember={recommendations === "on"}
          isSubscribed={isSubscribed}
          onChannelsChanged={refreshChannels}
          mini={mini}
          covered={saving !== null}
          onMini={() => leaveVideo(true)}
          locked={isLocked(video.target)}
          together={inSession && <SessionBar session={session} />}
          onExpand={() => {
            keepScrollPosition();
            setPlaying({ ...video, mini: false });
            setDrawer(false);
            setActive(video.tab);
          }}
          onOpenChannel={(channel) => {
            leaveVideo(true);
            navigate({ name: "channel", channel });
          }}
          onPrevious={neighbour(-1)}
          onNext={neighbour(1)}
          onBack={() => leaveVideo(false)}
        />
      )}
      <div
        className="shell"
        data-mode={mode}
        data-sidebar={expanded ? "open" : "closed"}
        data-mini={mini}
        data-song={song !== null}
        data-queue={song !== null && queueOpen}
        hidden={pageHidden}
      >
        <div className="searchbar">
          <form className="search glass" onSubmit={(event) => void submit(event)} role="search">
            <input
              key={tab.id}
              type="text"
              aria-label={mode === "music" ? "Search songs or paste a link" : "Search or paste a link"}
              placeholder={mode === "music" ? "Search songs and artists" : "Search or paste a link"}
              value={tab.query}
              onChange={(event) => change(tab.id, { query: event.target.value })}
              autoFocus
              autoComplete="off"
              spellCheck={false}
            />
            {tab.query && (
              <button
                type="button"
                className="round"
                aria-label="Clear"
                onClick={() => change(tab.id, { query: "" })}
              >
                <Icon name="close" />
              </button>
            )}
            <button
              type="submit"
              className="submit"
              title="Search"
              aria-label="Search"
              disabled={!tab.query.trim() || !report?.ready}
            >
              <Icon name="search" />
            </button>
          </form>
        </div>

        {narrow && drawer && <div className="backdrop" onClick={() => setDrawer(false)} />}
        <Sidebar
          page={page}
          mode={mode}
          onMode={switchMode}
          channels={channels}
          playlists={musicPlaylists}
          profile={profile}
          session={!inSession ? null : leads && room.requests.length > 0 ? "asking" : "active"}
          expanded={expanded}
          onNavigate={navigate}
        />

        <main className="page">
          <UpdateNotice found={newVersion} />
          {report && !report.ready && (
            <Setup
              report={report}
              preparing={preparing}
              error={preparation}
              onCheck={refreshTools}
            />
          )}
          {/* Hidden tabs keep their content, but do nothing in the background. */}
          {tabs.map((other) => (
            <Activity key={other.id} mode={other.id === tab.id ? "visible" : "hidden"}>
              <div key={other.visit}>{content(other)}</div>
            </Activity>
          ))}
        </main>
      </div>
      {song && (
        <MusicPlayer
          target={song.target}
          queue={queue}
          remember={recommendations === "on"}
          overlay={overlay === "on"}
          overlayInBackground={background === "on"}
          locked={isLocked(song.target)}
          together={inSession && <SessionBar session={session} />}
          similar={similar === "on"}
          onSimilar={changeSimilar}
          large={listening}
          onLarge={showLarge}
          queueOpen={queueOpen}
          onQueue={setQueueOpen}
          onPrevious={nextSong(-1)}
          onNext={nextSong(1)}
          onJump={jump}
          onArtist={(name) => {
            if (mode === "music") return void search(name);
            const opened = newTab("music", { name: "search" });
            keepScrollPosition();
            setTabs((tabs) => [...tabs, { ...opened, query: name, searched: name }]);
            setActive(opened.id);
            void searchSongs(name).then(
              (videos) => change(opened.id, { search: { state: "done", videos } }),
              (error) =>
                change(opened.id, { search: { state: "error", message: String(error) } }),
            );
          }}
          onSave={(video) => setSaving({ video, mode: "music" })}
          onOpen={() => {
            switchMode("music");
            setQueueOpen(true);
            const appWindow = getCurrentWindow();
            void appWindow
              .unminimize()
              .then(() => appWindow.show())
              .then(() => appWindow.setFocus())
              .catch(console.warn);
          }}
          onClose={stopPlaying}
        />
      )}
      {notice && (
        <p className="toast glass" role="status">
          {notice}
        </p>
      )}
      {saving && (
        <SaveDialog
          video={saving.video}
          mode={saving.mode}
          onClose={() => {
            setSaving(null);
            libraryChanged();
          }}
        />
      )}
    </>
  );
}
