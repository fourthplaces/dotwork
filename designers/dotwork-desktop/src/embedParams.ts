import { resolveTrustedHttpBase } from '@dotwork/stage-protocol';

export interface EmbedParams {
  openPath: string | null;
  sessionId: string | null;
  /** Optional explicit `?window=<id>` binding this Studio viewport to a host/agent window identity. */
  windowId: string | null;
  layout: 'slim' | 'full' | 'canvas';
  chrome: 'auto' | 'fixed';
  showChat: boolean;
  rightTab: 'design' | 'properties' | 'chat';
  surface: 'default' | 'isolated';
  server: string;
}

export function sanitizeEmbedWindowId(raw?: string | null): string | null {
  if (!raw) return null;
  const clean = raw
    .trim()
    .replace(/[^A-Za-z0-9_.-]+/g, '')
    .slice(0, 64);
  return clean.length > 0 ? clean : null;
}

export interface BrowserWindowIdentity {
  windowId: string | null;
  windowBound: boolean;
}

/**
 * Resolve the stable per-window identity for a Studio viewport:
 * - If `explicitWindowId` (from `?window=<id>`) is present, bind strictly (`windowBound: true`).
 * - Otherwise, read or mint a per-tab `tab_<12-hex>` ID in `sessionStorage` (`windowBound: false`)
 *   so reloads preserve identity while keeping manual URLs clean.
 */
export function resolveBrowserWindowIdentity(
  explicitWindowId?: string | null,
  storageKey = 'dw_studio_window_id',
): BrowserWindowIdentity {
  const sanitized = sanitizeEmbedWindowId(explicitWindowId);
  if (sanitized) {
    return { windowId: sanitized, windowBound: true };
  }
  if (typeof window === 'undefined') {
    return { windowId: null, windowBound: false };
  }
  try {
    const existing = sanitizeEmbedWindowId(window.sessionStorage.getItem(storageKey));
    if (existing) {
      return { windowId: existing, windowBound: false };
    }
    const rand =
      typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
        ? crypto.randomUUID().replace(/-/g, '').slice(0, 12)
        : Math.random().toString(36).slice(2, 14);
    const minted = `tab_${rand}`;
    window.sessionStorage.setItem(storageKey, minted);
    return { windowId: minted, windowBound: false };
  } catch {
    return {
      windowId: `tab_${Math.random().toString(36).slice(2, 14)}`,
      windowBound: false,
    };
  }
}

export const DEFAULT_SERVER_BASE = 'http://127.0.0.1:8651';
export const COMPACT_CANVAS_BREAKPOINT_PX = 560;

export function isStudioSelfHostPath(projectPath: string | null | undefined): boolean {
  if (!projectPath) return false;
  const norm = projectPath.replace(/\\/g, '/').replace(/\/+$/, '');
  return norm.endsWith('/libs/ui/src/studio-ui.dotproj');
}

export function parseEmbedParams(
  search: string,
  loc?: { origin?: string; pathname?: string } | null,
): EmbedParams {
  const qs = new URLSearchParams(search);
  const openRaw = qs.get('open')?.trim() || null;
  const sessionRaw = qs.get('session')?.trim() || null;
  const windowRaw = sanitizeEmbedWindowId(qs.get('window'));
  const layoutRaw = qs.get('layout')?.trim().toLowerCase();
  const layout: 'slim' | 'full' | 'canvas' =
    layoutRaw === 'full' ? 'full' : layoutRaw === 'canvas' ? 'canvas' : 'slim';
  const chromeRaw = qs.get('chrome')?.trim().toLowerCase();
  const chrome: 'auto' | 'fixed' = chromeRaw === 'fixed' ? 'fixed' : 'auto';
  const rightTabRaw = qs.get('rightTab')?.trim().toLowerCase();
  const chatRaw = qs.get('chat')?.trim().toLowerCase();
  const hasEmbedHost = Boolean(qs.get('embed')?.trim());
  // Unified ?chat= contract: 1|true|shown shows built-in Chat; 0|false|hidden hides it.
  // Defaults hidden in embedded browser mode (and whenever ?embed=<host> is present),
  // unless ?rightTab=chat is explicitly requested without ?embed=.
  const showChat =
    chatRaw === '1' || chatRaw === 'true' || chatRaw === 'shown'
      ? true
      : chatRaw === '0' || chatRaw === 'false' || chatRaw === 'hidden'
        ? false
        : !hasEmbedHost && rightTabRaw === 'chat';
  const rightTab: 'design' | 'properties' | 'chat' =
    showChat && rightTabRaw === 'chat'
      ? 'chat'
      : rightTabRaw === 'properties'
        ? 'properties'
        : 'design';

  const surfaceRaw = qs.get('surface')?.trim().toLowerCase();
  const surface: 'default' | 'isolated' =
    surfaceRaw === 'isolated' || qs.get('sandbox')?.trim() === '1' ? 'isolated' : 'default';

  const explicitServer = resolveTrustedHttpBase(qs.get('server'), loc?.origin);
  const pathname = loc?.pathname ?? '';
  const studioIdx = pathname.indexOf('/studio');
  const sameOriginStudio =
    studioIdx >= 0 && Boolean(loc?.origin && /^https?:\/\//i.test(loc.origin));
  const derivedBase = sameOriginStudio
    ? `${loc!.origin!.replace(/\/+$/, '')}${pathname.slice(0, studioIdx)}`
    : DEFAULT_SERVER_BASE;
  const server = (explicitServer || derivedBase).replace(/\/+$/, '');

  return {
    openPath: openRaw,
    sessionId: sessionRaw,
    windowId: windowRaw,
    layout,
    chrome,
    showChat,
    rightTab,
    surface,
    server,
  };
}
