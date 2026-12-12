import { memo, useCallback, useMemo, useRef, useState } from 'react';
import type {
  ComponentPreviewProvider,
  DropSource,
} from '@dotwork/stage-protocol';
import { GlobalKeyListener } from '../../primitives/AnchoredPopover.tsx';
import {
  KitBadge,
  KitDivider,
  KitIconButton,
  KitKbd,
  KitText,
} from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import {
  KitMenuLabel,
  KitTreeRow,
} from '../../studio-ui.dotproj/pc/kit-chrome.pc.tsx';
import {
  IconComponent,
  IconFile,
  IconFolder,
  IconFolderOpen,
  IconPlus,
  IconSearch,
  IconSliders,
  IconSparkles,
  IconToken,
} from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';
import {
  SpotlightAskAiBtn,
  SpotlightBackdrop,
  SpotlightFooter,
  SpotlightHeader,
  SpotlightListPane,
  SpotlightModal,
  SpotlightPreviewPane,
  SpotlightPreviewStage,
  SpotlightRow,
  SpotlightSplit,
} from '../../studio-ui.dotproj/pc/modals.pc.tsx';
import { ComponentLivePreviewImage } from '../panels/ComponentPreviewTile.tsx';
import { DOTWORK_COMPONENT_DRAG_MIME } from '../stage/ToolsLayer.tsx';
import {
  buildQuickFindIndex,
  searchQuickFindIndex,
  type SearchBucketId,
} from './quickFindIndex.ts';

export type QuickFindItemKind = 'component' | 'file' | 'folder' | 'token' | 'command';

export interface QuickFindItem {
  id: string;
  kind: QuickFindItemKind;
  name: string;
  /** Primary file or folder path relative to project root. */
  path: string;
  /** Short secondary label shown on the trailing edge of the row. */
  subtitle?: string;
  /** Target engine/platform (`html`, `swiftui`, `any`, etc.). */
  target?: string;
  /** For tokens: resolved value (e.g. `#85aed1`, `14px`). For commands: TOML snippet / action key. */
  tokenValue?: string;
  /** For commands / AI Standards: human-readable description shown in the Spotlight preview pane. */
  description?: string;
  /** For commands / AI Standards: live state pill (e.g. `"AA+"`, `"On"`, `"Off"`, `"⌘,"`). */
  statusBadge?: string;
  /** For commands / AI Standards: true when enabled/active. */
  statusActive?: boolean;
  /** For commands: keep Spotlight open after executing (e.g. cycling a dial). */
  keepOpenOnSelect?: boolean;
  /** Extra search terms matched in Spotlight (e.g. `"a11y"`, `"wcag"`, `"lint"`, `"contrast"`). */
  keywords?: string[];
  /** Optional explicit semantic concept buckets (`a11y`, `properties`, `colors`, `craft`, etc.). */
  buckets?: SearchBucketId[];
  /** For files: exported components/styles/tokens inside this file. */
  fileExports?: Array<{ kind: 'component' | 'token' | 'style'; name: string; detail?: string }>;
  /** For folders: immediate child files inside this folder. */
  folderChildren?: Array<{ name: string; path: string; isTokenFile?: boolean; countLabel?: string }>;
  /** For components: usage count across project if known. */
  usageCount?: number;
}

export interface QuickFindModalProps {
  open: boolean;
  items: QuickFindItem[];
  previewProvider?: ComponentPreviewProvider | null;
  previewRevision?: number;
  defaultTargetId?: string;
  /** Optional initial query pre-populated when opening Spotlight (e.g. `"AI Standards"` for `⌘,`). */
  initialQuery?: string;
  /** Optional global `⌘/` & `⌘K` toggle handler owned by the audited key listener boundary. */
  onToggleOpen?: () => void;
  onClose: () => void;
  /** Click or Enter: ALWAYS goes directly to source (Component def, File, Folder, Token def). */
  onGoToSource: (item: QuickFindItem) => void;
  /** `+` icon or Cmd+Enter: ONLY available on Components & Tokens (Insert instance / Apply token). */
  onUseItem?: (item: QuickFindItem) => void;
  /** Drag-through-Spotlight: fades modal out while dragging a Component onto the live canvas. */
  onDragStartItem?: (source: DropSource) => void;
  onDragEndItem?: () => void;
  /** Always-present `Ask AI` action inside the Spotlight header. */
  onAskAi?: (prompt: string) => void;
  /** Optional custom interactive right-pane renderer for `command` items (AI Standards, Properties, etc.). */
  renderCommandPreview?: (item: QuickFindItem, query: string) => React.ReactNode;
  /** Optional `⌘,` shortcut handler that opens Spotlight directly onto `AI Standards`. */
  onOpenSettingsShortcut?: () => void;
  /** Optional portable ranking engine (e.g. Rust `dotwork-designer-core` WASM `searchQuickFindCore`). */
  searchItems?: (items: readonly QuickFindItem[], query: string) => QuickFindItem[];
}

function isCssColor(value?: string): boolean {
  if (!value) return false;
  const v = value.trim().toLowerCase();
  return (
    v.startsWith('#') ||
    v.startsWith('rgb(') ||
    v.startsWith('rgba(') ||
    v.startsWith('hsl(') ||
    v.startsWith('hsla(') ||
    v.startsWith('oklch(')
  );
}

interface ParsedRgba {
  r: number;
  g: number;
  b: number;
  a: number;
}

function clampByte(n: number): number {
  return Math.max(0, Math.min(255, n));
}

function parseAlphaToken(raw?: string): number {
  if (!raw) return 1;
  const t = raw.trim();
  if (t.endsWith('%')) {
    const pct = Number(t.slice(0, -1));
    return Number.isFinite(pct) ? Math.max(0, Math.min(1, pct / 100)) : 1;
  }
  const n = Number(t);
  return Number.isFinite(n) ? Math.max(0, Math.min(1, n)) : 1;
}

function hslToRgb(hDeg: number, sPct: number, lPct: number): [number, number, number] {
  const h = (((hDeg % 360) + 360) % 360) / 360;
  const s = Math.max(0, Math.min(1, sPct / 100));
  const l = Math.max(0, Math.min(1, lPct / 100));
  if (s === 0) {
    const v = Math.round(l * 255);
    return [v, v, v];
  }
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  const hue2rgb = (t: number) => {
    let x = t;
    if (x < 0) x += 1;
    if (x > 1) x -= 1;
    if (x < 1 / 6) return p + (q - p) * 6 * x;
    if (x < 1 / 2) return q;
    if (x < 2 / 3) return p + (q - p) * (2 / 3 - x) * 6;
    return p;
  };
  return [
    Math.round(hue2rgb(h + 1 / 3) * 255),
    Math.round(hue2rgb(h) * 255),
    Math.round(hue2rgb(h - 1 / 3) * 255),
  ];
}

function parseCssColorToRgba(value?: string): ParsedRgba | null {
  if (!value) return null;
  const v = value.trim();

  // #rgb, #rgba, #rrggbb, #rrggbbaa
  const hexMatch = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(v);
  if (hexMatch) {
    const raw = hexMatch[1]!;
    if (raw.length === 3 || raw.length === 4) {
      const r = parseInt(`${raw[0]}${raw[0]}`, 16);
      const g = parseInt(`${raw[1]}${raw[1]}`, 16);
      const b = parseInt(`${raw[2]}${raw[2]}`, 16);
      const a = raw.length === 4 ? parseInt(`${raw[3]}${raw[3]}`, 16) / 255 : 1;
      return { r, g, b, a };
    }
    const r = parseInt(raw.slice(0, 2), 16);
    const g = parseInt(raw.slice(2, 4), 16);
    const b = parseInt(raw.slice(4, 6), 16);
    const a = raw.length === 8 ? parseInt(raw.slice(6, 8), 16) / 255 : 1;
    return { r, g, b, a };
  }

  // rgb(...) / rgba(...)
  const rgbMatch = /^rgba?\(\s*([^)]+)\s*\)$/i.exec(v);
  if (rgbMatch) {
    const inner = rgbMatch[1]!.replace(/\s*\/\s*/, ',');
    const parts = inner.includes(',')
      ? inner.split(',').map((s) => s.trim())
      : inner.split(/\s+/).filter(Boolean);
    if (parts.length >= 3) {
      const parseChannel = (tok: string) => {
        if (tok.endsWith('%')) return clampByte((Number(tok.slice(0, -1)) / 100) * 255);
        return clampByte(Number(tok));
      };
      const r = parseChannel(parts[0]!);
      const g = parseChannel(parts[1]!);
      const b = parseChannel(parts[2]!);
      const a = parseAlphaToken(parts[3]);
      if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) {
        return { r, g, b, a };
      }
    }
  }

  // hsl(...) / hsla(...)
  const hslMatch = /^hsla?\(\s*([^)]+)\s*\)$/i.exec(v);
  if (hslMatch) {
    const inner = hslMatch[1]!.replace(/\s*\/\s*/, ',');
    const parts = inner.includes(',')
      ? inner.split(',').map((s) => s.trim())
      : inner.split(/\s+/).filter(Boolean);
    if (parts.length >= 3) {
      const h = Number(parts[0]!.replace(/deg$/i, ''));
      const s = Number(parts[1]!.replace(/%$/, ''));
      const l = Number(parts[2]!.replace(/%$/, ''));
      const a = parseAlphaToken(parts[3]);
      if (Number.isFinite(h) && Number.isFinite(s) && Number.isFinite(l)) {
        const [r, g, b] = hslToRgb(h, s, l);
        return { r, g, b, a };
      }
    }
  }

  return null;
}

function relativeLuminance(r: number, g: number, b: number): number {
  const toLinear = (c255: number) => {
    const c = clampByte(c255) / 255;
    return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * toLinear(r) + 0.7152 * toLinear(g) + 0.0722 * toLinear(b);
}

function computeSwatchContrast(value?: string): {
  fg: string;
  fgMuted: string;
  badgeBg: string;
  isTranslucent: boolean;
  alphaPct: number;
  contrastLabel: string;
} {
  const isLightTheme =
    typeof document !== 'undefined' &&
    (document.documentElement.getAttribute('data-pc-variant') ?? '').includes('light');
  const backdrop = isLightTheme ? { r: 244, g: 246, b: 249 } : { r: 20, g: 23, b: 28 };
  const parsed = parseCssColorToRgba(value);
  if (!parsed) {
    return {
      fg: isLightTheme ? '#11151a' : '#f4f7fb',
      fgMuted: isLightTheme ? 'rgba(17, 21, 26, 0.72)' : 'rgba(244, 247, 251, 0.76)',
      badgeBg: isLightTheme ? 'rgba(17, 21, 26, 0.08)' : 'rgba(255, 255, 255, 0.12)',
      isTranslucent: false,
      alphaPct: 100,
      contrastLabel: 'AA',
    };
  }

  // Alpha-composite over the actual Studio surface so translucent tokens (`rgba(...)`) compute true contrast.
  const cr = parsed.r * parsed.a + backdrop.r * (1 - parsed.a);
  const cg = parsed.g * parsed.a + backdrop.g * (1 - parsed.a);
  const cb = parsed.b * parsed.a + backdrop.b * (1 - parsed.a);
  const lum = relativeLuminance(cr, cg, cb);

  const whiteLum = 1.0;
  const darkLum = relativeLuminance(17, 21, 26); // #11151a
  const contrastWhite = (whiteLum + 0.05) / (lum + 0.05);
  const contrastDark = (lum + 0.05) / (darkLum + 0.05);
  const useLightText = contrastWhite >= contrastDark;
  const ratio = Math.max(contrastWhite, contrastDark);

  return {
    fg: useLightText ? '#ffffff' : '#11151a',
    fgMuted: useLightText ? 'rgba(255, 255, 255, 0.78)' : 'rgba(17, 21, 26, 0.72)',
    badgeBg: useLightText ? 'rgba(0, 0, 0, 0.22)' : 'rgba(255, 255, 255, 0.36)',
    isTranslucent: parsed.a < 0.98,
    alphaPct: Math.round(parsed.a * 100),
    contrastLabel: `${ratio.toFixed(1)}:1`,
  };
}

const QuickFindRow = memo(function QuickFindRow(props: {
  item: QuickFindItem;
  idx: number;
  isActive: boolean;
  usable: boolean;
  canRunUse: boolean;
  onHover: (idx: number) => void;
  onSelect: (item: QuickFindItem) => void;
  onUse: (item: QuickFindItem) => void;
  onDragStart: (e: React.DragEvent, item: QuickFindItem) => void;
  onDragEnd: () => void;
}) {
  const {
    item,
    idx,
    isActive,
    usable,
    canRunUse,
    onHover,
    onSelect,
    onUse,
    onDragStart,
    onDragEnd,
  } = props;
  const draggable = item.kind === 'component';

  return (
    <SpotlightRow
      tone={isActive ? 'active' : 'default'}
      root={{
        'data-testid': `quick-find-row-${item.kind}-${item.name}`,
        draggable,
        onMouseEnter: () => onHover(idx),
        onClick: () => onSelect(item),
        onDragStart: draggable ? (e) => onDragStart(e, item) : undefined,
        onDragEnd: draggable ? onDragEnd : undefined,
      }}
      icon={
        item.kind === 'component' ? (
          <IconComponent size="sm" />
        ) : item.kind === 'folder' ? (
          isActive ? (
            <IconFolderOpen size="sm" />
          ) : (
            <IconFolder size="sm" />
          )
        ) : item.kind === 'token' ? (
          isCssColor(item.tokenValue) ? (
            <span
              style={{
                width: 14,
                height: 14,
                borderRadius: 4,
                background: item.tokenValue,
                border: '1px solid var(--dw-borderStrong, rgba(255,255,255,0.18))',
                flexShrink: 0,
              }}
            />
          ) : (
            <IconToken size="sm" />
          )
        ) : item.kind === 'command' ? (
          <IconSliders size="sm" />
        ) : (
          <IconFile size="sm" />
        )
      }
      label={
        <span
          style={{
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
            color:
              isActive && item.kind === 'component'
                ? 'var(--dw-prop, #c2ade0)'
                : isActive && (item.kind === 'token' || item.kind === 'command')
                  ? 'var(--dw-accent, #85aed1)'
                  : undefined,
          }}
        >
          {item.name}
        </span>
      }
      trailing={
        item.kind === 'command' && item.statusBadge ? (
          <KitBadge tone={item.statusActive ? 'live' : 'neutral'}>{item.statusBadge}</KitBadge>
        ) : isActive && usable && canRunUse ? (
          <KitIconButton
            size="xs"
            tone="accent"
            root={{
              'data-testid': `quick-find-use-${item.name}`,
              title:
                item.kind === 'component'
                  ? 'Insert on canvas (⌘↵) or drag'
                  : 'Apply token to selection (⌘↵)',
              onClick: (e) => {
                e.stopPropagation();
                onUse(item);
              },
            }}
          >
            <IconPlus size="xs" />
          </KitIconButton>
        ) : item.subtitle ? (
          <KitText role="small" tone="faint">
            {item.subtitle}
          </KitText>
        ) : null
      }
    />
  );
});

function ComponentLivePreview(props: {
  item: QuickFindItem;
  previewProvider?: ComponentPreviewProvider | null;
  previewRevision?: number;
  defaultTargetId: string;
}) {
  const { item, previewProvider, previewRevision, defaultTargetId } = props;
  return (
    <SpotlightPreviewStage>
      <ComponentLivePreviewImage
        componentId={item.id}
        file={item.path}
        name={item.name}
        targetId={item.target ?? defaultTargetId}
        previewProvider={previewProvider}
        previewRevision={previewRevision}
        width={340}
        height={196}
        debounceMs={60}
        fallback={
          <div
            style={{
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              gap: 8,
              color: 'var(--dw-inkMuted, var(--dw-muted))',
              textAlign: 'center',
            }}
          >
            <IconComponent size="md" />
            <KitText role="body" tone="primary" weight="semibold">
              {item.name}
            </KitText>
            <KitText role="small" tone="faint">
              {item.path}
            </KitText>
          </div>
        }
      />
    </SpotlightPreviewStage>
  );
}

export function QuickFindModal(props: QuickFindModalProps) {
  const {
    open,
    items,
    previewProvider,
    previewRevision,
    defaultTargetId = 'html',
    initialQuery = '',
    onToggleOpen,
    onClose,
    onGoToSource,
    onUseItem,
    onDragStartItem,
    onDragEndItem,
    onAskAi,
    renderCommandPreview,
    onOpenSettingsShortcut,
    searchItems,
  } = props;

  const [query, setQuery] = useState(initialQuery);
  const [aiMode, setAiMode] = useState(false);
  const [activeIndex, setActiveIndex] = useState(0);
  const [dragging, setDragging] = useState(false);
  const inputRef = useRef<HTMLInputElement | null>(null);

  const resetAndClose = useCallback(() => {
    setQuery('');
    setAiMode(false);
    setActiveIndex(0);
    setDragging(false);
    onClose();
  }, [onClose]);

  const searchIndex = useMemo(
    () => (searchItems ? null : buildQuickFindIndex(items)),
    [items, searchItems],
  );

  const sections = useMemo(() => {
    const scored = searchItems
      ? searchItems(items, query)
      : searchQuickFindIndex(searchIndex!, query).map((entry) => entry.item);

    const commands = scored.filter((i) => i.kind === 'command').slice(0, query.trim() ? 10 : 4);
    const components = scored.filter((i) => i.kind === 'component').slice(0, 14);
    const foldersAndFiles = scored
      .filter((i) => i.kind === 'folder' || i.kind === 'file')
      .slice(0, 14);
    const tokens = scored.filter((i) => i.kind === 'token').slice(0, 14);

    const out: Array<{ id: string; title: string; items: QuickFindItem[] }> = [];
    if (query.trim() && commands.length > 0) {
      out.push({ id: 'commands', title: 'AI STANDARDS & COMMANDS', items: commands });
    }
    if (components.length > 0) out.push({ id: 'components', title: 'COMPONENTS', items: components });
    if (foldersAndFiles.length > 0)
      out.push({ id: 'files', title: 'FOLDERS & FILES', items: foldersAndFiles });
    if (tokens.length > 0) out.push({ id: 'tokens', title: 'TOKENS', items: tokens });
    if (!query.trim() && commands.length > 0) {
      out.push({ id: 'commands', title: 'AI STANDARDS & COMMANDS', items: commands });
    }
    return out;
  }, [items, query, searchIndex, searchItems]);

  const flatItems = useMemo(() => sections.flatMap((s) => s.items), [sections]);

  const safeIndex = flatItems.length > 0 ? Math.min(activeIndex, flatItems.length - 1) : -1;
  const activeItem = safeIndex >= 0 ? flatItems[safeIndex]! : null;

  const canUseItem = (item: QuickFindItem | null): boolean =>
    Boolean(item && (item.kind === 'component' || item.kind === 'token'));

  const triggerAskAi = useCallback(() => {
    const trimmed = query.trim();
    if (!onAskAi) {
      setAiMode((v) => !v);
      return;
    }
    if (trimmed) {
      onAskAi(trimmed);
      resetAndClose();
      return;
    }
    setAiMode((prev) => !prev);
    inputRef.current?.focus();
  }, [onAskAi, query, resetAndClose]);

  const handleDragStart = useCallback(
    (e: React.DragEvent, item: QuickFindItem) => {
      if (item.kind !== 'component') return;
      const source: DropSource = {
        kind: 'component',
        id: item.id,
        file: item.path,
        name: item.name,
        target: item.target ?? defaultTargetId,
        isPublic: true,
      };
      setDragging(true);
      try {
        e.dataTransfer.effectAllowed = 'copy';
        e.dataTransfer.setData(DOTWORK_COMPONENT_DRAG_MIME, JSON.stringify(source));
        e.dataTransfer.setData('text/plain', item.name);
      } catch {
        // Ignore restricted drag environments
      }
      onDragStartItem?.(source);
    },
    [defaultTargetId, onDragStartItem],
  );

  const handleDragEnd = useCallback(() => {
    setDragging(false);
    onDragEndItem?.();
    resetAndClose();
  }, [onDragEndItem, resetAndClose]);

  const handleSelectRow = useCallback(
    (item: QuickFindItem) => {
      onGoToSource(item);
      if (!item.keepOpenOnSelect) {
        resetAndClose();
      }
    },
    [onGoToSource, resetAndClose],
  );

  const handleUseRow = useCallback(
    (item: QuickFindItem) => {
      onUseItem?.(item);
      resetAndClose();
    },
    [onUseItem, resetAndClose],
  );

  const handleGlobalKey = useCallback(
    (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && !e.altKey) {
        const k = e.key.toLowerCase();
        if (k === ',' && !e.shiftKey && onOpenSettingsShortcut) {
          e.preventDefault();
          e.stopPropagation();
          if (open && query.trim().toLowerCase() === 'ai standards') {
            resetAndClose();
          } else {
            setQuery('AI Standards');
            setAiMode(false);
            setActiveIndex(0);
            setDragging(false);
            if (!open) onOpenSettingsShortcut();
          }
          return;
        }
        if (k === '/' || k === 'k') {
          const active = document.activeElement as HTMLElement | null;
          const inEditable =
            Boolean(active) &&
            (active!.tagName === 'INPUT' ||
              active!.tagName === 'TEXTAREA' ||
              active!.isContentEditable);
          if (inEditable && !open && k === 'k') return;
          e.preventDefault();
          e.stopPropagation();
          if (open) {
            resetAndClose();
          } else {
            setQuery('');
            setAiMode(false);
            setActiveIndex(0);
            setDragging(false);
            onToggleOpen?.();
          }
          return;
        }
      }
      if (!open) return;
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        resetAndClose();
        return;
      }
      if (e.key === 'Tab') {
        e.preventDefault();
        e.stopPropagation();
        setAiMode((prev) => !prev);
        inputRef.current?.focus();
        return;
      }
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        if (flatItems.length > 0) {
          setActiveIndex((prev) => (prev + 1) % flatItems.length);
        }
        return;
      }
      if (e.key === 'ArrowUp') {
        e.preventDefault();
        if (flatItems.length > 0) {
          setActiveIndex((prev) => (prev - 1 + flatItems.length) % flatItems.length);
        }
        return;
      }
      if (e.key === 'Enter') {
        e.preventDefault();
        if (aiMode && query.trim() && onAskAi) {
          onAskAi(query.trim());
          resetAndClose();
          return;
        }
        if ((e.metaKey || e.ctrlKey) && activeItem && canUseItem(activeItem) && onUseItem) {
          onUseItem(activeItem);
          resetAndClose();
          return;
        }
        if (activeItem) {
          onGoToSource(activeItem);
          if (!activeItem.keepOpenOnSelect) {
            resetAndClose();
          }
        } else if (query.trim() && onAskAi) {
          onAskAi(query.trim());
          resetAndClose();
        }
      }
    },
    [
      activeItem,
      aiMode,
      flatItems.length,
      onAskAi,
      onGoToSource,
      onOpenSettingsShortcut,
      onToggleOpen,
      onUseItem,
      open,
      query,
      resetAndClose,
    ],
  );

  if (!open) {
    return <GlobalKeyListener onKeyDown={handleGlobalKey} />;
  }

  let runningIdx = 0;

  return (
    <>
      <GlobalKeyListener onKeyDown={handleGlobalKey} />
      <SpotlightBackdrop
        dragging={dragging}
        root={{
          'data-testid': 'quick-find-backdrop',
          onClick: resetAndClose,
        }}
      >
      <SpotlightModal
        aiMode={aiMode}
        root={{
          role: 'dialog',
          'aria-modal': true,
          'aria-label': 'Quick Find',
          'data-testid': 'quick-find-modal',
          onClick: (e) => e.stopPropagation(),
        }}
      >
        <SpotlightHeader>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, flex: 1, minWidth: 0 }}>
            <span
              style={{
                display: 'inline-flex',
                color: aiMode
                  ? 'var(--dw-prop, #c2ade0)'
                  : 'var(--dw-inkMuted, var(--dw-muted))',
                flexShrink: 0,
              }}
            >
              {aiMode ? <IconSparkles size="md" /> : <IconSearch size="md" />}
            </span>
            <input
              ref={inputRef}
              autoFocus
              type="text"
              value={query}
              data-testid="quick-find-input"
              placeholder={
                aiMode
                  ? 'Ask AI anything about components, files, or tokens…'
                  : 'Search components, files, tokens — or try "a11y", "properties", "craft"…'
              }
              onChange={(e) => {
                setQuery(e.target.value);
                setActiveIndex(0);
              }}
              style={{
                flex: 1,
                minWidth: 0,
                border: 'none',
                outline: 'none',
                background: 'transparent',
                color: 'var(--dw-inkPrimary, var(--dw-ink))',
                fontFamily: 'inherit',
                fontSize: 'var(--dw-textTitle, 16px)',
                fontWeight: 450,
              }}
            />
          </div>

          <SpotlightAskAiBtn
            active={aiMode}
            root={{
              'data-testid': 'quick-find-ask-ai-btn',
              title: aiMode ? 'Send question to AI (Enter)' : 'Ask AI (Tab)',
              onClick: triggerAskAi,
            }}
          >
            <IconSparkles size="xs" />
            <span>Ask AI</span>
          </SpotlightAskAiBtn>
        </SpotlightHeader>

        <SpotlightSplit>
          {/* Left: Uniform Flat List (Zero Filter Tabs, Hover Updates Right Preview) */}
          <SpotlightListPane root={{ 'data-testid': 'quick-find-list' }}>
            {aiMode ? (
              <div
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 4,
                  padding: '9px 11px',
                  marginBottom: 4,
                  borderRadius: 8,
                  background: 'var(--dw-propSoft, rgba(194,173,224,0.14))',
                  border: '1px solid var(--dw-propBorder, rgba(194,173,224,0.34))',
                }}
              >
                <KitText role="small" tone="prop" weight="semibold">
                  {query.trim()
                    ? `Press Enter to ask AI: "${query.trim()}"`
                    : 'Ask AI across your project'}
                </KitText>
                <KitText role="small" tone="secondary">
                  Find components, trace tokens, or request edits — hover matches below to preview.
                </KitText>
              </div>
            ) : null}

            {sections.length === 0 ? (
              <div
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'flex-start',
                  gap: 8,
                  padding: '18px 12px',
                }}
              >
                <KitText role="caption" tone="muted">
                  No direct matches for “{query.trim()}”.
                </KitText>
                {onAskAi && query.trim() ? (
                  <SpotlightAskAiBtn
                    root={{
                      onClick: () => {
                        onAskAi(query.trim());
                        onClose();
                      },
                    }}
                  >
                    <IconSparkles size="xs" />
                    <span>Ask AI to locate it</span>
                  </SpotlightAskAiBtn>
                ) : null}
              </div>
            ) : (
              sections.map((section) => (
                <div key={section.id} style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                  <KitMenuLabel>
                    <KitText role="micro" tone="faint">
                      {section.title}
                    </KitText>
                  </KitMenuLabel>
                  {section.items.map((item) => {
                    const idx = runningIdx;
                    runningIdx += 1;
                    return (
                      <QuickFindRow
                        key={item.id}
                        item={item}
                        idx={idx}
                        isActive={idx === safeIndex}
                        usable={canUseItem(item)}
                        canRunUse={Boolean(onUseItem)}
                        onHover={setActiveIndex}
                        onSelect={handleSelectRow}
                        onUse={handleUseRow}
                        onDragStart={handleDragStart}
                        onDragEnd={handleDragEnd}
                      />
                    );
                  })}
                </div>
              ))
            )}
          </SpotlightListPane>

          {/* Right: Live Universal Hover Preview (Component / File / Folder / Token) */}
          <SpotlightPreviewPane root={{ 'data-testid': 'quick-find-preview' }}>
            {!activeItem ? (
              <div
                style={{
                  flex: 1,
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'center',
                  justifyContent: 'center',
                  gap: 6,
                  color: 'var(--dw-inkMuted, var(--dw-muted))',
                }}
              >
                <IconSearch size="md" />
                <KitText role="caption" tone="muted">
                  Hover any item to preview
                </KitText>
              </div>
            ) : activeItem.kind === 'component' ? (
              <>
                <div
                  draggable
                  onDragStart={(e) => handleDragStart(e, activeItem)}
                  onDragEnd={handleDragEnd}
                  style={{ cursor: 'grab' }}
                  title="Drag onto canvas to insert"
                >
                  <ComponentLivePreview
                    item={activeItem}
                    previewProvider={previewProvider}
                    previewRevision={previewRevision}
                    defaultTargetId={defaultTargetId}
                  />
                </div>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      paddingBottom: 8,
                      borderBottom: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.075))',
                    }}
                  >
                    <KitText role="body" tone="primary" weight="semibold">
                      {activeItem.name}
                    </KitText>
                    <KitBadge tone="prop">Component</KitBadge>
                  </div>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      paddingBottom: 8,
                      borderBottom: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.075))',
                    }}
                  >
                    <KitText role="caption" tone="muted">
                      Source
                    </KitText>
                    <KitText role="mono" tone="secondary">
                      {activeItem.path}
                    </KitText>
                  </div>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                    }}
                  >
                    <KitText role="caption" tone="muted">
                      Target
                    </KitText>
                    <KitText role="caption" tone="secondary">
                      {activeItem.target ?? defaultTargetId}
                      {activeItem.usageCount != null ? ` · ${activeItem.usageCount} uses` : ''}
                    </KitText>
                  </div>
                </div>
              </>
            ) : activeItem.kind === 'file' ? (
              <>
                <div
                  style={{
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 10,
                    padding: 14,
                    borderRadius: 10,
                    background: 'var(--dw-bgPanel, var(--dw-panel))',
                    border: '1px solid var(--dw-border, rgba(255,255,255,0.1))',
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
                      <IconFile size="sm" />
                      <KitText role="body" tone="primary" weight="semibold">
                        {activeItem.name}
                      </KitText>
                    </span>
                    {activeItem.target ? (
                      <KitBadge tone="accent">{activeItem.target}</KitBadge>
                    ) : null}
                  </div>
                  <KitDivider />
                  <KitText role="micro" tone="faint">
                    {`EXPORTS · ${activeItem.fileExports?.length ?? 0}`}
                  </KitText>
                  {activeItem.fileExports && activeItem.fileExports.length > 0 ? (
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                      {activeItem.fileExports.slice(0, 6).map((exp) => (
                        <KitTreeRow
                          key={`${exp.kind}:${exp.name}`}
                          icon={
                            exp.kind === 'component' ? (
                              <IconComponent size="xs" />
                            ) : (
                              <IconToken size="xs" />
                            )
                          }
                          label={
                            <KitText
                              role="caption"
                              tone={exp.kind === 'component' ? 'prop' : 'accent'}
                            >
                              {exp.name}
                            </KitText>
                          }
                          meta={
                            exp.detail ? (
                              <KitText role="small" tone="faint">
                                {exp.detail}
                              </KitText>
                            ) : null
                          }
                        />
                      ))}
                    </div>
                  ) : (
                    <KitText role="caption" tone="muted">
                      Paperclip document
                    </KitText>
                  )}
                </div>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                  <KitText role="caption" tone="muted">
                    Path
                  </KitText>
                  <KitText role="mono" tone="secondary">
                    {activeItem.path}
                  </KitText>
                </div>
              </>
            ) : activeItem.kind === 'folder' ? (
              <>
                <div
                  style={{
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 10,
                    padding: 14,
                    borderRadius: 10,
                    background: 'var(--dw-bgPanel, var(--dw-panel))',
                    border: '1px solid var(--dw-border, rgba(255,255,255,0.1))',
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
                      <IconFolderOpen size="sm" />
                      <KitText role="body" tone="primary" weight="semibold">
                        {activeItem.name}
                      </KitText>
                    </span>
                    <KitBadge tone="neutral">
                      {`${activeItem.folderChildren?.length ?? 0} files`}
                    </KitBadge>
                  </div>
                  <KitDivider />
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                    {(activeItem.folderChildren ?? []).slice(0, 6).map((child) => (
                      <KitTreeRow
                        key={child.path}
                        icon={child.isTokenFile ? <IconToken size="xs" /> : <IconFile size="xs" />}
                        label={child.name}
                        meta={
                          child.countLabel ? (
                            <KitText role="small" tone="faint">
                              {child.countLabel}
                            </KitText>
                          ) : null
                        }
                      />
                    ))}
                  </div>
                </div>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                  <KitText role="caption" tone="muted">
                    Folder
                  </KitText>
                  <KitText role="mono" tone="secondary">
                    {activeItem.path}
                  </KitText>
                </div>
              </>
            ) : activeItem.kind === 'command' ? (
              renderCommandPreview ? (
                <>{renderCommandPreview(activeItem, query)}</>
              ) : (
              <>
                <div
                  style={{
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 12,
                    padding: 16,
                    borderRadius: 10,
                    background: 'var(--dw-bgPanel, var(--dw-panel))',
                    border: '1px solid var(--dw-border, rgba(255,255,255,0.1))',
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
                      <IconSliders size="sm" />
                      <KitText role="body" tone="primary" weight="semibold">
                        {activeItem.name}
                      </KitText>
                    </span>
                    {activeItem.statusBadge ? (
                      <KitBadge tone={activeItem.statusActive ? 'live' : 'neutral'}>
                        {activeItem.statusBadge}
                      </KitBadge>
                    ) : null}
                  </div>
                  {activeItem.description ? (
                    <KitText role="caption" tone="secondary">
                      {activeItem.description}
                    </KitText>
                  ) : null}
                  {activeItem.tokenValue ? (
                    <div
                      style={{
                        padding: '8px 10px',
                        borderRadius: 6,
                        background: 'var(--dw-bgPanelSubtle, rgba(0,0,0,0.22))',
                        border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
                        fontFamily: 'var(--dw-fontMono, monospace)',
                        fontSize: 11,
                        color: 'var(--dw-inkSecondary, #b8c2ce)',
                      }}
                    >
                      {activeItem.tokenValue}
                    </div>
                  ) : null}
                </div>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                  <KitText role="caption" tone="muted">
                    {activeItem.keepOpenOnSelect ? 'Press ↵ to cycle or toggle' : 'Press ↵ to open'}
                  </KitText>
                  <KitText role="small" tone="live">
                    Synced to dotwork.toml
                  </KitText>
                </div>
              </>
              )
            ) : (
              <>
                {isCssColor(activeItem.tokenValue) ? (
                  (() => {
                    const swatch = computeSwatchContrast(activeItem.tokenValue);
                    return (
                      <div
                        data-testid="quick-find-color-swatch"
                        style={{
                          position: 'relative',
                          width: '100%',
                          height: 184,
                          borderRadius: 12,
                          overflow: 'hidden',
                          border: '1px solid var(--dw-borderStrong, rgba(255,255,255,0.16))',
                          backgroundColor: 'var(--dw-bgCanvas, #14171c)',
                          backgroundImage: swatch.isTranslucent
                            ? 'linear-gradient(45deg, rgba(128,128,128,0.16) 25%, transparent 25%, transparent 75%, rgba(128,128,128,0.16) 75%), linear-gradient(45deg, rgba(128,128,128,0.16) 25%, transparent 25%, transparent 75%, rgba(128,128,128,0.16) 75%)'
                            : undefined,
                          backgroundSize: swatch.isTranslucent ? '16px 16px' : undefined,
                          backgroundPosition: swatch.isTranslucent ? '0 0, 8px 8px' : undefined,
                        }}
                      >
                        <div
                          style={{
                            position: 'absolute',
                            inset: 0,
                            display: 'flex',
                            flexDirection: 'column',
                            justifyContent: 'space-between',
                            padding: 16,
                            background: activeItem.tokenValue,
                            color: swatch.fg,
                          }}
                        >
                          <div
                            style={{
                              display: 'flex',
                              alignItems: 'center',
                              justifyContent: 'space-between',
                              gap: 8,
                            }}
                          >
                            <span
                              style={{
                                fontSize: 'var(--dw-textMicro, 11px)',
                                fontWeight: 600,
                                letterSpacing: '0.06em',
                                color: swatch.fgMuted,
                                textTransform: 'uppercase',
                              }}
                            >
                              COLOR TOKEN
                            </span>
                            <span
                              style={{
                                fontSize: 'var(--dw-textMicro, 11px)',
                                fontWeight: 600,
                                padding: '2px 7px',
                                borderRadius: 999,
                                background: swatch.badgeBg,
                                color: swatch.fg,
                                fontFamily: 'var(--dw-fontMono, monospace)',
                              }}
                            >
                              {swatch.isTranslucent
                                ? `${swatch.alphaPct}% · ${swatch.contrastLabel}`
                                : swatch.contrastLabel}
                            </span>
                          </div>
                          <div
                            style={{
                              display: 'flex',
                              alignItems: 'baseline',
                              justifyContent: 'space-between',
                              gap: 10,
                            }}
                          >
                            <span
                              style={{
                                fontSize: 'var(--dw-textTitle, 16px)',
                                fontWeight: 600,
                                letterSpacing: '-0.015em',
                              }}
                            >
                              {activeItem.name}
                            </span>
                            <span
                              style={{
                                fontSize: 'var(--dw-textCaption, 13px)',
                                fontFamily: 'var(--dw-fontMono, monospace)',
                                color: swatch.fgMuted,
                              }}
                            >
                              {activeItem.tokenValue}
                            </span>
                          </div>
                        </div>
                      </div>
                    );
                  })()
                ) : (
                  <SpotlightPreviewStage>
                    <div
                      style={{
                        display: 'flex',
                        flexDirection: 'column',
                        alignItems: 'center',
                        gap: 10,
                      }}
                    >
                      <KitBadge tone="accent">{activeItem.name}</KitBadge>
                      <KitText role="title" tone="primary" weight="semibold">
                        {activeItem.tokenValue ?? 'Token'}
                      </KitText>
                    </div>
                  </SpotlightPreviewStage>
                )}
                <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      paddingBottom: 8,
                      borderBottom: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.075))',
                    }}
                  >
                    <KitText role="caption" tone="muted">
                      Source
                    </KitText>
                    <KitText role="mono" tone="secondary">
                      {activeItem.path}
                    </KitText>
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                    <KitText role="caption" tone="muted">
                      Value
                    </KitText>
                    <KitText role="mono" tone="secondary">
                      {activeItem.tokenValue ?? '—'}
                    </KitText>
                  </div>
                </div>
              </>
            )}
          </SpotlightPreviewPane>
        </SpotlightSplit>

        <SpotlightFooter>
          <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
              <KitKbd>↵</KitKbd>
              <KitText role="small" tone="muted">
                {activeItem?.kind === 'folder'
                  ? 'Reveal folder'
                  : activeItem?.kind === 'file'
                    ? 'Go to file'
                    : activeItem?.kind === 'token'
                      ? 'Go to token'
                      : 'Go to source'}
              </KitText>
            </span>
            {canUseItem(activeItem) && onUseItem ? (
              <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
                <KitKbd>{activeItem?.kind === 'component' ? 'Drag / ⌘↵' : '⌘↵'}</KitKbd>
                <KitText role="small" tone="muted">
                  {activeItem?.kind === 'component' ? 'Insert instance' : 'Apply to selection'}
                </KitText>
              </span>
            ) : null}
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
              <KitKbd>Tab</KitKbd>
              <KitText role="small" tone="muted">
                Ask AI
              </KitText>
            </span>
          </div>
          <KitKbd>⌘/</KitKbd>
        </SpotlightFooter>
      </SpotlightModal>
    </SpotlightBackdrop>
    </>
  );
}
