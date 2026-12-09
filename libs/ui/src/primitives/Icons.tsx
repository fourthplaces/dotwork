/* Minimal 1.5px stroke monochrome SVG icons (no emojis or uneven Unicode glyphs) */

export function IconPlay() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true" data-icon="play">
      <path d="M4.5 3.2v9.6L12.5 8 4.5 3.2z" />
    </svg>
  );
}

export function IconPause() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true" data-icon="pause">
      <rect x="4" y="3" width="2.6" height="10" rx="0.8" />
      <rect x="9.4" y="3" width="2.6" height="10" rx="0.8" />
    </svg>
  );
}

export function IconComment() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" data-icon="comment-bubble">
      <path d="M2.5 3.8A1.8 1.8 0 0 1 4.3 2h7.4a1.8 1.8 0 0 1 1.8 1.8v5.4a1.8 1.8 0 0 1-1.8 1.8H6.5L3 13.8V11H4.3A1.8 1.8 0 0 1 2.5 9.2V3.8z" />
    </svg>
  );
}

export function IconPencil() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" data-icon="pencil-doodle">
      <path d="M11.3 2.3a1.5 1.5 0 0 1 2.1 2.1l-7.8 7.8-2.9.8.8-2.9 7.8-7.8z" />
    </svg>
  );
}

export function IconCode() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M5.5 4.5L2 8l3.5 3.5M10.5 4.5L14 8l-3.5 3.5" />
    </svg>
  );
}

export function IconReset() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M3 8a5 5 0 1 0 1.4-3.5L3 6" />
      <path d="M3 2.8V6h3.2" />
    </svg>
  );
}

export function IconArrowLeft() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M10.5 3.5L6 8l4.5 4.5" />
    </svg>
  );
}

export function IconArrowUp() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M8 12.5V3.5M4 7.5L8 3.5l4 4" />
    </svg>
  );
}

export function IconEye({ hidden }: { hidden: boolean }) {
  return hidden ? (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M2 2l12 12" />
      <path d="M6.4 6.5a2.2 2.2 0 0 0 3.1 3.1" />
      <path d="M1.8 8c1.4-2.4 3.6-3.8 6.2-3.8 1 0 1.9.2 2.8.6M14.2 8c-.6 1.1-1.5 2-2.6 2.7" />
    </svg>
  ) : (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M1.8 8C3.2 5.4 5.4 4.2 8 4.2s4.8 1.2 6.2 3.8c-1.4 2.6-3.6 3.8-6.2 3.8S3.2 10.6 1.8 8z" />
      <circle cx="8" cy="8" r="2" />
    </svg>
  );
}

export function IconPanelLeft() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="2" y="2.5" width="12" height="11" rx="2" />
      <path d="M6 2.5v11" />
    </svg>
  );
}

export function IconPanelRight() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="2" y="2.5" width="12" height="11" rx="2" />
      <path d="M10 2.5v11" />
    </svg>
  );
}

export function IconMinus() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" aria-hidden="true">
      <path d="M3.5 8h9" />
    </svg>
  );
}

export function IconPlus() {
  return (
    <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" aria-hidden="true">
      <path d="M8 3.5v9M3.5 8h9" />
    </svg>
  );
}

export function IconCheck() {
  return (
    <svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M3.5 8.5L6.5 11.5L12.5 4.5" />
    </svg>
  );
}

export function IconClose() {
  return (
    <svg width="10" height="10" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" aria-hidden="true">
      <path d="M4 4l8 8M12 4l-8 8" />
    </svg>
  );
}

export function IconChevron({ open }: { open: boolean }) {
  return (
    <svg
      width="11"
      height="11"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      style={{ transform: open ? 'rotate(90deg)' : 'rotate(0deg)', transition: 'transform 120ms ease' }}
    >
      <path d="M6 3.5L10.5 8 6 12.5" />
    </svg>
  );
}

export function IconTrash() {
  return (
    <svg width="12.5" height="12.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M2.8 4.2h10.4M6.2 4.2V3a1 1 0 0 1 1-1h1.6a1 1 0 0 1 1 1v1.2M4.5 4.2l.6 8.5a1 1 0 0 0 1 .9h3.8a1 1 0 0 0 1-.9l.6-8.5" />
    </svg>
  );
}

export function IconHome() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M2.5 7.2L8 2.5l5.5 4.7" />
      <path d="M4 6.2V13a.8.8 0 0 0 .8.8h6.4a.8.8 0 0 0 .8-.8V6.2" />
    </svg>
  );
}

export function IconExpand() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M10 2.5h3.5V6M6 13.5H2.5V10M13.5 2.5L9.2 6.8M2.5 13.5l4.3-4.3" />
    </svg>
  );
}

export function IconArrowRight() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M5.5 3.5L10 8l-4.5 4.5" />
    </svg>
  );
}

export function IconUndo() {
  return (
    <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M5.5 4L2.5 7l3 3" />
      <path d="M3 7h6.5a3.5 3.5 0 1 1 0 7H7.5" />
    </svg>
  );
}

export function IconRedo() {
  return (
    <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M10.5 4l3 3-3 3" />
      <path d="M13 7H6.5a3.5 3.5 0 1 0 0 7h2" />
    </svg>
  );
}

export function IconSearch() {
  return (
    <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <circle cx="7.2" cy="7.2" r="4.5" />
      <path d="M10.8 10.8L14 14" />
    </svg>
  );
}

export function IconHistory() {
  return (
    <svg width="12.5" height="12.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" data-icon="history">
      <path d="M2.6 8a5.4 5.4 0 1 0 1.4-3.6L2.6 5.8" />
      <path d="M2.6 2.9v2.9h2.9" />
      <path d="M8 5.2V8l2 1.3" />
    </svg>
  );
}

/** Semantic monochrome stroke icons for declarative engine `CanvasToolSpec` toolbar buttons. */
export function IconCanvasTool({ icon }: { icon?: string }) {
  const key = (icon ?? '').trim().toLowerCase();
  const base = {
    width: 15,
    height: 15,
    viewBox: '0 0 16 16',
    fill: 'none',
    stroke: 'currentColor',
    strokeWidth: 1.4,
    strokeLinecap: 'round' as const,
    strokeLinejoin: 'round' as const,
    'aria-hidden': true as const,
    'data-icon': `tool-${key || 'generic'}`,
  };

  switch (key) {
    case 'select':
    case 'pointer':
      return (
        <svg {...base}>
          <path d="M3.5 2.4l8.8 5.2-3.9.9-1.9 3.6-3-9.7z" />
        </svg>
      );
    case 'frame':
      return (
        <svg {...base}>
          <path d="M5 2v12M11 2v12M2 5h12M2 11h12" />
        </svg>
      );
    case 'card':
    case 'stack':
      return (
        <svg {...base}>
          <rect x="2.5" y="2.5" width="11" height="11" rx="2.2" />
          <path d="M5 6.2h6M5 9.6h4" />
        </svg>
      );
    case 'row':
      return (
        <svg {...base}>
          <rect x="2.5" y="3.2" width="11" height="9.6" rx="2.2" />
          <path d="M8 3.2v9.6" />
        </svg>
      );
    case 'box':
    case 'rect':
    case 'rectangle':
      return (
        <svg {...base}>
          <rect x="2.7" y="3.2" width="10.6" height="9.6" rx="1.8" />
        </svg>
      );
    case 'text':
    case 'type':
      return (
        <svg {...base}>
          <path d="M3.5 4.2V3h9v1.2M8 3v10M5.8 13h4.4" />
        </svg>
      );
    case 'image':
    case 'photo':
      return (
        <svg {...base}>
          <rect x="2.4" y="2.8" width="11.2" height="10.4" rx="2" />
          <circle cx="6" cy="6.2" r="1" fill="currentColor" stroke="none" />
          <path d="M3.2 11.4l2.9-3 2.1 2 1.8-1.8 2.8 2.8" />
        </svg>
      );
    case 'icon':
    case 'symbol':
      return (
        <svg {...base}>
          <rect x="2.6" y="2.6" width="4.4" height="4.4" rx="1.2" />
          <circle cx="11.2" cy="4.8" r="2.2" />
          <path d="M4.8 9.2l2.3 4.2H2.5l2.3-4.2z" />
          <rect x="9" y="9" width="4.4" height="4.4" rx="1.2" />
        </svg>
      );
    case 'brush':
    case 'paint':
      return (
        <svg {...base}>
          <path d="M12.6 2.6a1.5 1.5 0 0 1 0 2.1L7.3 10l-2.1-2.1 5.3-5.3a1.5 1.5 0 0 1 2.1 0z" />
          <path d="M5.2 7.9c-1.4.4-2.1 1.5-2.2 3.1-.1.8-.5 1.3-1 1.6 1.5.5 3.6.3 4.7-.8.6-.6.9-1.2.6-1.8" />
        </svg>
      );
    case 'flow':
    case 'flow-guide':
      return (
        <svg {...base}>
          <path d="M2.2 11.2c2-3.8 4.4-5.4 7-4.2 1.6.7 2.8.2 4.3-2.2" />
          <path d="M10.7 4.4l2.9.2-.3 2.9" />
          <path d="M2.5 6.8c1.4-1.5 2.8-2 4.4-1.5" opacity="0.55" />
        </svg>
      );
    case 'emitter':
    case 'particles':
      return (
        <svg {...base}>
          <circle cx="8" cy="8" r="2.1" />
          <path d="M8 2.2v1.8M8 12v1.8M2.2 8H4M12 8h1.8M3.9 3.9l1.3 1.3M10.8 10.8l1.3 1.3M12.1 3.9l-1.3 1.3M5.2 10.8l-1.3 1.3" />
        </svg>
      );
    case 'hand':
    case 'pan':
      return (
        <svg {...base}>
          <path d="M6.2 8.2V3.8a.9.9 0 0 1 1.8 0v3.4M8 4.2a.9.9 0 0 1 1.8 0v3.3M9.8 5.2a.9.9 0 0 1 1.8 0v3.7a4 4 0 0 1-4 4H7a3.5 3.5 0 0 1-3.1-1.9L2.8 8.7a.9.9 0 0 1 1.5-.9L6.2 9.4" />
        </svg>
      );
    case 'roll':
      return (
        <svg {...base}>
          <rect x="2.8" y="2.8" width="10.4" height="10.4" rx="2.2" />
          <circle cx="5.8" cy="5.8" r="0.9" fill="currentColor" stroke="none" />
          <circle cx="10.2" cy="5.8" r="0.9" fill="currentColor" stroke="none" />
          <circle cx="8" cy="8" r="0.9" fill="currentColor" stroke="none" />
          <circle cx="5.8" cy="10.2" r="0.9" fill="currentColor" stroke="none" />
          <circle cx="10.2" cy="10.2" r="0.9" fill="currentColor" stroke="none" />
        </svg>
      );
    case 'shape':
      return (
        <svg {...base}>
          <circle cx="6.3" cy="6.3" r="3.3" />
          <rect x="7" y="7" width="6.2" height="6.2" rx="1.2" />
        </svg>
      );
    case 'pen':
    case 'path':
      return (
        <svg {...base}>
          <path d="M11.6 2.4l2 2-3.4 3.4-2-2 3.4-3.4zM8.2 5.8L3.4 12.6l6.8-4.8" />
          <circle cx="6.2" cy="9.8" r="0.8" fill="currentColor" stroke="none" />
        </svg>
      );
    default:
      return (
        <svg {...base}>
          <rect x="3" y="3" width="10" height="10" rx="2.4" />
          <path d="M8 5.6v4.8M5.6 8h4.8" />
        </svg>
      );
  }
}

/** Semantic monochrome stroke icons for Studio's Unified Morphing Control Bar lenses. */
export function IconDockLens({ icon }: { icon?: string }) {
  const key = (icon ?? '').trim().toLowerCase();
  const base = {
    width: 15,
    height: 15,
    viewBox: '0 0 16 16',
    fill: 'none',
    stroke: 'currentColor',
    strokeWidth: 1.45,
    strokeLinecap: 'round' as const,
    strokeLinejoin: 'round' as const,
    'aria-hidden': true,
    'data-lens-icon': key || 'custom',
  };

  switch (key) {
    case 'canvas':
      return (
        <svg {...base}>
          <path d="M4.5 2.5v11M11.5 2.5v11M2.5 4.5h11M2.5 11.5h11" />
        </svg>
      );
    case 'animate':
      return (
        <svg {...base}>
          <path d="M2.2 8h2.6M11.2 8h2.6" />
          <path d="M8 4.4L11.2 8 8 11.6 4.8 8 8 4.4z" />
        </svg>
      );
    case 'direct':
      return (
        <svg {...base}>
          <path d="M8 2.2l1.35 4.05L13.4 7.6l-4.05 1.35L8 13l-1.35-4.05L2.6 7.6l4.05-1.35L8 2.2z" />
        </svg>
      );
    default:
      return <IconCanvasTool icon={icon} />;
  }
}
