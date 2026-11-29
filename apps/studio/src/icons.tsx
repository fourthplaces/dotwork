const stroke = { fill: 'none', stroke: 'currentColor', strokeWidth: 1.6, strokeLinecap: 'round', strokeLinejoin: 'round' } as const;

export const Plus = ({ size = 18 }: { size?: number }) => <svg width={size} height={size} viewBox="0 0 24 24" {...stroke} aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>;
export const FolderIcon = () => <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" aria-hidden="true"><path d="M1.5 4.5 a1 1 0 0 1 1-1 h3.2 l1.4 1.6 h6.4 a1 1 0 0 1 1 1 v6.4 a1 1 0 0 1-1 1 h-11 a1 1 0 0 1-1-1 z" /></svg>;
export const Eye = ({ off }: { off?: boolean }) => (
  <svg width="18" height="18" viewBox="0 0 24 24" {...stroke} aria-hidden="true">
    <path d="M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.6 6.5-10 6.5S2 12 2 12z" /><circle cx="12" cy="12" r="2.8" />{off && <path d="M4 4l16 16" />}
  </svg>
);

/** The Dotwork mark. */
export const Logo = ({ size = 38 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 338 338" fill="none" aria-hidden="true">
    <rect x="2.25" y="2.25" width="333" height="333" rx="166.5" strokeWidth="4.5" stroke="white"/>
    <rect x="54.8069" y="54.9687" width="227.784" height="227.783" strokeWidth="4.5" stroke="url(#fl-logo-grad)"/>
    <line x1="168.713" y1="55.6396" x2="168.713" y2="168.768" strokeWidth="4.5" stroke="white"/>
    <g clipPath="url(#fl-logo-clip)">
    <circle cx="168.713" cy="168.756" r="33.4688" strokeWidth="4.5" stroke="white"/>
    <circle cx="168.713" cy="168.756" r="2.25" fill="white"/>
    </g>
    <circle cx="185.468" cy="139.814" r="33.4688" strokeWidth="4.5" stroke="white"/>
    <circle cx="185.468" cy="139.814" r="1.6875" strokeWidth="1.125" stroke="white"/>
    <circle cx="135.243" cy="168.755" r="33.4688" strokeWidth="4.5" stroke="white"/>
    <circle cx="135.243" cy="168.755" r="1.6875" strokeWidth="1.125" stroke="white"/>
    <circle cx="152" cy="139.756" r="33.4688" strokeWidth="4.5" stroke="white"/>
    <circle cx="151.97" cy="197.745" r="33.4688" strokeWidth="4.5" stroke="white"/>
    <circle cx="151.97" cy="197.745" r="1.6875" strokeWidth="1.125" stroke="white"/>
    <circle cx="202.182" cy="168.826" r="33.4688" strokeWidth="4.5" stroke="white"/>
    <circle cx="202.182" cy="168.826" r="1.6875" strokeWidth="1.125" stroke="white"/>
    <circle cx="185.443" cy="197.803" r="33.4688" strokeWidth="4.5" stroke="white"/>
    <circle cx="168.714" cy="168.756" r="2.25" fill="white"/>
    <defs>
    <linearGradient id="fl-logo-grad" x1="168.699" y1="52.7187" x2="168.699" y2="285.002" gradientUnits="userSpaceOnUse">
    <stop stopColor="white"/>
    </linearGradient>
    <clipPath id="fl-logo-clip">
    <rect width="71.4375" height="71.4375" fill="white" transform="translate(204.494 133.099) rotate(90.0991)"/>
    </clipPath>
    </defs>
  </svg>
);

/** The white rabbit: a picture on a page that leads somewhere. */
export const Rabbit = ({ size = 20 }: { size?: number }) => <svg width={size} height={Math.round(size * 64 / 56.6)} viewBox="0 0 56.6 64" fill="currentColor" aria-hidden="true"><path d="M38.61 3.25 L38.17 3.14 L37.68 3.47 L36.83 6.50 L36.43 7.02 L35.85 7.25 L35.41 7.13 L34.98 6.79 L31.20 2.31 L30.77 2.06 L30.47 2.06 L30.10 2.31 L29.87 2.87 L29.17 8.10 L29.17 9.55 L29.40 11.01 L30.39 13.77 L33.30 18.13 L33.61 19.00 L33.82 20.31 L33.67 21.47 L33.57 25.39 L33.13 26.84 L32.22 28.15 L30.91 29.23 L29.75 29.71 L28.88 29.89 L27.71 29.89 L22.34 29.17 L20.45 29.10 L18.85 29.17 L16.96 29.44 L13.91 30.33 L11.15 31.64 L8.39 33.67 L5.69 36.58 L4.41 38.61 L3.47 40.50 L2.52 43.55 L2.00 47.04 L2.10 48.92 L2.64 51.98 L3.20 54.01 L3.83 55.46 L4.70 56.77 L5.49 57.64 L7.52 59.03 L12.17 60.73 L14.06 60.98 L25.97 61.73 L26.39 61.67 L26.72 61.42 L27.32 60.11 L27.34 59.09 L27.86 58.47 L31.20 57.70 L33.38 57.02 L34.25 57.27 L38.17 59.80 L39.05 60.22 L43.84 60.26 L44.42 60.11 L44.96 59.53 L45.06 58.80 L44.55 57.99 L40.40 55.17 L39.81 54.01 L39.92 52.85 L43.09 48.63 L44.05 46.89 L44.98 44.57 L45.73 41.37 L45.87 39.63 L45.73 36.72 L45.94 36.14 L46.75 35.62 L49.80 35.19 L51.10 34.69 L51.79 34.17 L52.49 33.38 L53.20 32.07 L54.11 30.91 L54.30 30.33 L54.15 29.89 L52.72 28.00 L48.59 20.74 L47.76 20.04 L46.89 19.58 L46.16 19.37 L43.69 19.06 L42.97 18.83 L42.45 18.42 L42.24 17.69 L42.53 15.80 L42.53 14.49 L42.18 12.46 L39.15 4.03 Z" /></svg>;

// ---------- every other icon the Studio uses ----------
const I = ({ d, size = 18, w = 1.6 }: { d: string[]; size?: number; w?: number }) => <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={w} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{d.map((x) => <path key={x} d={x} />)}</svg>;
type P = { size?: number };
export const More = ({ size = 18 }: P) => <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5.5" cy="12" r="1.6" /><circle cx="12" cy="12" r="1.6" /><circle cx="18.5" cy="12" r="1.6" /></svg>;
export const PageIcon = () => <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinejoin="round" aria-hidden="true"><path d="M4 1.8h5.4l2.8 2.9v9.5H4z" /><path d="M9.2 1.8v3.1h3" /></svg>;
export const Home = ({ size = 16 }: P) => <I size={size} w={1.8} d={['M4 11l8-7 8 7v9h-5.5v-6h-5v6H4z']} />;
export const Sliders = ({ size = 18 }: P) => <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M4 7h10M18 7h2M4 17h4M12 17h8" /><circle cx="16" cy="7" r="2" /><circle cx="10" cy="17" r="2" /></svg>;
export const LinkIcon = ({ size }: P) => <I size={size} d={['M10 14a4.5 4.5 0 0 0 6.4 0l3-3a4.5 4.5 0 0 0-6.4-6.4l-1.2 1.2', 'M14 10a4.5 4.5 0 0 0-6.4 0l-3 3a4.5 4.5 0 0 0 6.4 6.4l1.2-1.2']} />;
export const Sparkle = ({ size }: P) => <I size={size} d={['M12 3l1.7 4.6L18 9.3l-4.3 1.7L12 15.6l-1.7-4.6L6 9.3l4.3-1.7z', 'M18.5 15.5l.8 2.1 2.2.9-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.9z']} />;
export const Trash = ({ size }: P) => <I size={size} d={['M4 7h16M9 7V4.5h6V7M6.5 7l1 12.5h9l1-12.5M10 11v5M14 11v5']} />;
export const Close = ({ size }: P) => <I size={size} d={['M6 6l12 12M18 6L6 18']} />;
export const Send = ({ size = 16 }: P) => <I size={size} w={2} d={['M12 19V5M6 11l6-6 6 6']} />;
export const Chevron = ({ size = 16, to = 'down' }: P & { to?: 'down' | 'up' | 'left' | 'right' }) => <I size={size} w={1.8} d={[{ down: 'M6 9l6 6 6-6', up: 'M6 15l6-6 6 6', left: 'M15 5l-7 7 7 7', right: 'M9 5l7 7-7 7' }[to]]} />;
export const PlayPause = ({ playing, size = 20 }: P & { playing: boolean }) => <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">{playing ? <path d="M7 5h3.5v14H7zM13.5 5H17v14h-3.5z" /> : <path d="M7 4.5v15l13-7.5z" />}</svg>;
export const Clip = ({ size }: P) => <I size={size} d={['M20 11.5l-7.8 7.8a5 5 0 0 1-7.1-7.1l8.2-8.2a3.4 3.4 0 0 1 4.8 4.8l-8.1 8.1a1.8 1.8 0 0 1-2.5-2.5l7.4-7.4']} />;
export const Upload = ({ size }: P) => <I size={size} d={['M12 15V4M7.5 8.5L12 4l4.5 4.5', 'M5 15v3.5A1.5 1.5 0 0 0 6.5 20h11a1.500 1.500 0 0 0 1.500-1.500V15']} />;
