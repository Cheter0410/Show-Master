// Inline SVG icons (no icon font, no external assets). The symbols on buttons are the same shapes as in
// the program: lines on a grid from -1 to 1, taken from crates/sm-desktop/src/ui_buttons.rs.
import type { ReactNode } from "react";
import type { CueType } from "../api";

function Svg({ children, size = 16, title }: { children: ReactNode; size?: number; title?: string }) {
  return (
    <svg
      className="icon"
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden={title ? undefined : true}
      role={title ? "img" : undefined}
    >
      {title ? <title>{title}</title> : null}
      {children}
    </svg>
  );
}

/** A symbol on the grid of `ui_buttons.rs`. */
function Sym({ children, size = 16, title }: { children: ReactNode; size?: number; title?: string }) {
  return (
    <svg
      className="icon"
      width={size}
      height={size}
      viewBox="-1.12 -1.12 2.24 2.24"
      fill="none"
      stroke="currentColor"
      strokeWidth="0.23"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden={title ? undefined : true}
      role={title ? "img" : undefined}
    >
      {title ? <title>{title}</title> : null}
      {children}
    </svg>
  );
}

type P = { size?: number; title?: string };

export const IconPlay = (p: P) => (
  <Sym {...p}>
    <path d="M-0.6 -0.9L0.9 0L-0.6 0.9z" fill="currentColor" stroke="none" />
  </Sym>
);
export const IconPause = (p: P) => (
  <Sym {...p}>
    <path d="M-0.7 -0.9L-0.2 -0.9L-0.2 0.9L-0.7 0.9z" fill="currentColor" stroke="none" />
    <path d="M0.2 -0.9L0.7 -0.9L0.7 0.9L0.2 0.9z" fill="currentColor" stroke="none" />
  </Sym>
);
export const IconStop = (p: P) => (
  <Sym {...p}>
    <path d="M-0.75 -0.75L0.75 -0.75L0.75 0.75L-0.75 0.75z" fill="currentColor" stroke="none" />
  </Sym>
);
export const IconWarn = (p: P) => (
  <Sym {...p}>
    <path d="M0 -0.9L0.95 0.8L-0.95 0.8L0 -0.9" />
    <path d="M0 -0.25L0 0.3" />
    <circle cx="0" cy="0.55" r="0.11" fill="currentColor" stroke="none" />
  </Sym>
);
export const IconError = (p: P) => (
  <Svg {...p}>
    <circle cx="8" cy="8" r="6.2" />
    <path d="M5.6 5.6l4.8 4.8M10.4 5.6l-4.8 4.8" />
  </Svg>
);
export const IconInfo = (p: P) => (
  <Sym {...p}>
    <circle cx="0" cy="0" r="0.88" />
    <path d="M0 -0.05L0 0.5" />
    <circle cx="0" cy="-0.42" r="0.12" fill="currentColor" stroke="none" />
  </Sym>
);
export const IconChevronRight = (p: P) => (
  <Sym {...p}>
    <path d="M-0.4 -0.75L0.4 0L-0.4 0.75" />
  </Sym>
);
export const IconChevronDown = (p: P) => (
  <Sym {...p}>
    <path d="M-0.75 -0.4L0 0.4L0.75 -0.4" />
  </Sym>
);
export const IconUp = (p: P) => (
  <Sym {...p}>
    <path d="M-0.75 0.4L0 -0.4L0.75 0.4" />
  </Sym>
);
export const IconFolder = (p: P) => (
  <Sym {...p}>
    <path d="M-0.95 0.75L-0.95 -0.7L-0.3 -0.7L0 -0.4L0.95 -0.4L0.95 0.75L-0.95 0.75" />
  </Sym>
);
export const IconFile = (p: P) => (
  <Sym {...p}>
    <path d="M-0.65 -0.95L0.25 -0.95L0.7 -0.5L0.7 0.95L-0.65 0.95L-0.65 -0.95" />
    <path d="M0.25 -0.95L0.25 -0.45L0.7 -0.45" />
  </Sym>
);
export const IconPlus = (p: P) => (
  <Sym {...p}>
    <path d="M0 -0.85L0 0.85" />
    <path d="M-0.85 0L0.85 0" />
  </Sym>
);
export const IconX = (p: P) => (
  <Sym {...p}>
    <path d="M-0.75 -0.75L0.75 0.75" />
    <path d="M0.75 -0.75L-0.75 0.75" />
  </Sym>
);
export const IconUndo = (p: P) => (
  <Sym {...p}>
    <path d="M-0.4 -0.85L-0.9 -0.35L-0.4 0.15" />
    <path d="M-0.9 -0.35L0.4 -0.35L0.85 0L0.85 0.45L0.4 0.8L-0.4 0.8" />
  </Sym>
);
export const IconRedo = (p: P) => (
  <Sym {...p}>
    <path d="M0.4 -0.85L0.9 -0.35L0.4 0.15" />
    <path d="M0.9 -0.35L-0.4 -0.35L-0.85 0L-0.85 0.45L-0.4 0.8L0.4 0.8" />
  </Sym>
);
export const IconSave = (p: P) => (
  <Sym {...p}>
    <path d="M-0.85 -0.85L0.5 -0.85L0.85 -0.5L0.85 0.85L-0.85 0.85L-0.85 -0.85" />
    <path d="M-0.4 -0.85L-0.4 -0.35L0.3 -0.35L0.3 -0.85" />
    <path d="M-0.45 0.85L-0.45 0.2L0.45 0.2L0.45 0.85" />
  </Sym>
);
export const IconGear = (p: P) => (
  <Sym {...p}>
    <path d="M-0.95 -0.6L0.95 -0.6" />
    <path d="M-0.95 0L0.95 0" />
    <path d="M-0.95 0.6L0.95 0.6" />
    <circle cx="0.35" cy="-0.6" r="0.24" fill="currentColor" stroke="none" />
    <circle cx="-0.4" cy="0" r="0.24" fill="currentColor" stroke="none" />
    <circle cx="0.5" cy="0.6" r="0.24" fill="currentColor" stroke="none" />
  </Sym>
);
export const IconLock = (p: P) => (
  <Sym {...p}>
    <path d="M-0.7 -0.1L0.7 -0.1L0.7 0.9L-0.7 0.9L-0.7 -0.1" />
    <path d="M-0.42 -0.1L-0.42 -0.6L-0.2 -0.92L0.2 -0.92L0.42 -0.6L0.42 -0.1" />
  </Sym>
);
export const IconPrev = (p: P) => (
  <Sym {...p}>
    <path d="M-0.75 0.4L0 -0.4L0.75 0.4" />
  </Sym>
);
export const IconNext = (p: P) => (
  <Sym {...p}>
    <path d="M-0.75 -0.4L0 0.4L0.75 -0.4" />
  </Sym>
);
export const IconReset = (p: P) => (
  <Sym {...p}>
    <path d="M0.8 -0.25L0.45 -0.7L0 -0.85L-0.5 -0.7L-0.82 -0.25L-0.82 0.25L-0.5 0.7L0 0.85L0.5 0.7L0.8 0.3" />
    <path d="M0.85 -0.85L0.85 -0.22L0.25 -0.22" />
  </Sym>
);
export const IconLoaded = (p: P) => (
  <Svg {...p}>
    <path d="M3 3v10M6 4.5v7L12.5 8z" />
  </Svg>
);
export const IconDisarmed = (p: P) => (
  <Svg {...p}>
    <circle cx="8" cy="8" r="6" />
    <path d="M3.8 12.2l8.4-8.4" />
  </Svg>
);
export const IconTrash = (p: P) => (
  <Sym {...p}>
    <path d="M-0.9 -0.6L0.9 -0.6" />
    <path d="M-0.3 -0.6L-0.3 -0.95L0.3 -0.95L0.3 -0.6" />
    <path d="M-0.65 -0.6L-0.5 0.95L0.5 0.95L0.65 -0.6" />
  </Sym>
);
export const IconCopy = (p: P) => (
  <Sym {...p}>
    <path d="M-0.9 -0.9L0.35 -0.9L0.35 0.35L-0.9 0.35L-0.9 -0.9" />
    <path d="M0.35 -0.35L0.9 -0.35L0.9 0.9L-0.35 0.9L-0.35 0.35" />
  </Sym>
);
export const IconMore = (p: P) => (
  <Sym {...p}>
    <circle cx="-0.7" cy="0" r="0.18" fill="currentColor" stroke="none" />
    <circle cx="0" cy="0" r="0.18" fill="currentColor" stroke="none" />
    <circle cx="0.7" cy="0" r="0.18" fill="currentColor" stroke="none" />
  </Sym>
);
export const IconClock = (p: P) => (
  <Sym {...p}>
    <circle cx="0" cy="0" r="0.88" />
    <path d="M0 -0.5L0 0.05L0.4 0.3" />
  </Sym>
);
export const IconRecord = (p: P) => (
  <Sym {...p}>
    <circle cx="0" cy="0" r="0.75" fill="currentColor" stroke="none" />
  </Sym>
);
export const IconLeft = (p: P) => (
  <Sym {...p}>
    <path d="M0.4 -0.75L-0.4 0L0.4 0.75" />
  </Sym>
);
export const IconCheck = (p: P) => (
  <Sym {...p}>
    <path d="M-0.85 0.05L-0.25 0.7L0.9 -0.65" />
  </Sym>
);
export const IconPower = (p: P) => (
  <Sym {...p}>
    <path d="M0 -0.95L0 -0.05" />
    <path d="M-0.45 -0.65L-0.8 -0.2L-0.8 0.35L-0.4 0.8L0 0.9L0.4 0.8L0.8 0.35L0.8 -0.2L0.45 -0.65" />
  </Sym>
);
export const IconEdit = (p: P) => (
  <Sym {...p}>
    <path d="M-0.9 0.9L-0.7 0.2L0.5 -0.95L0.95 -0.5L-0.2 0.7L-0.9 0.9" />
  </Sym>
);
export const IconEye = (p: P) => (
  <Sym {...p}>
    <path d="M-0.95 0L-0.5 -0.5L0 -0.65L0.5 -0.5L0.95 0L0.5 0.5L0 0.65L-0.5 0.5L-0.95 0" />
    <circle cx="0" cy="0" r="0.26" fill="currentColor" stroke="none" />
  </Sym>
);
export const IconPrint = (p: P) => (
  <Sym {...p}>
    <path d="M-0.5 -0.35L-0.5 -0.95L0.5 -0.95L0.5 -0.35" />
    <path d="M-0.5 0.5L-0.95 0.5L-0.95 -0.35L0.95 -0.35L0.95 0.5L0.5 0.5" />
    <path d="M-0.5 0.15L0.5 0.15L0.5 0.95L-0.5 0.95L-0.5 0.15" />
  </Sym>
);
export const IconImport = (p: P) => (
  <Sym {...p}>
    <path d="M0 -0.95L0 0.35" />
    <path d="M-0.45 -0.1L0 0.35L0.45 -0.1" />
    <path d="M-0.9 0.3L-0.9 0.9L0.9 0.9L0.9 0.3" />
  </Sym>
);
export const IconExport = (p: P) => (
  <Sym {...p}>
    <path d="M0 0.4L0 -0.9" />
    <path d="M-0.45 -0.45L0 -0.9L0.45 -0.45" />
    <path d="M-0.9 0.3L-0.9 0.9L0.9 0.9L0.9 0.3" />
  </Sym>
);
export const IconLight = (p: P) => (
  <Svg {...p}>
    <path d="M5.8 1.8h4.4l1.4 4.4H4.4z" />
    <path d="M5 8.6 3 14M8 8.6V14M11 8.6 13 14" />
  </Svg>
);
export const IconPicture = (p: P) => (
  <Svg {...p}>
    <path d="M1.8 3h12.4v10H1.8z" />
    <path d="M2 11.5 6 7l3 3 2-2 3 3.2" />
  </Svg>
);
export const IconFlag = (p: P) => (
  <Sym {...p}>
    <path d="M-0.6 0.95L-0.6 -0.9L0.75 -0.45L-0.6 0.05" />
  </Sym>
);
export const IconList = (p: P) => (
  <Sym {...p}>
    <path d="M-0.4 -0.65L0.95 -0.65" />
    <path d="M-0.4 0L0.95 0" />
    <path d="M-0.4 0.65L0.95 0.65" />
    <circle cx="-0.82" cy="-0.65" r="0.13" fill="currentColor" stroke="none" />
    <circle cx="-0.82" cy="0" r="0.13" fill="currentColor" stroke="none" />
    <circle cx="-0.82" cy="0.65" r="0.13" fill="currentColor" stroke="none" />
  </Sym>
);
export const IconText = (p: P) => (
  <Sym {...p}>
    <path d="M-0.8 -0.5L-0.8 -0.85L0.8 -0.85L0.8 -0.5" />
    <path d="M0 -0.85L0 0.9" />
    <path d="M-0.35 0.9L0.35 0.9" />
  </Sym>
);
export const IconSound = (p: P) => (
  <Sym {...p}>
    <path d="M-0.45 -0.3L0.05 -0.8L0.05 0.8L-0.45 0.3z" fill="currentColor" stroke="none" />
    <path d="M-0.9 -0.3L-0.45 -0.3L-0.45 0.3L-0.9 0.3z" fill="currentColor" stroke="none" />
    <path d="M0.4 -0.35L0.52 0L0.4 0.35" />
    <path d="M0.72 -0.65L0.92 0L0.72 0.65" />
  </Sym>
);
export const IconNetwork = (p: P) => (
  <Sym {...p}>
    <path d="M0 -0.35L0 0.05" />
    <path d="M-0.65 0.4L-0.65 0.05L0.65 0.05L0.65 0.4" />
    <path d="M-0.35 -0.95L0.35 -0.95L0.35 -0.35L-0.35 -0.35L-0.35 -0.95" />
    <path d="M-0.95 0.4L-0.35 0.4L-0.35 0.9L-0.95 0.9L-0.95 0.4" />
    <path d="M0.35 0.4L0.95 0.4L0.95 0.9L0.35 0.9L0.35 0.4" />
  </Sym>
);
export const IconLink = (p: P) => (
  <Sym {...p}>
    <path d="M-0.1 -0.4L-0.55 -0.4L-0.9 0L-0.55 0.4L-0.1 0.4" />
    <path d="M0.1 -0.4L0.55 -0.4L0.9 0L0.55 0.4L0.1 0.4" />
    <path d="M-0.4 0L0.4 0" />
  </Sym>
);
export const IconScreen = (p: P) => (
  <Sym {...p}>
    <path d="M-0.95 -0.75L0.95 -0.75L0.95 0.45L-0.95 0.45L-0.95 -0.75" />
    <path d="M0 0.45L0 0.85" />
    <path d="M-0.5 0.88L0.5 0.88" />
  </Sym>
);
export const IconSkipBack = (p: P) => (
  <Sym {...p}>
    <path d="M0.8 -0.85L-0.45 0L0.8 0.85z" fill="currentColor" stroke="none" />
    <path d="M-0.75 -0.85L-0.75 0.85" />
  </Sym>
);

// ---- cue type icons ----
const TYPE_PATHS: Record<CueType, ReactNode> = {
  audio: (
    <>
      <path d="M2.5 6.2v3.6h2.4L8.2 13V3L4.9 6.2z" />
      <path d="M10.5 5.8a3 3 0 0 1 0 4.4M12.3 4a5.6 5.6 0 0 1 0 8" />
    </>
  ),
  fade: <path d="M2 3.5h3.5c3.5 0 3 9 6.5 9h2" />,
  midi: (
    <>
      <rect x="1.8" y="3.5" width="12.4" height="9" rx="1" />
      <path d="M5 3.5v5M8 3.5v5M11 3.5v5" />
    </>
  ),
  osc: (
    <>
      <circle cx="4" cy="11.5" r="1.4" />
      <path d="M4 7.5a4 4 0 0 1 4 4M4 3.5a8 8 0 0 1 8 8" />
    </>
  ),
  music: (
    <>
      <path d="M6 12V3.5l7-1.5v8.5" />
      <circle cx="4.3" cy="12" r="1.7" />
      <circle cx="11.3" cy="10.5" r="1.7" />
    </>
  ),
  http: (
    <>
      <circle cx="8" cy="8" r="5.8" />
      <path d="M2.2 8h11.6M8 2.2c2 1.8 2 9.8 0 11.6M8 2.2c-2 1.8-2 9.8 0 11.6" />
    </>
  ),
  timecode: (
    <>
      <circle cx="8" cy="8.6" r="5.2" />
      <path d="M8 5.8v2.8l1.8 1.2M6.5 1.8h3" />
    </>
  ),
  control: (
    <>
      <path d="M2.5 8h7" />
      <path d="M7 4.5 10.5 8 7 11.5" />
      <path d="M13.5 3.5v9" />
    </>
  ),
  group: (
    <>
      <rect x="2" y="2.5" width="12" height="11" rx="1.2" />
      <path d="M4.8 6h6.4M4.8 8.5h6.4M4.8 11h4" />
    </>
  ),
  memo: (
    <>
      <path d="M3 2.5h10v8l-3 3H3z" />
      <path d="M13 10.5h-3v3M5.5 5.5h5M5.5 8h3.5" />
    </>
  ),
};

export function TypeIcon({ type, size = 16, title }: { type: CueType; size?: number; title?: string }) {
  return (
    <Svg size={size} title={title}>
      {TYPE_PATHS[type]}
    </Svg>
  );
}
