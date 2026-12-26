const PATHS = {
  play: "M8 5v14l11-7z",
  pause: "M7 5h3.5v14H7zM13.5 5H17v14h-3.5z",
  replay: "M12 5V2L7.5 6 12 10V7a5.5 5.5 0 1 1-5.5 5.5h-2A7.5 7.5 0 1 0 12 5z",
  volume: "M4 9.5v5h3.5L12 19V5L7.5 9.5zM14.5 8.6v6.8a4 4 0 0 0 0-6.8zM14.5 4.6v2.1a6 6 0 0 1 0 10.6v2.1a8 8 0 0 0 0-14.8z",
  muted: "M4 9.5v5h3.5L12 19V5L7.5 9.5zM21 9.9 19.6 8.5 17.5 10.6 15.4 8.5 14 9.9 16.1 12 14 14.1 15.4 15.5 17.5 13.4 19.6 15.5 21 14.1 18.9 12z",
  enter: "M5 10V5h5v2H7v3zM14 5h5v5h-2V7h-3zM5 14h2v3h3v2H5zM17 14h2v5h-5v-2h3z",
  exit: "M8 5h2v5H5V8h3zM14 5h2v3h3v2h-5zM5 14h5v5H8v-3H5zM14 14h5v2h-3v3h-2z",
  back: "M14.5 5 16 6.5 10.5 12l5.5 5.5-1.5 1.5-7-7z",
};

export default function Icon({ name }: { name: keyof typeof PATHS }) {
  return (
    <svg viewBox="0 0 24 24" width="24" height="24" fill="currentColor" aria-hidden="true">
      <path d={PATHS[name]} />
    </svg>
  );
}
