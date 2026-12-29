import { useEffect, useRef, type ReactNode } from "react";
import type { Mode } from "./api";
import Icon from "./Icons";
import WindowControls from "./WindowControls";

export type TabInfo = {
  id: number;
  mode: Mode;
  title: string;
  /** Whether a video or song that was opened here is playing. */
  playing: boolean;
};

type Props = {
  tabs: TabInfo[];
  active: number;
  onSelect: (id: number) => void;
  onClose: (id: number) => void;
  onNew: () => void;
  /** Shown on the left: the name of the app, or the way back from a video. */
  children: ReactNode;
};

const NAMES: Record<Mode, string> = { video: "Chompy", music: "ChompyMusic" };

/** The bar at the top of the window. Tabs are grouped by where they were opened. */
export default function TitleBar({ tabs, active, onSelect, onClose, onNew, children }: Props) {
  const strip = useRef<HTMLDivElement>(null);
  useEffect(() => {
    strip.current?.querySelector("[aria-current]")?.scrollIntoView({ inline: "nearest" });
  }, [active, tabs.length]);

  const groups = (["video", "music"] as const)
    .map((mode) => ({ mode, tabs: tabs.filter((tab) => tab.mode === mode) }))
    .filter((group) => group.tabs.length > 0);

  return (
    <header className="titlebar glass" data-tauri-drag-region="deep">
      <div className="brand">{children}</div>
      <nav className="tabs" aria-label="Tabs" ref={strip}>
        {groups.map((group) => (
          <div className="tab-group" key={group.mode} role="group" aria-label={NAMES[group.mode]}>
            {groups.length > 1 && (
              <span className="tab-mode" title={NAMES[group.mode]} aria-hidden="true">
                {group.mode === "music" ? <Icon name="music" /> : <span className="logo" />}
              </span>
            )}
            {group.tabs.map((tab) => (
              <div
                className="tab"
                key={tab.id}
                aria-current={tab.id === active ? "page" : undefined}
                onAuxClick={(event) => event.button === 1 && onClose(tab.id)}
              >
                <button
                  type="button"
                  className="tab-name"
                  title={tab.title}
                  onClick={() => onSelect(tab.id)}
                >
                  {tab.playing && <Icon name="volume" />}
                  <span>{tab.title}</span>
                </button>
                {tabs.length > 1 && (
                  <button
                    type="button"
                    className="tab-close"
                    aria-label={`Close tab ${tab.title}`}
                    onClick={() => onClose(tab.id)}
                  >
                    <Icon name="close" />
                  </button>
                )}
              </div>
            ))}
          </div>
        ))}
        <button
          type="button"
          className="round tab-new"
          title="New tab (Ctrl+T)"
          aria-label="New tab"
          onClick={onNew}
        >
          <Icon name="plus" />
        </button>
      </nav>
      <WindowControls />
    </header>
  );
}
