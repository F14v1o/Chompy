import type { ToolReport } from "./api";

type Props = { report: ToolReport; onCheck: () => void };

export default function Setup({ report, onCheck }: Props) {
  return (
    <section className="setup card">
      <h2>Something is missing</h2>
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
