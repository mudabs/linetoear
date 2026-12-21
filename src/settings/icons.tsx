import type { ReactNode } from "react";

/** 20 px outline icons sharing one stroke style. */
function Icon({ children }: { children: ReactNode }) {
  return (
    <svg className="icon" viewBox="0 0 20 20" width={20} height={20} fill="none" stroke="currentColor" strokeWidth={1.4} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {children}
    </svg>
  );
}

export const SidebarIcon = () => (
  <Icon>
    <rect x="2.75" y="4" width="14.5" height="12" rx="2.5" />
    <path d="M7.75 4v12" />
  </Icon>
);

/** Sliders */
export const GeneralIcon = () => (
  <Icon>
    <path d="M3 6.5h7M14 6.5h3M3 13.5h3M10 13.5h7" />
    <circle cx="12" cy="6.5" r="2" />
    <circle cx="8" cy="13.5" r="2" />
  </Icon>
);

/** Speaker */
export const VoicesIcon = () => (
  <Icon>
    <path d="M3 8v4h2.75L9.5 15.25V4.75L5.75 8z" />
    <path d="M12.5 7.5a3.6 3.6 0 0 1 0 5M14.9 5.2a6.8 6.8 0 0 1 0 9.6" />
  </Icon>
);

/** Speech bubble with a waveform */
export const ExpressiveIcon = () => (
  <Icon>
    <path d="M5.25 3.5h9.5A2.25 2.25 0 0 1 17 5.75v6A2.25 2.25 0 0 1 14.75 14H10l-3.5 3v-3H5.25A2.25 2.25 0 0 1 3 11.75v-6A2.25 2.25 0 0 1 5.25 3.5z" />
    <path d="M7 8v1.5M10 6.5V11M13 8v1.5" />
  </Icon>
);

/** Pulse */
export const DiagnosticsIcon = () => (
  <Icon>
    <path d="M2.5 10.5h3.25L8 4.5l4 11 2.25-5h3.25" />
  </Icon>
);

export const AboutIcon = () => (
  <Icon>
    <circle cx="10" cy="10" r="7" />
    <path d="M10 9.25v4M10 6.6v.1" />
  </Icon>
);
