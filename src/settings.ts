import { useEffect, useState } from "react";

export type Theme = "system" | "light" | "dark";

/** State that survives a restart. Falls back to the default if nothing usable is stored. */
export function useStored<T extends string | number>(key: string, fallback: T) {
  const [value, setValue] = useState<T>(() => {
    const stored = localStorage.getItem(key);
    if (stored === null) return fallback;
    if (typeof fallback === "string") return stored as T;
    const number = Number(stored);
    return (Number.isFinite(number) ? number : fallback) as T;
  });
  useEffect(() => localStorage.setItem(key, String(value)), [key, value]);
  return [value, setValue] as const;
}
