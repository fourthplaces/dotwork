// Two-Lane WorkspaceChannel WebSocket client (`/api/dotwork/workspaces/{id}/channel`).
// Maintains a resumable `ParticipantSession` (`resumeToken` + `durable` seq + `epoch`),
// replays `missedEvents` on reconnect, triggers full snapshot resync on `resync_required` or
// epoch mismatch, and isolates Volatile presence frames from Durable document/thread events.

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
  durableSeq?: number;
  missedEvents?: Array<Record<string, unknown>>;
  resyncRequired?: boolean;
};

export type WorkspaceChannelClientOptions = {
  url: string;
  workspaceId: string;
  name?: string;
  avatarHash?: string | null;
  topics?: ChannelFeedTopic[];
  onWelcome?: (welcome: ChannelWelcome) => void;
  onDurableEvent?: (ev: ChannelDurableEvent) => void;
  onVolatileEvent?: (ev: ChannelVolatileEvent) => void;
  onResyncRequired?: (info: { epoch: number; rev: number }) => void;
  WebSocketImpl?: typeof WebSocket;
};

type PendingCommand = {
  resolve: (result: unknown) => void;
  reject: (err: Error) => void;
};

export class WorkspaceChannelClient {
  private readonly opts: WorkspaceChannelClientOptions;
  private ws: WebSocket | null = null;
  private closed = false;
  private resumeToken: string | null = null;
  private sessionId: string | null = null;
  private durableSeq = 0;
  private epoch = 0;
  private nextReqId = 1;
  private reconnectAttempt = 0;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private readonly pending = new Map<string, PendingCommand>();

  constructor(opts: WorkspaceChannelClientOptions) {
    this.opts = opts;
  }

  get currentSessionId(): string | null {
    return this.sessionId;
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
      if (this.closed || this.ws !== socket) return;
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
            capabilities: ['stage', 'threads', 'presence'],
          },
          topics: this.opts.topics ?? ['docs', 'threads', 'presence'],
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
      if (kind === 'reply') {
        const id = String(frame.id ?? '');
        const entry = this.pending.get(id);
        if (!entry) return;
        this.pending.delete(id);
        if (frame.ok) {
          entry.resolve(frame.result);
        } else {
          entry.reject(new Error(String(frame.error ?? 'WorkspaceChannel command failed')));
        }
      }
    };

    socket.onclose = () => {
      if (this.ws === socket) {
        this.ws = null;
      }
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
    if (seq > this.durableSeq) {
      this.durableSeq = seq;
    }
    if (eventType === 'epoch_bumped') {
      const nextEpoch = typeof payload.epoch === 'number' ? payload.epoch : this.epoch + 1;
      this.epoch = nextEpoch;
      this.opts.onResyncRequired?.({ epoch: nextEpoch, rev });
    }
    this.opts.onDurableEvent?.({
      lane: 'durable',
      topic: (frame.topic as ChannelFeedTopic) ?? 'docs',
      seq,
      eventType,
      rev,
      payload,
    });
  }

  sendCommand<T = unknown>(command: string, params: Record<string, unknown> = {}): Promise<T> {
    if (!this.ws || this.ws.readyState !== 1) {
      return Promise.reject(new Error('WorkspaceChannel is not connected'));
    }
    const id = `cmd-${this.nextReqId++}`;
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, {
        resolve: (val) => resolve(val as T),
        reject,
      });
      try {
        this.ws!.send(JSON.stringify({ type: 'command', id, command, params }));
      } catch (err) {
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

  dispose(): void {
    this.closed = true;
    if (this.reconnectTimer !== null) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
    this.rejectAllPending('WorkspaceChannel disposed');
    if (this.ws) {
      try {
        if (this.ws.readyState === 1) {
          this.ws.send(JSON.stringify({ type: 'bye' }));
        }
        this.ws.close();
      } catch {
        /* ignore close errors */
      }
      this.ws = null;
    }
  }

  private rejectAllPending(reason: string): void {
    const err = new Error(reason);
    for (const p of this.pending.values()) {
      p.reject(err);
    }
    this.pending.clear();
  }

  private scheduleReconnect(): void {
    if (this.closed || this.reconnectTimer !== null) return;
    const delayMs = Math.min(8000, 350 * Math.pow(2, this.reconnectAttempt));
    this.reconnectAttempt += 1;
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      this.connect();
    }, delayMs);
  }
}
