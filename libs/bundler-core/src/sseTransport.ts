/**
 * Shared `fetch`-SSE transport for `@dotwork/bundler-core` and `@dotwork/live-bar` (Contract 5.1).
 *
 * Replaces raw browser `EventSource` usage with an authenticated, abortable `fetch` ReadableStream
 * SSE loop that permanently honors revoke / `session_closed` frames without reconnecting.
 */

export interface SseFrame {
  event: string;
  data: string;
  id?: string;
}

export interface FetchSseOptions {
  url: string;
  headers?: Record<string, string>;
  fetchImpl?: typeof globalThis.fetch;
  reconnect?: boolean;
  initialBackoffMs?: number;
  maxBackoffMs?: number;
  onOpen?: () => void | Promise<void>;
  onFrame: (frame: SseFrame) => void | Promise<void>;
  onRevoke?: (frame: SseFrame) => void;
  onError?: (err: unknown) => void;
}

export interface FetchSseHandle {
  close(): void;
  readonly closed: boolean;
  readonly revoked: boolean;
}

const REVOKE_EVENTS = new Set(['revoke', 'session_closed', 'session_revoked']);

/** Parse complete SSE frames from a mutable line buffer, returning `[frames, remainder]`. */
export function parseSseBuffer(
  buffer: string,
  state: { event: string; dataLines: string[]; id?: string },
): { frames: SseFrame[]; remainder: string } {
  const frames: SseFrame[] = [];
  let rest = buffer;
  let nlIdx: number;
  while ((nlIdx = rest.indexOf('\n')) !== -1) {
    const rawLine = rest.slice(0, nlIdx);
    rest = rest.slice(nlIdx + 1);
    const line = rawLine.endsWith('\r') ? rawLine.slice(0, -1) : rawLine;
    if (line === '') {
      if (state.dataLines.length > 0) {
        frames.push({
          event: state.event || 'message',
          data: state.dataLines.join('\n'),
          id: state.id,
        });
      }
      state.event = '';
      state.dataLines = [];
      state.id = undefined;
      continue;
    }
    if (line.startsWith(':')) continue;
    const colon = line.indexOf(':');
    const field = colon === -1 ? line : line.slice(0, colon);
    let value = colon === -1 ? '' : line.slice(colon + 1);
    if (value.startsWith(' ')) value = value.slice(1);
    if (field === 'event') {
      state.event = value.trim();
    } else if (field === 'data') {
      state.dataLines.push(value);
    } else if (field === 'id') {
      state.id = value;
    }
  }
  return { frames, remainder: rest };
}

/** Connect a resilient `fetch`-based SSE stream that stops permanently on revoke frames. */
export function connectFetchSse(opts: FetchSseOptions): FetchSseHandle {
  const fetchFn = opts.fetchImpl ?? globalThis.fetch;
  const ctrl = new AbortController();
  let closed = false;
  let revoked = false;
  let backoffMs = opts.initialBackoffMs ?? 250;
  const maxBackoffMs = opts.maxBackoffMs ?? 4000;
  const shouldReconnect = opts.reconnect !== false;

  const isRevokeFrame = (frame: SseFrame): boolean => {
    if (REVOKE_EVENTS.has(frame.event)) return true;
    try {
      const parsed = JSON.parse(frame.data) as Record<string, unknown>;
      const evType = typeof parsed.eventType === 'string' ? parsed.eventType : '';
      return REVOKE_EVENTS.has(evType) || parsed.revoked === true;
    } catch {
      return false;
    }
  };

  void (async () => {
    while (!closed && !revoked && !ctrl.signal.aborted) {
      try {
        const headers: Record<string, string> = {
          accept: 'text/event-stream',
          ...(opts.headers ?? {}),
        };
        const res = await fetchFn(opts.url, { headers, signal: ctrl.signal });
        if (res.status === 401 || res.status === 403 || res.status === 410) {
          revoked = true;
          closed = true;
          opts.onRevoke?.({ event: 'revoke', data: JSON.stringify({ status: res.status }) });
          break;
        }
        if (!res.ok || !res.body) {
          throw new Error(`SSE HTTP ${res.status}`);
        }
        backoffMs = opts.initialBackoffMs ?? 250;
        await opts.onOpen?.();

        const reader = res.body.getReader();
        const decoder = new TextDecoder();
        let buf = '';
        const parserState: { event: string; dataLines: string[]; id?: string } = {
          event: '',
          dataLines: [],
        };

        while (!closed && !revoked && !ctrl.signal.aborted) {
          const { done, value } = await reader.read();
          if (done) break;
          buf += decoder.decode(value, { stream: true });
          const { frames, remainder } = parseSseBuffer(buf, parserState);
          buf = remainder;
          for (const frame of frames) {
            if (isRevokeFrame(frame)) {
              revoked = true;
              closed = true;
              ctrl.abort();
              opts.onRevoke?.(frame);
              return;
            }
            await opts.onFrame(frame);
            if (closed || revoked || ctrl.signal.aborted) return;
          }
        }
      } catch (err) {
        if (closed || revoked || ctrl.signal.aborted) break;
        opts.onError?.(err);
      }
      if (!shouldReconnect || closed || revoked || ctrl.signal.aborted) break;
      await new Promise((resolve) => setTimeout(resolve, backoffMs));
      backoffMs = Math.min(maxBackoffMs, backoffMs * 2);
    }
  })();

  return {
    close() {
      closed = true;
      ctrl.abort();
    },
    get closed() {
      return closed;
    },
    get revoked() {
      return revoked;
    },
  };
}
