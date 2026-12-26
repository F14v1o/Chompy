import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import Icon, { type IconName } from "./Icons";

/**
 * Replaces the title bar of the system. The bar around it moves the window
 * through the attribute `data-tauri-drag-region`.
 */
export default function WindowControls() {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    const appWindow = getCurrentWindow();
    const update = async () => setMaximized(await appWindow.isMaximized());
    void update();
    const listener = appWindow.onResized(update);
    return () => void listener.then((unlisten) => unlisten());
  }, []);

  const control = (
    kind: "minimize" | "maximize" | "close",
    label: string,
    icon: IconName,
    action: () => Promise<void>,
  ) => (
    <button
      type="button"
      className={kind}
      title={label}
      aria-label={label}
      onClick={() => void action()}
    >
      <span>
        <Icon name={icon} />
      </span>
    </button>
  );
  return (
    <div className="window-controls">
      {control("minimize", "Minimize", "minus", () => getCurrentWindow().minimize())}
      {control("maximize", maximized ? "Restore" : "Maximize", maximized ? "minus" : "plus", () =>
        getCurrentWindow().toggleMaximize(),
      )}
      {control("close", "Close window", "close", () => getCurrentWindow().close())}
    </div>
  );
}
