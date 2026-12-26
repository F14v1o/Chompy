import { useEffect, useState, useSyncExternalStore } from "react";

export type Theme = "system" | "light" | "dark";

/** The colours are defined in styles.css. */
export const ACCENTS = ["blue", "red", "green", "yellow", "orange", "pink", "gray"] as const;
export type Accent = (typeof ACCENTS)[number];

export const MAX_NAME = 24;
/** Shown to others while watching together. The picture is a `data:` URL. */
export type Profile = { name: string; picture: string | null };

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

export function useProfile() {
  const [profile, setProfile] = useState<Profile>(() => {
    try {
      const { name, picture } = JSON.parse(localStorage.getItem("profile") ?? "{}");
      return { name: String(name ?? ""), picture: picture ?? null };
    } catch {
      return { name: "", picture: null };
    }
  });
  useEffect(() => localStorage.setItem("profile", JSON.stringify(profile)), [profile]);
  return [profile, setProfile] as const;
}

/** Whether a CSS media query currently applies. */
export function useMediaQuery(query: string): boolean {
  return useSyncExternalStore(
    (onChange) => {
      const media = window.matchMedia(query);
      media.addEventListener("change", onChange);
      return () => media.removeEventListener("change", onChange);
    },
    () => window.matchMedia(query).matches,
  );
}
