import { useEffect, useRef, useState, type FormEvent } from "react";
import { checkTools, searchVideos, videoId, type ToolReport, type Video } from "./api";
import Legal from "./Legal";
import Results from "./Results";
import { useStored, type Theme } from "./settings";
import Setup from "./Setup";
import Watch, { type WatchTarget } from "./Watch";

type SearchState =
  | { state: "empty" }
  | { state: "searching" }
  | { state: "done"; videos: Video[] }
  | { state: "error"; message: string };

const looksLikeLink = (text: string) => /^(https?:\/\/\S+|[\w.-]+\.[a-z]{2,}\/\S+)$/i.test(text);

export default function App() {
  const [query, setQuery] = useState("");
  const [search, setSearch] = useState<SearchState>({ state: "empty" });
  const [watching, setWatching] = useState<WatchTarget | null>(null);
  const [showLegal, setShowLegal] = useState(false);
  const [report, setReport] = useState<ToolReport | null>(null);
  const [theme, setTheme] = useStored<Theme>("theme", "system");
  const latestSearch = useRef(0);

  const refreshTools = () => void checkTools().then(setReport);
  useEffect(refreshTools, []);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    const text = query.trim();
    // A slow earlier search must not overwrite a newer one.
    const current = ++latestSearch.current;
    try {
      if (looksLikeLink(text)) {
        setWatching({ id: await videoId(text) });
        return;
      }
      setSearch({ state: "searching" });
      const videos = await searchVideos(text);
      if (current === latestSearch.current) setSearch({ state: "done", videos });
    } catch (error) {
      if (current === latestSearch.current) setSearch({ state: "error", message: String(error) });
    }
  }

  if (watching) {
    return <Watch key={watching.id} target={watching} onBack={() => setWatching(null)} />;
  }
  if (showLegal) return <Legal onBack={() => setShowLegal(false)} />;

  return (
    <main className={search.state === "empty" ? "start" : undefined}>
      <header>
        <span className="logo" aria-hidden="true" />
        <h1>HaiRohr</h1>
        <form onSubmit={submit} role="search">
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
          <button type="submit" disabled={!query.trim() || !report?.ready}>
            Search
          </button>
        </form>
      </header>

      {report && !report.ready && <Setup report={report} onCheck={refreshTools} />}

      <div aria-live="polite">
        {search.state === "searching" && <p className="muted">Searching…</p>}
        {search.state === "error" && <p className="error">{search.message}</p>}
      </div>
      {search.state === "done" && <Results videos={search.videos} onOpen={setWatching} />}

      <footer>
        <label>
          Appearance{" "}
          <select value={theme} onChange={(event) => setTheme(event.target.value as Theme)}>
            <option value="system">System</option>
            <option value="light">Light</option>
            <option value="dark">Dark</option>
          </select>
        </label>
        <button type="button" className="link" onClick={() => setShowLegal(true)}>
          Legal
        </button>
      </footer>
    </main>
  );
}
