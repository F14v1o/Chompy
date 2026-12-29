import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback, useEffect, useState } from "react";

/** Minimizing is reported by some systems only after the window has lost the focus. */
const LATER = [0, 300, 1000];
const CHECK_EVERY = 1000;

/**
 * Whether the main window is out of the way, so the floating player is of use.
 * That means minimized, or with `background` also that another window is used.
 * Also returns a function that ends it until the window is left again.
 */
export function useAway(enabled: boolean, background: boolean) {
  const [minimized, setMinimized] = useState(false);
  const [left, setLeft] = useState(false);

  useEffect(() => {
    if (!enabled) return;
    const appWindow = getCurrentWindow();
    let current = true;
    const check = () =>
      void appWindow.isMinimized().then((now) => {
        if (!current) return;
        setMinimized(now);
        if (now) setLeft(true);
      });
    const timers = new Set<number>();
    const checkSoon = () => {
      for (const delay of LATER) timers.add(window.setTimeout(check, delay));
    };
    const onHere = () => setLeft(false);

    void appWindow.isFocused().then((focused) => current && setLeft(!focused));
    checkSoon();
    const listener = appWindow.onFocusChanged(({ payload: focused }) => {
      setLeft(!focused);
      checkSoon();
    });
    // The window can be minimized or brought back without ever having the focus.
    const interval = window.setInterval(check, CHECK_EVERY);
    document.addEventListener("visibilitychange", checkSoon);
    window.addEventListener("resize", checkSoon);
    window.addEventListener("pointerdown", onHere);
    return () => {
      current = false;
      for (const timer of timers) clearTimeout(timer);
      clearInterval(interval);
      document.removeEventListener("visibilitychange", checkSoon);
      window.removeEventListener("resize", checkSoon);
      window.removeEventListener("pointerdown", onHere);
      void listener.then((unlisten) => unlisten());
    };
  }, [enabled]);

  // Bringing the window to the front does not always give it the focus.
  const comeBack = useCallback(() => {
    setMinimized(false);
    setLeft(false);
  }, []);
  return [enabled && (minimized || (background && left)), comeBack] as const;
}
