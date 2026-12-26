import {
  createConversationLiveView,
  createFeedbackLiveView,
  createPcTreeLiveView,
  createRoomMessagesLiveView,
  createRoomThreadsLiveView,
  createStagingLiveView,
  type ConversationLiveView,
  type FeedbackLiveView,
  type PcTreeLiveView,
  type RoomMessagesLiveView,
  type RoomThreadsLiveView,
  type StagingLiveView,
} from './liveViews.ts';
import type {
  AppliedHistoryCommitResult,
  DraftPick,
  ElementTimeMachinePreview,
  HistoryDagState,
  PatchTapeWindow,
  PreparedHistoryCommit,
  RequestedScope,
  TakeOverlapReport,
} from '../domains/history/types.ts';
import type {
  CapturePlan,
  CapturedFramePayload,
  DesignerTurnResult,
  ExportDotworkResult,
  ParticipantPresence,
  PcEntryInfo,
  PcEvaluatedNode,
  PcFilesListing,
  PcGraphInterface,
  PcMutationOp,
  PcProjectIndex,
  RoomMessage,
  RoomThread,
  SessionHistoryEntry,
  StudioCapabilities,
  StudioEvent,
  StudioExportProgress,
  StudioFocus,
  StudioSessionSnapshot,
  ThreadAnchor,
  VariationProposal,
  VisionRunResult,
} from './types.ts';

import {
  BRUSHWORK_TRANSFORM_COMMAND,
  type BrushworkTransformParams,
} from './brushworkTransform.ts';

function trimTrailingSlash(url: string): string {
  return url.replace(/\/+$/, '');
}

function uint8ToBase64(bytes: Uint8Array): string {
  let binary = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

function base64ToUint8(b64: string): Uint8Array {
  const binary = atob(b64);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    out[i] = binary.charCodeAt(i);
  }
  return out;
}

export type LiveSignalTopic = 'pc' | 'staging' | 'room';

const ALL_LIVE_SIGNAL_TOPICS: readonly LiveSignalTopic[] = ['pc', 'staging', 'room'];

/**
 * Maps an inbound server event to the exact LiveView topics it invalidates (mirroring
 * `dotwork-server/src/live_views.rs`). Streaming `pc_updated` previews, `chat_delta`,
 * volatile presence, and agent progress steps return `[]` so they NEVER trigger HTTP
 * `view.read()` storms!
 */
export function liveSignalTopicsForEvent(
  eventType: string | undefined,
  payload?: Record<string, unknown>,
): readonly LiveSignalTopic[] {
  if (!eventType) return [];
  if (eventType === 'pc_updated') {
    return payload?.streaming === true ? [] : ['pc'];
  }
  switch (eventType) {
    case 'reconcile_committed':
    case 'reconcile_reverted':
    case 'undo':
    case 'redo':
    case 'style_synthesized':
    case 'command':
    case 'command_applied':
      return ['pc'];
    case 'staging_updated':
    case 'staging.updated':
    case 'staging.proposed':
    case 'staging.previewed':
    case 'staging.applied':
    case 'staging.discarded':
    case 'variation_proposed':
    case 'variation_previewed':
    case 'variation_applied':
    case 'variation_dismissed':
      return ['staging'];
    case 'room_thread_created':
    case 'room_thread_updated':
    case 'room_message_appended':
    case 'room_thread_cancel_requested':
    case 'room_anchors_updated':
    case 'conversation_appended':
    case 'lease_acquired':
    case 'lease_released':
    case 'epoch_bumped':
    case 'designer_turn':
      return ['room'];
    case 'session_opened':
    case 'session_restored':
      return ALL_LIVE_SIGNAL_TOPICS;
    default:
      return [];
  }
}

/**
 * Host-agnostic, framework-agnostic client for a single Dotwork Studio session.
 * Contains zero hardcoded backend paths, zero persistence, and zero gallery logic.
 */
export class DotworkSessionClient {
  readonly endpoint: string;
  readonly capabilitiesEndpoint: string;
  readonly feedbackEndpoint: string;
  readonly liveEndpoint: string;
  readonly wsEndpoint: string;
  private readonly http: typeof globalThis.fetch;
  private readonly defaultHeaders: Record<string, string>;
  private activeWs: WebSocket | null = null;
  private boundChannel: import('./channelClient.ts').WorkspaceChannelClient | null = null;
  private readonly liveSignalListeners = new Set<{
    listener: () => void;
    topics: ReadonlySet<LiveSignalTopic> | null;
  }>();

  /**
   * Bind a canonical Two-Lane `WorkspaceChannelClient` to this session client so
   * `connectLiveSocket()` and `syncContext()` multiplex over the single `/channel` socket
   * instead of opening a duplicate legacy `/ws` connection.
   */
  bindChannel(channel: import('./channelClient.ts').WorkspaceChannelClient | null): () => void {
    this.boundChannel = channel;
    return () => {
      if (this.boundChannel === channel) {
        this.boundChannel = null;
      }
    };
  }

  /** Notify LiveView subscribers (e.g. Room threads/messages) of a durable server update. */
  notifyLiveSignal(topics?: readonly LiveSignalTopic[]): void {
    this.emitLiveSignal(topics);
  }

  /** Subscribe to topic-filtered session change signals pushed over the single shared WebSocket. */
  onLiveSignal(
    listener: () => void,
    topics?: readonly LiveSignalTopic[],
  ): () => void {
    const entry = {
      listener,
      topics: topics && topics.length > 0 ? new Set(topics) : null,
    };
    this.liveSignalListeners.add(entry);
    return () => {
      this.liveSignalListeners.delete(entry);
    };
  }

  private emitLiveSignal(topics?: readonly LiveSignalTopic[]): void {
    if (topics && topics.length === 0) return;
    for (const entry of this.liveSignalListeners) {
      if (topics && entry.topics) {
        let matched = false;
        for (const t of topics) {
          if (entry.topics.has(t)) {
            matched = true;
            break;
          }
        }
        if (!matched) continue;
      }
      try {
        entry.listener();
      } catch {
        /* ignore subscriber error */
      }
    }
  }

  constructor(options: {
    endpoint: string;
    capabilitiesEndpoint?: string;
    /** Optional explicit WebSocket URL for reverse-proxied remote deployments (defaults to `<endpoint>/ws`). */
    wsEndpoint?: string;
    /** Optional default HTTP headers (e.g. `Authorization: Bearer ...` for remote multi-tenant hosts). */
    headers?: Record<string, string>;
    fetchImpl?: typeof globalThis.fetch;
  }) {
    this.endpoint = trimTrailingSlash(options.endpoint);
    if (options.capabilitiesEndpoint) {
      this.capabilitiesEndpoint = trimTrailingSlash(options.capabilitiesEndpoint);
    } else {
      const parent = this.endpoint.replace(/\/[^/]+$/, '');
      this.capabilitiesEndpoint = `${parent}/capabilities`;
    }
    this.feedbackEndpoint = this.capabilitiesEndpoint.replace(
      /\/sessions\/capabilities$/,
      '/feedback',
    );
    this.liveEndpoint = this.capabilitiesEndpoint.replace(
      /\/sessions\/capabilities$/,
      '/live',
    );
    this.wsEndpoint = options.wsEndpoint
      ? trimTrailingSlash(options.wsEndpoint)
      : `${this.endpoint.replace(/^http/i, 'ws')}/ws`;
    this.defaultHeaders = options.headers ?? {};
    const baseFetch = options.fetchImpl ?? ((...args) => globalThis.fetch(...args));
    this.http = (input, init) => {
      if (Object.keys(this.defaultHeaders).length === 0) return baseFetch(input, init);
      const merged = new Headers(this.defaultHeaders);
      if (init?.headers) {
        new Headers(init.headers).forEach((v, k) => merged.set(k, v));
      }
      return baseFetch(input, { ...init, headers: merged });
    };
  }

  async getSnapshot(): Promise<StudioSessionSnapshot> {
    const res = await this.http(this.endpoint, { method: 'GET' });
    const body = (await res.json()) as { ok?: boolean; error?: string; snapshot?: StudioSessionSnapshot };
    if (!body.ok || !body.snapshot) {
      throw new Error(body.error ?? `Failed to load session snapshot (HTTP ${res.status})`);
    }
    return body.snapshot;
  }

  async getCapabilities(): Promise<StudioCapabilities | null> {
    try {
      const res = await this.http(this.capabilitiesEndpoint, { method: 'GET' });
      const body = (await res.json()) as { ok?: boolean; capabilities?: StudioCapabilities };
      return body.ok && body.capabilities ? body.capabilities : null;
    } catch {
      return null;
    }
  }

  async dispatch(
    command: string,
    params: Record<string, unknown> = {},
    origin: 'designer' | 'host' = 'designer',
    expectedRev?: number,
    signal?: AbortSignal,
  ): Promise<StudioSessionSnapshot> {
    const res = await this.http(`${this.endpoint}/command`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ command, params, origin, expectedRev }),
      ...(signal ? { signal } : {}),
    });
    const body = (await res.json()) as { ok?: boolean; error?: string; snapshot?: StudioSessionSnapshot };
    if (!body.ok || !body.snapshot) {
      throw new Error(body.error ?? `Command "${command}" failed`);
    }
    if (command !== 'context.sync') {
      if (command.startsWith('variations.')) {
        this.emitLiveSignal(['staging']);
      } else if (
        command.startsWith('pc.') ||
        command === 'undo' ||
        command === 'redo' ||
        command === BRUSHWORK_TRANSFORM_COMMAND
      ) {
        this.emitLiveSignal(['pc']);
      } else {
        this.emitLiveSignal(['pc', 'staging']);
      }
    }
    return body.snapshot;
  }

  async importDotwork(bytes: Uint8Array, filename: string, activate = true): Promise<StudioSessionSnapshot> {
    const res = await this.http(`${this.endpoint}/import-dotwork`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        filename,
        activate,
        dotworkBase64: uint8ToBase64(bytes),
      }),
    });
    const body = (await res.json()) as { ok?: boolean; error?: string; snapshot?: StudioSessionSnapshot };
    if (!body.ok || !body.snapshot) {
      throw new Error(body.error ?? `Failed to import "${filename}"`);
    }
    this.emitLiveSignal(['pc', 'staging']);
    return body.snapshot;
  }

  async exportDotwork(designId?: string, targets?: string[]): Promise<ExportDotworkResult> {
    const res = await this.http(`${this.endpoint}/export-dotwork`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ designId, targets }),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      filename?: string;
      skinHash?: string;
      dotworkBase64?: string;
    };
    if (!body.ok || !body.dotworkBase64 || !body.filename) {
      throw new Error(body.error ?? 'Failed to export .dotwork bundle');
    }
    return {
      filename: body.filename,
      skinHash: body.skinHash ?? '',
      bytes: base64ToUint8(body.dotworkBase64),
    };
  }

  async designerTurn(
    prompt: string,
    framesBase64: string[] = [],
    options?: {
      mode?: 'auto' | 'resynthesize' | 'refine' | 'agent' | 'patch';
      styleId?: string;
      threadId?: string;
      runSettings?: import('./types.ts').ChatRunSettings;
    },
  ): Promise<DesignerTurnResult> {
    const res = await this.http(`${this.endpoint}/designer/turn`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        prompt,
        framesBase64,
        ...(options?.mode ? { mode: options.mode } : {}),
        ...(options?.styleId ? { styleId: options.styleId } : {}),
        ...(options?.threadId ? { threadId: options.threadId } : {}),
        ...(options?.runSettings ? { runSettings: options.runSettings } : {}),
      }),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      provider?: string;
      model?: string;
      reply?: string;
      patch?: Record<string, unknown>;
      resynthesized?: boolean;
      styleId?: string | null;
      engine?: string | null;
      renderModuleId?: string | null;
      checkpointId?: string | null;
      quickReplies?: Array<{ label: string; prompt: string }>;
      agentSteps?: Array<{
        step: number;
        action: string;
        thought?: string;
        ok: boolean;
        result?: unknown;
      }>;
      snapshot?: StudioSessionSnapshot;
    };
    if (!body.ok || !body.snapshot) {
      throw new Error(body.error ?? 'AI Designer turn failed');
    }
    return {
      provider: body.provider ?? 'unknown',
      model: body.model ?? '',
      reply: body.reply ?? '',
      patch: body.patch ?? {},
      resynthesized: Boolean(body.resynthesized),
      styleId: body.styleId ?? null,
      engine: body.engine ?? null,
      renderModuleId: body.renderModuleId ?? null,
      checkpointId: body.checkpointId ?? null,
      quickReplies: Array.isArray(body.quickReplies) ? body.quickReplies : undefined,
      agentSteps: Array.isArray(body.agentSteps) ? body.agentSteps : undefined,
      snapshot: body.snapshot,
    };
  }

  async steerDesignerTurn(
    text: string,
    threadId?: string,
  ): Promise<{ ok: boolean; steeredActiveTurn: boolean; messageId?: string }> {
    const res = await this.http(`${this.endpoint}/designer/steer`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        text,
        ...(threadId ? { threadId } : {}),
      }),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      steeredActiveTurn?: boolean;
      messageId?: string;
    };
    return {
      ok: Boolean(body.ok),
      steeredActiveTurn: Boolean(body.steeredActiveTurn),
      messageId: body.messageId,
    };
  }

  async cancelDesignerTurn(): Promise<{ ok: boolean; cancelled: boolean }> {
    const res = await this.http(`${this.endpoint}/designer/cancel`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: '{}',
    });
    const body = (await res.json()) as { ok?: boolean; cancelled?: boolean };
    return { ok: Boolean(body.ok), cancelled: Boolean(body.cancelled) };
  }

  async cancelShotgun(
    runId?: string,
    workerId?: string,
  ): Promise<{ ok: boolean; cancelled: boolean }> {
    const res = await this.http(`${this.endpoint}/shotgun/cancel`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        ...(runId ? { runId } : {}),
        ...(workerId ? { workerId } : {}),
      }),
    });
    const body = (await res.json()) as { ok?: boolean; cancelled?: boolean };
    return { ok: Boolean(body.ok), cancelled: Boolean(body.cancelled) };
  }

  async getBrief(options?: {
    focus?: string;
    maxChars?: number;
    includePreview?: boolean;
  }): Promise<{ brief: Record<string, unknown>; previewPngBase64?: string | null }> {
    const qs = new URLSearchParams();
    if (options?.focus) qs.set('focus', options.focus);
    if (options?.maxChars != null) qs.set('maxChars', String(options.maxChars));
    if (options?.includePreview) qs.set('includePreview', 'true');
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    const res = await this.http(`${this.endpoint}/brief${suffix}`, { method: 'GET' });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      brief?: Record<string, unknown>;
      previewPngBase64?: string | null;
    };
    if (!body.ok || !body.brief) {
      throw new Error(body.error ?? 'Failed to fetch session brief');
    }
    return { brief: body.brief, previewPngBase64: body.previewPngBase64 ?? null };
  }

  async simulateInput(
    steps: Array<Record<string, unknown>>,
    options?: { captureAfterEach?: boolean; previewPatch?: Record<string, unknown> },
  ): Promise<{
    source: string;
    stepCount: number;
    frameCount: number;
    metrics?: Record<string, unknown>;
    contactSheetPngBase64?: string | null;
  }> {
    const res = await this.http(`${this.endpoint}/simulate-input`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        steps,
        ...(options?.captureAfterEach != null
          ? { captureAfterEach: options.captureAfterEach }
          : {}),
        ...(options?.previewPatch ? { previewPatch: options.previewPatch } : {}),
      }),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      source?: string;
      stepCount?: number;
      frameCount?: number;
      metrics?: Record<string, unknown>;
      contactSheetPngBase64?: string | null;
    };
    if (!body.ok) {
      throw new Error(body.error ?? 'Failed to simulate input');
    }
    return {
      source: body.source ?? 'live-studio',
      stepCount: body.stepCount ?? steps.length,
      frameCount: body.frameCount ?? 0,
      metrics: body.metrics,
      contactSheetPngBase64: body.contactSheetPngBase64 ?? null,
    };
  }

  async paintAsset(req: {
    name: string;
    prompt: string;
    matchCanvasStyle?: boolean;
    cutout?: boolean;
    maxDots?: number;
    insertIntoScene?: string | null;
    at?: [number, number];
    size?: number;
  }): Promise<Record<string, unknown>> {
    const res = await this.http(`${this.endpoint}/paint-asset`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(req),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      result?: Record<string, unknown>;
    };
    if (!body.ok || !body.result) {
      throw new Error(body.error ?? 'Failed to paint asset');
    }
    return body.result;
  }

  async submitFeedback(req: {
    message: string;
    category?: string;
    source?: string;
    sessionId?: string;
    projectTitle?: string;
    selectedEntity?: string | null;
    contextText?: string;
    fileGithubIssue?: boolean;
  }): Promise<{ id: string; githubIssueUrl?: string | null }> {
    const res = await this.http(this.feedbackEndpoint, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(req),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      item?: { id: string; githubIssueUrl?: string | null };
    };
    if (!body.ok || !body.item) {
      throw new Error(body.error ?? 'Failed to submit feedback');
    }
    return body.item;
  }

  async getHistory(): Promise<{
    rev: number;
    cursor: number;
    canUndo: boolean;
    canRedo: boolean;
    entries: SessionHistoryEntry[];
  }> {
    const res = await this.http(`${this.endpoint}/history`, { method: 'GET' });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      history?: {
        rev: number;
        cursor: number;
        canUndo: boolean;
        canRedo: boolean;
        entries: SessionHistoryEntry[];
      };
    };
    if (!body.ok || !body.history) {
      throw new Error(body.error ?? 'Failed to load project history');
    }
    return body.history;
  }

  async undo(): Promise<{ restored: SessionHistoryEntry | null; snapshot: StudioSessionSnapshot }> {
    const res = await this.http(`${this.endpoint}/history/undo`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: '{}',
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      restored?: SessionHistoryEntry | null;
      snapshot?: StudioSessionSnapshot;
    };
    if (!body.ok || !body.snapshot) {
      throw new Error(body.error ?? 'Undo failed');
    }
    return { restored: body.restored ?? null, snapshot: body.snapshot };
  }

  async redo(): Promise<{ restored: SessionHistoryEntry | null; snapshot: StudioSessionSnapshot }> {
    const res = await this.http(`${this.endpoint}/history/redo`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: '{}',
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      restored?: SessionHistoryEntry | null;
      snapshot?: StudioSessionSnapshot;
    };
    if (!body.ok || !body.snapshot) {
      throw new Error(body.error ?? 'Redo failed');
    }
    return { restored: body.restored ?? null, snapshot: body.snapshot };
  }

  async restoreHistory(opts: {
    checkpointId?: string;
    cursor?: number;
  }): Promise<{ restored: SessionHistoryEntry | null; snapshot: StudioSessionSnapshot }> {
    const res = await this.http(`${this.endpoint}/history/restore`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(opts),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      restored?: SessionHistoryEntry | null;
      snapshot?: StudioSessionSnapshot;
    };
    if (!body.ok || !body.snapshot) {
      throw new Error(body.error ?? 'Restore history failed');
    }
    return { restored: body.restored ?? null, snapshot: body.snapshot };
  }

  // ── Non-Destructive DAG History Mode, Takes & Two-Phase Impact Commit ─────

  historyBlobUrl(sha256: string): string {
    return `${this.endpoint}/history/blobs/${encodeURIComponent(sha256)}`;
  }

  async getHistoryBeats(): Promise<HistoryDagState> {
    const res = await this.http(`${this.endpoint}/history/beats`, { method: 'GET' });
    const body = (await res.json()) as { ok?: boolean; error?: string; dag?: HistoryDagState };
    if (!body.ok || !body.dag) {
      throw new Error(body.error ?? 'Failed to load history DAG');
    }
    return body.dag;
  }

  async getHistoryPatchTape(canvasPath: string, beatIds?: string[]): Promise<PatchTapeWindow> {
    const res = await this.http(`${this.endpoint}/history/tape`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ canvasPath, ...(beatIds ? { beatIds } : {}) }),
    });
    const body = (await res.json()) as { ok?: boolean; error?: string; tape?: PatchTapeWindow };
    if (!body.ok || !body.tape) {
      throw new Error(body.error ?? 'Failed to build history patch tape');
    }
    return body.tape;
  }

  async getHistoryElementBeats(
    file: string,
    elementId: string,
    refName?: string,
  ): Promise<string[]> {
    const res = await this.http(`${this.endpoint}/history/element/beats`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ file, elementId, ...(refName ? { refName } : {}) }),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      beatIds?: Array<string | { beatId?: string }>;
    };
    if (!body.ok || !Array.isArray(body.beatIds)) {
      throw new Error(body.error ?? 'Failed to load element timeline');
    }
    return body.beatIds
      .map((entry) => (typeof entry === 'string' ? entry : entry?.beatId ?? ''))
      .filter((id) => id.length > 0);
  }

  async getHistoryElementPreview(
    beatId: string,
    file: string,
    elementId: string,
    canvasPath?: string,
  ): Promise<ElementTimeMachinePreview> {
    const res = await this.http(`${this.endpoint}/history/element/preview`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        beatId,
        file,
        elementId,
        ...(canvasPath ? { canvasPath } : {}),
      }),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      preview?: ElementTimeMachinePreview;
    };
    if (!body.ok || !body.preview) {
      throw new Error(body.error ?? 'Failed to preview element beat');
    }
    return body.preview;
  }

  async createHistoryTake(
    refName: string,
    fromBeatId?: string,
  ): Promise<{ refName: string; beatId: string; refs: Record<string, string> }> {
    const res = await this.http(`${this.endpoint}/history/takes`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ refName, ...(fromBeatId ? { fromBeatId } : {}) }),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      take?: { refName: string; beatId: string; refs: Record<string, string> };
    };
    if (!body.ok || !body.take) {
      throw new Error(body.error ?? 'Failed to create take');
    }
    return body.take;
  }

  async deleteHistoryTake(
    refName: string,
  ): Promise<{ refName: string; deleted: boolean; refs: Record<string, string> }> {
    const encoded = refName
      .split('/')
      .map((seg) => encodeURIComponent(seg))
      .join('/');
    const res = await this.http(`${this.endpoint}/history/takes/${encoded}`, {
      method: 'DELETE',
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      take?: { refName: string; deleted: boolean; refs: Record<string, string> };
    };
    if (!body.ok || !body.take) {
      throw new Error(body.error ?? 'Failed to delete take');
    }
    return body.take;
  }

  async checkTakeOverlap(refA: string, refB: string): Promise<TakeOverlapReport> {
    const res = await this.http(`${this.endpoint}/history/takes/overlap`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ refA, refB }),
    });
    const body = (await res.json()) as { ok?: boolean; error?: string; overlap?: TakeOverlapReport };
    if (!body.ok || !body.overlap) {
      throw new Error(body.error ?? 'Failed to check take overlap');
    }
    return body.overlap;
  }

  async prepareHistoryCommit(opts: {
    targetRef?: string;
    picks: DraftPick[];
    requestedScope?: RequestedScope;
    includeGallery?: boolean;
  }): Promise<PreparedHistoryCommit> {
    const res = await this.http(`${this.endpoint}/history/prepare`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        ...(opts.targetRef ? { targetRef: opts.targetRef } : {}),
        picks: opts.picks,
        ...(opts.requestedScope ? { requestedScope: opts.requestedScope } : {}),
        includeGallery: opts.includeGallery ?? true,
      }),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      prepared?: PreparedHistoryCommit;
    };
    if (!body.ok || !body.prepared) {
      throw new Error(body.error ?? 'Failed to prepare history commit');
    }
    return body.prepared;
  }

  async applyHistoryCommit(opts: {
    targetRef?: string;
    picks: DraftPick[];
    author?: string;
    label?: string;
    allowWarnings?: boolean;
  }): Promise<AppliedHistoryCommitResult> {
    const res = await this.http(`${this.endpoint}/history/apply`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(opts),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      applied?: AppliedHistoryCommitResult;
    };
    if (!body.ok || !body.applied) {
      throw new Error(body.error ?? 'Failed to apply history commit');
    }
    return body.applied;
  }

  async bookmarkHistoryBeat(beatId: string, bookmarked: boolean, note?: string): Promise<boolean> {
    const res = await this.http(`${this.endpoint}/history/bookmark`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ beatId, bookmarked, ...(note !== undefined ? { note } : {}) }),
    });
    const body = (await res.json()) as { ok?: boolean; error?: string; updated?: boolean };
    if (!body.ok) {
      throw new Error(body.error ?? 'Failed to update beat bookmark');
    }
    return Boolean(body.updated);
  }

  async addHistoryBeatNote(
    beatId: string,
    text: string,
    opts?: { author?: string; sourceId?: string | null; path?: string | null },
  ): Promise<{ added: boolean; noteId: string }> {
    const res = await this.http(`${this.endpoint}/history/note`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        beatId,
        text,
        ...(opts?.author ? { author: opts.author } : {}),
        ...(opts?.sourceId ? { sourceId: opts.sourceId } : {}),
        ...(opts?.path ? { path: opts.path } : {}),
      }),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      added?: boolean;
      noteId?: string;
    };
    if (!body.ok) {
      throw new Error(body.error ?? 'Failed to add history beat note');
    }
    return { added: Boolean(body.added), noteId: body.noteId ?? '' };
  }

  async compileHistoryBeat(
    beatId: string,
    path?: string | null,
  ): Promise<{
    beatId: string;
    path: string;
    targetId: string;
    missingInBeat?: boolean;
    payload: unknown;
    mountedArtifacts?: Record<string, import('@dotwork/stage-protocol').CompiledMountArtifact>;
  }> {
    const res = await this.http(`${this.endpoint}/history/beat/compile`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ beatId, ...(path ? { path } : {}) }),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      compiled?: {
        beatId: string;
        path: string;
        targetId: string;
        missingInBeat?: boolean;
        payload: unknown;
        mountedArtifacts?: Record<string, import('@dotwork/stage-protocol').CompiledMountArtifact>;
      };
    };
    if (!body.ok || !body.compiled) {
      throw new Error(body.error ?? 'Failed to compile historical beat');
    }
    return body.compiled;
  }

  async runVision(
    imageBase64: string,
    op: 'cutout' | 'decompose' = 'cutout',
    slotId?: string,
  ): Promise<VisionRunResult> {
    const res = await this.http(`${this.endpoint}/vision`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ imageBase64, op, slotId }),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      provider?: string;
      maskDataUrl?: string | null;
      cutoutDataUrl?: string | null;
      layers?: Array<{ id: string; label: string; mimeType: string; dataUrl: string }>;
    };
    if (!body.ok) {
      throw new Error(body.error ?? 'Vision operation failed');
    }
    return {
      provider: body.provider ?? 'unknown',
      maskDataUrl: body.maskDataUrl ?? null,
      cutoutDataUrl: body.cutoutDataUrl ?? null,
      layers: body.layers ?? [],
    };
  }

  /**
   * Push live Studio selection, active state, playback, locked dials, inspector controls, and
   * optional preview frame to server. Prefers the open WebSocket (`presence_update`) for zero HTTP
   * churn, falling back to `context.sync` over HTTP when disconnected.
   */
  async syncContext(
    focus: StudioFocus,
    previewPngBase64?: string | null,
    participantName = 'Designer',
  ): Promise<void> {
    const payload = {
      type: 'presence_update',
      name: participantName,
      focus,
      ...(previewPngBase64 ? { previewPngBase64 } : {}),
    };
    if (this.boundChannel?.sendRaw(payload)) {
      return;
    }
    if (this.activeWs && this.activeWs.readyState === WebSocket.OPEN) {
      try {
        this.activeWs.send(JSON.stringify(payload));
        return;
      } catch {
        // Fall through to HTTP sync if socket write fails.
      }
    }
    // When a canonical `/channel` client is bound (still connecting or reconnecting), skip
    // fire-and-forget HTTP presence sync unless carrying a preview frame so we never spawn a
    // stray stateless `"human:designer"` ghost participant alongside our channel session.
    if (this.boundChannel && !previewPngBase64) {
      return;
    }
    const channelSessionId = this.boundChannel?.currentSessionId ?? null;
    await this.dispatch(
      'context.sync',
      {
        ...(channelSessionId ? { participantId: channelSessionId } : {}),
        participantName,
        focus,
        ...(previewPngBase64 ? { previewPngBase64 } : {}),
      },
      'designer',
    );
  }

  /** Stage non-destructive variations on the session for user preview and approval. */
  async proposeVariations(variations: VariationProposal[]): Promise<StudioSessionSnapshot> {
    return this.dispatch('variations.propose', { variations }, 'designer');
  }

  private variationPreviewTimer: ReturnType<typeof setTimeout> | null = null;
  private variationPreviewWaiters: Array<{
    resolve: (snap: StudioSessionSnapshot) => void;
    reject: (err: unknown) => void;
  }> = [];

  async previewVariation(variationId: string | null): Promise<StudioSessionSnapshot> {
    if (this.variationPreviewTimer) {
      clearTimeout(this.variationPreviewTimer);
      this.variationPreviewTimer = null;
    }
    const flush = (id: string | null) => {
      const waiters = this.variationPreviewWaiters;
      this.variationPreviewWaiters = [];
      return this.dispatch('variations.preview', { variationId: id }, 'designer').then(
        (snap) => {
          for (const w of waiters) w.resolve(snap);
          return snap;
        },
        (err) => {
          for (const w of waiters) w.reject(err);
          throw err;
        },
      );
    };
    if (variationId === null) {
      return flush(null);
    }
    return new Promise((resolve, reject) => {
      this.variationPreviewWaiters.push({ resolve, reject });
      this.variationPreviewTimer = setTimeout(() => {
        this.variationPreviewTimer = null;
        void flush(variationId).catch(() => {});
      }, 60);
    });
  }

  async applyVariation(variationId: string): Promise<StudioSessionSnapshot> {
    return this.dispatch('variations.apply', { variationId }, 'designer');
  }

  async discardVariations(): Promise<StudioSessionSnapshot> {
    return this.dispatch('variations.discard', {}, 'designer');
  }

  /**
   * Open a bidirectional live WebSocket to `dotwork-server` for:
   * - Receiving external AI/MCP edits, previews, and variation proposals in real time
   * - Answering live `capture_request` calls (single frames, animation filmstrips, driver sweeps)
   */
  connectLiveSocket(handlers: {
    onEvent?: (event: StudioEvent) => void;
    onPresenceChanged?: (
      participants: ParticipantPresence[],
      selfParticipantId: string | null,
    ) => void;
    onExportProgress?: (progress: StudioExportProgress) => void;
    onCaptureRequest?: (req: {
      requestId: string;
      plan: CapturePlan;
      reportProgress: (completed: number, total: number) => void;
    }) => Promise<CapturedFramePayload[]>;
  }): () => void {
    // Single-socket consolidation: when a canonical Two-Lane `WorkspaceChannelClient` is bound,
    // route durable events, export progress, and live capture requests directly over `/channel`
    // without opening a second legacy `/ws` connection.
    if (this.boundChannel) {
      const ch = this.boundChannel;
      const unsubCap = ch.setCaptureHandler(handlers.onCaptureRequest ?? null);
      const unsubDurable = ch.subscribeDurable((ev) => {
        if (ev.eventType === 'export_progress') {
          const prog = ev.payload as unknown as StudioExportProgress;
          if (prog && typeof prog.exportId === 'string') {
            handlers.onExportProgress?.(prog);
          }
          return;
        }
        if (ev.eventType === 'presence_changed') {
          // Canonical `/channel` owns presence via `welcome.roster` + `participant_*` + 60Hz
          // `presence_volatile` (preserving `typingThreadId`, `cursorChat`, `spotlight`).
          return;
        }
        handlers.onEvent?.({
          seq: ev.seq,
          sessionId: this.workspaceId(),
          eventType: ev.eventType,
          rev: ev.rev,
          payload: ev.payload,
        });
        this.emitLiveSignal(liveSignalTopicsForEvent(ev.eventType, ev.payload));
      });
      return () => {
        unsubCap();
        unsubDurable();
      };
    }
    if (typeof WebSocket === 'undefined') {
      return () => {};
    }
    const wsUrl = this.wsEndpoint;
    let closed = false;
    let ws: WebSocket | null = null;
    let retryTimer: ReturnType<typeof setTimeout> | null = null;
    let selfParticipantId: string | null = null;

    const connect = () => {
      if (closed) return;
      try {
        ws = new WebSocket(wsUrl);
      } catch {
        return;
      }
      ws.onopen = () => {
        this.activeWs = ws;
      };
      ws.onmessage = (msg) => {
        if (typeof msg.data !== 'string') return;
        let parsed: Record<string, unknown>;
        try {
          parsed = JSON.parse(msg.data) as Record<string, unknown>;
        } catch {
          return;
        }
        if (parsed.type === 'ready') {
          if (typeof parsed.participantId === 'string') {
            selfParticipantId = parsed.participantId;
          }
          if (Array.isArray(parsed.participants)) {
            handlers.onPresenceChanged?.(
              parsed.participants as ParticipantPresence[],
              selfParticipantId,
            );
          }
          handlers.onEvent?.(parsed as unknown as StudioEvent);
          return;
        }
        if (parsed.eventType === 'presence_changed') {
          const payload = (parsed.payload ?? {}) as Record<string, unknown>;
          if (Array.isArray(payload.participants)) {
            handlers.onPresenceChanged?.(
              payload.participants as ParticipantPresence[],
              selfParticipantId,
            );
          }
          return;
        }
        if (parsed.eventType === 'export_progress') {
          const payload = parsed.payload as StudioExportProgress | undefined;
          if (payload && typeof payload.exportId === 'string') {
            handlers.onExportProgress?.(payload);
          }
          return;
        }
        if (parsed.type === 'capture_request' && typeof parsed.requestId === 'string') {
          const reqId = parsed.requestId;
          const plan = parsed.plan as CapturePlan;
          if (!handlers.onCaptureRequest) {
            ws?.send(
              JSON.stringify({
                type: 'capture_response',
                requestId: reqId,
                error: 'Studio client has no capture handler attached.',
              }),
            );
            return;
          }
          const reportProgress = (completed: number, total: number) => {
            if (ws && ws.readyState === WebSocket.OPEN) {
              try {
                ws.send(
                  JSON.stringify({
                    type: 'capture_progress',
                    requestId: reqId,
                    completed,
                    total,
                  }),
                );
              } catch {
                /* ignore transient progress send error */
              }
            }
          };
          void handlers
            .onCaptureRequest({ requestId: reqId, plan, reportProgress })
            .then((frames) => {
              ws?.send(JSON.stringify({ type: 'capture_response', requestId: reqId, frames }));
            })
            .catch((err) => {
              ws?.send(
                JSON.stringify({
                  type: 'capture_response',
                  requestId: reqId,
                  error: err instanceof Error ? err.message : String(err),
                }),
              );
            });
          return;
        }
        handlers.onEvent?.(parsed as unknown as StudioEvent);
        const eventType = typeof parsed.eventType === 'string' ? parsed.eventType : undefined;
        const payload =
          parsed.payload && typeof parsed.payload === 'object'
            ? (parsed.payload as Record<string, unknown>)
            : undefined;
        this.emitLiveSignal(liveSignalTopicsForEvent(eventType, payload));
      };
      ws.onclose = () => {
        if (this.activeWs === ws) this.activeWs = null;
        if (closed) return;
        retryTimer = setTimeout(connect, 1500);
      };
    };

    const handleResume = () => {
      if (closed) return;
      if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return;
      if (!ws || ws.readyState === WebSocket.CLOSED || ws.readyState === WebSocket.CLOSING) {
        if (retryTimer) {
          clearTimeout(retryTimer);
          retryTimer = null;
        }
        connect();
      }
    };
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', handleResume);
    }
    if (typeof window !== 'undefined') {
      window.addEventListener('online', handleResume);
    }

    connect();
    return () => {
      closed = true;
      if (typeof document !== 'undefined') {
        document.removeEventListener('visibilitychange', handleResume);
      }
      if (typeof window !== 'undefined') {
        window.removeEventListener('online', handleResume);
      }
      if (retryTimer) clearTimeout(retryTimer);
      if (this.activeWs === ws) this.activeWs = null;
      try {
        ws?.close();
      } catch {
        /* ignore close errors */
      }
    };
  }

  private inFlightCompiles = new Map<
    string,
    Promise<{
      targetId: string;
      capabilities?: import('@dotwork/stage-protocol').EngineCapabilities;
      payload: unknown;
      nodes: unknown[];
      mountedArtifacts?: Record<string, import('@dotwork/stage-protocol').CompiledMountArtifact>;
      diagnostics: unknown[];
    } | null>
  >();

  /** Compile a `.pc` canvas file through the server's registered Paperclip target engine. */
  async compilePcFile(
    pcPath: string,
    opts?: { readonly bypassInFlight?: boolean },
  ): Promise<{
    targetId: string;
    capabilities?: import('@dotwork/stage-protocol').EngineCapabilities;
    payload: unknown;
    nodes: unknown[];
    mountedArtifacts?: Record<string, import('@dotwork/stage-protocol').CompiledMountArtifact>;
    diagnostics: unknown[];
  } | null> {
    const clean = pcPath.replace(/^\/+/, '').replace(/^(?:\.\/)+/, '');
    if (!opts?.bypassInFlight) {
      const existing = this.inFlightCompiles.get(clean);
      if (existing) return existing;
    }
    const req = (async () => {
      const res = await this.http(`${this.endpoint}/pc-compile/${encodeURI(clean)}`, {
        method: 'GET',
      });
      if (!res.ok) return null;
      const body = (await res.json()) as {
        ok?: boolean;
        compiled?: {
          targetId: string;
          capabilities?: import('@dotwork/stage-protocol').EngineCapabilities;
          payload: unknown;
          nodes: unknown[];
          mountedArtifacts?: Record<string, import('@dotwork/stage-protocol').CompiledMountArtifact>;
          diagnostics: unknown[];
        };
      };
      return body.ok && body.compiled ? body.compiled : null;
    })().finally(() => {
      if (this.inFlightCompiles.get(clean) === req) {
        this.inFlightCompiles.delete(clean);
      }
    });
    this.inFlightCompiles.set(clean, req);
    return req;
  }

  /** Build the live or historical (`?beatId=&h=`) bundled ESM URL for a `code/` backing script. */
  codeEsmUrl(codePath: string, opts?: { beatId?: string; hash?: string }): string {
    const clean = codePath
      .replace(/^\.\.\//, '')
      .replace(/^\.\//, '')
      .replace(/^\/+/, '')
      .replace(/^code\//, '');
    const qs = new URLSearchParams();
    if (opts?.beatId) qs.set('beatId', opts.beatId);
    if (opts?.hash) qs.set('h', opts.hash);
    const suffix = qs.toString();
    return `${this.endpoint}/code-esm/${encodeURI(clean)}${suffix ? `?${suffix}` : ''}`;
  }

  /** Build the live or historical (`?beatId=`) asset URL pinned to the active `TreeView`. */
  assetUrl(relPath: string, beatId?: string): string {
    const clean = relPath
      .replace(/^\.\.\//, '')
      .replace(/^\.\//, '')
      .replace(/^\/+/, '')
      .replace(/^assets\//, '');
    const qs = beatId ? `?beatId=${encodeURIComponent(beatId)}` : '';
    return `${this.endpoint}/assets/${encodeURI(clean)}${qs}`;
  }

  /** Run single-call `.pc` + `code/` validation & schema introspection for AI / editor tooling. */
  async validatePcWorkspace(checkCode = true): Promise<Record<string, unknown>> {
    const res = await this.http(`${this.endpoint}/pc/validate`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ checkCode }),
    });
    return (await res.json()) as Record<string, unknown>;
  }

  /** Fetch the target-agnostic inferred Paperclip component, prop, variant, and token interface. */
  async getPcInterface(file?: string, signal?: AbortSignal): Promise<PcGraphInterface | null> {
    try {
      const qs = file ? `?file=${encodeURIComponent(file)}` : '';
      const res = await this.http(`${this.endpoint}/pc/interface${qs}`, {
        method: 'GET',
        ...(signal ? { signal } : {}),
      });
      if (!res.ok) return null;
      const body = (await res.json()) as { ok?: boolean; interface?: PcGraphInterface };
      if (!body.ok || !body.interface) return null;
      const iface = body.interface;
      return {
        ...iface,
        tokens: Array.isArray(iface.tokens) ? iface.tokens : [],
        components: Array.isArray(iface.components)
          ? iface.components.map((c) => ({
              ...c,
              props: Array.isArray(c.props) ? c.props : [],
              variants: Array.isArray(c.variants) ? c.variants : [],
            }))
          : [],
      };
    } catch {
      return null;
    }
  }

  /** Evaluate a `.pc` component or AST node with live provenance (tokens, variants, mixins, overrides). */
  async evalPcNode(req: {
    file?: string;
    nodeId?: string;
    component?: string;
    activeVariants?: string[];
    instanceArgs?: Record<string, unknown>;
  }): Promise<PcEvaluatedNode | null> {
    try {
      const res = await this.http(`${this.endpoint}/pc/eval`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          entry: req.file,
          target: req.nodeId ?? req.component,
          activeVariants: req.activeVariants,
          instanceArgs: req.instanceArgs,
        }),
      });
      if (!res.ok) return null;
      const body = (await res.json()) as { ok?: boolean; evaluated?: PcEvaluatedNode };
      return body.ok && body.evaluated ? body.evaluated : null;
    } catch {
      return null;
    }
  }

  /** Tier 2 on-demand Designer node inspection (`GET /pc/inspect`) keyed by canonical `virtId`. */
  async inspectPcNode(req: {
    entry?: string;
    virtId: string;
    activeVariants?: string[];
    environment?: import('@dotwork/stage-protocol').PcEnvironmentContext;
    signal?: AbortSignal;
  }): Promise<import('./types.ts').PcInspectedNode | null> {
    try {
      const qs = new URLSearchParams();
      qs.set('virtId', req.virtId);
      if (req.entry) qs.set('entry', req.entry);
      if (req.activeVariants && req.activeVariants.length > 0) {
        qs.set('variants', req.activeVariants.join(','));
      }
      if (req.environment) {
        const env = req.environment;
        if (env.appearance) qs.set('appearance', env.appearance);
        if (env.textScale) qs.set('textScale', env.textScale);
        if (env.contrast) qs.set('contrast', env.contrast);
        if (env.reducedMotion) qs.set('reducedMotion', 'true');
        if (env.reducedTransparency) qs.set('reducedTransparency', 'true');
        if (env.layoutDirection) qs.set('layoutDirection', env.layoutDirection);
        if (env.deviceClass) qs.set('deviceClass', env.deviceClass);
        if (env.viewportSize && env.viewportSize[0] > 0 && env.viewportSize[1] > 0) {
          qs.set('viewportWidth', String(env.viewportSize[0]));
          qs.set('viewportHeight', String(env.viewportSize[1]));
        }
        if (env.themeSeed) qs.set('themeSeed', env.themeSeed);
      }
      const res = await this.http(`${this.endpoint}/pc/inspect?${qs.toString()}`, {
        method: 'GET',
        ...(req.signal ? { signal: req.signal } : {}),
      });
      if (!res.ok) return null;
      const body = (await res.json()) as {
        ok?: boolean;
        inspected?: import('./types.ts').PcInspectedNode;
      };
      return body.ok && body.inspected ? body.inspected : null;
    } catch {
      return null;
    }
  }

  /** Tier 2 on-demand `public style` / style mixin inspection (`GET /pc/inspect-style`). */
  async inspectPcStyleMixin(req: {
    entry?: string;
    file: string;
    name: string;
    activeVariants?: string[];
  }): Promise<import('./types.ts').PcInspectedStyleMixin | null> {
    try {
      const qs = new URLSearchParams();
      qs.set('file', req.file);
      qs.set('name', req.name);
      if (req.entry) qs.set('entry', req.entry);
      if (req.activeVariants && req.activeVariants.length > 0) {
        qs.set('variants', req.activeVariants.join(','));
      }
      const res = await this.http(`${this.endpoint}/pc/inspect-style?${qs.toString()}`, {
        method: 'GET',
      });
      if (!res.ok) return null;
      const body = (await res.json()) as {
        ok?: boolean;
        inspected?: import('./types.ts').PcInspectedStyleMixin;
      };
      return body.ok && body.inspected ? body.inspected : null;
    } catch {
      return null;
    }
  }

  /**
   * Copy-on-Write *Override in this instance*: clones the defining component's fallback
   * children into an explicit `insert <slotName>` on `instanceId` and returns `idRemap`.
   */
  async overridePcSlot(req: {
    entry?: string;
    instanceId: string;
    slotName: string;
    author?: string;
  }): Promise<{
    snapshot: StudioSessionSnapshot;
    idRemap: Record<string, string>;
  } | null> {
    const res = await this.http(`${this.endpoint}/pc/override-slot`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(req),
    });
    if (!res.ok) return null;
    const body = (await res.json()) as {
      ok?: boolean;
      snapshot?: StudioSessionSnapshot;
      idRemap?: Record<string, string>;
    };
    if (!body.ok || !body.snapshot) return null;
    return {
      snapshot: body.snapshot,
      idRemap: body.idRemap ?? {},
    };
  }

  /** List all `.pc` files, entrypoints, and the Project Graph Index (components, mixins, tokens, usedBy). */
  async listPcFiles(options?: { includeFiles?: boolean }): Promise<PcFilesListing | null> {
    try {
      const qs = options?.includeFiles === false ? '?includeFiles=0' : '';
      const res = await this.http(`${this.endpoint}/pc${qs}`, { method: 'GET' });
      if (!res.ok) return null;
      const body = (await res.json()) as {
        ok?: boolean;
        entries?: PcEntryInfo[];
        files?: Record<string, string>;
        index?: PcProjectIndex;
      };
      if (!body.ok) return null;
      return {
        entries: Array.isArray(body.entries) ? body.entries : [],
        files: body.files ?? {},
        index: body.index,
      };
    } catch {
      return null;
    }
  }

  /** Switch the session's active Paperclip `.pc` page/entry. */
  async selectPcEntry(
    path: string,
    origin: 'designer' | 'host' = 'designer',
  ): Promise<StudioSessionSnapshot> {
    return this.dispatch('pc.selectEntry', { path }, origin);
  }

  /** Read raw `.pc` source text for an entry file under `pc/`. */
  async readPcFile(path: string): Promise<string | null> {
    const clean = path.replace(/^\/+/, '').replace(/^(?:\.\/)+/, '');
    if (!clean) return null;
    try {
      const res = await this.http(`${this.endpoint}/pc/${encodeURI(clean)}`, {
        method: 'GET',
      });
      if (!res.ok) return null;
      const body = (await res.json()) as { ok?: boolean; content?: string };
      return body.ok && typeof body.content === 'string' ? body.content : null;
    } catch {
      return null;
    }
  }

  /**
   * Compile the session's active (or specified) `.pc` entry to readable multi-target code
   * (`react`, `swiftui`, `compose`, `tokens:css`, `tokens:json`, `tokens:ts`, `tokens:swift`).
   */
  async compilePcTarget(
    target: string,
    entry?: string | null,
    packageName?: string,
  ): Promise<{
    entry: string;
    target: string;
    files: Array<{ filename: string; language: string; code: string }>;
    emittedComponents: string[];
    diagnostics: unknown[];
  } | null> {
    const qs = new URLSearchParams();
    qs.set('target', target);
    if (entry) qs.set('entry', entry.replace(/^\/+/, '').replace(/^(?:\.\/)+/, ''));
    if (packageName) qs.set('package', packageName);
    const res = await this.http(`${this.endpoint}/pc/compile?${qs.toString()}`, {
      method: 'GET',
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      entry?: string;
      target?: string;
      files?: Array<{ filename: string; language: string; code: string }>;
      emittedComponents?: string[];
      diagnostics?: unknown[];
    };
    if (!res.ok || !body.ok || !Array.isArray(body.files)) {
      throw new Error(body.error ?? `Failed to compile target "${target}" (HTTP ${res.status})`);
    }
    return {
      entry: body.entry ?? entry ?? '',
      target: body.target ?? target,
      files: body.files,
      emittedComponents: Array.isArray(body.emittedComponents) ? body.emittedComponents : [],
      diagnostics: Array.isArray(body.diagnostics) ? body.diagnostics : [],
    };
  }

  /** Create or overwrite a `.pc` source file under `pc/` (supports nested folders). */
  async writePcFile(path: string, content: string): Promise<boolean> {
    const clean = path.replace(/^\/+/, '').replace(/^(?:\.\/)+/, '');
    const res = await this.http(`${this.endpoint}/pc/${encodeURI(clean)}`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ content }),
    });
    return res.ok;
  }

  /** Apply one or more invertible Paperclip AST mutations through the session Reconciler. */
  async mutatePc(
    path: string,
    ops: PcMutationOp[],
    origin: 'designer' | 'host' = 'designer',
    label?: string,
    signal?: AbortSignal,
  ): Promise<StudioSessionSnapshot> {
    return this.dispatch(
      'pc.mutate',
      { path, ops, ...(label ? { label } : {}) },
      origin,
      undefined,
      signal,
    );
  }

  /** Persist a Brushwork hold move/resize/depth edit into its `.pc` call site as one undoable command. */
  async transformBrushworkEntity(
    params: BrushworkTransformParams,
    origin: 'designer' | 'host' = 'designer',
  ): Promise<StudioSessionSnapshot> {
    return this.dispatch(BRUSHWORK_TRANSFORM_COMMAND, params, origin);
  }

  /**
   * Apply (or dry-run preview) an atomic cross-file Paperclip graph refactor through the
   * canonical `pc.refactor` session command (shared with gRPC `DispatchCommand` / `RefactorPc` and WebSocket).
   */
  async refactorPc(
    op: Record<string, unknown>,
    options: {
      dryRun?: boolean;
      policy?: 'lastWriteWins' | 'rejectOnConflict' | 'mergeIfDisjoint';
      origin?: 'designer' | 'host';
      expectedRev?: number;
    } = {},
  ): Promise<StudioSessionSnapshot> {
    return this.dispatch(
      'pc.refactor',
      {
        op,
        ...(options.dryRun !== undefined ? { dryRun: options.dryRun } : {}),
        ...(options.policy ? { policy: options.policy } : {}),
      },
      options.origin ?? 'designer',
      options.expectedRev,
    );
  }

  /** Create a Room thread (optionally anchored to an HTML component/element or Stage entity). */
  async createRoomThread(
    req: {
      id?: string;
      anchor?: ThreadAnchor | null;
      text?: string;
      messageId?: string;
    },
    signal?: AbortSignal,
  ): Promise<{ thread: RoomThread; message?: RoomMessage | null }> {
    const res = await this.http(`${this.endpoint}/room/threads`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(req),
      ...(signal ? { signal } : {}),
    });
    const body = (await res.json()) as {
      ok?: boolean;
      error?: string;
      thread?: RoomThread;
      message?: RoomMessage | null;
    };
    if (!body.ok || !body.thread) {
      throw new Error(body.error ?? 'Failed to create room thread');
    }
    return { thread: body.thread, message: body.message ?? null };
  }

  /** Post an immutable, idempotency-keyed reply message into any Room thread. */
  async postRoomMessage(
    threadId: string,
    text: string,
    messageId?: string,
    signal?: AbortSignal,
  ): Promise<RoomMessage> {
    const res = await this.http(
      `${this.endpoint}/room/threads/${encodeURIComponent(threadId)}/messages`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ text, ...(messageId ? { messageId } : {}) }),
        ...(signal ? { signal } : {}),
      },
    );
    const body = (await res.json()) as { ok?: boolean; error?: string; message?: RoomMessage };
    if (!body.ok || !body.message) {
      throw new Error(body.error ?? 'Failed to post room message');
    }
    return body.message;
  }

  /** Resolve or reopen a Room thread via CAS version / lease verification. */
  async resolveRoomThread(
    threadId: string,
    status: 'open' | 'resolved' = 'resolved',
    options?: { expectedVersion?: number; leaseToken?: number },
    signal?: AbortSignal,
  ): Promise<RoomThread> {
    const res = await this.http(
      `${this.endpoint}/room/threads/${encodeURIComponent(threadId)}/resolve`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          status,
          ...(options?.expectedVersion != null ? { expectedVersion: options.expectedVersion } : {}),
          ...(options?.leaseToken != null ? { leaseToken: options.leaseToken } : {}),
        }),
        ...(signal ? { signal } : {}),
      },
    );
    const body = (await res.json()) as { ok?: boolean; error?: string; thread?: RoomThread };
    if (!body.ok || !body.thread) {
      throw new Error(body.error ?? 'Failed to update room thread status');
    }
    return body.thread;
  }

  /** Cooperative cancel signal for an active thread turn (`POST .../room/threads/{id}/cancel`). */
  async cancelRoomThread(threadId: string, signal?: AbortSignal): Promise<void> {
    await this.http(
      `${this.endpoint}/room/threads/${encodeURIComponent(threadId)}/cancel`,
      { method: 'POST', ...(signal ? { signal } : {}) },
    );
  }

  /** Revert a specific server-minted transaction (`tx.revert` via the reconciler). */
  async revertTx(txId: string, signal?: AbortSignal): Promise<StudioSessionSnapshot> {
    return this.dispatch('tx.revert', { txId }, 'designer', undefined, signal);
  }

  /** Set or clear a hierarchical server FieldLock (`lock.set` / `lock.clear`). */
  async setFieldLock(
    path: string,
    locked: boolean,
    signal?: AbortSignal,
  ): Promise<StudioSessionSnapshot> {
    return this.dispatch(locked ? 'lock.set' : 'lock.clear', { path }, 'designer', undefined, signal);
  }

  /** Derive the Two-Lane WorkspaceChannel WebSocket URL (`/api/dotwork/workspaces/{id}/channel`). */
  workspaceChannelUrl(): string | null {
    const sid = this.endpoint.split('/').pop()?.trim();
    if (!sid) return null;
    const apiBase = this.endpoint.replace(/\/sessions\/[^/]+$/, '');
    const wsBase = apiBase.replace(/^http:\/\//i, 'ws://').replace(/^https:\/\//i, 'wss://');
    if (wsBase.startsWith('ws://') || wsBase.startsWith('wss://')) {
      return `${wsBase}/workspaces/${encodeURIComponent(sid)}/channel`;
    }
    if (typeof window !== 'undefined' && window.location) {
      const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
      const rel = apiBase.startsWith('/') ? apiBase : `/${apiBase}`;
      return `${proto}//${window.location.host}${rel}/workspaces/${encodeURIComponent(sid)}/channel`;
    }
    return null;
  }

  /** Extract the workspace/session ID from this client's endpoint URL. */
  workspaceId(): string {
    return this.endpoint.split('/').pop()?.trim() ?? '';
  }

  /** Cursor-resumable `@fourthplaces/live-view` stream for this session's Room threads. */
  roomThreadsLiveView(): RoomThreadsLiveView {
    const sid = this.endpoint.split('/').pop() ?? '';
    return createRoomThreadsLiveView(
      `${this.liveEndpoint}/sessions/${encodeURIComponent(sid)}/room/threads`,
      this.http,
    );
  }

  /** Cursor-resumable `@fourthplaces/live-view` stream for this session's Room messages. */
  roomMessagesLiveView(): RoomMessagesLiveView {
    const sid = this.endpoint.split('/').pop() ?? '';
    return createRoomMessagesLiveView(
      `${this.liveEndpoint}/sessions/${encodeURIComponent(sid)}/room/messages`,
      this.http,
    );
  }

  /** Cursor-resumable `@fourthplaces/live-view` stream for this session's conversation thread. */
  conversationLiveView(): ConversationLiveView {
    const sid = this.endpoint.split('/').pop() ?? '';
    return createConversationLiveView(
      `${this.liveEndpoint}/sessions/${encodeURIComponent(sid)}/conversation`,
      this.http,
    );
  }

  /** Cursor-resumable `@fourthplaces/live-view` stream for this session's AI variation staging tray. */
  stagingLiveView(): StagingLiveView {
    const sid = this.endpoint.split('/').pop() ?? '';
    return createStagingLiveView(
      `${this.liveEndpoint}/sessions/${encodeURIComponent(sid)}/staging`,
      this.http,
    );
  }

  /** Cursor-resumable `@fourthplaces/live-view` stream for this session's Figma/Paperclip Layers tree. */
  pcTreeLiveView(): PcTreeLiveView {
    const sid = this.endpoint.split('/').pop() ?? '';
    return createPcTreeLiveView(
      `${this.liveEndpoint}/sessions/${encodeURIComponent(sid)}/pc-tree`,
      this.http,
    );
  }

  /** Cursor-resumable `@fourthplaces/live-view` stream for the universal feedback/refinement queue. */
  feedbackLiveView(): FeedbackLiveView {
    return createFeedbackLiveView(`${this.liveEndpoint}/feedback`, this.http);
  }

  /** Derive the authenticated content-addressed URL for an exploration artifact digest. */
  explorationArtifactUrl(digest: string): string {
    return `${this.endpoint}/explorations/artifacts/${encodeURIComponent(digest)}`;
  }

  /** Negotiate available CreativeEngines, raised Chat knobs, and host capability guarantees. */
  async describeExplorations(outputProfiles: string[] = []): Promise<{
    protocolVersion: number;
    workspaceId: string;
    rev: number;
    activeTarget: string;
    taste: import('@dotwork/stage-protocol').ExplorationTasteSnapshot;
    engines: import('@dotwork/stage-protocol').EngineOffer[];
  }> {
    const qs = outputProfiles.length > 0 ? `?profiles=${encodeURIComponent(outputProfiles.join(','))}` : '';
    const res = await this.http(`${this.endpoint}/explorations/describe${qs}`);
    const body = (await res.json()) as { error?: string } & Record<string, unknown>;
    if (!res.ok) throw new Error(body.error ?? `Failed to describe explorations (${res.status})`);
    return body as never;
  }

  /** Non-blocking start/roll/branch/continue on any registered CreativeEngine. */
  async startExploration(
    req: import('@dotwork/stage-protocol').StartExplorationRequest,
  ): Promise<import('@dotwork/stage-protocol').StartExplorationAck> {
    const res = await this.http(`${this.endpoint}/explorations/start`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(req),
    });
    const body = (await res.json()) as { error?: string } & Record<string, unknown>;
    if (!res.ok) throw new Error(body.error ?? `Failed to start exploration (${res.status})`);
    return body as unknown as import('@dotwork/stage-protocol').StartExplorationAck;
  }

  /** Fetch durable exploration snapshot + missed events after `afterSequence` (reconnect safe). */
  async getExploration(explorationId: string, afterSequence?: number): Promise<Record<string, unknown>> {
    const qs = afterSequence != null ? `?afterSequence=${encodeURIComponent(String(afterSequence))}` : '';
    const res = await this.http(
      `${this.endpoint}/explorations/${encodeURIComponent(explorationId)}${qs}`,
    );
    const body = (await res.json()) as { error?: string } & Record<string, unknown>;
    if (!res.ok) throw new Error(body.error ?? `Failed to get exploration (${res.status})`);
    return body;
  }

  /** Retry a single failed slot without touching healthy siblings. */
  async retryExplorationSlot(
    explorationId: string,
    runId: string,
    slot: number,
  ): Promise<import('@dotwork/stage-protocol').StartExplorationAck> {
    const res = await this.http(
      `${this.endpoint}/explorations/${encodeURIComponent(explorationId)}/retry`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ runId, slot }),
      },
    );
    const body = (await res.json()) as { error?: string } & Record<string, unknown>;
    if (!res.ok) throw new Error(body.error ?? `Failed to retry slot (${res.status})`);
    return body as unknown as import('@dotwork/stage-protocol').StartExplorationAck;
  }

  /** Cancel an active exploration run or specific slot while preserving completed revisions. */
  async cancelExploration(explorationId: string, runId?: string, slot?: number): Promise<boolean> {
    const res = await this.http(
      `${this.endpoint}/explorations/${encodeURIComponent(explorationId)}/cancel`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          ...(runId ? { runId } : {}),
          ...(slot != null ? { slot } : {}),
        }),
      },
    );
    const body = (await res.json()) as { cancelled?: boolean; error?: string };
    if (!res.ok) throw new Error(body.error ?? `Failed to cancel exploration (${res.status})`);
    return Boolean(body.cancelled);
  }

  /** Favorite/unfavorite a candidate inside an exploration tree. */
  async favoriteExplorationCandidate(
    explorationId: string,
    candidateId: string,
    favorited = true,
  ): Promise<string[]> {
    const res = await this.http(
      `${this.endpoint}/explorations/${encodeURIComponent(explorationId)}/favorite`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ candidateId, favorited }),
      },
    );
    const body = (await res.json()) as { favorites?: string[]; error?: string };
    if (!res.ok) throw new Error(body.error ?? `Failed to update favorite (${res.status})`);
    return body.favorites ?? [];
  }

  /** Atomically promote one immutable candidate revision onto the live workspace (1-click Undo). */
  async promoteExplorationCandidate(
    req: import('@dotwork/stage-protocol').PromoteCandidateRequest,
  ): Promise<import('@dotwork/stage-protocol').PromoteReceipt> {
    const res = await this.http(
      `${this.endpoint}/explorations/${encodeURIComponent(req.explorationId)}/promote`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(req),
      },
    );
    const body = (await res.json()) as { error?: string } & Record<string, unknown>;
    if (!res.ok) throw new Error(body.error ?? `Failed to promote candidate (${res.status})`);
    return body as unknown as import('@dotwork/stage-protocol').PromoteReceipt;
  }

  private readonly explorationArtifactCache = new Map<string, Uint8Array>();
  private readonly explorationArtifactInFlight = new Map<string, Promise<Uint8Array>>();
  private explorationArtifactCacheBytes = 0;

  /** Synchronous O(1) lookup for already-prefetched immutable CAS exploration artifacts. */
  getCachedExplorationArtifact(digest: string): Uint8Array | undefined {
    const hit = this.explorationArtifactCache.get(digest);
    if (!hit) return undefined;
    // Refresh LRU order
    this.explorationArtifactCache.delete(digest);
    this.explorationArtifactCache.set(digest, hit);
    return hit;
  }

  /** Coalesced fetch + bounded LRU cache (64 MB) so switching options swaps in < 1 ms. */
  async fetchExplorationArtifactBytes(digest: string): Promise<Uint8Array> {
    const hit = this.getCachedExplorationArtifact(digest);
    if (hit) return hit;

    const running = this.explorationArtifactInFlight.get(digest);
    if (running) return running;

    const task = (async () => {
      const res = await this.http(
        `${this.endpoint}/explorations/artifacts/${encodeURIComponent(digest)}`,
      );
      if (!res.ok) {
        throw new Error(`Failed to fetch exploration artifact ${digest} (${res.status})`);
      }
      const bytes = new Uint8Array(await res.arrayBuffer());
      this.explorationArtifactCache.set(digest, bytes);
      this.explorationArtifactCacheBytes += bytes.byteLength;
      const MAX_BYTES = 64 * 1024 * 1024;
      while (this.explorationArtifactCacheBytes > MAX_BYTES && this.explorationArtifactCache.size > 1) {
        const oldestKey = this.explorationArtifactCache.keys().next().value;
        if (!oldestKey) break;
        const oldest = this.explorationArtifactCache.get(oldestKey);
        this.explorationArtifactCache.delete(oldestKey);
        if (oldest) this.explorationArtifactCacheBytes -= oldest.byteLength;
      }
      return bytes;
    })().finally(() => {
      this.explorationArtifactInFlight.delete(digest);
    });

    this.explorationArtifactInFlight.set(digest, task);
    return task;
  }

  /** Fire-and-forget warm prefetch as streaming candidate events arrive. */
  warmExplorationArtifact(digest: string): void {
    if (this.explorationArtifactCache.has(digest) || this.explorationArtifactInFlight.has(digest)) {
      return;
    }
    void this.fetchExplorationArtifactBytes(digest).catch(() => {});
  }

  /** Approve a human-reviewed Taste Memory delta for this workspace. */
  async approveExplorationTaste(
    delta: import('@dotwork/stage-protocol').ExplorationTasteDelta,
  ): Promise<import('@dotwork/stage-protocol').ExplorationTasteSnapshot> {
    const res = await this.http(`${this.endpoint}/explorations/taste`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(delta),
    });
    const body = (await res.json()) as { error?: string } & Record<string, unknown>;
    if (!res.ok) throw new Error(body.error ?? `Failed to approve taste update (${res.status})`);
    return body as unknown as import('@dotwork/stage-protocol').ExplorationTasteSnapshot;
  }

  /** Subscribe to live session events over SSE (auto-cleans up on returned unsubscribe). */
  subscribe(onEvent: (event: StudioEvent) => void): () => void {
    if (typeof EventSource === 'undefined') {
      return () => {};
    }
    const es = new EventSource(`${this.endpoint}/events`);
    es.onmessage = (msg) => {
      try {
        const parsed = JSON.parse(msg.data) as StudioEvent;
        onEvent(parsed);
      } catch {
        /* ignore malformed event frames */
      }
    };
    return () => es.close();
  }
}
