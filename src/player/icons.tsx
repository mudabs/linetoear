// Inline line icons (original, 20×20 grid) — no icon font or network fetches.
const PATHS: Record<string, string> = {
  play: "M7 4.5v11l9-5.5z",
  pause: "M6.5 4.5h2.5v11H6.5zM11 4.5h2.5v11H11z",
  stop: "M5.5 5.5h9v9h-9z",
  replay: "M4 10a6 6 0 1 0 1.8-4.3M4 3.5v3.2h3.2",
  close: "M5.5 5.5l9 9M14.5 5.5l-9 9",
  check: "M4.5 10.5l3.5 3.5 7.5-8",
  alert: "M10 3.5l7 12.5H3zM10 8.5v3.5M10 14.2v.3",
  cursor: "M7 3.5h2M8 3.5v13M7 16.5h2M11.5 7h5M11.5 10h5M11.5 13h3.5",
  cloud: "M6 15h8.5a3.25 3.25 0 0 0 .4-6.47A4.75 4.75 0 0 0 5.8 9.1 3 3 0 0 0 6 15z",
  chip: "M6.5 6.5h7v7h-7zM8.5 3.5v3M11.5 3.5v3M8.5 13.5v3M11.5 13.5v3M3.5 8.5h3M3.5 11.5h3M13.5 8.5h3M13.5 11.5h3",
};

const FILLED = new Set(["play", "pause", "stop"]);

export function Icon({ name }: { name: keyof typeof PATHS | string }) {
  const filled = FILLED.has(name);
  return (
    <svg className="icon" viewBox="0 0 20 20" width="18" height="18" aria-hidden focusable="false">
      <path
        d={PATHS[name]}
        fill={filled ? "currentColor" : "none"}
        stroke={filled ? "none" : "currentColor"}
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
