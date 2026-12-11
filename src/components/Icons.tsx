import type { SVGProps } from "react";

type P = SVGProps<SVGSVGElement> & { size?: number };

function base({ size = 18, ...rest }: P) {
  return {
    width: size,
    height: size,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.9,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    "aria-hidden": true,
    ...rest,
  };
}

export const IconPlay = (p: P) => (
  <svg {...base(p)}>
    <path d="M7 4.8v14.4a1 1 0 0 0 1.52.85l11.5-7.2a1 1 0 0 0 0-1.7L8.52 3.95A1 1 0 0 0 7 4.8Z" fill="currentColor" stroke="none" />
  </svg>
);
export const IconPause = (p: P) => (
  <svg {...base(p)}>
    <rect x="6" y="4.5" width="4" height="15" rx="1.3" fill="currentColor" stroke="none" />
    <rect x="14" y="4.5" width="4" height="15" rx="1.3" fill="currentColor" stroke="none" />
  </svg>
);
export const IconNext = (p: P) => (
  <svg {...base(p)}>
    <path d="M5 5.6v12.8a.9.9 0 0 0 1.4.75l9.3-6.4a.9.9 0 0 0 0-1.5L6.4 4.85A.9.9 0 0 0 5 5.6Z" fill="currentColor" stroke="none" />
    <rect x="17" y="4.5" width="2.6" height="15" rx="1.1" fill="currentColor" stroke="none" />
  </svg>
);
export const IconPrev = (p: P) => (
  <svg {...base(p)} style={{ transform: "scaleX(-1)", ...p.style }}>
    <path d="M5 5.6v12.8a.9.9 0 0 0 1.4.75l9.3-6.4a.9.9 0 0 0 0-1.5L6.4 4.85A.9.9 0 0 0 5 5.6Z" fill="currentColor" stroke="none" />
    <rect x="17" y="4.5" width="2.6" height="15" rx="1.1" fill="currentColor" stroke="none" />
  </svg>
);
export const IconHeart = ({ filled, ...p }: P & { filled?: boolean }) => (
  <svg {...base(p)}>
    <path
      d="M12 20s-7.5-4.6-7.5-10.1A4.4 4.4 0 0 1 12 7.3a4.4 4.4 0 0 1 7.5 2.6C19.5 15.4 12 20 12 20Z"
      fill={filled ? "currentColor" : "none"}
    />
  </svg>
);
export const IconDisc = (p: P) => (
  <svg {...base(p)}>
    <circle cx="12" cy="12" r="8.5" />
    <circle cx="12" cy="12" r="2.4" />
  </svg>
);
export const IconLibrary = (p: P) => (
  <svg {...base(p)}>
    <path d="M4 4.5v15M8.5 4.5v15" />
    <path d="m13 5.2 3.6-.9 3.4 14.6-3.6.9Z" />
  </svg>
);
export const IconSettings = (p: P) => (
  <svg {...base(p)}>
    <path d="M4 7h10M18 7h2M4 17h2M10 17h10" />
    <circle cx="16" cy="7" r="2.2" />
    <circle cx="8" cy="17" r="2.2" />
  </svg>
);
export const IconMinus = (p: P) => (
  <svg {...base(p)}>
    <path d="M6 12h12" />
  </svg>
);
export const IconClose = (p: P) => (
  <svg {...base(p)}>
    <path d="m6.5 6.5 11 11m0-11-11 11" />
  </svg>
);
export const IconPlus = (p: P) => (
  <svg {...base(p)}>
    <path d="M12 5.5v13M5.5 12h13" />
  </svg>
);
export const IconTrash = (p: P) => (
  <svg {...base(p)}>
    <path d="M5 7h14M10 7V5h4v2M7 7l.8 12h8.4L17 7" />
  </svg>
);
export const IconEdit = (p: P) => (
  <svg {...base(p)}>
    <path d="m14.5 5.5 4 4L9 19H5v-4Z" />
  </svg>
);
export const IconUp = (p: P) => (
  <svg {...base(p)}>
    <path d="m6.5 14.5 5.5-5.5 5.5 5.5" />
  </svg>
);
export const IconDown = (p: P) => (
  <svg {...base(p)}>
    <path d="m6.5 9.5 5.5 5.5 5.5-5.5" />
  </svg>
);
export const IconBack = (p: P) => (
  <svg {...base(p)}>
    <path d="m14.5 6-6 6 6 6" />
  </svg>
);
export const IconSearch = (p: P) => (
  <svg {...base(p)}>
    <circle cx="11" cy="11" r="6.5" />
    <path d="m16 16 4 4" />
  </svg>
);
export const IconExternal = (p: P) => (
  <svg {...base(p)}>
    <path d="M14 5h5v5M19 5l-8 8M17 14v4a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V8a1 1 0 0 1 1-1h4" />
  </svg>
);
export const IconLayers = (p: P) => (
  <svg {...base(p)}>
    <path d="m12 4 8.5 4.5L12 13 3.5 8.5Z" />
    <path d="m3.5 12.5 8.5 4.5 8.5-4.5" />
    <path d="m3.5 16.3 8.5 4.2 8.5-4.2" />
  </svg>
);
export const IconListAdd = (p: P) => (
  <svg {...base(p)}>
    <path d="M4 6.5h11M4 11.5h11M4 16.5h7M17 14v6M14 17h6" />
  </svg>
);
export const IconReload = (p: P) => (
  <svg {...base(p)}>
    <path d="M19.5 12A7.5 7.5 0 1 1 17 6.4" />
    <path d="M19.5 4.5v4h-4" />
  </svg>
);
export const IconGrip = (p: P) => (
  <svg {...base(p)}>
    <circle cx="9" cy="7" r=".9" fill="currentColor" />
    <circle cx="15" cy="7" r=".9" fill="currentColor" />
    <circle cx="9" cy="12" r=".9" fill="currentColor" />
    <circle cx="15" cy="12" r=".9" fill="currentColor" />
    <circle cx="9" cy="17" r=".9" fill="currentColor" />
    <circle cx="15" cy="17" r=".9" fill="currentColor" />
  </svg>
);
export const IconClock = (p: P) => (
  <svg {...base(p)}>
    <circle cx="12" cy="12" r="8.5" />
    <path d="M12 7.5V12l3 2" />
  </svg>
);
export const IconVolume = ({ level = 2, ...p }: P & { level?: 0 | 1 | 2 }) => (
  <svg {...base(p)}>
    <path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5Z" fill="currentColor" stroke="none" />
    {level >= 1 && <path d="M15.5 9.2a4 4 0 0 1 0 5.6" />}
    {level >= 2 && <path d="M18.2 6.6a7.6 7.6 0 0 1 0 10.8" />}
  </svg>
);
export const IconMute = (p: P) => (
  <svg {...base(p)}>
    <path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5Z" fill="currentColor" stroke="none" />
    <path d="m16 9.5 5 5m0-5-5 5" />
  </svg>
);
export const IconRepeat = ({ one, ...p }: P & { one?: boolean }) => (
  <svg {...base(p)}>
    <path d="M17 3.5 20 6.5 17 9.5" />
    <path d="M4 11.5V10a3.5 3.5 0 0 1 3.5-3.5H20" />
    <path d="M7 20.5 4 17.5 7 14.5" />
    <path d="M20 12.5V14a3.5 3.5 0 0 1-3.5 3.5H4" />
    {one && (
      <text x="12" y="14.6" textAnchor="middle" fontSize="7.5" fontWeight="800" fill="currentColor" stroke="none">
        1
      </text>
    )}
  </svg>
);
export const IconChart = (p: P) => (
  <svg {...base(p)}>
    <path d="M4 20h16" />
    <rect x="5.5" y="11" width="3" height="6.5" rx="1" />
    <rect x="10.5" y="6" width="3" height="11.5" rx="1" />
    <rect x="15.5" y="13.5" width="3" height="4" rx="1" />
  </svg>
);
