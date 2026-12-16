// Designer host port adapter for `designer.machine` (`reaches: [designerHost]`).

import type { StageHost } from '@dotwork/particle-host/protocol';
import type { DotworkState } from '../../app/state.ts';
import { selectEntityRows } from '../../app/selectors.ts';
import { readThreadAnchorTarget } from '../../session/roomAnchors.ts';
import type { ChatRunSettings, DesignerModelOption } from '../../session/types.ts';
import type { DesignerHostPort } from '../../machines/contexts/designer.io.ts';
import { translateBackendPatch, type BackendPatch } from './patchTranslator.ts';

type NoteReply = DotworkState['notes']['items'][number]['replies'][number];

export type DesignerHostOptions = {
  getStageHost?: () => StageHost | null;
  supportsFrameCapture?: () => boolean;
  sessionStatus?: () => Promise<{
    ready: boolean;
    provider: string | null;
    model: string | null;
    fastModel?: string | null;
    availableModels?: DesignerModelOption[];
  }>;
  sessionTurn?: (
    prompt: string,
    framesBase64: string[],
    threadId?: string,
    runSettings?: ChatRunSettings,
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
  sessionSteer?: (text: string, threadId?: string) => Promise<{ steeredActiveTurn?: boolean }>;
  sessionCancel?: () => Promise<void>;
  sessionCancelWorker?: (runId: string, workerId: string) => Promise<void>;
};

export function createDesignerHostPort(
  getState: () => DotworkState,
  opts: DesignerHostOptions,
): DesignerHostPort {
  return {
    async fetchStatus() {
      if (!opts.sessionStatus) {
        return { ready: false, provider: null, model: null, fastModel: null, availableModels: [] };
      }
      const data = await opts.sessionStatus();
      return {
        ready: Boolean(data.ready),
        provider: data.provider ?? null,
        model: data.model ?? null,
        fastModel: data.fastModel ?? null,
        availableModels: data.availableModels ?? [],
      };
    },
    captureFrames(requestId, times, signal) {
      const host = opts.getStageHost?.() ?? null;
      if (!host) return Promise.resolve([]);
      if (opts.supportsFrameCapture && !opts.supportsFrameCapture()) {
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
      if (!opts.sessionTurn) {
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

      const res = await opts.sessionTurn(
        promptForAi,
        [...req.frames],
        req.pinId ?? undefined,
        activeRunSettings,
      );
      if (signal.aborted) {
        throw new Error('Cancelled');
      }
      const host = opts.getStageHost?.() ?? null;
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
      await opts.sessionCancel?.();
    },
    async cancelWorker(runId, workerId) {
      await opts.sessionCancelWorker?.(runId, workerId);
    },
    async steerTurn(req) {
      if (!opts.sessionSteer) return false;
      const res = await opts.sessionSteer(req.text, req.threadId);
      return Boolean(res?.steeredActiveTurn);
    },
  };
}
