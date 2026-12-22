// Two-Lane WorkspaceChannel WebSocket client (`/api/dotwork/workspaces/{id}/channel`).
// Maintains a resumable `ParticipantSession` (`resumeToken` + `durable` seq + `epoch`),
// replays `missedEvents` on reconnect, triggers full snapshot resync on `resync_required` or
// epoch mismatch, and isolates Volatile presence frames from Durable document/thread events.

import type { AttentionStop, PointerIntent, PresencePointer } from './attentionTypes.ts';
import type {
  BlobRef,
  CapturePlan,
  CapturedFramePayload,
  DoodleStroke,
  DoodleStrokeKind,
  LiveDoodleStroke,
  ParticipantFeatures,
  ParticipantPresence,
  SurfaceFeatures,
} from './types.ts';

export type ChannelCaptureHandler = (req: {
  requestId: string;
  plan: CapturePlan;
  reportProgress: (completed: number, total: number) => void;
}) => Promise<CapturedFramePayload[]>;

export type ChannelFeedTopic = 'docs' | 'threads' | 'presence' | 'staging';

export type ChannelDurableEvent = {
  lane: 'durable';
  topic: ChannelFeedTopic;
  seq: number;
  eventType: string;
  rev: number;
  payload: Record<string, unknown>;
};

export type ChannelVolatileEvent = {
  lane: 'volatile';
  topic: 'presence';
  eventType: string;
  rev: number;
  payload: Record<string, unknown>;
};

export type ChannelWelcome = {
  protocolVersion: number;
  principal?: {
    id: string;
    policy?: string;
    onBehalfOf?: string | null;
    badge?: string;
  };
  sessionId: string;
  resumeToken: string;
  channelId: string;
  name: string;
  color: string;
  avatarHash?: string | null;
  resumed: boolean;
  workspace: {
    id: string;
    epoch: number;
    rev: number;
    files: string[];
  };
  roster: Array<Record<string, unknown>>;
  features?: SurfaceFeatures;
  doodleStrokes?: DoodleStroke[];
  durableSeq?: number;
  missedEvents?: Array<Record<string, unknown>>;
  resyncRequired?: boolean;
};

export type WorkspaceChannelClientOptions = {
  url: string;
  workspaceId: string;
  name?: string;
  avatarHash?: string | null;
  /** Stable per-window identity (`?window=<id>` or tab-minted on load). */
  windowId?: string | null;
  /** True when `windowId` came from an explicit `?window=<id>` URL/host binding. */
  windowBound?: boolean;
  features?: ParticipantFeatures;
  topics?: ChannelFeedTopic[];
  onWelcome?: (welcome: ChannelWelcome) => void;
  onDurableEvent?: (ev: ChannelDurableEvent) => void;
  onVolatileEvent?: (ev: ChannelVolatileEvent) => void;
  onResyncRequired?: (info: { epoch: number; rev: number }) => void;
  onCaptureRequest?: ChannelCaptureHandler;
  WebSocketImpl?: typeof WebSocket;
};

type PendingCommand = {
  resolve: (result: unknown) => void;
  reject: (err: Error) => void;
  timer: ReturnType<typeof setTimeout> | null;
};

export class WorkspaceChannelClient {
  private readonly opts: WorkspaceChannelClientOptions;
  private ws: WebSocket | null = null;
  private closed = false;
  private resumeToken: string | null = null;
  private sessionId: string | null = null;
  private principalId: string | null = null;
  private durableSeq = 0;
  private epoch = 0;
  private nextReqId = 1;
  private reconnectAttempt = 0;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private readonly pending = new Map<string, PendingCommand>();
  private readonly durableListeners = new Set<(ev: ChannelDurableEvent) => void>();
  private captureHandler: ChannelCaptureHandler | null = null;
  private pageHideHandler: (() => void) | null = null;

  constructor(opts: WorkspaceChannelClientOptions) {
    this.opts = opts;
    this.captureHandler = opts.onCaptureRequest ?? null;
    if (typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
      this.pageHideHandler = () => {
        this.sendByeAndClose();
      };
      window.addEventListener('pagehide', this.pageHideHandler);
    }
  }

  /** Subscribe an additional listener to durable events (e.g. StudioSessionClient single-socket bind). */
  subscribeDurable(listener: (ev: ChannelDurableEvent) => void): () => void {
    this.durableListeners.add(listener);
    return () => {
      this.durableListeners.delete(listener);
    };
  }

  /** Attach or replace the live canvas capture handler served over this single `/channel` socket. */
  setCaptureHandler(handler: ChannelCaptureHandler | null): () => void {
    this.captureHandler = handler;
    return () => {
      if (this.captureHandler === handler) {
        this.captureHandler = this.opts.onCaptureRequest ?? null;
      }
    };
  }

  /** Send a raw JSON frame over the open channel socket (returns true if sent). */
  sendRaw(payload: Record<string, unknown>): boolean {
    if (!this.ws || this.ws.readyState !== 1) return false;
    try {
      this.ws.send(JSON.stringify(payload));
      return true;
    } catch {
      return false;
    }
  }

  get currentSessionId(): string | null {
    return this.sessionId;
  }

  get currentPrincipalId(): string | null {
    return this.principalId;
  }

  get currentEpoch(): number {
    return this.epoch;
  }

  get currentDurableSeq(): number {
    return this.durableSeq;
  }

  connect(): void {
    if (this.closed) return;
    const WS = this.opts.WebSocketImpl ?? (typeof WebSocket !== 'undefined' ? WebSocket : null);
    if (!WS) return;

    let socket: WebSocket;
    try {
      socket = new WS(this.opts.url);
    } catch {
      this.scheduleReconnect();
      return;
    }
    this.ws = socket;

    socket.onopen = () => {
      if (this.closed || this.ws !== socket) {
        try {
          socket.close();
        } catch {
          /* ignore */
        }
        return;
      }
      this.reconnectAttempt = 0;
      const cursors: Record<string, string> = {};
      if (this.durableSeq > 0) cursors.durable = String(this.durableSeq);
      if (this.epoch > 0) cursors.epoch = String(this.epoch);
      socket.send(
        JSON.stringify({
          type: 'hello',
          protocolVersion: 1,
          workspaceId: this.opts.workspaceId,
          ...(this.resumeToken ? { resumeToken: this.resumeToken } : {}),
          profile: {
            name: this.opts.name ?? 'Designer',
            ...(this.opts.avatarHash ? { avatarHash: this.opts.avatarHash } : {}),
            ...(this.opts.windowId ? { windowId: this.opts.windowId } : {}),
            ...(this.opts.windowId && this.opts.windowBound ? { windowBound: true } : {}),
            capabilities: ['ui', 'followable', 'stage', 'threads', 'presence'],
            features: this.opts.features ?? WorkspaceChannelClient.defaultStudioParticipantFeatures(),
          },
          topics: this.opts.topics ?? ['docs', 'threads', 'presence', 'staging'],
          cursors,
        }),
      );
    };

    socket.onmessage = (evt) => {
      if (this.closed || this.ws !== socket) return;
      let frame: Record<string, unknown>;
      try {
        frame = JSON.parse(String(evt.data)) as Record<string, unknown>;
      } catch {
        return;
      }
      const kind = String(frame.type ?? '');
      if (kind === 'welcome' && frame.welcome && typeof frame.welcome === 'object') {
        const welcome = frame.welcome as ChannelWelcome;
        this.sessionId = welcome.sessionId;
        this.principalId =
          typeof welcome.principal?.id === 'string' ? welcome.principal.id : null;
        this.resumeToken = welcome.resumeToken;
        if (typeof welcome.workspace?.epoch === 'number') {
          this.epoch = welcome.workspace.epoch;
        }
        if (typeof welcome.durableSeq === 'number' && welcome.durableSeq > this.durableSeq) {
          this.durableSeq = welcome.durableSeq;
        }
        this.opts.onWelcome?.(welcome);
        if (welcome.resyncRequired) {
          this.opts.onResyncRequired?.({
            epoch: welcome.workspace?.epoch ?? this.epoch,
            rev: welcome.workspace?.rev ?? 0,
          });
        } else if (Array.isArray(welcome.missedEvents)) {
          for (const raw of welcome.missedEvents) {
            this.handleFeedFrame(raw);
          }
        }
        return;
      }
      if (kind === 'feed') {
        this.handleFeedFrame(frame);
        return;
      }
      if (kind === 'resync_required') {
        const epoch = typeof frame.epoch === 'number' ? frame.epoch : this.epoch;
        const rev = typeof frame.rev === 'number' ? frame.rev : 0;
        this.epoch = epoch;
        this.opts.onResyncRequired?.({ epoch, rev });
        return;
      }
      if (kind === 'capture_request' && typeof frame.requestId === 'string') {
        const reqId = frame.requestId;
        const plan = frame.plan as CapturePlan;
        const handler = this.captureHandler;
        if (!handler) {
          this.sendRaw({
            type: 'capture_response',
            requestId: reqId,
            error: 'Studio channel client has no capture handler attached.',
          });
          return;
        }
        const reportProgress = (completed: number, total: number) => {
          this.sendRaw({ type: 'capture_progress', requestId: reqId, completed, total });
        };
        void handler({ requestId: reqId, plan, reportProgress })
          .then((frames) => {
            this.sendRaw({ type: 'capture_response', requestId: reqId, frames });
          })
          .catch((err) => {
            this.sendRaw({
              type: 'capture_response',
              requestId: reqId,
              error: err instanceof Error ? err.message : String(err),
            });
          });
        return;
      }
      if (kind === 'reply') {
        const id = String(frame.id ?? '');
        const entry = this.pending.get(id);
        if (!entry) return;
        this.pending.delete(id);
        if (entry.timer !== null) clearTimeout(entry.timer);
        if (frame.ok) {
          entry.resolve(frame.result);
        } else {
          entry.reject(new Error(String(frame.error ?? 'WorkspaceChannel command failed')));
        }
      }
    };

    socket.onclose = () => {
      if (this.ws !== socket) {
        return;
      }
      this.ws = null;
      this.rejectAllPending('WorkspaceChannel disconnected');
      if (!this.closed) {
        this.scheduleReconnect();
      }
    };

    socket.onerror = () => {
      // `onclose` handles cleanup and reconnect scheduling.
    };
  }

  private handleFeedFrame(frame: Record<string, unknown>): void {
    const lane = String(frame.lane ?? 'durable');
    const eventType = String(frame.eventType ?? '');
    const rev = typeof frame.rev === 'number' ? frame.rev : 0;
    const payload =
      frame.payload && typeof frame.payload === 'object'
        ? (frame.payload as Record<string, unknown>)
        : {};
    if (lane === 'volatile') {
      this.opts.onVolatileEvent?.({
        lane: 'volatile',
        topic: 'presence',
        eventType,
        rev,
        payload,
      });
      return;
    }
    const seq = typeof frame.seq === 'number' ? frame.seq : 0;
    const isDurable = frame.durable !== false;
    if (isDurable && seq > this.durableSeq) {
      this.durableSeq = seq;
    }
    if (eventType === 'epoch_bumped') {
      const nextEpoch = typeof payload.epoch === 'number' ? payload.epoch : this.epoch + 1;
      this.epoch = nextEpoch;
      this.opts.onResyncRequired?.({ epoch: nextEpoch, rev });
    }
    const durableEv: ChannelDurableEvent = {
      lane: 'durable',
      topic: (frame.topic as ChannelFeedTopic) ?? 'docs',
      seq,
      eventType,
      rev,
      payload,
    };
    this.opts.onDurableEvent?.(durableEv);
    for (const listener of this.durableListeners) {
      try {
        listener(durableEv);
      } catch {
        /* isolate listener faults */
      }
    }
  }

  sendCommand<T = unknown>(
    command: string,
    params: Record<string, unknown> = {},
    timeoutMs = 30_000,
  ): Promise<T> {
    if (!this.ws || this.ws.readyState !== 1) {
      return Promise.reject(new Error('WorkspaceChannel is not connected'));
    }
    const id = `cmd-${this.nextReqId++}`;
    return new Promise<T>((resolve, reject) => {
      const timer =
        timeoutMs > 0
          ? setTimeout(() => {
              if (this.pending.delete(id)) {
                reject(new Error(`WorkspaceChannel command "${command}" timed out after ${timeoutMs}ms`));
              }
            }, timeoutMs)
          : null;
      this.pending.set(id, {
        resolve: (val) => resolve(val as T),
        reject,
        timer,
      });
      try {
        this.ws!.send(JSON.stringify({ type: 'command', id, command, params }));
      } catch (err) {
        if (timer !== null) clearTimeout(timer);
        this.pending.delete(id);
        reject(err instanceof Error ? err : new Error(String(err)));
      }
    });
  }

  publishVolatile(frame: Record<string, unknown>): void {
    if (!this.ws || this.ws.readyState !== 1) return;
    try {
      this.ws.send(
        JSON.stringify({
          type: 'volatile',
          frame: {
            epoch: this.epoch || 1,
            baseRev: 0,
            ...frame,
          },
        }),
      );
    } catch {
      /* best-effort volatile frame */
    }
  }

  revertGroup(txGroupId: string): Promise<unknown> {
    return this.sendCommand('history.revertGroup', { txGroupId });
  }

  requestCancel(threadId: string): Promise<unknown> {
    return this.sendCommand('thread.requestCancel', { threadId });
  }

  /**
   * Signal live typing on any `threadId` (`"main"`, stage comment pin, or DM/topic thread).
   * The Rust backend owns the expiry timer (default 3.5s) and clears automatically on expiry
   * or immediately when a message is posted to `threadId`. Pass `ttlMs: 0` to clear immediately.
   */
  typing(threadId = 'main', ttlMs?: number): Promise<unknown> {
    return this.sendCommand('presence.typing', {
      threadId,
      ...(ttlMs !== undefined ? { ttlMs } : {}),
    });
  }

  /** Set or clear an ephemeral Figma-style `/` cursor chat pill (server-managed TTL, default 6s). */
  cursorChat(text: string, ttlMs?: number): Promise<unknown> {
    return this.sendCommand('presence.cursorChat', {
      text,
      ...(ttlMs !== undefined ? { ttlMs } : {}),
    });
  }

  /** Drop an ephemeral canvas spotlight/ping ripple at `(x, y)` (server-managed TTL, default 4s). */
  spotlight(
    x: number,
    y: number,
    options?: { document?: string; label?: string; ttlMs?: number },
  ): Promise<unknown> {
    return this.sendCommand('presence.spotlight', {
      x,
      y,
      ...(options?.document ? { document: options.document } : {}),
      ...(options?.label ? { label: options.label } : {}),
      ...(options?.ttlMs !== undefined ? { ttlMs: options.ttlMs } : {}),
    });
  }

  /** Set a platform-agnostic spatial attention pointer (1..12 stops) with fail-closed server scoping. */
  point(req: {
    stops: AttentionStop[];
    intent?: PointerIntent;
    targetSessionId?: string | null;
    threadId?: string | null;
    ttlMs?: number;
  }): Promise<unknown> {
    return this.sendCommand('presence.point', {
      stops: req.stops,
      intent: req.intent ?? 'ambient',
      ...(req.targetSessionId ? { targetSessionId: req.targetSessionId } : {}),
      ...(req.threadId ? { threadId: req.threadId } : {}),
      ...(req.ttlMs !== undefined ? { ttlMs: req.ttlMs } : {}),
    });
  }

  /** Set or clear who this session is currently following (enables live follower awareness). */
  follow(targetSessionId: string | null): Promise<unknown> {
    return this.sendCommand('presence.follow', { targetSessionId });
  }

  /** Lock a first-wins answer on a `MessageBlock::Prompt` card. */
  answerPrompt(req: {
    entryId: string;
    promptId: string;
    selectedIds?: string[];
    value?: number | null;
    note?: string | null;
    appendReply?: boolean;
  }): Promise<unknown> {
    return this.sendCommand('thread.answerPrompt', req);
  }

  /** Select an item inside a `MessageBlock::Gallery` card. */
  selectGallery(entryId: string, galleryId: string, itemId: string): Promise<unknown> {
    return this.sendCommand('thread.selectGallery', { entryId, galleryId, itemId });
  }

  /** Toggle an emoji reaction on any `RoomMessage` entry. */
  react(entryId: string, emoji: string, remove?: boolean): Promise<unknown> {
    return this.sendCommand('thread.react', {
      entryId,
      emoji,
      ...(remove !== undefined ? { remove } : {}),
    });
  }

  /** Update this participant's read watermark on `threadId`. */
  markRead(threadId: string, lastEntryId: string): Promise<unknown> {
    return this.sendCommand('presence.read', { threadId, lastEntryId });
  }

  /** Post a rich Room entry (`attachments`, `blocks`, `replyTo`, `to`) on any `threadId`. */
  postThreadEntry(req: {
    threadId: string;
    text: string;
    kind?: 'message' | 'step';
    attachments?: BlobRef[];
    blocks?: unknown[];
    replyTo?: string;
    to?: string[];
  }): Promise<unknown> {
    return this.sendCommand('thread.postEntry', req);
  }

  /** Add or update a freehand stroke, directional motion arrow, or callout on the shared doodle board. */
  doodleUpsertStroke(req: {
    strokeId?: string;
    kind: DoodleStrokeKind;
    points: Array<[number, number]>;
    pointTimesMs?: number[];
    durationMs?: number;
    targetId?: string;
    targetLabel?: string;
    color?: string;
    width?: number;
    label?: string;
    document?: string;
  }): Promise<unknown> {
    return this.sendCommand('doodle.upsertStroke', req);
  }

  /** Erase a single stroke or motion arrow from the shared doodle board. */
  doodleEraseStroke(strokeId: string): Promise<unknown> {
    return this.sendCommand('doodle.eraseStroke', { strokeId });
  }

  /** Clear strokes on the shared doodle board (optionally scoped to `document`). */
  doodleClear(document?: string): Promise<unknown> {
    return this.sendCommand('doodle.clear', document ? { document } : {});
  }

  /** Bundle active doodle strokes (+ optional PNG `BlobRef`) into a Room thread entry (`MessageBlock::Doodle`). */
  doodleCommitToThread(req: {
    threadId?: string;
    title?: string;
    text?: string;
    document?: string;
    blob?: BlobRef | null;
    clearBoard?: boolean;
  }): Promise<unknown> {
    return this.sendCommand('doodle.commitToThread', req);
  }

  /** Discover all built-in AND custom engine (`engines/<name>/schema.json`) pipelines + host capabilities. */
  describePipelines(): Promise<unknown> {
    return this.sendCommand('pipeline.describe', {});
  }

  /** Stream live stage progress for any built-in or custom engine pipeline. */
  reportPipelineProgress(progress: Record<string, unknown>): Promise<unknown> {
    return this.sendCommand('pipeline.progress', progress);
  }

  /** Run a built-in engine pipeline or obtain an `agent_driven` handoff for a custom engine. */
  runPipeline(req: {
    styleId?: string;
    targetId?: string;
    artDirection?: string;
    blobShas?: string[];
  }): Promise<unknown> {
    return this.sendCommand('pipeline.run', req);
  }

  /** Promote a workspace-scoped `BlobStore` attachment/doodle into immutable `sources/*`. */
  promoteBlobToSource(sha256: string, filename?: string): Promise<unknown> {
    return this.sendCommand('sources.promoteBlob', filename ? { sha256, filename } : { sha256 });
  }

  /** Stage or update a private/public multi-file draft (`.pc` + `codeWrites` + `assetWrites`). */
  upsertDraft(variation: Record<string, unknown>): Promise<unknown> {
    return this.sendCommand('staging.upsertDraft', { variation });
  }

  /** Off-screen dry-run validating a staged draft's schemas, blobs, and stale conflicts. */
  verifyDraft(variationId: string): Promise<unknown> {
    return this.sendCommand('staging.verifyDraft', { variationId });
  }

  /** Atomically publish a staged draft onto the live canvas through SessionReconciler. */
  applyDraft(
    variationId: string,
    opts?: { threadId?: string; txGroupId?: string; force?: boolean },
  ): Promise<unknown> {
    return this.sendCommand('staging.apply', { variationId, ...(opts ?? {}) });
  }

  /** Engine-agnostic Vision ML (CoreML/Qwen cutout or layer decompose) on a workspace BlobRef. */
  mediaVision(op: 'cutout' | 'decompose', blobSha256: string): Promise<unknown> {
    return this.sendCommand('media.vision', { op, blobSha256 });
  }

  /** Engine-agnostic image generation conditioned on optional workspace BlobRefs -> BlobRef. */
  mediaGenerate(prompt: string, referenceBlobShas?: string[], name?: string): Promise<unknown> {
    return this.sendCommand('media.generate', {
      prompt,
      ...(referenceBlobShas ? { referenceBlobShas } : {}),
      ...(name ? { name } : {}),
    });
  }

  private parseChannelHttpEndpoint(): { httpBase: string; token: string | null } {
    const httpUrl = this.opts.url
      .replace(/^ws:\/\//i, 'http://')
      .replace(/^wss:\/\//i, 'https://');
    const qIdx = httpUrl.indexOf('?');
    let token: string | null = null;
    if (qIdx >= 0) {
      const sp = new URLSearchParams(httpUrl.slice(qIdx + 1));
      token = sp.get('token');
    }
    const httpBase = (qIdx >= 0 ? httpUrl.slice(0, qIdx) : httpUrl).replace(/\/channel$/, '');
    return { httpBase, token };
  }

  /** Build the immutable HTTP URL for a content-addressed attachment blob. */
  blobUrl(sha256: string): string {
    const { httpBase, token } = this.parseChannelHttpEndpoint();
    const tokQs = token ? `?token=${encodeURIComponent(token)}` : '';
    return `${httpBase}/blobs/${encodeURIComponent(sha256)}${tokQs}`;
  }

  /** Upload a content-addressed attachment blob (`BlobRef`, SVG/HTML XSS rejected by server). */
  async uploadBlob(
    bytes: Blob | ArrayBuffer | Uint8Array,
    name: string,
    mediaType = 'application/octet-stream',
    signal?: AbortSignal,
  ): Promise<{ blob: BlobRef; url: string }> {
    const { httpBase, token } = this.parseChannelHttpEndpoint();
    const qs = `?name=${encodeURIComponent(name)}&mediaType=${encodeURIComponent(mediaType)}`;
    const body: BodyInit =
      bytes instanceof Uint8Array
        ? new Uint8Array(bytes).buffer
        : bytes;
    const headers: Record<string, string> = { 'Content-Type': mediaType };
    if (token) headers.Authorization = `Bearer ${token}`;
    const res = await fetch(`${httpBase}/blobs${qs}`, {
      method: 'POST',
      headers,
      body,
      ...(signal ? { signal } : {}),
    });
    if (!res.ok) {
      const text = await res.text().catch(() => '');
      let msg = `Failed to upload attachment blob (HTTP ${res.status})`;
      try {
        const parsed = JSON.parse(text) as { error?: string };
        if (parsed.error) msg = parsed.error;
      } catch {
        if (text.trim()) msg = text.trim().slice(0, 240);
      }
      throw new Error(msg);
    }
    const data = (await res.json()) as {
      ok?: boolean;
      error?: string;
      blob?: BlobRef;
      url?: string;
    };
    if (!data.ok || !data.blob || !data.url) {
      throw new Error(data.error ?? 'Failed to upload attachment blob');
    }
    return { blob: data.blob, url: data.url };
  }

  /** Declared participant capabilities advertised in `Hello`. */
  static defaultStudioParticipantFeatures(): ParticipantFeatures {
    return {
      canEdit: true,
      canStreamSteps: false,
      canHandleCancel: true,
      canRenderCapture: true,
      canProposeOptions: false,
      canAskPrompts: true,
      canInterpretDoodles: false,
    };
  }

  private sendByeAndClose(): void {
    const sock = this.ws;
    if (!sock) return;
    this.ws = null;
    try {
      if (sock.readyState === 1) {
        sock.send(JSON.stringify({ type: 'bye' }));
      }
      sock.close();
    } catch {
      /* ignore close errors */
    }
  }

  dispose(): void {
    this.closed = true;
    if (
      this.pageHideHandler &&
      typeof window !== 'undefined' &&
      typeof window.removeEventListener === 'function'
    ) {
      window.removeEventListener('pagehide', this.pageHideHandler);
      this.pageHideHandler = null;
    }
    if (this.reconnectTimer !== null) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
    this.rejectAllPending('WorkspaceChannel disposed');
    this.sendByeAndClose();
  }

  private rejectAllPending(reason: string): void {
    const err = new Error(reason);
    for (const p of this.pending.values()) {
      if (p.timer !== null) clearTimeout(p.timer);
      p.reject(err);
    }
    this.pending.clear();
  }

  private scheduleReconnect(): void {
    if (this.closed || this.reconnectTimer !== null) return;
    const baseMs = Math.min(8000, 350 * Math.pow(2, this.reconnectAttempt));
    const jitteredMs = Math.round(baseMs * (0.75 + Math.random() * 0.5));
    this.reconnectAttempt += 1;
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      this.connect();
    }, jitteredMs);
  }
}

/**
 * Project a raw `WorkspaceChannel` `ParticipantSession` roster entry into Studio's canonical
 * `ParticipantPresence` shape so `/channel` peers share the exact same canvas cursors,
 * peer selection boxes, activity badges, and Follow Mode as legacy `/ws` participants.
 */
export function projectChannelSessionToPresence(
  raw: Record<string, unknown>,
): ParticipantPresence | null {
  const sessionId = typeof raw.sessionId === 'string' ? raw.sessionId : '';
  if (!sessionId) return null;
  if (raw.state === 'suspended') return null;
  const principal =
    raw.principal && typeof raw.principal === 'object'
      ? (raw.principal as Record<string, unknown>)
      : {};
  const badge = String(principal.badge ?? 'local');
  const explicitKind = raw.kind;
  const kind: ParticipantPresence['kind'] =
    explicitKind === 'agent' || explicitKind === 'human' || explicitKind === 'tool'
      ? explicitKind
      : badge === 'delegated'
        ? 'agent'
        : badge === 'disk'
          ? 'tool'
          : 'human';
  const name = typeof raw.name === 'string' && raw.name.trim() ? raw.name : 'Participant';
  const pres =
    raw.presence && typeof raw.presence === 'object'
      ? (raw.presence as Record<string, unknown>)
      : null;
  return {
    id: sessionId,
    principalId: typeof principal.id === 'string' && principal.id.trim() ? principal.id : null,
    windowId: typeof raw.windowId === 'string' && raw.windowId.trim() ? raw.windowId.trim() : null,
    windowBound: Boolean(raw.windowBound),
    kind,
    name,
    focus: pres ? projectVolatileFrameToFocus(pres) : null,
    activity: pres ? projectVolatileFrameToActivity(pres, name) : null,
    typingThreadId: pres ? extractTypingThreadId(pres) : null,
    cursorChat: pres ? extractCursorChat(pres) : null,
    spotlight: pres ? extractSpotlight(pres) : null,
    pointer: pres ? extractPointer(pres) : null,
    followingSessionId:
      typeof pres?.followingSessionId === 'string' ? pres.followingSessionId : null,
    liveStroke: pres ? extractLiveStroke(pres) : null,
    updatedAtMs:
      typeof pres?.updatedAtMs === 'number'
        ? pres.updatedAtMs
        : typeof raw.lastSeenMs === 'number'
          ? raw.lastSeenMs
          : 0,
  };
}

export function applyVolatileFrameToPresence(
  prev: ParticipantPresence,
  frame: Record<string, unknown>,
): ParticipantPresence {
  return {
    ...prev,
    focus: projectVolatileFrameToFocus(frame),
    activity: projectVolatileFrameToActivity(frame, prev.name),
    typingThreadId: extractTypingThreadId(frame),
    cursorChat: extractCursorChat(frame),
    spotlight: extractSpotlight(frame),
    pointer: extractPointer(frame),
    followingSessionId:
      typeof frame.followingSessionId === 'string' ? frame.followingSessionId : null,
    liveStroke: extractLiveStroke(frame),
    updatedAtMs: typeof frame.updatedAtMs === 'number' ? frame.updatedAtMs : prev.updatedAtMs,
  };
}

function extractLiveStroke(frame: Record<string, unknown>): LiveDoodleStroke | null {
  const ls =
    frame.liveStroke && typeof frame.liveStroke === 'object'
      ? (frame.liveStroke as Record<string, unknown>)
      : null;
  if (!ls || typeof ls.strokeId !== 'string' || !Array.isArray(ls.points) || ls.points.length === 0) {
    return null;
  }
  return {
    strokeId: ls.strokeId,
    kind: (ls.kind === 'arrow' || ls.kind === 'callout' ? ls.kind : 'stroke') as DoodleStrokeKind,
    color: typeof ls.color === 'string' ? ls.color : '#6ee7b7',
    width: typeof ls.width === 'number' ? ls.width : 3,
    points: ls.points as Array<[number, number]>,
    label: typeof ls.label === 'string' ? ls.label : null,
    document: typeof ls.document === 'string' ? ls.document : null,
  };
}

function extractTypingThreadId(frame: Record<string, unknown>): string | null {
  const typing =
    frame.typing && typeof frame.typing === 'object'
      ? (frame.typing as Record<string, unknown>)
      : null;
  return typeof typing?.threadId === 'string' && typing.threadId.trim()
    ? typing.threadId.trim()
    : null;
}

function extractCursorChat(frame: Record<string, unknown>): string | null {
  const chat =
    frame.cursorChat && typeof frame.cursorChat === 'object'
      ? (frame.cursorChat as Record<string, unknown>)
      : null;
  return typeof chat?.text === 'string' && chat.text.trim() ? chat.text.trim() : null;
}

function extractSpotlight(
  frame: Record<string, unknown>,
): ParticipantPresence['spotlight'] {
  const spot =
    frame.spotlight && typeof frame.spotlight === 'object'
      ? (frame.spotlight as Record<string, unknown>)
      : null;
  if (!spot || typeof spot.x !== 'number' || typeof spot.y !== 'number') return null;
  return {
    x: spot.x,
    y: spot.y,
    document: typeof spot.document === 'string' ? spot.document : null,
    label: typeof spot.label === 'string' ? spot.label : null,
  };
}

function extractPointer(frame: Record<string, unknown>): PresencePointer | null {
  const raw =
    frame.pointer && typeof frame.pointer === 'object'
      ? (frame.pointer as Record<string, unknown>)
      : null;
  if (!raw || typeof raw.id !== 'string' || !Array.isArray(raw.stops) || raw.stops.length === 0) {
    return null;
  }
  return {
    id: raw.id,
    stops: raw.stops as AttentionStop[],
    intent: raw.intent === 'show' ? 'show' : 'ambient',
    targetPrincipalId: typeof raw.targetPrincipalId === 'string' ? raw.targetPrincipalId : null,
    targetSessionId: typeof raw.targetSessionId === 'string' ? raw.targetSessionId : null,
    atMs: typeof raw.atMs === 'number' ? raw.atMs : 0,
    expiresAtMs: typeof raw.expiresAtMs === 'number' ? raw.expiresAtMs : 0,
  };
}

function projectVolatileFrameToFocus(
  frame: Record<string, unknown>,
): ParticipantPresence['focus'] {
  const activePcPath =
    typeof frame.activeDocument === 'string' ? frame.activeDocument : null;
  const sel = Array.isArray(frame.selection) ? frame.selection : [];
  const selectedEntityId = typeof sel[0] === 'string' ? sel[0] : null;
  const cur =
    frame.cursor && typeof frame.cursor === 'object'
      ? (frame.cursor as Record<string, unknown>)
      : null;
  const cursor: [number, number] | null =
    cur &&
    cur.visible !== false &&
    typeof cur.x === 'number' &&
    typeof cur.y === 'number'
      ? [cur.x, cur.y]
      : null;
  const viewport =
    frame.viewport && typeof frame.viewport === 'object'
      ? (frame.viewport as { width: number; height: number; zoom: number })
      : null;
  return {
    activePcPath,
    selectedEntityId,
    cursor,
    viewport,
    lockedParams: [],
    layers: [],
    controls: [],
  };
}

function projectVolatileFrameToActivity(
  frame: Record<string, unknown>,
  name?: string,
): ParticipantPresence['activity'] {
  const typingTid = extractTypingThreadId(frame);
  if (typingTid) {
    return {
      status: 'thinking',
      label: name ? `${name} is typing…` : 'Typing…',
      targetScope: typingTid,
    };
  }
  const act =
    frame.activity && typeof frame.activity === 'object'
      ? (frame.activity as Record<string, unknown>)
      : null;
  if (!act) return null;
  const scope =
    act.scope && typeof act.scope === 'object'
      ? (act.scope as Record<string, unknown>)
      : null;
  const targetScope =
    typeof scope?.threadId === 'string'
      ? scope.threadId
      : typeof scope?.sourceId === 'string'
        ? scope.sourceId
        : typeof scope?.document === 'string'
          ? scope.document
          : null;
  const rawStatus = String(act.status ?? 'idle');
  const status = (
    rawStatus === 'working' || rawStatus === 'editing' || rawStatus === 'running'
      ? 'proposing'
      : rawStatus === 'viewing' || rawStatus === 'inspecting' || rawStatus === 'selecting'
        ? 'observing'
        : rawStatus === 'typing'
          ? 'thinking'
          : rawStatus
  ) as NonNullable<ParticipantPresence['activity']>['status'];
  return {
    status,
    label: typeof act.label === 'string' ? act.label : null,
    targetScope,
  };
}
