/** Filled shapes, used by the player. */
const SOLID = {
  play: "M8 5v14l11-7z",
  pause: "M7 5h3.5v14H7zM13.5 5H17v14h-3.5z",
  previous: "M6 5h2.5v14H6zM19 5v14L9.5 12z",
  next: "M15.5 5H18v14h-2.5zM5 5v14l9.5-7z",
  replay: "M12 5V2L7.5 6 12 10V7a5.5 5.5 0 1 1-5.5 5.5h-2A7.5 7.5 0 1 0 12 5z",
  volume:
    "M4 9.5v5h3.5L12 19V5L7.5 9.5zM14.5 8.6v6.8a4 4 0 0 0 0-6.8zM14.5 4.6v2.1a6 6 0 0 1 0 10.6v2.1a8 8 0 0 0 0-14.8z",
  muted:
    "M4 9.5v5h3.5L12 19V5L7.5 9.5zM21 9.9 19.6 8.5 17.5 10.6 15.4 8.5 14 9.9 16.1 12 14 14.1 15.4 15.5 17.5 13.4 19.6 15.5 21 14.1 18.9 12z",
  enter: "M5 10V5h5v2H7v3zM14 5h5v5h-2V7h-3zM5 14h2v3h3v2H5zM17 14h2v5h-5v-2h3z",
  exit: "M8 5h2v5H5V8h3zM14 5h2v3h3v2h-5zM5 14h5v5H8v-3H5zM14 14h5v2h-3v3h-2z",
};

/** Outlines, used everywhere else. */
const OUTLINE = {
  back: "M14.5 6l-6 6 6 6",
  up: "M6 14.5l6-6 6 6",
  down: "M6 9.5l6 6 6-6",
  menu: "M4 7h16M4 12h16M4 17h16",
  search: "M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM15.3 15.3 20 20",
  close: "M6 6l12 12M18 6 6 18",
  home: "M4 11l8-7 8 7v8a1 1 0 0 1-1 1h-4.5v-6h-5v6H5a1 1 0 0 1-1-1z",
  playlist: "M4 7h16M4 12h9M4 17h9M16.5 12.5v7l5-3.5z",
  channels:
    "M9 11.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM2.5 19.5c.4-3.3 3-5 6.5-5s6.1 1.7 6.5 5M16 5a3.3 3.3 0 0 1 0 6.2M18 14.8c2 .7 3.2 2.3 3.5 4.7",
  person: "M12 11.5a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4.5 20c.6-3.6 3.6-5.5 7.5-5.5s6.9 1.9 7.5 5.5",
  download: "M12 4v11M7.5 10.5 12 15l4.5-4.5M5 19.5h14",
  together:
    "M3 6.5a1.5 1.5 0 0 1 1.5-1.5h15A1.5 1.5 0 0 1 21 6.5v8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 14.5zM10.5 8v5l4-2.5zM7 19.5h10",
  settings:
    "M4 7h9M18 7h2M4 17h2M11 17h9M15.5 9.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5zM8.5 19.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5z",
  minus: "M5 12h14",
  mini: "M20 11V7a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h4M13.5 14h6a1 1 0 0 1 1 1v3.5a1 1 0 0 1-1 1h-6a1 1 0 0 1-1-1V15a1 1 0 0 1 1-1z",
  expand: "M14 5h5v5M19 5l-6 6M10 19H5v-5M5 19l6-6",
  plus: "M12 5v14M5 12h14",
  check: "M5 12.5l4.5 4.5L19 7.5",
  music: "M9 17.5V5.5l10-2v12M6.5 20a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5zM16.5 18a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5z",
  queue: "M4 6h16M4 11h16M4 16h8M4 20.5h8M16 15v6l4.5-3z",
  shuffle: "M4 7h3.5c5 0 5 10 10 10H20M4 17h3.5c1.8 0 2.9-1.2 3.8-2.8M13.6 9.2c.9-1.3 2-2.2 3.9-2.2H20M17.5 4.5 20 7l-2.5 2.5M17.5 14.5 20 17l-2.5 2.5",
};

export type IconName = keyof typeof SOLID | keyof typeof OUTLINE;

export default function Icon({ name }: { name: IconName }) {
  const outline = name in OUTLINE;
  return (
    <svg
      viewBox="0 0 24 24"
      width="24"
      height="24"
      fill={outline ? "none" : "currentColor"}
      stroke={outline ? "currentColor" : "none"}
      strokeWidth={1.8}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={{ ...SOLID, ...OUTLINE }[name]} />
    </svg>
  );
}
