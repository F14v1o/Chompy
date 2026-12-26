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

  const control = (label: string, icon: IconName, action: () => Promise<void>) => (
    <button type="button" title={label} aria-label={label} onClick={() => void action()}>
      <Icon name={icon} />
    </button>
  );
  return (
    <div className="window-controls">
      {control("Minimize", "minimize", () => getCurrentWindow().minimize())}
      {control(maximized ? "Restore" : "Maximize", maximized ? "restore" : "maximize", () =>
        getCurrentWindow().toggleMaximize(),
      )}
      {control("Close window", "exitWindow", () => getCurrentWindow().close())}
    </div>
  );
}
