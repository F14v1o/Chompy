import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import type { ToolReport } from "./api";

type Props = {
  report: ToolReport;
  /** Whether the app is still fetching what it can fetch itself. */
  preparing: boolean;
  error: string | null;
  onCheck: () => void;
};

export default function Setup({ report, preparing, error, onCheck }: Props) {
  const [percent, setPercent] = useState(0);
  useEffect(() => {
    const listener = listen<number>("program-progress", ({ payload }) => setPercent(payload));
    return () => void listener.then((unlisten) => unlisten());
  }, []);

  const missing = report.tools.filter((tool) => !tool.found);
  if (preparing && missing.every((tool) => tool.name === "yt-dlp")) {
    return (
      <section className="setup card">
        <h2>Getting ready</h2>
        <p className="muted">
          Chompy is fetching yt-dlp, the program that finds the videos. From now on it stays up to
          date by itself.
        </p>
        <progress aria-label="Progress" max={100} value={percent} />
      </section>
    );
  }
  return (
    <section className="setup card">
      <h2>Something is missing</h2>
      {error && <p className="error">{error}</p>}
      <ul>
        {report.tools.map((tool) => (
          <li key={tool.name}>
            <span>
              {tool.name} <span className="muted">{tool.purpose}</span>
            </span>
            <span className={tool.found ? "muted" : "error"}>
              {tool.found ? "installed" : "missing"}
            </span>
          </li>
        ))}
      </ul>
      <p>Run this in a terminal:</p>
      <pre>{report.installHint}</pre>
      <button type="button" className="quiet" onClick={onCheck}>
        Check again
      </button>
    </section>
  );
}
