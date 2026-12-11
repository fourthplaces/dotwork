// Designer domain engine — single responsibility: orchestrate 2-pass "Watching it move" turns
// against /api/designer/* and dispatch ONLY designer/* facts.

import type { EngineCreator } from '@fourthplaces/machine';
import { makeShadedPalette, type StageHost } from '@dotwork/particle-host/protocol';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { selectActiveOverrides, selectActiveProject, selectEntityRows, selectScopedNotes } from '../../app/selectors.ts';
import { readThreadAnchorTarget } from '../../session/roomAnchors.ts';
import { coalesceNextQueuedBatch } from './queue.ts';
import type { QueuedMessageAttachment } from './state.ts';

type DesignerPatch = DotworkState['stage']['overridesByProject'][string]['designerPatches'][number];
type NoteReply = DotworkState['notes']['items'][number]['replies'][number];
type EscalationItem = DotworkState['designer']['escalations'][number];

export type DesignerEngineDeps = {
  getStageHost: () => StageHost | null;
  fetchFn?: typeof fetch;
  apiBase?: string;
  /** Optional host-injected status probe (e.g. embedded dotwork-server session capabilities). */
  sessionStatus?: () => Promise<{ ready: boolean; provider: string | null; model: string | null }>;
  /** Optional host-injected LLM turn adapter (e.g. embedded dotwork-server session designer/turn). */
  sessionTurn?: (prompt: string, framesBase64: string[], threadId?: string) => Promise<{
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

type RegeneratedLayer = {
  entityId: string;
  paintingName: string;
  imageUrl: string;
  prompt?: string;
  provider?: string;
};

type DesignerTurnResponse = {
  ok?: boolean;
  reply?: string;
  patch?: BackendPatch | null;
  regenerated?: RegeneratedLayer | null;
  escalation?: EscalationItem | null;
  error?: string;
};

/** Translate /api/designer/turn's declarative patch ({ look, holds, addEntities, removeEntities }) into canonical DesignerPatch ops. */
export function translateBackendPatch(raw: BackendPatch | null | undefined): DesignerPatch | null {
  if (!raw || typeof raw !== 'object') return null;

  // Already in canonical ops form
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

export const designerEngine: EngineCreator<DotworkState, DotworkEvent, DesignerEngineDeps> = (
  { dispatch, getState },
  deps,
) => {
  const http = deps.fetchFn ?? globalThis.fetch.bind(globalThis);
  const base = deps.apiBase ?? '';
  const cancelledCallIds = new Set<string>();
  let activeCallId: string | null = null;

  type TurnInput = {
    id: string;
    at: string;
    projectId: string;
    entityId: string | null;
    pinId: string | null;
    text: string;
    anchor?: import('../../session/types.ts').ThreadAnchor | null;
    attachments?: QueuedMessageAttachment[];
  };

  function drainQueueIfIdle() {
    const st = getState();
    if (st.designer.turn) return;
    if (st.designer.queuedMessages.length === 0) return;
    const activeProject = selectActiveProject(st);
    const batch = coalesceNextQueuedBatch(st.designer.queuedMessages, activeProject?.id ?? null);
    if (!batch) return;
    dispatch({
      type: 'designer/queueDrained',
      drainedIds: batch.matched.map((m) => m.id),
      projectId: batch.projectId,
      entityId: batch.entityId,
      pinId: batch.pinId,
      text: batch.combinedText,
      attachments: batch.combinedAttachments,
    });
  }

  function captureMotionFrames(requestId: string, times: number[]): Promise<string[]> {
    const host = deps.getStageHost();
    if (!host) return Promise.resolve([]);
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        unsub();
        resolve([]);
      }, 4000);
      const unsub = host.subscribe((fact) => {
        if (fact.kind === 'framesCaptured' && fact.requestId === requestId) {
          clearTimeout(timer);
          unsub();
          resolve(fact.frames);
        }
      });
      host.send({ kind: 'captureFrames', requestId, times });
    });
  }

  async function fetchStatus() {
    if (deps.sessionStatus) {
      try {
        const data = await deps.sessionStatus();
        dispatch({
          type: 'designer/statusLoaded',
          ready: Boolean(data.ready),
          provider: data.provider ?? null,
          model: data.model ?? null,
        });
      } catch {
        dispatch({ type: 'designer/statusLoaded', ready: false, provider: null, model: null });
      }
      return;
    }
    try {
      const res = await http(`${base}/api/designer/status`);
      if (!res.ok) throw new Error(`Designer status HTTP ${res.status}`);
      const data = (await res.json()) as {
        ready?: boolean;
        provider?: string | null;
        model?: string | null;
      };
      dispatch({
        type: 'designer/statusLoaded',
        ready: Boolean(data.ready),
        provider: data.provider ?? null,
        model: data.model ?? null,
      });
    } catch {
      dispatch({
        type: 'designer/statusLoaded',
        ready: false,
        provider: null,
        model: null,
      });
    }
  }

  async function runTurn(event: TurnInput) {
    const state = getState();
    const callId = event.id;
    activeCallId = callId;
    const noteId = event.pinId ?? `note-${callId}`;
    const project = selectActiveProject(state);
    const overrides = selectActiveOverrides(state);
    const entityRows = selectEntityRows(state);
    const targetEnt = event.entityId
      ? entityRows.find((e) => e.id === event.entityId) ?? null
      : null;

    const history: Array<{ author: string; text: string }> = [];
    for (const n of selectScopedNotes(state)) {
      if (n.id === noteId || n.isSeed) continue;
      if (n.text) history.push({ author: 'Craig', text: n.text });
      for (const r of n.replies) {
        if (r.text) history.push({ author: r.author === 'designer' ? 'Designer' : 'Craig', text: r.text });
      }
    }

    try {
      const preFrames = await captureMotionFrames(`${callId}-pre`, [0]);

      if (deps.sessionTurn) {
        // Attach structured element context when the user submitted/replied on a pinned comment
        // so the AI Designer knows the exact clicked element, sourceId, file, and component.
        const pinNote = event.pinId
          ? state.notes.items.find((n) => n.id === event.pinId) ?? null
          : null;
        const pinAnchor = event.anchor ?? pinNote?.anchor ?? null;
        const anchorTarget = readThreadAnchorTarget(pinAnchor);
        const resolvedEntityId =
          event.entityId ?? pinNote?.entityId ?? anchorTarget?.entityId ?? null;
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
          contextParts.push(
            `localUv: [${anchorTarget.localUv[0]}, ${anchorTarget.localUv[1]}]`,
          );
        }
        const promptForAi =
          event.pinId && contextParts.length > 0
            ? `[Pinned comment target — ${contextParts.join(', ')}]\n\n${event.text}`
            : event.text;

        const res = await deps.sessionTurn(promptForAi, preFrames, event.pinId ?? undefined);
        if (cancelledCallIds.has(callId)) return;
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
        }
        const reply: NoteReply = {
          id: `reply-${callId}`,
          author: 'designer',
          text: res.reply || 'Updated design parameters.',
          at: new Date().toISOString(),
          ...(res.quickReplies && res.quickReplies.length > 0 ? { quickReplies: res.quickReplies } : {}),
          ...(res.agentSteps && res.agentSteps.length > 0 ? { agentSteps: res.agentSteps } : {}),
        };
        dispatch({
          type: 'designer/turnFinished',
          callId,
          noteId,
          reply,
        });
        if (activeCallId === callId) activeCallId = null;
        return;
      }

      const basePayload = {
        phase: 'act',
        message: event.text,
        project: {
          id: event.projectId,
          title: project?.title ?? 'Untitled',
          look: overrides.look,
          canvasSource: overrides.canvasSource,
        },
        scope: targetEnt
          ? { kind: 'entity', entityId: targetEnt.id, entityName: targetEnt.name }
          : { kind: 'project', projectTitle: project?.title ?? 'Untitled' },
        entities: entityRows.map((e) => ({
          id: e.id,
          name: e.name,
          color: e.color,
          at: e.at,
          size: e.size,
          parentId: e.parentId ?? null,
          hidden: e.hidden,
        })),
        history: history.slice(-8),
        sources: (event.attachments ?? []).map((a) => ({ name: a.name, url: a.url, kind: a.kind })),
        frames: preFrames.map((url) => ({ label: 'Current canvas', image: url })),
      };

      const res1 = await http(`${base}/api/designer/turn`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(basePayload),
      });
      const rawText1 = await res1.text();
      let pass1: DesignerTurnResponse = {};
      if (rawText1) {
        try {
          pass1 = JSON.parse(rawText1) as DesignerTurnResponse;
        } catch (parseErr) {
          if (!res1.ok) throw new Error(`Designer turn failed (HTTP ${res1.status})`);
          throw parseErr;
        }
      }
      if (!res1.ok) {
        throw new Error(pass1.error || `Designer turn failed (HTTP ${res1.status})`);
      }
      if (pass1.error) throw new Error(pass1.error);

      if (pass1.escalation && pass1.escalation.id) {
        dispatch({ type: 'designer/escalationLogged', escalation: pass1.escalation });
      }

      let translated1 = translateBackendPatch(pass1.patch);
      let sampledPaintings: Record<string, Record<string, unknown>> | undefined;

      if (pass1.regenerated?.imageUrl && pass1.regenerated.entityId && pass1.regenerated.paintingName) {
        const reg = pass1.regenerated;
        let imgModUrl: string | null = null;
        try {
          const pr = await http(`${base}/api/projects`);
          if (pr.ok) {
            const pdata = (await pr.json()) as { packs?: Array<{ imageToCanvasUrl?: string | null }> };
            imgModUrl = pdata.packs?.find((p) => p.imageToCanvasUrl)?.imageToCanvasUrl ?? null;
          }
        } catch (err) {
          console.warn('Could not resolve imageToCanvasUrl from /api/projects:', err);
        }
        const imgMod = imgModUrl
          ? ((await import(/* @vite-ignore */ imgModUrl)) as {
              rgbaImageToPainting?: (
                url: string,
                opts?: { name?: string; dots?: number; zRelief?: number; role?: string },
              ) => Promise<Record<string, unknown>>;
            })
          : null;
        if (imgMod && typeof imgMod.rgbaImageToPainting === 'function') {
          const targetDots =
            entityRows.find((e) => e.id === reg.entityId)?.dots || 14000;
          const painting = await imgMod.rgbaImageToPainting(reg.imageUrl, {
            name: reg.paintingName,
            dots: Math.max(6000, targetDots),
            zRelief: 0.34,
            role: 'subject',
          });
          sampledPaintings = { [reg.paintingName]: painting };
          const setOp: DesignerPatch['ops'][number] = {
            op: 'set_entity_painting',
            entityId: reg.entityId,
            paintingName: reg.paintingName,
            imageUrl: reg.imageUrl,
          };
          if (translated1) {
            translated1 = { ...translated1, ops: [...translated1.ops, setOp] };
          } else {
            translated1 = {
              summary: `Regenerated ${reg.entityId.replace(/_/g, ' ')}`,
              ops: [setOp],
            };
          }
        }
      }

      if (translated1) {
        dispatch({
          type: 'designer/patchProposed',
          callId,
          projectId: event.projectId,
          patch: translated1,
          paintings: sampledPaintings,
        });
      }

      let finalReplyText = pass1.reply || 'Updated.';
      let filmstrip: Array<{ label: string; url: string }> = [];

      if (translated1) {
        dispatch({ type: 'designer/phaseChanged', callId, phase: 'watching' });
        // Allow stageEngine a brief moment to compile & paint the applied patch before capturing frames
        await new Promise((r) => setTimeout(r, 260));
        const motionFrames = await captureMotionFrames(`${callId}-watch`, [0, 1.5, 3.5]);
        filmstrip = motionFrames.map((url, idx) => ({
          label: `t +${[0, 1.5, 3.5][idx].toFixed(1)}s`,
          url,
        }));

        if (motionFrames.length > 0) {
          dispatch({ type: 'designer/phaseChanged', callId, phase: 'refining' });
          const res2 = await http(`${base}/api/designer/turn`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              ...basePayload,
              phase: 'review',
              skipEscalation: Boolean(pass1.escalation),
              priorPatch: pass1.patch,
              frames: filmstrip.map((f) => ({ label: f.label, image: f.url })),
            }),
          });
          if (res2.ok) {
            const pass2 = (await res2.json()) as DesignerTurnResponse;
            const translated2 = translateBackendPatch(pass2.patch);
            if (translated2) {
              dispatch({
                type: 'designer/patchProposed',
                callId,
                projectId: event.projectId,
                patch: translated2,
              });
            }
            if (pass2.reply) finalReplyText = pass2.reply;
          }
        }
      }

      if (cancelledCallIds.has(callId)) return;
      const reply: NoteReply = {
        id: `reply-${callId}`,
        author: 'designer',
        text: finalReplyText,
        at: event.at,
        images: filmstrip.length > 0 ? filmstrip : undefined,
        patchSummary: translated1?.summary ?? null,
      };
      dispatch({ type: 'designer/turnFinished', callId, noteId, reply });
    } catch (err) {
      if (cancelledCallIds.has(callId)) return;
      dispatch({
        type: 'designer/turnFailed',
        callId,
        said: err instanceof Error ? err.message : 'Designer request failed.',
      });
    } finally {
      if (activeCallId === callId) activeCallId = null;
    }
  }

  function shouldRunBuiltInTurn(text: string, pinId: string | null, noteOnly = false): boolean {
    if (noteOnly) return false;
    const explicitInvoke = /\B@(chat|designer)\b/i.test(text);
    const hasExternalAgent = getState().session.collaborators.some((c) => c.kind === 'agent');
    // When an external MCP / Mothership participant is attached, stay passive unless explicitly @mentioned.
    if (hasExternalAgent && !explicitInvoke) return false;
    // In standalone mode (no external participant attached), respond cleanly to BOTH Chat and stage pins!
    void pinId;
    return true;
  }

  return {
    handleEvent(event) {
      if (event.type === 'ui/appOpened') {
        void fetchStatus();
        return;
      }
      if (event.type === 'ui/turnCancelled') {
        if (activeCallId) {
          cancelledCallIds.add(activeCallId);
          activeCallId = null;
        }
        void deps.sessionCancel?.().catch((err) => {
          console.warn('[designerEngine] cancelDesignerTurn failed:', err);
        });
        return;
      }
      if (event.type === 'ui/queuedMessageSteered') {
        // If a built-in turn is actively running, steer it cleanly at the next step boundary!
        if (activeCallId && deps.sessionSteer) {
          void deps.sessionSteer(event.text, event.pinId ?? 'main').catch((err) => {
            console.warn('[designerEngine] steerDesignerTurn failed:', err);
          });
          return;
        }
        // If no built-in turn is active and a live external agent is connected, steer via Room/server.
        const hasLiveAgent = getState().session.collaborators.some((c) => c.kind === 'agent');
        if (hasLiveAgent && !/\B@chat\b/i.test(event.text)) {
          void deps.sessionSteer?.(event.text, event.pinId ?? 'main').catch((err) => {
            console.warn('[designerEngine] steerDesignerTurn failed:', err);
          });
          return;
        }
        // Otherwise run immediately as an active turn (cancelling any stale in-flight HTTP call if present).
        if (activeCallId) {
          cancelledCallIds.add(activeCallId);
          activeCallId = null;
          void deps.sessionCancel?.().catch((err) => {
            console.warn('[designerEngine] cancelDesignerTurn failed:', err);
          });
        }
        if (shouldRunBuiltInTurn(event.text, event.pinId)) {
          void runTurn({
            id: event.id,
            at: event.at,
            projectId: event.projectId,
            entityId: event.entityId,
            pinId: event.pinId,
            text: event.text,
            attachments: event.attachments,
          });
        }
        return;
      }
      if (event.type === 'designer/turnFinished' || event.type === 'designer/turnFailed') {
        queueMicrotask(() => drainQueueIfIdle());
        return;
      }
      if (event.type === 'designer/queueDrained') {
        if (shouldRunBuiltInTurn(event.text, event.pinId)) {
          void runTurn({
            id: event.id,
            at: event.at,
            projectId: event.projectId,
            entityId: event.entityId,
            pinId: event.pinId,
            text: event.text,
            attachments: event.attachments,
          });
        }
        return;
      }
      if (event.type === 'ui/pinSubmitted') {
        const pinId = `pin-${event.id}`;
        if (!shouldRunBuiltInTurn(event.text, pinId, Boolean(event.isRule))) {
          return;
        }
        void runTurn({
          id: event.id,
          at: event.at,
          projectId: event.projectId,
          entityId: event.entityId,
          pinId,
          text: event.text,
          anchor: event.anchor ?? null,
          attachments: [],
        });
        return;
      }
      if (event.type === 'ui/messageSubmitted') {
        if (!shouldRunBuiltInTurn(event.text, event.pinId)) {
          return;
        }
        void runTurn(event);
      }
    },
  };
};
