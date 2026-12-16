// Designer domain engine — thin `.machine` bridge backed 100% by `designer.machine`
// (launch-fenced `capturingFrames (after 4s) -> running (after 180s)` turn lifecycle,
// synchronous queue coalescing, abort-fenced cancellation). Zero `cancelledCallIds`,
// zero `activeCallId`, zero manual `setTimeout(4000)`, zero `queueMicrotask`.

import type { EngineCreator } from '../../app/machineTypes.ts';
import { makeShadedPalette, type StageHost } from '@dotwork/particle-host/protocol';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { selectEntityRows } from '../../app/selectors.ts';
import { readThreadAnchorTarget } from '../../session/roomAnchors.ts';
import { coalesceNextQueuedBatch } from './queue.ts';
import {
  DEFAULT_CHAT_RUN_SETTINGS,
  mergeChatRunSettings,
  shouldBuiltInDesignerHandle,
} from './state.ts';
import { createDesignerContext } from '../../machines/contexts/designer.gen.ts';
import { designerIo, type DesignerHostPort } from '../../machines/contexts/designer.io.ts';
import { designerPure, type DesignerKernel } from '../../machines/contexts/designer.pure.ts';

type DesignerPatch = DotworkState['stage']['overridesByProject'][string]['designerPatches'][number];
type NoteReply = DotworkState['notes']['items'][number]['replies'][number];

export type DesignerEngineDeps = {
  getStageHost: () => StageHost | null;
  /** Optional capability probe (Wall 20): when false, skip `captureFrames` in 0ms instead of waiting 4s. */
  supportsFrameCapture?: () => boolean;
  /** Optional host-injected status probe (e.g. embedded dotwork-server session capabilities). */
  sessionStatus?: () => Promise<{
    ready: boolean;
    provider: string | null;
    model: string | null;
    fastModel?: string | null;
    availableModels?: import('../../session/types.ts').DesignerModelOption[];
  }>;
  /** Optional host-injected LLM turn adapter (e.g. embedded dotwork-server session designer/turn). */
  sessionTurn?: (
    prompt: string,
    framesBase64: string[],
    threadId?: string,
    runSettings?: import('../../session/types.ts').ChatRunSettings,
  ) => Promise<{
    reply: string;
    provider?: string;
    model?: string;
    patch?: {
      setParams?: Record<string, unknown>;
      setRoles?: Record<string, string>;
      setScene?: string | null;
      fireCue?: string | null;
    };
    quickReplies?: Array<{ label: string; prompt: string }>;
    agentSteps?: Array<{
      step: number;
      action: string;
      label: string;
      detail?: string;
      ok: boolean;
    }>;
  }>;
  /** Optional host-injected live mid-turn steering adapter (`POST /designer/steer`). */
  sessionSteer?: (text: string, threadId?: string) => Promise<{ steeredActiveTurn?: boolean }>;
  /** Optional host-injected cooperative turn cancellation (`POST /designer/cancel`). */
  sessionCancel?: () => Promise<void>;
  /** Optional host-injected per-worker Shotgun cancellation (`POST /shotgun/cancel`). */
  sessionCancelWorker?: (runId: string, workerId: string) => Promise<void>;
};

type RawHoldPatch = {
  color?: string;
  palette?: string[];
  hidden?: boolean;
  size?: number;
  at?: [number, number];
  depth?: number;
  brush?: number;
  density?: number;
  stroke?: number;
  dots?: number;
  speedScale?: number;
  spin?: Record<string, unknown> | null;
  swing?: Record<string, unknown> | Array<Record<string, unknown>> | null;
  flows?: Array<Record<string, unknown>>;
};

type RawAddEntity = {
  id: string;
  shape?: string;
  dots?: number;
  color?: string;
  at?: [number, number];
  size?: number;
  depth?: number;
  brush?: number;
  spin?: Record<string, unknown> | null;
  flows?: Array<Record<string, unknown>>;
  body?: Record<string, unknown>;
  across?: string;
  down?: string;
  deep?: string;
};

type BackendPatch = {
  look?: string;
  summary?: string;
  speedScale?: number;
  ops?: DesignerPatch['ops'];
  holds?: Record<string, RawHoldPatch>;
  addEntities?: RawAddEntity[];
  removeEntities?: string[];
};

/** Translate declarative backend patches ({ look, holds, addEntities, removeEntities }) into canonical DesignerPatch ops. */
export function translateBackendPatch(raw: BackendPatch | null | undefined): DesignerPatch | null {
  if (!raw || typeof raw !== 'object') return null;

  if (Array.isArray(raw.ops) && raw.ops.length > 0) {
    return {
      summary: raw.summary,
      look: typeof raw.look === 'string' ? raw.look : undefined,
      ops: raw.ops,
    };
  }

  const ops: DesignerPatch['ops'] = [];
  const look = typeof raw.look === 'string' && raw.look.trim() ? raw.look.trim() : undefined;

  if (typeof raw.speedScale === 'number' && Number.isFinite(raw.speedScale) && raw.speedScale > 0) {
    ops.push({
      op: 'scale_speed',
      scale: Math.max(0.1, Math.min(4.0, raw.speedScale)),
    });
  }

  if (raw.holds && typeof raw.holds === 'object') {
    for (const [entityId, hp] of Object.entries(raw.holds)) {
      if (!hp || typeof hp !== 'object') continue;
      if (hp.hidden === true) {
        ops.push({ op: 'remove_entity', entityId });
        continue;
      }
      if (typeof hp.speedScale === 'number' && Number.isFinite(hp.speedScale) && hp.speedScale > 0) {
        ops.push({
          op: 'scale_speed',
          entityId,
          scale: Math.max(0.1, Math.min(4.0, hp.speedScale)),
        });
      }
      const hold: Record<string, unknown> = {};
      if (typeof hp.size === 'number' && Number.isFinite(hp.size)) {
        hold.size = Math.max(0.05, Math.min(2.4, hp.size));
      }
      if (Array.isArray(hp.at) && hp.at.length >= 2 && hp.at.every((v) => typeof v === 'number' && Number.isFinite(v))) {
        hold.at = [hp.at[0], hp.at[1]];
      }
      if (typeof hp.depth === 'number' && Number.isFinite(hp.depth)) {
        hold.depth = hp.depth;
      }
      if (typeof hp.brush === 'number' && Number.isFinite(hp.brush)) {
        hold.brush = Math.max(0.01, Math.min(0.6, hp.brush));
      }
      if (typeof hp.density === 'number' && Number.isFinite(hp.density)) {
        hold.density = Math.max(0.05, Math.min(2.0, hp.density));
      }
      if (typeof hp.stroke === 'number' && Number.isFinite(hp.stroke)) {
        hold.stroke = Math.max(0, Math.min(1, hp.stroke));
      }
      if (typeof hp.dots === 'number' && Number.isInteger(hp.dots) && hp.dots > 0) {
        hold.dots = hp.dots;
      }
      if (typeof hp.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(hp.color.trim())) {
        hold.palette = makeShadedPalette(hp.color.trim());
      } else if (Array.isArray(hp.palette) && hp.palette.length > 0) {
        hold.palette = hp.palette;
      }
      if (hp.spin && typeof hp.spin === 'object') {
        hold.spin = hp.spin;
      }
      if (hp.swing && typeof hp.swing === 'object') {
        hold.swing = hp.swing;
      }
      if (Array.isArray(hp.flows)) {
        const sanitized = hp.flows.slice(0, 4).flatMap((fl) => {
          if (!fl || typeof fl !== 'object' || typeof fl.kind !== 'string') return [];
          const kind = fl.kind;
          const out: Record<string, unknown> = { ...fl };
          if (typeof out.duration !== 'number' || !Number.isFinite(out.duration) || out.duration <= 0) {
            out.duration = 8.0;
          }
          if (['wander', 'curl', 'wave', 'pulse', 'swell'].includes(kind)) {
            if (typeof out.far !== 'number' || !Number.isFinite(out.far)) out.far = 0.01;
          }
          if (kind === 'twist' && (typeof out.angle !== 'number' || !Number.isFinite(out.angle))) {
            out.angle = 0.25;
          }
          return [out];
        });
        if (sanitized.length > 0) hold.flows = sanitized;
      }
      if (Object.keys(hold).length > 0) {
        ops.push({ op: 'update_hold', entityId, hold });
      }
    }
  }

  if (Array.isArray(raw.addEntities)) {
    for (const item of raw.addEntities.slice(0, 4)) {
      if (!item || typeof item !== 'object' || !item.id) continue;
      const entityId = String(item.id).replace(/[^a-zA-Z0-9_]/g, '_');
      const painting: Record<string, unknown> = {
        shape: item.shape || 'ball',
      };
      if (item.across) painting.across = item.across;
      if (item.down) painting.down = item.down;
      if (item.deep) painting.deep = item.deep;

      const form: Record<string, unknown> = { painting };
      if (item.body && typeof item.body === 'object') form.body = item.body;
      if (item.spin && typeof item.spin === 'object') form.spin = item.spin;
      if (Array.isArray(item.flows)) form.flows = item.flows.slice(0, 4);

      const hold: Record<string, unknown> = {
        as: 'main',
        at: Array.isArray(item.at) && item.at.length >= 2 ? [item.at[0], item.at[1]] : [0, 0],
        size: typeof item.size === 'number' && Number.isFinite(item.size) ? item.size : 0.35,
      };
      if (typeof item.depth === 'number' && Number.isFinite(item.depth)) hold.depth = item.depth;
      if (typeof item.brush === 'number' && Number.isFinite(item.brush)) hold.brush = item.brush;
      if (typeof item.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(item.color.trim())) {
        hold.palette = makeShadedPalette(item.color.trim());
      }

      const entity: Record<string, unknown> = {
        dots: typeof item.dots === 'number' && item.dots > 0 ? Math.round(item.dots) : 2400,
        forms: { main: form },
      };

      ops.push({ op: 'add_entity', entityId, entity, hold });
    }
  }

  if (Array.isArray(raw.removeEntities)) {
    for (const entityId of raw.removeEntities) {
      if (typeof entityId === 'string' && entityId) {
        ops.push({ op: 'remove_entity', entityId });
      }
    }
  }

  if (ops.length === 0 && !look) return null;
  return { summary: raw.summary, look, ops };
}

const designerKernel: DesignerKernel = {
  shouldBuiltInHandle: shouldBuiltInDesignerHandle,
  coalesceNextBatch: (queue, activeProjectId) =>
    coalesceNextQueuedBatch([...queue], activeProjectId),
  defaultRunSettings: DEFAULT_CHAT_RUN_SETTINGS,
  mergeRunSettings: mergeChatRunSettings,
};

export const designerEngine: EngineCreator<DotworkState, DotworkEvent, DesignerEngineDeps> = (
  { dispatch, getState },
  deps,
) => {
  const designerHost: DesignerHostPort = {
    async fetchStatus() {
      if (!deps.sessionStatus) {
        return { ready: false, provider: null, model: null, fastModel: null, availableModels: [] };
      }
      const data = await deps.sessionStatus();
      return {
        ready: Boolean(data.ready),
        provider: data.provider ?? null,
        model: data.model ?? null,
        fastModel: data.fastModel ?? null,
        availableModels: data.availableModels ?? [],
      };
    },
    captureFrames(requestId, times, signal) {
      const host = deps.getStageHost();
      if (!host) return Promise.resolve([]);
      if (deps.supportsFrameCapture && !deps.supportsFrameCapture()) {
        return Promise.resolve([]);
      }
      if (signal.aborted) return Promise.resolve([]);
      return new Promise((resolve) => {
        const unsub = host.subscribe((fact) => {
          if (fact.kind === 'framesCaptured' && fact.requestId === requestId) {
            signal.removeEventListener('abort', onAbort);
            unsub();
            resolve(fact.frames);
          }
        });
        const onAbort = () => {
          unsub();
          resolve([]);
        };
        signal.addEventListener('abort', onAbort, { once: true });
        host.send({ kind: 'captureFrames', requestId, times: [...times] });
      });
    },
    async executeTurn(req, emit, signal) {
      if (!deps.sessionTurn) {
        throw new Error('No session LLM backend connected.');
      }
      const state = getState();
      const noteId = req.pinId ?? `note-${req.callId}`;
      const entityRows = selectEntityRows(state);
      const targetEnt = req.entityId
        ? entityRows.find((e) => e.id === req.entityId) ?? null
        : null;
      const pinNote = req.pinId
        ? state.notes.items.find((n) => n.id === req.pinId) ?? null
        : null;
      const pinAnchor = req.anchor ?? pinNote?.anchor ?? null;
      const anchorTarget = readThreadAnchorTarget(pinAnchor);
      const resolvedEntityId = req.entityId ?? pinNote?.entityId ?? anchorTarget?.entityId ?? null;
      const resolvedLabel =
        anchorTarget?.elementLabel ??
        targetEnt?.name ??
        (resolvedEntityId
          ? state.stage.entities.find((e) => e.id === resolvedEntityId)?.name ??
            state.stage.runtimeLayers.find((l) => l.id === resolvedEntityId)?.name ??
            null
          : null);
      const contextParts: string[] = [];
      if (resolvedLabel) contextParts.push(`element: "${resolvedLabel}"`);
      if (resolvedEntityId) contextParts.push(`id: "${resolvedEntityId}"`);
      if (anchorTarget?.sourceId) contextParts.push(`sourceId: "${anchorTarget.sourceId}"`);
      if (anchorTarget?.component) contextParts.push(`component: "${anchorTarget.component}"`);
      if (anchorTarget?.sourceFile) contextParts.push(`file: "${anchorTarget.sourceFile}"`);
      if (anchorTarget?.localUv) {
        contextParts.push(`localUv: [${anchorTarget.localUv[0]}, ${anchorTarget.localUv[1]}]`);
      }
      const promptForAi =
        req.pinId && contextParts.length > 0
          ? `[Pinned comment target — ${contextParts.join(', ')}]\n\n${req.text}`
          : req.text;

      const runSettings = req.runSettings ?? state.designer.runSettings;
      const trimmedWorkerModels = runSettings.workerModels.slice(0, runSettings.count);
      const activeRunSettings =
        runSettings.mode !== 'auto' ||
        runSettings.experimentBold ||
        trimmedWorkerModels.some((m) => m.trim().length > 0)
          ? {
              ...runSettings,
              workerModels: trimmedWorkerModels,
            }
          : undefined;

      const res = await deps.sessionTurn(
        promptForAi,
        [...req.frames],
        req.pinId ?? undefined,
        activeRunSettings,
      );
      if (signal.aborted) {
        throw new Error('Cancelled');
      }
      const host = deps.getStageHost();
      if (host && res.patch) {
        const lockedBare = new Set<string>();
        for (const sec of state.stage.renderInspectorSections) {
          for (const c of sec.controls) {
            if ('locked' in c && c.locked) {
              lockedBare.add(c.id);
              const bare = c.id.includes('.') ? (c.id.split('.').pop() ?? c.id) : c.id;
              lockedBare.add(bare);
            }
          }
        }
        if (res.patch.setScene && host.authoring?.setControl) {
          host.authoring.setControl('render.scene', res.patch.setScene);
        }
        if (res.patch.setRoles && host.authoring?.setControl) {
          for (const [role, hex] of Object.entries(res.patch.setRoles)) {
            const cid = `role.${role}`;
            if (lockedBare.has(cid) || lockedBare.has(role)) continue;
            host.authoring.setControl(cid, hex);
          }
        }
        if (res.patch.setParams && host.authoring) {
          for (const [k, v] of Object.entries(res.patch.setParams)) {
            const bare = k.includes('.') ? (k.split('.').pop() ?? k) : k;
            if (lockedBare.has(k) || lockedBare.has(bare)) continue;
            if ((k.includes('.') || k.includes(':')) && host.authoring.setControl) {
              host.authoring.setControl(k, v as number | string | boolean);
            } else {
              host.authoring.setParam?.(k, v);
            }
          }
        }
        if (res.patch.fireCue) {
          host.send({ kind: 'fireCue', cueId: res.patch.fireCue });
        }
        const translated = translateBackendPatch(res.patch as BackendPatch);
        if (translated) {
          emit.phaseChanged('refining');
          emit.patchProposed(req.projectId, translated);
        }
      }
      const reply: NoteReply = {
        id: `reply-${req.callId}`,
        author: 'designer',
        text: res.reply || 'Updated design parameters.',
        at: new Date().toISOString(),
        ...(res.quickReplies && res.quickReplies.length > 0 ? { quickReplies: res.quickReplies } : {}),
        ...(res.agentSteps && res.agentSteps.length > 0 ? { agentSteps: res.agentSteps } : {}),
      };
      return { noteId, reply };
    },
    async cancelTurn() {
      await deps.sessionCancel?.();
    },
    async cancelWorker(runId, workerId) {
      await deps.sessionCancelWorker?.(runId, workerId);
    },
    async steerTurn(req) {
      if (!deps.sessionSteer) return false;
      const res = await deps.sessionSteer(req.text, req.threadId);
      return Boolean(res?.steeredActiveTurn);
    },
  };

  let lastRunningCallId = '';
  let lastQueuedIds: string[] = [];

  const ctx = createDesignerContext({
    pure: designerPure,
    kernels: { designerKernel },
    io: designerIo,
    ports: { designerHost },
    onEvent(ev, snap) {
      if (snap.turn.state === 'running') {
        lastRunningCallId = snap.turn.callId;
      }

      if (ev.type === 'fetchStatus.ok') {
        dispatch({
          type: 'designer/statusLoaded',
          ready: ev.ready,
          provider: ev.provider,
          model: ev.model,
          fastModel: ev.fastModel,
          availableModels: [...ev.availableModels],
        });
      } else if (ev.type === 'fetchStatus.fail') {
        dispatch({
          type: 'designer/statusLoaded',
          ready: false,
          provider: null,
          model: null,
        });
      } else if (ev.type === 'executeTurn.phaseChanged') {
        dispatch({
          type: 'designer/phaseChanged',
          callId: lastRunningCallId,
          phase: ev.phase,
        });
      } else if (ev.type === 'executeTurn.patchProposed') {
        dispatch({
          type: 'designer/patchProposed',
          callId: lastRunningCallId,
          projectId: ev.projectId,
          patch: ev.patch,
        });
      } else if (ev.type === 'executeTurn.ok') {
        dispatch({
          type: 'designer/turnFinished',
          callId: lastRunningCallId,
          noteId: ev.noteId,
          reply: ev.reply,
        });
        if (snap.turn.state === 'capturingFrames') {
          const curIds = new Set(snap.turnData.queuedMessages.map((m) => m.id));
          const drainedIds = lastQueuedIds.filter((id) => !curIds.has(id));
          if (drainedIds.length > 0) {
            dispatch({
              type: 'designer/queueDrained',
              drainedIds,
              projectId: snap.turn.projectId,
              entityId: snap.turn.targetEntityId,
              pinId: snap.turn.pinId,
              text: snap.turnData.activeText,
              attachments: [...snap.turnData.activeAttachments],
            });
          }
        }
      } else if (ev.type === 'executeTurn.fail') {
        dispatch({
          type: 'designer/turnFailed',
          callId: lastRunningCallId,
          said: ev.said,
        });
      }

      lastQueuedIds = snap.turnData.queuedMessages.map((m) => m.id);
    },
  });

  const hasLiveAgent = () =>
    getState().session.collaborators.some((c) => c.kind === 'agent');

  return {
    handleEvent(event) {
      if (event.type === 'ui/appOpened') {
        ctx.in.appOpened();
        return;
      }
      if (event.type === 'ui/swarmSettingsUpdated') {
        ctx.in.runSettingsChanged({ runSettings: getState().designer.runSettings });
        return;
      }
      if (event.type === 'ui/responderModeSelected') {
        ctx.in.responderModeChanged({ mode: event.mode });
        return;
      }
      if (event.type === 'ui/messageQueued') {
        ctx.in.messageQueued({
          id: event.id,
          projectId: event.projectId,
          entityId: event.entityId,
          pinId: event.pinId,
          text: event.text,
          attachments: event.attachments ?? [],
          queuedAt: event.at,
        });
        return;
      }
      if (event.type === 'ui/queuedMessageRemoved') {
        ctx.in.queuedMessageRemoved({ id: event.id });
        return;
      }
      if (event.type === 'ui/turnCancelled') {
        ctx.in.turnCancelled();
        return;
      }
      if (event.type === 'ui/swarmWorkerCancelled') {
        ctx.in.swarmWorkerCancelled({ runId: event.runId, workerId: event.workerId });
        return;
      }
      if (event.type === 'ui/queuedMessageSteered') {
        ctx.in.queuedMessageSteered({
          callId: event.id,
          at: event.at,
          id: event.id,
          projectId: event.projectId,
          entityId: event.entityId,
          pinId: event.pinId,
          text: event.text,
          attachments: event.attachments ?? [],
          hasLiveAgent: hasLiveAgent(),
        });
        return;
      }
      if (event.type === 'ui/pinSubmitted') {
        ctx.in.turnRequested({
          callId: event.id,
          at: event.at,
          projectId: event.projectId,
          entityId: event.entityId,
          pinId: `pin-${event.id}`,
          text: event.text,
          anchor: event.anchor ?? null,
          attachments: [],
          hasLiveAgent: hasLiveAgent(),
          noteOnly: Boolean(event.isRule),
        });
        return;
      }
      if (event.type === 'ui/messageSubmitted') {
        ctx.in.turnRequested({
          callId: event.id,
          at: event.at,
          projectId: event.projectId,
          entityId: event.entityId,
          pinId: event.pinId,
          text: event.text,
          anchor: null,
          attachments: event.attachments ?? [],
          hasLiveAgent: hasLiveAgent(),
          noteOnly: false,
        });
      }
    },
    dispose() {
      ctx.dispose();
    },
  };
};
