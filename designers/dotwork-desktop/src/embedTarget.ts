import { resolveTrustedHttpBase, resolveTrustedOrigin } from '@dotwork/stage-protocol';

/**
 * What the single-session Studio page (`embed.html`) shows, read from its query string:
 *
 * - `?session=<id>`: mount the Studio on that session (waiting until something opens it).
 * - `?open=<absolute path>`: open that project first (under `session` when given).
 * - `?server=<http base>`: the dotwork-server to talk to (default: this page's origin when
 *   the server itself serves the page, else `http://127.0.0.1:8651`).
 * - `?layout=slim|full` (default `slim`).
 * - `?embed=<host>` or `?chat=hidden`: hide the Studio's own Chat tab, because the host's
 *   agent drives the session over MCP. Selections are posted to the host as
 *   `{ type: "context", label, data }`: to `window.webkit.messageHandlers[<host>]` when
 *   that handler exists, and to `window.parent` when the page is in a frame.
 *
 * Nothing here names or special-cases a particular host.
 */
export interface EmbedTarget {
  server: string;
  parentOrigin: string | null;
  sessionId: string | null;
  openPath: string | null;
  layout: 'slim' | 'full';
  viewport: 'auto' | 'mobile' | 'desktop';
  hideChat: boolean;
  hostHandler: string | null;
}

const DEFAULT_SERVER = 'http://127.0.0.1:8651';

export function readEmbedTarget(search: string, origin: string, pathname: string): EmbedTarget {
  const q = new URLSearchParams(search);
  const text = (key: string): string | null => {
    const v = q.get(key)?.trim();
    return v ? v : null;
  };
  // Preserve any reverse-proxy prefix before `/studio` (e.g. Tailscale HTTPS proxy paths
  // like `https://host.tailnet/proxy/surfaces/123/studio/`) so API + WebSocket URLs stay relative.
  const studioIdx = pathname.indexOf('/studio');
  const servedByServer = /^https?:/.test(origin) && studioIdx >= 0;
  const derivedBase = servedByServer ? `${origin}${pathname.slice(0, studioIdx)}` : DEFAULT_SERVER;
  const explicitServer = resolveTrustedHttpBase(text('server'), origin);
  const server = (explicitServer ?? derivedBase).replace(/\/+$/, '');
  const parentOrigin =
    resolveTrustedOrigin(text('parentOrigin'), origin) ??
    resolveTrustedOrigin(origin, origin);
  const embed = text('embed');
  const rawViewport = text('viewport');
  const viewport: 'auto' | 'mobile' | 'desktop' =
    rawViewport === 'mobile' || rawViewport === 'compact'
      ? 'mobile'
      : rawViewport === 'desktop'
        ? 'desktop'
        : 'auto';
  return {
    server,
    parentOrigin,
    sessionId: text('session'),
    openPath: text('open'),
    layout: text('layout') === 'full' ? 'full' : 'slim',
    viewport,
    hideChat: embed !== null || text('chat') === 'hidden',
    hostHandler: embed && /^[A-Za-z][A-Za-z0-9_-]{0,63}$/.test(embed) ? embed : null,
  };
}

export interface ContextMessage {
  type: 'context';
  label: string;
  data: unknown;
}

/** Posts a selection to whichever host is listening; a no-op on a plain page. */
export function postContext(target: EmbedTarget, label: string, data: unknown, win: Window = window): void {
  const message: ContextMessage = { type: 'context', label, data };
  const handlers = (win as unknown as { webkit?: { messageHandlers?: Record<string, { postMessage(m: unknown): void }> } })
    .webkit?.messageHandlers;
  if (target.hostHandler) handlers?.[target.hostHandler]?.postMessage(message);
  if (win.parent && win.parent !== win) {
    const currentOrigin = typeof win.location?.origin === 'string' ? win.location.origin : null;
    const refOrigin =
      typeof win.document?.referrer === 'string'
        ? resolveTrustedOrigin(win.document.referrer, currentOrigin)
        : null;
    const targetOrigin = target.parentOrigin ?? refOrigin;
    if (targetOrigin) {
      win.parent.postMessage({ source: 'dotwork', ...message }, targetOrigin);
    }
  }
}
