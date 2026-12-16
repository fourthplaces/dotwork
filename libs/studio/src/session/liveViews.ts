import {
  LiveViewError,
  orderedList,
  reduceFrame,
  type Codec,
  type Cursor,
  type Frame,
  type LiveView,
  type Snapshot,
  type Splice,
} from '@fourthplaces/live-view';
import type {
  PcLayerTree,
  RoomMessage,
  RoomThread,
  SessionConversationMessage,
  StagingSet,
} from './types.ts';

export { orderedList, reduceFrame, LiveViewError };
export type { Codec, Cursor, Frame, LiveView, Snapshot, Splice };

type QueryParam = string | number | boolean | undefined;

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

export function decodeLiveViewFrame<S, P>(data: string): Frame<S, P> {
  let frame: unknown;
  try {
    frame = JSON.parse(data);
  } catch {
    throw new LiveViewError('refused');
  }
  if (isRecord(frame)) {
    if (frame.type === 'revoke') return { type: 'revoke' };
    if (typeof frame.cursor === 'string') {
      const cursor = frame.cursor;
      if (frame.type === 'unchanged') return { type: 'unchanged', cursor };
      if (frame.type === 'replace' && Object.hasOwn(frame, 'value')) {
        return { type: 'replace', cursor, value: frame.value as S };
      }
      if (
        frame.type === 'patch' &&
        typeof frame.base === 'string' &&
        Object.hasOwn(frame, 'patch')
      ) {
        return { type: 'patch', base: frame.base, cursor, patch: frame.patch as P };
      }
    }
  }
  throw new LiveViewError('refused');
}

async function* sseLines(body: ReadableStream<Uint8Array>, signal?: AbortSignal) {
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let tail = '';
  let afterCR = false;
  let closed = false;
  try {
    while (true) {
      const { value, done } = await reader.read();
      if (done) {
        closed = true;
        return;
      }
      let text = decoder.decode(value, { stream: true });
      if (!text) continue;
      if (afterCR && text.startsWith('\n')) text = text.slice(1);
      afterCR = text.endsWith('\r');
      const parts = text.split(/\r\n|\r|\n/);
      parts[0] = tail + parts[0]!;
      tail = parts.pop()!;
      for (const line of parts) yield line;
    }
  } catch {
    closed = true;
    signal?.throwIfAborted();
    throw new LiveViewError('transport');
  } finally {
    try {
      if (!closed) await reader.cancel();
    } finally {
      reader.releaseLock();
    }
  }
}

async function* streamServerEvents(
  url: string,
  fetchImpl: typeof globalThis.fetch,
  signal?: AbortSignal,
) {
  let response: Response;
  try {
    response = await fetchImpl(url, {
      headers: { Accept: 'text/event-stream' },
      signal,
      cache: 'no-store',
    });
  } catch {
    signal?.throwIfAborted();
    throw new LiveViewError('transport');
  }

  const contentType = response.headers.get('content-type')?.split(';')[0]?.trim().toLowerCase();
  if (!response.ok || contentType !== 'text/event-stream' || !response.body) {
    await response.body?.cancel();
    if (response.status === 401) throw new LiveViewError('unauthenticated');
    if (response.status === 404) throw new LiveViewError('not_found');
    if (response.status >= 500 || response.status === 408 || response.status === 429) {
      throw new LiveViewError('transport');
    }
    throw new LiveViewError('refused');
  }

  let data: string[] = [];
  for await (const line of sseLines(response.body, signal)) {
    signal?.throwIfAborted();
    if (!line) {
      if (data.length > 0) {
        yield data.join('\n');
        data = [];
      }
    } else if (line === 'data' || line.startsWith('data:')) {
      data.push(line.slice(5).replace(/^ /, ''));
    }
  }
  throw new LiveViewError('transport');
}

/**
 * Transport-agnostic HTTP/SSE `LiveView<Q, S, P>` matching `@fourthplaces/live-view`
 * and `dotwork-server`'s `/live/*` endpoints (HMAC-signed cursors + `ordered_list` patches).
 */
export function httpLiveView<Q extends Record<string, QueryParam>, S, P = never>(
  url: string,
  codec?: Codec<S, P>,
  fetchImpl: typeof globalThis.fetch = (...args) => globalThis.fetch(...args),
): LiveView<Q, S, P> {
  const buildUrl = (query: Q, since?: Cursor): string => {
    const params = new URLSearchParams();
    for (const [k, v] of Object.entries(query)) {
      if (v !== undefined) params.set(k, String(v));
    }
    if (since !== undefined) params.set('since', since);
    if (!params.size) return url;
    return `${url}${url.includes('?') ? '&' : '?'}${params.toString()}`;
  };

  return {
    ...(codec ? { apply: (s: S, p: P) => codec.apply(s, p) } : {}),
    async read(query, { signal } = {}) {
      let response: Response;
      try {
        response = await fetchImpl(buildUrl(query), {
          headers: { Accept: 'application/json' },
          signal,
          cache: 'no-store',
        });
      } catch {
        signal?.throwIfAborted();
        throw new LiveViewError('transport');
      }
      if (!response.ok) {
        if (response.status === 401) throw new LiveViewError('unauthenticated');
        if (response.status === 404) throw new LiveViewError('not_found');
        if (response.status >= 500) throw new LiveViewError('transport');
        throw new LiveViewError('refused');
      }
      const parsed: unknown = await response.json();
      if (!isRecord(parsed) || typeof parsed.cursor !== 'string' || !Object.hasOwn(parsed, 'value')) {
        throw new LiveViewError('refused');
      }
      return parsed as Snapshot<S>;
    },
    async *watch(query, { since, signal } = {}) {
      for await (const raw of streamServerEvents(buildUrl(query, since), fetchImpl, signal)) {
        const frame = decodeLiveViewFrame<S, P>(raw);
        yield frame;
        if (frame.type === 'revoke') return;
      }
    },
  };
}

/**
 * Subscribe to a `LiveView` with automatic cursor resume (`?since=<cursor>`),
 * `reduceFrame` patch folding, and clean cancellation. Returns an unsubscribe function.
 */
export function watchLiveView<Q, S, P = never>(
  view: LiveView<Q, S, P>,
  query: Q,
  handlers: {
    onSnapshot: (snapshot: Snapshot<S>) => void;
    onRevoked?: () => void;
    onError?: (err: unknown) => void;
    retryDelayMs?: number;
    /**
     * Optional push wakeup source (e.g. shared session WebSocket). When supplied, `watchLiveView`
     * performs short-lived `view.read()` calls on mount and on each signal instead of holding an
     * extra permanent HTTP/1.1 SSE socket open per view (preventing 6-connection browser deadlocks).
     */
    signalStream?: (notify: () => void) => () => void;
  },
): () => void {
  const controller = new AbortController();
  const retryDelayMs = handlers.retryDelayMs ?? 1500;

  if (handlers.signalStream) {
    let lastCursor: Cursor | undefined;
    let inFlight = false;
    let queued = false;
    let debounceTimer: ReturnType<typeof setTimeout> | null = null;

    const refresh = async () => {
      if (controller.signal.aborted) return;
      if (inFlight) {
        queued = true;
        return;
      }
      inFlight = true;
      try {
        do {
          queued = false;
          const snap = await view.read(query, { signal: controller.signal });
          if (controller.signal.aborted) return;
          if (snap.cursor !== lastCursor) {
            lastCursor = snap.cursor;
            handlers.onSnapshot(snap);
          }
        } while (queued && !controller.signal.aborted);
      } catch (err) {
        if (!controller.signal.aborted) {
          handlers.onError?.(err);
        }
      } finally {
        inFlight = false;
      }
    };

    const scheduleRefresh = () => {
      if (controller.signal.aborted) return;
      if (debounceTimer) return;
      debounceTimer = setTimeout(() => {
        debounceTimer = null;
        void refresh();
      }, 40);
    };

    void refresh();
    const unsubSignal = handlers.signalStream(scheduleRefresh);
    // Push-driven resync ONLY on tab visibility / network reconnect — zero 8s background HTTP polling!
    const onVisibility = () => {
      if (typeof document !== 'undefined' && document.visibilityState === 'visible') {
        scheduleRefresh();
      }
    };
    const onOnline = () => scheduleRefresh();
    if (typeof document !== 'undefined' && typeof document.addEventListener === 'function') {
      document.addEventListener('visibilitychange', onVisibility);
    }
    if (typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
      window.addEventListener('online', onOnline);
    }

    return () => {
      controller.abort();
      unsubSignal();
      if (debounceTimer) clearTimeout(debounceTimer);
      if (typeof document !== 'undefined' && typeof document.removeEventListener === 'function') {
        document.removeEventListener('visibilitychange', onVisibility);
      }
      if (typeof window !== 'undefined' && typeof window.removeEventListener === 'function') {
        window.removeEventListener('online', onOnline);
      }
    };
  }

  void (async () => {
    let current: Snapshot<S> | undefined;
    while (!controller.signal.aborted) {
      let resetRequested = false;
      try {
        for await (const frame of view.watch(query, {
          since: current?.cursor,
          signal: controller.signal,
        })) {
          if (controller.signal.aborted) return;
          const applied = reduceFrame(current, frame, view.apply);
          if (applied.kind === 'ready') {
            current = applied.snapshot;
            handlers.onSnapshot(applied.snapshot);
          } else if (applied.kind === 'revoked') {
            handlers.onRevoked?.();
            return;
          } else {
            // Cursor mismatch or unapplicable patch -> drop cursor & reconnect for a fresh Replace
            current = undefined;
            resetRequested = true;
            break;
          }
        }
      } catch (err) {
        if (controller.signal.aborted) return;
        if (err instanceof LiveViewError && !err.retryable) {
          handlers.onError?.(err);
          return;
        }
        handlers.onError?.(err);
      }
      if (controller.signal.aborted) return;
      if (!resetRequested) {
        await new Promise<void>((resolve) => {
          const onAbort = () => {
            clearTimeout(timer);
            resolve();
          };
          const timer = setTimeout(() => {
            controller.signal.removeEventListener('abort', onAbort);
            resolve();
          }, retryDelayMs);
          controller.signal.addEventListener('abort', onAbort, { once: true });
        });
      }
    }
  })();

  return () => controller.abort();
}

export type ConversationLiveView = LiveView<
  { thread?: string },
  SessionConversationMessage[],
  Splice<SessionConversationMessage>[]
>;

export type RoomThreadsLiveView = LiveView<
  { status?: 'open' | 'resolved' },
  RoomThread[],
  Splice<RoomThread>[]
>;

export type RoomMessagesLiveView = LiveView<
  { threadId?: string },
  RoomMessage[],
  Splice<RoomMessage>[]
>;

export type StagingLiveView = LiveView<Record<string, never>, StagingSet, never>;

export type PcTreeLiveView = LiveView<{ entry?: string }, PcLayerTree, never>;

export interface FeedbackLiveItem {
  id: string;
  atMs: number;
  status: string;
  category: string;
  source: string;
  message: string;
  sessionId?: string;
  projectTitle?: string;
  githubIssueUrl?: string | null;
  resolutionNote?: string | null;
}

export type FeedbackLiveView = LiveView<
  { status?: string; limit?: number },
  FeedbackLiveItem[],
  Splice<FeedbackLiveItem>[]
>;

export function createConversationLiveView(
  url: string,
  fetchImpl?: typeof globalThis.fetch,
): ConversationLiveView {
  return httpLiveView(
    url,
    orderedList((msg: SessionConversationMessage) => msg.id),
    fetchImpl,
  );
}

export function createRoomThreadsLiveView(
  url: string,
  fetchImpl?: typeof globalThis.fetch,
): RoomThreadsLiveView {
  return httpLiveView(
    url,
    orderedList((t: RoomThread) => t.id),
    fetchImpl,
  );
}

export function createRoomMessagesLiveView(
  url: string,
  fetchImpl?: typeof globalThis.fetch,
): RoomMessagesLiveView {
  return httpLiveView(
    url,
    orderedList((m: RoomMessage) => m.id),
    fetchImpl,
  );
}

export function createStagingLiveView(
  url: string,
  fetchImpl?: typeof globalThis.fetch,
): StagingLiveView {
  return httpLiveView(url, undefined, fetchImpl);
}

export function createPcTreeLiveView(
  url: string,
  fetchImpl?: typeof globalThis.fetch,
): PcTreeLiveView {
  return httpLiveView(url, undefined, fetchImpl);
}

export function createFeedbackLiveView(
  url: string,
  fetchImpl?: typeof globalThis.fetch,
): FeedbackLiveView {
  return httpLiveView(
    url,
    orderedList((item: FeedbackLiveItem) => item.id),
    fetchImpl,
  );
}
