/* Canonical Lucide SVG icons backed 100% by Paperclip `kit-icons.pc` (single stroke weight & size ladder) */
import {
  IconBox as KitIconBox,
  IconCheck as KitIconCheck,
  IconChevronLeft as KitIconChevronLeft,
  IconChevronRight as KitIconChevronRight,
  IconClose as KitIconClose,
  IconCode as KitIconCode,
  IconComment as KitIconComment,
  IconEye as KitIconEye,
  IconEyeOff as KitIconEyeOff,
  IconFrame as KitIconFrame,
  IconHistory as KitIconHistory,
  IconHome as KitIconHome,
  IconImage as KitIconImage,
  IconMinus as KitIconMinus,
  IconMotion as KitIconMotion,
  IconPanelLeft as KitIconPanelLeft,
  IconPanelRight as KitIconPanelRight,
  IconPause as KitIconPause,
  IconPencil as KitIconPencil,
  IconPlay as KitIconPlay,
  IconPlus as KitIconPlus,
  IconPointer as KitIconPointer,
  IconRedo as KitIconRedo,
  IconSearch as KitIconSearch,
  IconSparkles as KitIconSparkles,
  IconTrash as KitIconTrash,
  IconType as KitIconType,
  IconUndo as KitIconUndo,
} from '../studio-ui.dotproj/pc/kit-icons.pc.tsx';

export function IconPlay() {
  return <KitIconPlay size="sm" root={{ 'data-icon': 'play' }} />;
}

export function IconPause() {
  return <KitIconPause size="sm" root={{ 'data-icon': 'pause' }} />;
}

export function IconComment() {
  return <KitIconComment size="sm" root={{ 'data-icon': 'comment-bubble' }} />;
}

export function IconPencil() {
  return <KitIconPencil size="sm" root={{ 'data-icon': 'pencil-doodle' }} />;
}

export function IconCode() {
  return <KitIconCode size="sm" />;
}

export function IconReset() {
  return <KitIconUndo size="sm" />;
}

export function IconArrowLeft() {
  return <KitIconChevronLeft size="xs" />;
}

export function IconArrowUp() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M8 12.5V3.5M4 7.5L8 3.5l4 4" />
    </svg>
  );
}

export function IconEye({ hidden }: { hidden: boolean }) {
  return hidden ? <KitIconEyeOff size="xs" /> : <KitIconEye size="xs" />;
}

export function IconPanelLeft() {
  return <KitIconPanelLeft size="sm" />;
}

export function IconPanelRight() {
  return <KitIconPanelRight size="sm" />;
}

export function IconMinus() {
  return <KitIconMinus size="xs" />;
}

export function IconPlus() {
  return <KitIconPlus size="xs" />;
}

export function IconCheck() {
  return <KitIconCheck size="xs" />;
}

export function IconClose() {
  return <KitIconClose size="xs" />;
}

export function IconChevron({ open }: { open: boolean }) {
  return (
    <KitIconChevronRight
      size="xs"
      root={{
        style: {
          transform: open ? 'rotate(90deg)' : 'rotate(0deg)',
          transition: 'transform 120ms ease',
        },
      }}
    />
  );
}

export function IconTrash() {
  return <KitIconTrash size="xs" />;
}

export function IconHome() {
  return <KitIconHome size="sm" />;
}

export function IconExpand() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M10 2.5h3.5V6M6 13.5H2.5V10M13.5 2.5L9.2 6.8M2.5 13.5l4.3-4.3" />
    </svg>
  );
}

export function IconArrowRight() {
  return <KitIconChevronRight size="xs" />;
}

export function IconUndo() {
  return <KitIconUndo size="sm" />;
}

export function IconRedo() {
  return <KitIconRedo size="sm" />;
}

export function IconSearch() {
  return <KitIconSearch size="xs" />;
}

export function IconHistory() {
  return <KitIconHistory size="sm" root={{ 'data-icon': 'history' }} />;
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
      return <KitIconPointer size="sm" root={{ 'data-icon': `tool-${key || 'generic'}` }} />;
    case 'frame':
      return <KitIconFrame size="sm" root={{ 'data-icon': `tool-${key || 'generic'}` }} />;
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
      return <KitIconBox size="sm" root={{ 'data-icon': `tool-${key || 'generic'}` }} />;
    case 'text':
    case 'type':
      return <KitIconType size="sm" root={{ 'data-icon': `tool-${key || 'generic'}` }} />;
    case 'image':
    case 'photo':
      return <KitIconImage size="sm" root={{ 'data-icon': `tool-${key || 'generic'}` }} />;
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

  switch (key) {
    case 'canvas':
      return <KitIconFrame size="sm" root={{ 'data-lens-icon': 'canvas' }} />;
    case 'animate':
      return <KitIconMotion size="sm" root={{ 'data-lens-icon': 'animate' }} />;
    case 'direct':
      return <KitIconSparkles size="sm" root={{ 'data-lens-icon': 'direct' }} />;
    default:
      return <IconCanvasTool icon={icon} />;
  }
}
