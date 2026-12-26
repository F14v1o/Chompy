import { useEffect, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import Legal from "./Legal";

type Tool = { name: string; purpose: string; found: boolean; version: string | null };
type ToolReport = { tools: Tool[]; ready: boolean; installHint: string };

/** Entspricht `PlayerStatus` in src-tauri/src/player.rs */
type PlayerStatus =
  | { state: "idle" }
  | { state: "loading" }
  | { state: "playing"; title: string; height: number | null }
  | { state: "error"; message: string };

export default function App() {
  const [view, setView] = useState<"player" | "legal">("player");
  const [link, setLink] = useState("");
  const [status, setStatus] = useState<PlayerStatus>({ state: "idle" });
  const [report, setReport] = useState<ToolReport | null>(null);

  const checkTools = () => invoke<ToolReport>("check_tools").then(setReport);

  useEffect(() => {
    void checkTools();
    const unlisten = listen<PlayerStatus>("player-status", (event) => setStatus(event.payload));
    return () => void unlisten.then((stop) => stop());
  }, []);

  async function play(event: FormEvent) {
    event.preventDefault();
    try {
      await invoke("play", { link });
    } catch (error) {
      setStatus({ state: "error", message: String(error) });
    }
  }

  if (view === "legal") return <Legal onBack={() => setView("player")} />;

  const active = status.state === "loading" || status.state === "playing";

  return (
    <main>
      <h1>HaiRohr</h1>

      <form onSubmit={play}>
        <label htmlFor="link">Videolink</label>
        <div className="row">
          <input
            id="link"
            value={link}
            onChange={(event) => setLink(event.target.value)}
            autoFocus
            autoComplete="off"
            spellCheck={false}
          />
          <button type="submit" disabled={!link.trim() || !report?.ready}>
            Abspielen
          </button>
        </div>
      </form>

      <section className="status" aria-live="polite">
        {status.state === "loading" && <p>Video wird geladen …</p>}
        {status.state === "playing" && (
          <p>
            <strong>{status.title}</strong>
            {status.height && <span className="muted"> {status.height}p</span>}
          </p>
        )}
        {status.state === "error" && <p className="error">{status.message}</p>}
        {active && (
          <button type="button" className="quiet" onClick={() => void invoke("stop")}>
            Stoppen
          </button>
        )}
      </section>

      {report && !report.ready && (
        <section className="setup">
          <h2>Es fehlt noch etwas</h2>
          <ul>
            {report.tools.map((tool) => (
              <li key={tool.name}>
                <span>
                  {tool.name} <span className="muted">{tool.purpose}</span>
                </span>
                <span className={tool.found ? "muted" : "error"}>
                  {tool.found ? "vorhanden" : "fehlt"}
                </span>
              </li>
            ))}
          </ul>
          <p>Im Terminal ausführen:</p>
          <pre>{report.installHint}</pre>
          <button type="button" className="quiet" onClick={() => void checkTools()}>
            Erneut prüfen
          </button>
        </section>
      )}

      <footer>
        {report?.ready && (
          <span>{report.tools.map((tool) => `${tool.name} ${tool.version ?? ""}`.trim()).join(", ")}</span>
        )}
        <button type="button" className="link" onClick={() => setView("legal")}>
          Rechtliches
        </button>
      </footer>
    </main>
  );
}
