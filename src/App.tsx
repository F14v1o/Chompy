import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type FormEvent } from "react";
import {
  canBlur,
  checkTools,
  listChannels,
  loadAvatars,
  rememberSearch,
  searchVideos,
  videoId,
  type Channel,
  type Playlist,
  type ToolReport,
  type Video,
} from "./api";
import { ChannelList, ChannelPage } from "./Channels";
import { DownloadPage } from "./Downloads";
import Feed from "./Feed";
import Icon from "./Icons";
import Legal from "./Legal";
import { PlaylistList, PlaylistPage } from "./Playlists";
import ProfilePage from "./Profile";
import Recommended from "./Recommended";
import { SaveDialog } from "./Save";
import { useMediaQuery, useProfile, useStored, type Accent, type Theme } from "./settings";
import SettingsPage from "./SettingsPage";
import Setup from "./Setup";
import Sidebar from "./Sidebar";
import Videos from "./Videos";
import Watch, { type WatchTarget } from "./Watch";
import WindowControls from "./WindowControls";

export type Page =
  | {
      name:
        | "home"
        | "search"
        | "playlists"
        | "channels"
        | "downloads"
        | "profile"
        | "settings"
        | "legal";
    }
  | { name: "playlist"; playlist: Playlist }
  | { name: "channel"; channel: Channel };

type SearchState =
  { state: "searching" } | { state: "done"; videos: Video[] } | { state: "error"; message: string };

const looksLikeLink = (text: string) => /^(https?:\/\/\S+|[\w.-]+\.[a-z]{2,}\/\S+)$/i.test(text);

export default function App() {
  const [page, setPage] = useState<Page>({ name: "home" });
  /** Counts page changes, so reopening a page starts it afresh. */
  const [visit, setVisit] = useState(0);
  const [query, setQuery] = useState("");
  const [search, setSearch] = useState<SearchState>({ state: "searching" });
  const [watching, setWatching] = useState<{ target: WatchTarget; queue: Video[] } | null>(null);
  /** The video keeps playing in a corner while the pages are in use. */
  const [mini, setMini] = useState(false);
  const [saving, setSaving] = useState<Video | null>(null);
  const [libraryVersion, setLibraryVersion] = useState(0);
  const [report, setReport] = useState<ToolReport | null>(null);
  const [channels, setChannels] = useState<Channel[] | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [theme, setTheme] = useStored<Theme>("theme", "system");
  const [profile, setProfile] = useProfile();
  const [accent, setAccent] = useStored<Accent>("accent", "blue");
  const [recommendations, setRecommendations] = useStored<"on" | "off">("recommendations", "off");
  /** Home always starts with the subscriptions. */
  const [recommended, setRecommended] = useState(false);

  // Wide windows make room for the sidebar. In narrow ones it covers the page.
  const narrow = useMediaQuery("(max-width: 860px)");
  const [sidebar, setSidebar] = useStored<"open" | "closed">("sidebar", "open");
  const [drawer, setDrawer] = useState(false);
  const expanded = narrow ? drawer : sidebar === "open";

  const latestSearch = useRef(0);
  const scrollPosition = useRef(0);

  const refreshTools = () => void checkTools().then(setReport);
  const refreshChannels = useCallback(
    () => void listChannels().then(setChannels, (error) => setFailure(String(error))),
    [],
  );
  useEffect(() => {
    void canBlur().then((blur) => (document.documentElement.dataset.blur = blur ? "on" : "off"));
    refreshTools();
    refreshChannels();
  }, [refreshChannels]);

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

  // The page stays in place while a video plays, but hiding it loses the scroll position.
  const pageHidden = watching !== null && !mini;
  useLayoutEffect(() => {
    if (!pageHidden) window.scrollTo(0, scrollPosition.current);
  }, [pageHidden]);

  function navigate(target: Page) {
    latestSearch.current++;
    scrollPosition.current = 0;
    window.scrollTo(0, 0);
    if (target.name !== "search") setQuery("");
    setDrawer(false);
    setVisit((visit) => visit + 1);
    setPage(target);
  }

  function watch(target: WatchTarget, queue: Video[] = []) {
    if (!pageHidden) scrollPosition.current = window.scrollY;
    setMini(false);
    setWatching({ target, queue });
  }

  function leaveVideo(keepPlaying: boolean) {
    // The video may have been put into a playlist.
    setLibraryVersion((version) => version + 1);
    setMini(keepPlaying);
    if (!keepPlaying) setWatching(null);
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    const text = query.trim();
    if (!text) return;
    navigate({ name: "search" });
    setSearch({ state: "searching" });
    // A slow earlier search must not overwrite a newer one.
    const current = ++latestSearch.current;
    try {
      if (looksLikeLink(text)) {
        const id = await videoId(text);
        if (current !== latestSearch.current) return;
        navigate({ name: "home" });
        watch({ id });
        return;
      }
      if (recommendations === "on") rememberSearch(text).catch(console.warn);
      const videos = await searchVideos(text);
      if (current === latestSearch.current) setSearch({ state: "done", videos });
    } catch (error) {
      if (current === latestSearch.current) setSearch({ state: "error", message: String(error) });
    }
  }

  // Wait for the channels, so the empty start page does not flash before the feed.
  if (!channels) {
    return (
      <>
        <header className="topbar" data-tauri-drag-region="deep">
          <WindowControls />
        </header>
        {failure && <p className="error page">{failure}</p>}
      </>
    );
  }

  const isSubscribed = (id: string) => channels.some((channel) => channel.id === id);

  const homeHeading =
    recommendations === "on" ? (
      <div className="segments" role="group" aria-label="Videos on Home">
        <button type="button" aria-pressed={!recommended} onClick={() => setRecommended(false)}>
          Subscriptions
        </button>
        <button type="button" aria-pressed={recommended} onClick={() => setRecommended(true)}>
          Recommended
        </button>
      </div>
    ) : (
      <h1>Home</h1>
    );

  const content = () => {
    switch (page.name) {
      case "home":
        if (recommendations === "on" && recommended) {
          return <Recommended heading={homeHeading} onOpen={watch} onSave={setSaving} />;
        }
        return channels.length > 0 ? (
          <Feed channels={channels} heading={homeHeading} onOpen={watch} onSave={setSaving} />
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
                <p className="muted">No videos found.</p>
              )}
            </div>
            {search.state === "done" && (
              <Videos layout="rows" videos={search.videos} onOpen={watch} onSave={setSaving} />
            )}
          </section>
        );
      case "playlists":
        return <PlaylistList onOpen={(playlist) => navigate({ name: "playlist", playlist })} />;
      case "playlist":
        return (
          <PlaylistPage
            playlist={page.playlist}
            version={libraryVersion}
            onOpen={watch}
            onSave={setSaving}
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
            channel={channels.find((known) => known.id === page.channel.id) ?? page.channel}
            subscribed={isSubscribed(page.channel.id)}
            onChanged={refreshChannels}
            onOpen={watch}
            onSave={setSaving}
          />
        );
      case "downloads":
        return <DownloadPage onOpen={watch} onSave={setSaving} />;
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
            onImported={refreshChannels}
            onLegal={() => navigate({ name: "legal" })}
          />
        );
      case "legal":
        return <Legal onBack={() => navigate({ name: "settings" })} />;
    }
  };

  const position = watching?.queue.findIndex((video) => video.id === watching.target.id) ?? -1;
  const neighbour = (offset: number) => {
    const video = position < 0 ? undefined : watching?.queue[position + offset];
    return video && (() => watch(video, watching!.queue));
  };

  return (
    <>
      {watching && (
        <Watch
          key={watching.target.file ?? watching.target.id}
          target={watching.target}
          remember={recommendations === "on"}
          isSubscribed={isSubscribed}
          onChannelsChanged={refreshChannels}
          mini={mini}
          covered={saving !== null}
          onMini={() => leaveVideo(true)}
          onExpand={() => watch(watching.target, watching.queue)}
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
        data-sidebar={expanded ? "open" : "closed"}
        data-mini={mini && watching !== null}
        hidden={pageHidden}
      >
        <header className="topbar glass" data-tauri-drag-region="deep">
          <div className="brand">
            <button
              type="button"
              className="round"
              aria-label={expanded ? "Collapse sidebar" : "Expand sidebar"}
              aria-expanded={expanded}
              aria-controls="sidebar"
              onClick={() =>
                narrow ? setDrawer(!drawer) : setSidebar(sidebar === "open" ? "closed" : "open")
              }
            >
              <Icon name="menu" />
            </button>
            <button type="button" className="home" onClick={() => navigate({ name: "home" })}>
              <span className="logo" aria-hidden="true" />
              Chompy
            </button>
          </div>
          <form className="search" onSubmit={submit} role="search">
            <input
              type="text"
              aria-label="Search or paste a link"
              placeholder="Search or paste a link"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              autoFocus
              autoComplete="off"
              spellCheck={false}
            />
            {query && (
              <button
                type="button"
                className="round"
                aria-label="Clear"
                onClick={() => setQuery("")}
              >
                <Icon name="close" />
              </button>
            )}
            <button
              type="submit"
              className="submit"
              title="Search"
              aria-label="Search"
              disabled={!query.trim() || !report?.ready}
            >
              <Icon name="search" />
            </button>
          </form>
          <WindowControls />
        </header>

        {narrow && drawer && <div className="backdrop" onClick={() => setDrawer(false)} />}
        <Sidebar
          page={page}
          channels={channels}
          profile={profile}
          expanded={expanded}
          onNavigate={navigate}
        />

        <main className="page">
          {report && !report.ready && <Setup report={report} onCheck={refreshTools} />}
          <div key={visit}>{content()}</div>
        </main>
      </div>
      {saving && (
        <SaveDialog
          video={saving}
          onClose={() => {
            setSaving(null);
            setLibraryVersion((version) => version + 1);
          }}
        />
      )}
    </>
  );
}
