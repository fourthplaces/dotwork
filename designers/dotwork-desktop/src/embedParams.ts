export interface EmbedParams {
  openPath: string | null;
  sessionId: string | null;
  layout: 'slim' | 'full' | 'canvas';
  chrome: 'auto' | 'fixed';
  showChat: boolean;
  rightTab: 'design' | 'properties' | 'chat';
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
  // In embedded browser mode, built-in Chat is hidden by default so external hosts
  // can provide their own chat UI. Pass `&chat=1` or `&rightTab=chat` to enable it.
  const showChat =
    chatRaw === '1' || chatRaw === 'true'
      ? true
      : chatRaw === '0' || chatRaw === 'false'
        ? false
        : rightTabRaw === 'chat';
  const rightTab: 'design' | 'properties' | 'chat' =
    showChat && rightTabRaw === 'chat'
      ? 'chat'
      : rightTabRaw === 'properties'
        ? 'properties'
        : 'design';

  const explicitServer = qs.get('server')?.trim().replace(/\/+$/, '');
  const sameOriginStudio =
    Boolean(loc?.pathname?.startsWith('/studio')) &&
    Boolean(loc?.origin && /^https?:\/\//i.test(loc.origin));
  const server =
    explicitServer || (sameOriginStudio ? loc!.origin!.replace(/\/+$/, '') : DEFAULT_SERVER_BASE);

  return {
    openPath: openRaw,
    sessionId: sessionRaw,
    layout,
    chrome,
    showChat,
    rightTab,
    server,
  };
}
