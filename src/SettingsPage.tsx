import { useState } from "react";
import { clearHistory, count, importLibrary, openExportPage, type ImportSummary } from "./api";
import { LAST_REFRESH } from "./Recommended";
import { UpdateSettings } from "./Updates";
import { ACCENTS, type Accent, type Theme } from "./settings";

type Props = {
  theme: Theme;
  onTheme: (theme: Theme) => void;
  accent: Accent;
  onAccent: (accent: Accent) => void;
  recommendations: boolean;
  onRecommendations: (on: boolean) => void;
  /** The floating player of ChompyMusic. */
  overlay: boolean;
  onOverlay: (on: boolean) => void;
  /** Whether it also appears while Chompy is open behind another window. */
  overlayInBackground: boolean;
  onOverlayInBackground: (on: boolean) => void;
  similar: boolean;
  onSimilar: (on: boolean) => void;
  updates: boolean;
  onUpdates: (on: boolean) => void;
  onImported: () => void;
  onLegal: () => void;
};

type SwitchProps = {
  label: string;
  text: string;
  checked: boolean;
  onChange: (on: boolean) => void;
};

function Switch({ label, text, checked, onChange }: SwitchProps) {
  return (
    <div className="switch-row">
      <div>
        <strong>{label}</strong>
        <p className="muted">{text}</p>
      </div>
      <button
        type="button"
        role="switch"
        className="switch"
        aria-checked={checked}
        aria-label={label}
        onClick={() => onChange(!checked)}
      />
    </div>
  );
}

const THEMES: [Theme, string][] = [
  ["system", "System"],
  ["light", "Light"],
  ["dark", "Dark"],
];

function describe({ channels, playlists, videos }: ImportSummary): string {
  if (channels + playlists + videos === 0) return "Everything in this file was already here.";
  const added = `Added ${count(channels, "channel")}, ${count(playlists, "playlist")} and ${count(videos, "playlist video")}.`;
  if (channels === 0) return added;
  return `${added} Channel pictures load slowly on purpose, so it can take a few minutes until you see them all.`;
}

export default function SettingsPage(props: Props) {
  const { theme, onTheme, onImported, onLegal } = props;
  const [importing, setImporting] = useState(false);
  const [cleared, setCleared] = useState(false);
  const [result, setResult] = useState<{ text: string; failed: boolean } | null>(null);

  async function run(action: () => Promise<string | null>) {
    setResult(null);
    try {
      const text = await action();
      if (text) setResult({ text, failed: false });
    } catch (error) {
      setResult({ text: String(error), failed: true });
    }
  }

  async function pickFile() {
    setImporting(true);
    await run(async () => {
      const summary = await importLibrary();
      if (!summary) return null;
      onImported();
      return describe(summary);
    });
    setImporting(false);
  }

  return (
    <section className="settings">
      <h1>Settings</h1>

      <div className="card">
        <h2>Import subscriptions and playlists</h2>
        <p className="muted">
          Bring them over from YouTube with the ZIP file from Google Takeout. It is read on this
          computer and never uploaded.
        </p>
        <ol>
          <li>
            <button
              type="button"
              className="link"
              onClick={() =>
                void run(async () => {
                  await openExportPage();
                  return null;
                })
              }
            >
              Open Google Takeout
            </button>{" "}
            in your browser and sign in there.
          </li>
          <li>Select only subscriptions and playlists, then create and download the export.</li>
          <li>Choose the ZIP file here. If there are several, select them all.</li>
        </ol>
        <button type="button" disabled={importing} onClick={() => void pickFile()}>
          {importing ? "Importing…" : "Choose ZIP file"}
        </button>
        <p className={result?.failed ? "error" : undefined} aria-live="polite">
          {result?.text}
        </p>
      </div>

      <div className="card">
        <h2>Appearance</h2>
        <div className="segments" role="group" aria-label="Appearance">
          {THEMES.map(([value, label]) => (
            <button
              key={value}
              type="button"
              aria-pressed={theme === value}
              onClick={() => onTheme(value)}
            >
              {label}
            </button>
          ))}
        </div>
        <div className="swatches" role="group" aria-label="Accent colour">
          {ACCENTS.map((accent) => (
            <button
              key={accent}
              type="button"
              data-accent={accent}
              title={accent[0].toUpperCase() + accent.slice(1)}
              aria-label={accent}
              aria-pressed={props.accent === accent}
              onClick={() => props.onAccent(accent)}
            />
          ))}
        </div>
      </div>

      <div className="card">
        <div className="switch-row">
          <h2 id="recommendations">Recommendations</h2>
          <button
            type="button"
            role="switch"
            className="switch"
            aria-checked={props.recommendations}
            aria-labelledby="recommendations"
            onClick={() => props.onRecommendations(!props.recommendations)}
          />
        </div>
        <p className="muted">
          Adds a switch to Home that shows videos related to what you watch and search from now on.
          ChompyMusic does the same with songs and keeps the two apart.
          Your history stays on this computer.
        </p>
        <button
          type="button"
          className="quiet"
          disabled={cleared}
          onClick={() =>
            void clearHistory().then(() => {
              setCleared(true);
              for (const key of Object.values(LAST_REFRESH)) localStorage.removeItem(key);
            })
          }
        >
          {cleared ? "History cleared" : "Clear history"}
        </button>
      </div>

      <div className="card">
        <h2>ChompyMusic</h2>
        <Switch
          label="Floating mini player"
          checked={props.overlay}
          onChange={props.onOverlay}
          text="When you minimize Chompy while a song is loaded, a small player stays on top. Point at it to skip, move within the song or return to Chompy. It stays where you drag it."
        />
        {props.overlay && (
          <Switch
            label="Also when Chompy is in the background"
            checked={props.overlayInBackground}
            onChange={props.onOverlayInBackground}
            text="Shows the small player whenever you use another window. Useful for desktops that cannot minimize windows."
          />
        )}
        <Switch
          label="Keep playing similar songs"
          checked={props.similar}
          onChange={props.onSimilar}
          text="When a song or playlist ends, songs that go well with it follow."
        />
      </div>

      <UpdateSettings enabled={props.updates} onEnabled={props.onUpdates} />

      <button type="button" className="link" onClick={onLegal}>
        Legal
      </button>
    </section>
  );
}
