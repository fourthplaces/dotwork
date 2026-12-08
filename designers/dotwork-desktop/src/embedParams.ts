import { resolveTrustedHttpBase } from '@dotwork/stage-protocol';

export interface EmbedParams {
  openPath: string | null;
  sessionId: string | null;
  layout: 'slim' | 'full' | 'canvas';
  chrome: 'auto' | 'fixed';
  showChat: boolean;
  rightTab: 'design' | 'properties' | 'chat';
  surface: 'default' | 'isolated';
  server: string;
}

export const DEFAULT_SERVER_BASE = 'http://127.0.0.1:8651';
export const COMPACT_CANVAS_BREAKPOINT_PX = 560;

export function parseEmbedParams(
  search: string,
  loc?: { origin?: string; pathname?: string } | null,
): EmbedParams {
  const qs = new URLSearchParams(search);
  const openRaw = qs.get('open')?.trim() || null;
  const sessionRaw = qs.get('session')?.trim() || null;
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
    layout,
    chrome,
    showChat,
    rightTab,
    surface,
    server,
  };
}
