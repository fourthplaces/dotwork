import {
  captureEngineSnapshot,
  loadCustomEnginePlugin,
  restoreEngineSnapshot,
} from '@dotwork/code-runtime';
import type { HtmlCssOutput } from '@dotwork/html-host';
import type {
  EngineAiFixError,
  PersistedBoardSnapshot,
  RenderEngineRegistry,
  RendererCommand,
  SignalBus,
  StageHost,
} from '@dotwork/stage-protocol';
import { registerEnginePluginMeta } from '../app/inspector.ts';
import { selectActiveProject } from '../app/selectors.ts';
import type { DotworkState } from '../app/state.ts';
import type { ProjectSummary } from '../domains/workspace/state.ts';
import type { StudioRuntime } from '../studio/studioRuntime.ts';
import { formatAgentStepBadge } from './agentUi.ts';
import type { DotworkSessionClient } from './client.ts';
import {
  createCompiledPayloadHydrator,
  type CompiledPayloadHydrator,
} from './compiledPayload.ts';
import {
  applyPatchToHost,
  captureCanvasPngAsync,
  selectLockedParamSet,
  waitAnimationFrames,
  yieldToMainThread,
  type PatchPoliteness,
} from './focusAndPatch.ts';
import {
  doesPcUpdateAffectCanvas,
  isHtmlCanvasNoOpUpdate,
  selectHtmlCanvasCommand,
  selectMountedArtifactsCommand,
} from './pcHtmlUpdate.ts';
import { createLosslessStagingProjector, type StagingProjectionAction } from './stagingProjector.ts';
import type { LiveCssEnvelope, LiveCssOverlayController } from './pcSelfHostHmr.ts';
import {
  filterDoodleStrokesForDoc,
  type CapturePlan,
  type CapturedFramePayload,
  type DoodleStroke,
  type ParticipantPresence,
  type PcDiagnosticItem,
  type StudioExportProgress,
  type StudioSessionSnapshot,
  type VariationProposal,
} from './types.ts';

export interface StudioSessionWsDeps {
  sessionClient: DotworkSessionClient;
  getState: () => DotworkState;
  studio: StudioRuntime;
  getProject: () => ProjectSummary;
  getHost: () => StageHost | null;
  setHost: (host: StageHost) => void;
  getSurfaceElement: () => HTMLElement | null;
  getBoardElements?: () => ReadonlyMap<string, HTMLElement>;
  findActiveCanvas: () => HTMLCanvasElement | null;
  engineRegistry: RenderEngineRegistry;
  signalBus: SignalBus;
  compiledOutputCache: Map<string, HtmlCssOutput>;
  isDragLocked: () => boolean;
  pushBufferedCommand: (cmd: RendererCommand) => void;
  getLiveCssOverlay: () => LiveCssOverlayController | null;
  getDraggingControls: () => ReadonlySet<string>;
  getPendingEngineSnapshotMap: () => Map<string, unknown>;
  syncSnapshotIntoMachine: (snap: StudioSessionSnapshot) => void;
  notifySessionMutated: (
    snap: StudioSessionSnapshot,
    reason: 'resynthesized' | 'restored' | 'turn',
  ) => void;
  onExportProgress?: (progress: StudioExportProgress) => void;
  onPresenceChange?: (participants: ParticipantPresence[]) => void;
  onRequestAiFix?: (error: EngineAiFixError) => void;
  selectPcPage?: (
    path: string,
    focusTargetId?: string,
    selectNodeId?: string,
    options?: { preserveFollow?: boolean },
  ) => void;
  /** When true, StageHost is displaying a History Mode draft; shield it from live WS patches. */
  isHistoryModeActive?: () => boolean;
  /** When true, StageHost is displaying a read-only preview (Compare or Variations); shield it from live WS patches. */
  isCanvasPreviewActive?: () => boolean;
  /** Active canvas preview owner (`historyReel` | `compare` | `variations` | null). */
  getCanvasPreviewOwner?: () => 'historyReel' | 'compare' | 'variations' | null;
  /** Invoked whenever live workspace updates arrive while a non-history canvas preview is active. */
  onLiveUpdateDuringPreview?: () => void;
  /** Shared monotonic compile/hydrate coordinator (falls back to a local instance in unit tests). */
  payloadHydrator?: CompiledPayloadHydrator;
  /** Invoked whenever live workspace updates arrive while History Mode is active (`Live +N`). */
  onLiveUpdateDuringHistoryMode?: () => void;
  /** Invoked whenever an AI or human creates, updates, or deletes an isolated DAG Take (`ai/*`). */
  onTakesUpdated?: (
    takes: Array<{ refName: string; beatId: string; label?: string; author?: string }>,
    refs: Record<string, string>,
  ) => void;
}

/**
 * Composites active multiplayer doodle ink strokes directly over a captured stage PNG
 * so any vision-capable AI calling `session_observe` or `capture` sees the user's exact
 * hand-drawn arrows, shapes, and annotations in place over the live scene.
 */
async function compositeDoodlesOntoPngAsync(
  pngDataUrl: string,
  strokes: DoodleStroke[],
  transform: { x: number; y: number; z: number },
  stageSize: { width: number; height: number },
): Promise<string> {
  if (
    strokes.length === 0 ||
    typeof document === 'undefined' ||
    typeof Image === 'undefined'
  ) {
    return pngDataUrl;
  }
  return new Promise<string>((resolve) => {
    const img = new Image();
    img.onload = () => {
      try {
        const w = img.naturalWidth || img.width;
        const h = img.naturalHeight || img.height;
        if (w <= 0 || h <= 0) {
          resolve(pngDataUrl);
          return;
        }
        const off = document.createElement('canvas');
        off.width = w;
        off.height = h;
        const ctx = off.getContext('2d');
        if (!ctx) {
          resolve(pngDataUrl);
          return;
        }
        ctx.drawImage(img, 0, 0, w, h);
        const sx = w / Math.max(1, stageSize.width);
        const sy = h / Math.max(1, stageSize.height);
        const strokeScale = (sx + sy) * 0.5;
        ctx.save();
        ctx.lineCap = 'round';
        ctx.lineJoin = 'round';
        ctx.shadowColor = 'rgba(0, 0, 0, 0.28)';
        ctx.shadowBlur = Math.max(2, 3 * strokeScale);
        for (const st of strokes) {
          if (!Array.isArray(st.points) || st.points.length < 2) continue;
          const pts = st.points.map(([wx, wy]) => [
            (wx * transform.z + transform.x) * sx,
            (wy * transform.z + transform.y) * sy,
          ]);
          ctx.beginPath();
          ctx.strokeStyle = st.color || '#6ee7b7';
          ctx.lineWidth = Math.max(2, (st.width || 3) * strokeScale);
          if (st.kind === 'arrow') {
            ctx.setLineDash([8 * strokeScale, 5 * strokeScale]);
          } else {
            ctx.setLineDash([]);
          }
          ctx.moveTo(pts[0]![0]!, pts[0]![1]!);
          for (let i = 1; i < pts.length - 1; i += 1) {
            const mx = (pts[i]![0]! + pts[i + 1]![0]!) / 2;
            const my = (pts[i]![1]! + pts[i + 1]![1]!) / 2;
            ctx.quadraticCurveTo(pts[i]![0]!, pts[i]![1]!, mx, my);
          }
          const last = pts[pts.length - 1]!;
          ctx.lineTo(last[0]!, last[1]!);
          ctx.stroke();
          if (st.kind === 'arrow') {
            const prev = pts[Math.max(0, pts.length - 2)]!;
            const ang = Math.atan2(last[1]! - prev[1]!, last[0]! - prev[0]!);
            const head = 12 * strokeScale;
            ctx.setLineDash([]);
            ctx.fillStyle = st.color || '#6ee7b7';
            ctx.beginPath();
            ctx.moveTo(last[0]!, last[1]!);
            ctx.lineTo(
              last[0]! - head * Math.cos(ang - Math.PI / 6),
              last[1]! - head * Math.sin(ang - Math.PI / 6),
            );
            ctx.lineTo(
              last[0]! - head * Math.cos(ang + Math.PI / 6),
              last[1]! - head * Math.sin(ang + Math.PI / 6),
            );
            ctx.closePath();
            ctx.fill();
          }
        }
        ctx.restore();
        resolve(off.toDataURL('image/png'));
      } catch {
        resolve(pngDataUrl);
      }
    };
    img.onerror = () => resolve(pngDataUrl);
    img.src = pngDataUrl;
  });
}

/**
 * Attaches the bidirectional `dotwork-server` live WebSocket to a Studio session
 * (remote capture plans, live MCP parameter/PC edits, custom engine HMR, and staging variations).
 * Returns a cleanup callback that restores any active variation preview and closes the socket.
 */
export function attachStudioSessionWs(deps: StudioSessionWsDeps): () => void {
  const { sessionClient } = deps;
  const hydrator = deps.payloadHydrator ?? createCompiledPayloadHydrator();
  const stagingProjector = createLosslessStagingProjector();
  let disposed = false;
  let engineReloadGen = 0;

  const captureCurrentPngAsync = async (time?: number): Promise<string | null> => {
    const host = deps.getHost();
    const candidate = deps.findActiveCanvas();
    let png: string | null = null;
    if (typeof host?.captureFrame === 'function') {
      try {
        const captured = await host.captureFrame(
          typeof time === 'number' && Number.isFinite(time)
            ? { format: 'png', time }
            : { format: 'png' },
        );
        if (captured?.dataUrl && captured.dataUrl.startsWith('data:image/png')) {
          png = captured.dataUrl;
        }
      } catch {
        png = null;
      }
    } else if (candidate && candidate.style?.display !== 'none') {
      png = await captureCanvasPngAsync(candidate);
    }
    if (!png) return null;
    const st = deps.getState();
    const strokes = st.session.doodlesDimmed
      ? []
      : filterDoodleStrokesForDoc(st.session.doodleStrokes, st.session.activePcPath);
    if (strokes.length > 0) {
      const stageSize = candidate
        ? {
            width: candidate.clientWidth || st.canvas.size.width,
            height: candidate.clientHeight || st.canvas.size.height,
          }
        : st.canvas.size;
      return compositeDoodlesOntoPngAsync(png, strokes, st.canvas.transform, stageSize);
    }
    return png;
  };

  const restoreBaseline = () => {
    deps.studio.actions.requestVariationPreview({
      projectId: deps.getProject().id,
      patch: null,
      apply: false,
    });
  };

  const applyStagingProjection = (action: StagingProjectionAction) => {
    const projectId = deps.getProject().id;
    if (action.kind === 'noop') return;
    if (action.kind === 'replace') {
      if (action.restoreBaseline) {
        restoreBaseline();
      } else if (action.previewPatch) {
        deps.studio.actions.requestVariationPreview({
          projectId,
          patch: action.previewPatch,
          apply: false,
        });
      }
      deps.studio.contexts.session.in.stagingUpdated({ staging: action.staging });
      return;
    }
    if (action.kind === 'preview') {
      if (action.restoreBaseline) {
        restoreBaseline();
      } else if (action.previewPatch) {
        deps.studio.actions.requestVariationPreview({
          projectId,
          patch: action.previewPatch,
          apply: false,
        });
      }
      deps.studio.contexts.session.in.stagingPreviewChanged({
        previewingId: action.previewingId,
      });
      return;
    }
    if (action.kind === 'apply') {
      if (action.target) {
        deps.studio.actions.requestVariationPreview({
          projectId,
          patch: action.target.patch,
          apply: true,
        });
      } else if (action.restoreBaseline) {
        restoreBaseline();
      }
      deps.studio.contexts.session.in.stagingCleared();
      return;
    }
    if (action.kind === 'clear') {
      restoreBaseline();
      deps.studio.contexts.session.in.stagingCleared();
    }
  };

  const handleCaptureRequest = async ({
    plan,
    reportProgress,
  }: {
    requestId: string;
    plan: CapturePlan;
    reportProgress: (completed: number, total: number) => void;
  }): Promise<CapturedFramePayload[]> => {
    const host = deps.getHost();
    if (!host) throw new Error('Stage host not mounted yet.');
    const st0 = deps.getState();
    const savedSnap = st0.stage.renderBoardsByProject[deps.getProject().id] ?? null;
    const wasPlaying = st0.stage.playing;
    const savedTimeSecs = st0.stage.timelineTimeSeconds ?? 0;
    const savedSceneIdx = st0.stage.playtest?.activeSceneIndex ?? st0.stage.sceneIndex;
    const savedSceneItem = st0.stage.playtest?.scenes?.[savedSceneIdx];
    const savedSceneControlValue = savedSceneItem?.id ?? savedSceneIdx;
    const savedControlValues = new Map<string, number | string | boolean>();
    for (const sec of st0.stage.renderInspectorSections ?? []) {
      for (const ctrl of sec.controls ?? []) {
        const val = 'value' in ctrl ? ctrl.value : undefined;
        if (typeof val === 'number' || typeof val === 'string' || typeof val === 'boolean') {
          savedControlValues.set(ctrl.id, val);
        }
      }
    }
    const savedDrivers = new Map<string, number | boolean>();
    for (const d of st0.stage.playtest?.drivers ?? []) {
      const val = (d as { value?: unknown }).value;
      if (typeof val === 'number' || typeof val === 'boolean') {
        savedDrivers.set(d.id, val);
      }
    }
    const touchedDrivers = new Set<string>();
    const touchedDurableControls = new Set<string>();
    const touchedRoles = new Set<string>();
    let usedPreviewControl = false;
    let mutatedScene = false;
    let mutatedTime = false;
    let mutatedPlaying = false;
    const frames: CapturedFramePayload[] = [];

    try {
      if (plan.previewPatch) {
        const patch = plan.previewPatch;
        if (patch.setScene) mutatedScene = true;
        if (patch.fireCue) {
          mutatedScene = true;
          mutatedTime = true;
        }
        // Prefer transactional `previewControl` for style/entity controls so `clearPreviewControl`
        // restores cleanly even when `hydrateSnapshot` is not implemented on the host!
        const nonPreviewParams: Record<string, unknown> = {};
        if (patch.setParams) {
          for (const [k, v] of Object.entries(patch.setParams)) {
            if (k.startsWith('style.')) {
              if (
                typeof host.authoring?.previewControl === 'function' &&
                host.authoring.previewControl(k, v as number | string | boolean)
              ) {
                usedPreviewControl = true;
              } else {
                nonPreviewParams[k] = v;
                touchedDurableControls.add(k);
              }
            } else if (k.startsWith('entity.')) {
              const parts = k.split('.');
              if (parts.length < 3 || !parts[1] || !parts[2]) {
                throw new Error(
                  `Capture previewPatch entity param "${k}" must target an entity as "entity.<entityId>.<field>".`,
                );
              }
              const targetEntityId = parts[1];
              const fieldCtrl = `entity.${parts.slice(2).join('.')}`;
              if (
                typeof host.authoring?.previewControl === 'function' &&
                host.authoring.previewControl(fieldCtrl, v as number | string | boolean, targetEntityId)
              ) {
                usedPreviewControl = true;
              } else {
                throw new Error(
                  `Host cannot transactionally preview entity param "${k}" on "${targetEntityId}".`,
                );
              }
            } else {
              nonPreviewParams[k] = v;
              touchedDurableControls.add(k);
            }
          }
        }
        const nonPreviewRoles: Record<string, string> = {};
        if (patch.setRoles) {
          for (const [role, hex] of Object.entries(patch.setRoles)) {
            if (
              typeof host.authoring?.previewControl === 'function' &&
              host.authoring.previewControl(`role.${role}`, hex)
            ) {
              usedPreviewControl = true;
            } else {
              nonPreviewRoles[role] = hex;
              touchedRoles.add(role);
            }
          }
        }
        applyPatchToHost(host, {
          ...patch,
          setRoles: Object.keys(nonPreviewRoles).length > 0 ? nonPreviewRoles : undefined,
          setParams: Object.keys(nonPreviewParams).length > 0 ? nonPreviewParams : undefined,
        });
      }

      if (plan.kind === 'single') {
        if (typeof plan.atSecs === 'number' && typeof host.captureFrame === 'function') {
          if (plan.previewPatch) await waitAnimationFrames(2);
          const png = await captureCurrentPngAsync(plan.atSecs);
          if (png) {
            frames.push({
              label: `t=${plan.atSecs.toFixed(2)}s`,
              pngBase64: png,
            });
          }
        } else {
          if (typeof plan.atSecs === 'number') {
            mutatedPlaying = true;
            mutatedTime = true;
            host.send({ kind: 'setPlaying', playing: false });
            host.send({ kind: 'seek', timeSeconds: plan.atSecs });
          }
          await waitAnimationFrames(3);
          const png = await captureCurrentPngAsync();
          if (png) {
            frames.push({
              label: typeof plan.atSecs === 'number' ? `t=${plan.atSecs.toFixed(2)}s` : 'live',
              pngBase64: png,
            });
          }
        }
        reportProgress(1, 1);
      } else if (plan.kind === 'filmstrip') {
        mutatedPlaying = true;
        host.send({ kind: 'setPlaying', playing: false });
        if (plan.fromState && host.authoring?.setControl) {
          mutatedScene = true;
          // @wall-allow: io-handle
          host.authoring.setControl('render.scene', plan.fromState);
          await waitAnimationFrames(2);
        }
        if (plan.toState && host.authoring?.setControl) {
          mutatedScene = true;
          // @wall-allow: io-handle
          host.authoring.setControl('render.scene', plan.toState);
        }
        if (plan.cue) {
          mutatedScene = true;
          host.send({ kind: 'fireCue', cueId: plan.cue });
        }
        const sampleTimes = plan.times.slice(0, 240);
        const total = sampleTimes.length;
        const settle = total > 16 ? 2 : 3;
        for (let i = 0; i < total; i += 1) {
          const t = sampleTimes[i]!;
          mutatedTime = true;
          host.send({ kind: 'seek', timeSeconds: t });
          await waitAnimationFrames(settle);
          const png = await captureCurrentPngAsync();
          if (png) {
            frames.push({ label: `t=${t.toFixed(2)}s`, pngBase64: png });
          }
          reportProgress(i + 1, total);
          if (i % 4 === 3) {
            await yieldToMainThread();
          }
        }
      } else if (plan.kind === 'driverSweep') {
        mutatedPlaying = true;
        host.send({ kind: 'setPlaying', playing: false });
        const samples = plan.samples.slice(0, 8);
        touchedDrivers.add(plan.driver);
        for (let i = 0; i < samples.length; i += 1) {
          const val = samples[i]!;
          host.send({ kind: 'setDriver', driver: plan.driver, value: val });
          await waitAnimationFrames(3);
          const png = await captureCurrentPngAsync();
          if (png) {
            frames.push({ label: `${plan.driver}=${val.toFixed(2)}`, pngBase64: png });
          }
          reportProgress(i + 1, samples.length);
        }
      } else if (plan.kind === 'simulateInput') {
        mutatedTime = true;
        mutatedPlaying = true;
        const steps = (plan.steps ?? []).slice(0, 24);
        const captureEach = plan.captureAfterEach !== false;
        const canvasEl = deps.findActiveCanvas();
        const emitPointer = (
          type: 'pointermove' | 'pointerdown' | 'pointerup',
          nx: number,
          ny: number,
        ) => {
          touchedDrivers.add('pointerX');
          touchedDrivers.add('pointerY');
          host.send({ kind: 'setDriver', driver: 'pointerX', value: nx });
          host.send({ kind: 'setDriver', driver: 'pointerY', value: ny });
          if (type === 'pointerdown' || type === 'pointerup') {
            touchedDrivers.add('pointerDown');
            host.send({
              kind: 'setDriver',
              driver: 'pointerDown',
              value: type === 'pointerdown',
            });
          }
          if (canvasEl && typeof PointerEvent !== 'undefined') {
            const rect = canvasEl.getBoundingClientRect();
            canvasEl.dispatchEvent(
              new PointerEvent(type, {
                bubbles: true,
                clientX: rect.left + nx * rect.width,
                clientY: rect.top + ny * rect.height,
                buttons: type === 'pointerdown' ? 1 : 0,
              }),
            );
          }
        };
        const waitMs = (ms: number) =>
          new Promise<void>((resolve) => setTimeout(resolve, Math.min(2000, Math.max(0, ms))));

        for (let i = 0; i < steps.length; i += 1) {
          const step = steps[i]!;
          let label: string = step.action;
          switch (step.action) {
            case 'pointerMove':
              emitPointer('pointermove', step.x, step.y);
              label = `move(${step.x.toFixed(2)},${step.y.toFixed(2)})`;
              break;
            case 'pointerDown':
              emitPointer('pointerdown', step.x, step.y);
              label = `down(${step.x.toFixed(2)},${step.y.toFixed(2)})`;
              break;
            case 'pointerUp':
              emitPointer('pointerup', step.x, step.y);
              label = `up(${step.x.toFixed(2)},${step.y.toFixed(2)})`;
              break;
            case 'click':
              emitPointer('pointerdown', step.x, step.y);
              await waitAnimationFrames(2);
              emitPointer('pointerup', step.x, step.y);
              label = `click(${step.x.toFixed(2)},${step.y.toFixed(2)})`;
              break;
            case 'drag': {
              const n = Math.max(2, Math.min(16, step.steps ?? 5));
              emitPointer('pointerdown', step.fromX, step.fromY);
              for (let k = 1; k <= n; k += 1) {
                const t = k / n;
                emitPointer(
                  'pointermove',
                  step.fromX + (step.toX - step.fromX) * t,
                  step.fromY + (step.toY - step.fromY) * t,
                );
                await waitAnimationFrames(1);
              }
              emitPointer('pointerup', step.toX, step.toY);
              label = `drag→(${step.toX.toFixed(2)},${step.toY.toFixed(2)})`;
              break;
            }
            case 'keyPress':
              if (typeof window !== 'undefined' && typeof KeyboardEvent !== 'undefined') {
                window.dispatchEvent(new KeyboardEvent('keydown', { key: step.key, bubbles: true }));
                await waitAnimationFrames(2);
                window.dispatchEvent(new KeyboardEvent('keyup', { key: step.key, bubbles: true }));
              }
              label = `key:${step.key}`;
              break;
            case 'setDriver':
              touchedDrivers.add(step.driver);
              host.send({ kind: 'setDriver', driver: step.driver, value: step.value });
              label = `${step.driver}=${step.value.toFixed(2)}`;
              break;
            case 'fireCue':
              mutatedScene = true;
              host.send({ kind: 'fireCue', cueId: step.cueId });
              label = `cue:${step.cueId}`;
              break;
            case 'wait':
              await waitMs(step.ms);
              label = `wait:${step.ms}ms`;
              break;
          }
          if ('holdMs' in step && typeof step.holdMs === 'number' && step.holdMs > 0) {
            await waitMs(step.holdMs);
          }
          await waitAnimationFrames(2);
          if (captureEach || i === steps.length - 1) {
            const png = await captureCurrentPngAsync();
            if (png) frames.push({ label, pngBase64: png });
          }
          reportProgress(i + 1, steps.length);
        }
      }
    } finally {
      if (usedPreviewControl) {
        host.authoring?.clearPreviewControl?.();
      }
      if (plan.previewPatch && savedSnap && host.authoring?.hydrateSnapshot) {
        host.authoring.hydrateSnapshot(savedSnap);
      }
      for (const role of touchedRoles) {
        const cid = `role.${role}`;
        const prevRole = savedControlValues.get(cid);
        // @wall-allow: io-handle
        host.authoring?.setControl?.(cid, typeof prevRole === 'string' ? prevRole : '');
      }
      for (const cid of touchedDurableControls) {
        if (savedControlValues.has(cid)) {
          const prevVal = savedControlValues.get(cid)!;
          if ((cid.includes('.') || cid.includes(':')) && host.authoring?.setControl) {
            // @wall-allow: io-handle
            host.authoring.setControl(cid, prevVal);
          } else {
            // @wall-allow: io-handle
            host.authoring?.setParam?.(cid, prevVal);
          }
        }
      }
      for (const drv of touchedDrivers) {
        const prevVal = savedDrivers.get(drv) ?? (drv === 'pointerDown' ? false : 0);
        host.send({ kind: 'setDriver', driver: drv, value: prevVal });
      }
      if (touchedDrivers.has('pointerX')) {
        const canvasEl = deps.findActiveCanvas();
        if (canvasEl && typeof PointerEvent !== 'undefined') {
          canvasEl.dispatchEvent(new PointerEvent('pointerleave', { bubbles: false }));
        }
      }
      // Restore `seek` BEFORE `render.scene` so paused scene restore settles cleanly on the
      // original scene instead of activating a transition-sampling window!
      if (mutatedTime) {
        host.send({ kind: 'seek', timeSeconds: savedTimeSecs });
      }
      if (mutatedScene && host.authoring?.setControl) {
        // @wall-allow: io-handle
        host.authoring.setControl('render.scene', savedSceneControlValue);
      }
      if (mutatedPlaying) {
        host.send({ kind: 'setPlaying', playing: wasPlaying });
      }
    }

    return frames;
  };

  const disconnect = sessionClient.connectLiveSocket({
    onCaptureRequest: handleCaptureRequest,
    onExportProgress: (prog) => {
      deps.onExportProgress?.(prog);
    },
    onPresenceChanged: (participants, selfId) => {
      const others = participants.filter((p) => {
        if (selfId && p.id === selfId) return false;
        if (p.id === 'human:local' || p.id === 'human:designer') return false;
        if (p.kind === 'agent' && p.activity?.status === 'idle') return false;
        return true;
      });
      deps.studio.contexts.session.in.collaboratorsUpdated({ collaborators: others });
      deps.onPresenceChange?.(others);
    },
    onEvent: (ev) => {
      const payload = ev.payload as Record<string, unknown> | undefined;
      if (!payload) return;

      if (ev.eventType === 'synthesis_progress') {
        const label =
          typeof payload.label === 'string' && payload.label ? payload.label : 'Synthesizing…';
        const detail = typeof payload.detail === 'string' ? payload.detail : '';
        const frac =
          typeof payload.fraction === 'number' && Number.isFinite(payload.fraction)
            ? payload.fraction
            : null;
        deps.studio.contexts.stage.in.synthesisProgress({
          label,
          detail,
          value: frac,
          done: frac !== null && frac >= 1,
        });
        return;
      }

      if (ev.eventType === 'style_synthesized') {
        deps.studio.contexts.stage.in.synthesisProgress({
          label: '',
          detail: '',
          value: null,
          done: true,
        });
        void sessionClient
          .getSnapshot()
          .then((snap) => {
            deps.syncSnapshotIntoMachine(snap);
            deps.notifySessionMutated(snap, 'resynthesized');
          })
          .catch(() => {});
        return;
      }

      if (ev.eventType === 'project_restored') {
        void sessionClient
          .getSnapshot()
          .then((snap) => {
            deps.syncSnapshotIntoMachine(snap);
            deps.notifySessionMutated(snap, 'restored');
          })
          .catch(() => {});
        return;
      }

      if (ev.eventType === 'sources_updated') {
        void sessionClient
          .getSnapshot()
          .then((snap) => deps.syncSnapshotIntoMachine(snap))
          .catch(() => {});
        return;
      }

      if (ev.eventType === 'lock_changed') {
        const path = typeof payload.path === 'string' ? payload.path : '';
        if (path) {
          const owner =
            typeof payload.owner === 'string' && payload.owner.trim().length > 0
              ? payload.owner
              : null;
          deps.studio.contexts.session.in.fieldLockUpdated({
            path,
            owner,
            locked: Boolean(payload.locked),
          });
        }
        return;
      }

      if (ev.eventType === 'takes_updated') {
        const takes = Array.isArray(payload.activeTakes)
          ? (payload.activeTakes as Array<{
              refName: string;
              beatId: string;
              label?: string;
              author?: string;
            }>)
          : [];
        const refs =
          payload.refs && typeof payload.refs === 'object'
            ? (payload.refs as Record<string, string>)
            : {};
        deps.onTakesUpdated?.(takes, refs);
        return;
      }

      if (ev.eventType === 'engine_updated') {
        const relPath = typeof payload.path === 'string' ? payload.path : '';
        const entryPath =
          typeof payload.entryPath === 'string' && payload.entryPath.length > 0
            ? payload.entryPath
            : relPath;
        const rev = typeof payload.rev === 'number' ? payload.rev : Date.now();
        const isScript = /\.(?:ts|tsx|js|mjs)$/.test(entryPath);
        const cleanEp = sessionClient.endpoint.replace(/\/$/, '');
        if (payload.bundleOk !== false && isScript && cleanEp) {
          const reloadGen = ++engineReloadGen;
          const savedSnap = captureEngineSnapshot(deps.getHost());
          const esmUrl = `${cleanEp}/engines-esm/${encodeURI(entryPath)}`;
          void loadCustomEnginePlugin(esmUrl, {
            cacheBust: `${rev}-${reloadGen}`,
            sourceFile: `engines/${entryPath}`,
            onRequestAiFix: deps.onRequestAiFix
              ? (err) => {
                  if (!disposed) deps.onRequestAiFix?.(err);
                }
              : undefined,
          })
            .then((reloadedPlugin) => {
              if (disposed || reloadGen !== engineReloadGen) return;
              deps.engineRegistry.register(reloadedPlugin);
              registerEnginePluginMeta(reloadedPlugin);
              const activeProj = selectActiveProject(deps.getState()) ?? deps.getProject();
              const surfaceEl = deps.getSurfaceElement();
              if (activeProj.targetId === reloadedPlugin.targetId && surfaceEl) {
                deps.getHost()?.dispose();
                const nextHost = deps.engineRegistry.createHost(reloadedPlugin.targetId, {
                  signals: deps.signalBus,
                  onRequestAiFix: deps.onRequestAiFix,
                  moduleId: activeProj.renderModuleId,
                  initialSnapshot: deps.getState().stage.renderBoardsByProject[activeProj.id] ?? null,
                });
                if (nextHost) {
                  deps.setHost(nextHost);
                  nextHost.authoring?.attachSurfaceElement?.('main', surfaceEl);
                  const boardEls = deps.getBoardElements?.();
                  if (boardEls) {
                    for (const [boardId, boardEl] of boardEls.entries()) {
                      nextHost.authoring?.attachSurfaceElement?.(boardId, boardEl);
                    }
                  }
                  nextHost.send({
                    kind: 'setMode',
                    mode: deps.getState().workspace.previewMode ? 'preview' : 'design',
                  });
                  if (savedSnap !== undefined) {
                    restoreEngineSnapshot(nextHost, savedSnap);
                  }
                  const activePc = deps.getState().session.activePcPath ?? activeProj.pcPath;
                  if (activePc) {
                    const reqGen = hydrator.nextGen();
                    void sessionClient
                      .compilePcFile(activePc)
                      .then((compiled) => {
                        if (!disposed && compiled && hydrator.isCurrent(reqGen) && deps.getHost() === nextHost) {
                          hydrator.apply({
                            compiled,
                            pcPath: activePc,
                            projectId: activeProj.id,
                            plugin: reloadedPlugin,
                            host: nextHost,
                            state: deps.getState(),
                            studio: deps.studio,
                            syncHoldTransformRoute: true,
                          });
                        }
                      })
                      .catch(() => {});
                  }
                }
              } else if (savedSnap !== undefined) {
                deps.getPendingEngineSnapshotMap().set(reloadedPlugin.targetId, savedSnap);
              }
              deps.studio.actions.bumpPreviewRevision(true);
            })
            .catch(() => {});
        } else if (payload.schemaUpdated === true) {
          deps.studio.actions.bumpPreviewRevision(true);
        }
        return;
      }

      if (ev.eventType === 'pc_updated') {
        const activeProj = selectActiveProject(deps.getState()) ?? deps.getProject();
        const activeEntryPath = deps.getState().session.activePcPath ?? activeProj.pcPath;
        const projCaps = activeProj.targetId
          ? deps.engineRegistry.get(activeProj.targetId)?.capabilities
          : undefined;
        const isDomSurface = projCaps?.surfaceKind === 'dom' || activeProj.surfaceKind === 'dom';
        const affectsActiveCanvas = !isDomSurface || doesPcUpdateAffectCanvas(payload, activeEntryPath);

        // Off-screen `.pc` edits (neither the active entry nor a transitive dependency of it):
        // invalidate ONLY the changed off-screen cache key and keep the active canvas untouched!
        if (!affectsActiveCanvas) {
          if (payload.streaming !== true) {
            const changedPath = typeof payload.path === 'string' ? payload.path : null;
            if (changedPath) {
              deps.compiledOutputCache.delete(changedPath);
            }
            const isNewPage =
              changedPath !== null &&
              !deps.getState().session.pcPages.some((p) => p.path === changedPath);
            deps.studio.actions.bumpPreviewRevision(isNewPage);
          }
          const liveOverlay = deps.getLiveCssOverlay();
          if (liveOverlay && Array.isArray(payload.liveEnvelopes)) {
            for (const rawEnv of payload.liveEnvelopes) {
              if (rawEnv && typeof rawEnv === 'object') {
                liveOverlay.applyEnvelope(rawEnv as LiveCssEnvelope);
              }
            }
          }
          return;
        }

        if (Array.isArray(payload.diagnostics)) {
          deps.studio.contexts.stage.in.pcDiagnosticsSynced({
            diagnostics: payload.diagnostics as PcDiagnosticItem[],
          });
        }
        if (payload.streaming !== true) {
          if (activeEntryPath) {
            deps.compiledOutputCache.delete(activeEntryPath);
          } else {
            deps.compiledOutputCache.clear();
          }
          const changedPath = typeof payload.path === 'string' ? payload.path : null;
          const isNewPage =
            changedPath !== null &&
            !deps.getState().session.pcPages.some((p) => p.path === changedPath);
          deps.studio.actions.bumpPreviewRevision(isNewPage);
          // Note: `stage.machine` owns deduplicated `getPcInterface` fetches on
          // `sessionRev` / `pcTree` updates — avoid issuing a duplicate HTTP GET here.
        }
        const host = deps.getHost();
        if (deps.isHistoryModeActive?.()) {
          // Shield the active Change Reel draft from live background updates; mark hydrator stale
          // so exiting History or later Compare never restores a pre-History cached payload (`R2-P1-05`).
          hydrator.markLivePatched(activeEntryPath);
          if (payload.streaming !== true) {
            deps.onLiveUpdateDuringHistoryMode?.();
          }
          return;
        }
        if (deps.isCanvasPreviewActive?.()) {
          // Shield active Compare / Variations canvas preview from live background updates;
          // mark live payload dirty so preview exit restores from authoritative live state.
          hydrator.markLivePatched(activeEntryPath);
          deps.onLiveUpdateDuringPreview?.();
          return;
        }
        if (host && isDomSurface) {
          const mountCmd = selectMountedArtifactsCommand(payload);
          if (mountCmd) {
            deps.studio.contexts.stage.in.mountedArtifactsSynced({
              artifacts: mountCmd.artifacts,
              merge: true,
            });
            if (deps.isDragLocked()) {
              deps.pushBufferedCommand(mountCmd);
            } else {
              host.send(mountCmd);
            }
          }
          const cmd = selectHtmlCanvasCommand(payload, activeEntryPath);
          const knownPages = deps.getState().session.pcPages;
          const entryStillExists =
            !activeEntryPath ||
            knownPages.length === 0 ||
            knownPages.some((p) => p.path === activeEntryPath);
          if (cmd) {
            hydrator.invalidate();
            hydrator.markLivePatched(activeEntryPath);
            if (deps.isDragLocked()) {
              deps.pushBufferedCommand(cmd);
            } else {
              host.send(cmd);
            }
          } else if (
            activeEntryPath &&
            entryStillExists &&
            !isHtmlCanvasNoOpUpdate(payload, activeEntryPath)
          ) {
            // Mark cache stale BEFORE async compile so a fast Compare/Variations tap that
            // invalidates `reqGen` before the HTTP response returns MUST recompile on release (`R3-P1-01`).
            hydrator.markLivePatched(activeEntryPath);
            const reqGen = hydrator.nextGen();
            const expectedProjId = activeProj.id;
            const activePlugin = activeProj.targetId
              ? deps.engineRegistry.get(activeProj.targetId)
              : undefined;
            const compilePromise = sessionClient
              .compilePcFile(activeEntryPath, { bypassInFlight: true })
              .then((compiled): boolean => {
                if (disposed || !compiled || deps.getHost() !== host) return false;
                // Post-await preview fence (`R2-P1-02`): if Compare/Variations/History started while
                // this compile was in flight, do NOT paint over the active preview!
                if (deps.isHistoryModeActive?.() || deps.isCanvasPreviewActive?.()) {
                  hydrator.markLivePatched(activeEntryPath);
                  deps.onLiveUpdateDuringPreview?.();
                  return false;
                }
                if (hydrator.isCurrent(reqGen)) {
                  hydrator.apply({
                    compiled,
                    pcPath: activeEntryPath,
                    projectId: expectedProjId,
                    plugin: activePlugin,
                    host,
                    state: deps.getState(),
                    studio: deps.studio,
                  });
                  return true;
                }
                return true;
              })
              .catch(() => false);
            hydrator.trackPending(reqGen, compilePromise);
          }
        } else if (
          activeEntryPath &&
          payload.streaming !== true &&
          (projCaps?.supportsNodeRects ||
            activeProj.engine === 'custom' ||
            Boolean(activeProj.targetId && deps.engineRegistry.get(activeProj.targetId)?.describeCompiledPayload))
        ) {
          hydrator.markLivePatched(activeEntryPath);
          const reqGen = hydrator.nextGen();
          const expectedProjId = activeProj.id;
          const activePlugin = activeProj.targetId
            ? deps.engineRegistry.get(activeProj.targetId)
            : undefined;
          const compilePromise = sessionClient
            .compilePcFile(activeEntryPath, { bypassInFlight: true })
            .then((compiled): boolean => {
              if (!compiled || disposed) return false;
              if (deps.isHistoryModeActive?.() || deps.isCanvasPreviewActive?.()) {
                hydrator.markLivePatched(activeEntryPath);
                deps.onLiveUpdateDuringPreview?.();
                return false;
              }
              if (!hydrator.isCurrent(reqGen)) return true;
              const st = deps.getState();
              hydrator.apply({
                compiled,
                pcPath: activeEntryPath,
                projectId: expectedProjId,
                plugin: activePlugin,
                host: deps.getHost() === host ? host : null,
                state: st,
                studio: deps.studio,
              });
              return true;
            })
            .catch(() => false);
          hydrator.trackPending(reqGen, compilePromise);
        }
        const liveOverlay = deps.getLiveCssOverlay();
        if (liveOverlay && Array.isArray(payload.liveEnvelopes)) {
          for (const rawEnv of payload.liveEnvelopes) {
            if (rawEnv && typeof rawEnv === 'object') {
              liveOverlay.applyEnvelope(rawEnv as LiveCssEnvelope);
            }
          }
        }
        return;
      }

      if (ev.eventType === 'chat_delta') {
        const turnId = typeof payload.turnId === 'string' ? payload.turnId : '';
        const threadId = typeof payload.threadId === 'string' ? payload.threadId : null;
        const text = typeof payload.text === 'string' ? payload.text : '';
        if (turnId && text) {
          deps.studio.actions.receiveChatDelta({
            turnId,
            threadId,
            text,
            streaming: payload.streaming !== false,
          });
        }
        return;
      }

      if (ev.eventType === 'shotgun_started') {
        const runId = typeof payload.runId === 'string' ? payload.runId : '';
        const mode = typeof payload.mode === 'string' ? payload.mode : 'divide_and_conquer';
        if (runId) {
          deps.studio.contexts.session.in.swarmStarted({ runId, mode });
        }
        return;
      }

      if (ev.eventType === 'shotgun_worker_started') {
        const runId = typeof payload.runId === 'string' ? payload.runId : '';
        const workerId = typeof payload.workerId === 'string' ? payload.workerId : '';
        const name = typeof payload.name === 'string' ? payload.name : workerId;
        const model = typeof payload.model === 'string' ? payload.model : null;
        const file = typeof payload.file === 'string' ? payload.file : null;
        const rawFrame = Array.isArray(payload.frame) ? payload.frame : null;
        const frame: [number, number, number, number] | null =
          rawFrame &&
          rawFrame.length === 4 &&
          rawFrame.every((n) => typeof n === 'number' && Number.isFinite(n))
            ? [rawFrame[0] as number, rawFrame[1] as number, rawFrame[2] as number, rawFrame[3] as number]
            : null;
        if (runId && workerId) {
          deps.studio.group.batch(() => {
            deps.studio.contexts.session.in.swarmWorkerUpdated({
              runId,
              worker: { workerId, name, model, status: 'running' },
            });
            if (frame) {
              const id = `${runId}:${workerId}`;
              deps.studio.contexts.session.in.pendingArtboardUpserted({
                id,
                artboard: {
                  id,
                  name,
                  file,
                  frame,
                  agentName: name,
                  model,
                  label: model ? `Generating with ${model}…` : 'Generating…',
                  runId,
                  workerId,
                  phase: 'loading',
                  startedAtMs: Date.now(),
                },
              });
            }
          });
        }
        return;
      }

      if (ev.eventType === 'shotgun_slice_ready') {
        const runId = typeof payload.runId === 'string' ? payload.runId : '';
        const workerId = typeof payload.workerId === 'string' ? payload.workerId : '';
        const name = typeof payload.name === 'string' ? payload.name : workerId;
        const model = typeof payload.model === 'string' ? payload.model : null;
        const elapsedMs = typeof payload.elapsedMs === 'number' ? payload.elapsedMs : undefined;
        if (runId && (workerId || name)) {
          const slotId = `${runId}:${workerId || name}`;
          deps.studio.group.batch(() => {
            deps.studio.contexts.session.in.swarmWorkerUpdated({
              runId,
              worker: {
                workerId: workerId || name,
                name,
                model,
                status: 'committed',
                elapsedMs,
              },
            });
            deps.studio.contexts.session.in.pendingArtboardSettled({ id: slotId });
          });
        }
        return;
      }

      if (ev.eventType === 'shotgun_worker_cancelled') {
        const runId = typeof payload.runId === 'string' ? payload.runId : '';
        const workerId = typeof payload.workerId === 'string' ? payload.workerId : '';
        const name = typeof payload.name === 'string' ? payload.name : workerId;
        if (runId && workerId) {
          deps.studio.group.batch(() => {
            deps.studio.contexts.session.in.swarmWorkerUpdated({
              runId,
              worker: { workerId, name, status: 'cancelled' },
            });
            deps.studio.contexts.session.in.pendingArtboardRemoved({ id: `${runId}:${workerId}` });
          });
        }
        return;
      }

      if (ev.eventType === 'shotgun_worker_failed') {
        const runId = typeof payload.runId === 'string' ? payload.runId : '';
        const workerId = typeof payload.workerId === 'string' ? payload.workerId : '';
        const name = typeof payload.name === 'string' ? payload.name : workerId;
        const model = typeof payload.model === 'string' ? payload.model : null;
        if (runId && workerId) {
          deps.studio.group.batch(() => {
            deps.studio.contexts.session.in.swarmWorkerUpdated({
              runId,
              worker: { workerId, name, model, status: 'failed' },
            });
            deps.studio.contexts.session.in.pendingArtboardRemoved({ id: `${runId}:${workerId}` });
          });
        }
        return;
      }

      if (ev.eventType === 'agent_frame_started') {
        const id = typeof payload.id === 'string' ? payload.id : '';
        const name = typeof payload.name === 'string' ? payload.name : id;
        const file = typeof payload.file === 'string' ? payload.file : null;
        const agentName = typeof payload.agentName === 'string' ? payload.agentName : 'AI Agent';
        const model = typeof payload.model === 'string' ? payload.model : null;
        const label = typeof payload.label === 'string' ? payload.label : null;
        const rawFrame = Array.isArray(payload.frame) ? payload.frame : null;
        const frame: [number, number, number, number] | null =
          rawFrame &&
          rawFrame.length === 4 &&
          rawFrame.every((n) => typeof n === 'number' && Number.isFinite(n))
            ? [rawFrame[0] as number, rawFrame[1] as number, rawFrame[2] as number, rawFrame[3] as number]
            : null;
        if ((id || name) && frame) {
          const slotId = id || name;
          deps.studio.contexts.session.in.pendingArtboardUpserted({
            id: slotId,
            artboard: {
              id: slotId,
              name: name || id,
              file,
              frame,
              agentName,
              model,
              label,
              phase: 'loading',
              startedAtMs: Date.now(),
            },
          });
        }
        return;
      }

      if (ev.eventType === 'agent_frame_settled') {
        const id =
          typeof payload.id === 'string' && payload.id
            ? payload.id
            : typeof payload.name === 'string'
              ? payload.name
              : '';
        if (id) {
          deps.studio.contexts.session.in.pendingArtboardSettled({ id });
        }
        return;
      }

      if (ev.eventType === 'shotgun_completed') {
        const runId = typeof payload.runId === 'string' ? payload.runId : '';
        if (runId) {
          deps.studio.contexts.session.in.swarmFinished({ runId });
        }
        return;
      }

      if (ev.eventType === 'agent_step') {
        const stepNum = typeof payload.step === 'number' ? payload.step : 0;
        const action = typeof payload.action === 'string' ? payload.action : 'step';
        const thought = typeof payload.thought === 'string' ? payload.thought : undefined;
        const ok = payload.ok !== false;
        const badge = formatAgentStepBadge({
          step: stepNum,
          action,
          thought,
          ok,
          result: payload.result,
        });
        deps.studio.contexts.session.in.agentStepReceived({ step: badge });
        return;
      }

      if (
        ev.eventType === 'staging_updated' ||
        ev.eventType === 'staging.updated' ||
        ev.eventType === 'staging.proposed' ||
        ev.eventType === 'staging.previewed' ||
        ev.eventType === 'staging.applied' ||
        ev.eventType === 'staging.discarded'
      ) {
        const action = stagingProjector.project(
          {
            seq: ev.seq,
            rev: ev.rev,
            eventType: ev.eventType,
            payload,
          },
          deps.getState().session.staging,
        );
        applyStagingProjection(action);
        return;
      }

      if (ev.eventType !== 'command_applied') return;
      const cmd = typeof payload.command === 'string' ? payload.command : '';
      const origin = typeof payload.origin === 'string' ? payload.origin : '';
      const p = (payload.params ?? {}) as Record<string, unknown>;
      if (
        origin === 'designer' &&
        cmd !== 'variations.propose' &&
        cmd !== 'variations.preview' &&
        cmd !== 'variations.apply' &&
        cmd !== 'variations.discard'
      ) {
        return;
      }

      // Route staging `variations.*` commands BEFORE the background-live shield so a Variations
      // preview lease NEVER drops its own `variations.preview` projection (`R4-P1-06`).
      if (
        cmd === 'variations.propose' ||
        cmd === 'variations.preview' ||
        cmd === 'variations.apply' ||
        cmd === 'variations.discard'
      ) {
        const previewOwner = deps.getCanvasPreviewOwner?.() ?? null;
        if (
          cmd === 'variations.preview' &&
          (deps.isHistoryModeActive?.() || previewOwner === 'compare')
        ) {
          return;
        }
        const action = stagingProjector.project(
          {
            seq: ev.seq,
            rev: ev.rev,
            eventType: ev.eventType,
            payload,
          },
          deps.getState().session.staging,
        );
        applyStagingProjection(action);
        return;
      }

      const host = deps.getHost();
      if (deps.isHistoryModeActive?.() || deps.isCanvasPreviewActive?.()) {
        if (deps.isHistoryModeActive?.()) {
          deps.onLiveUpdateDuringHistoryMode?.();
        }
        const activePcPath = deps.getState().session.activePcPath ?? deps.getProject().pcPath;
        if (activePcPath) deps.payloadHydrator?.markLivePatched(activePcPath);
        deps.onLiveUpdateDuringPreview?.();
        return;
      }
      const projectId = deps.getProject().id;
      const draggingControls = Array.from(deps.getDraggingControls());
      const wsCallId = `ws:${cmd}:${String(ev.seq ?? '')}`;
      if (cmd === 'params.set') {
        const values = (p.values ?? p) as Record<string, unknown>;
        deps.studio.actions.proposeWsCommandPatch({
          callId: wsCallId,
          projectId,
          proposal: { setParams: values },
          draggingControls,
        });
      } else if (cmd === 'roles.set') {
        const roles = (p.roles ?? p) as Record<string, string>;
        deps.studio.actions.proposeWsCommandPatch({
          callId: wsCallId,
          projectId,
          proposal: { setRoles: roles },
          draggingControls,
        });
      } else if (cmd === 'trigger.select' && typeof p.trigger === 'string') {
        deps.studio.actions.proposeWsCommandPatch({
          callId: wsCallId,
          projectId,
          proposal: { setScene: p.trigger },
          draggingControls,
        });
      } else if (cmd === 'cue.fire' && typeof p.id === 'string') {
        deps.studio.actions.proposeWsCommandPatch({
          callId: wsCallId,
          projectId,
          proposal: { fireCue: p.id },
          draggingControls,
        });
      } else if (cmd === 'stage.focus' && typeof p.targetId === 'string') {
        const focusPath =
          typeof p.activePcPath === 'string' && p.activePcPath.trim()
            ? p.activePcPath.trim().replace(/^\/+/, '').replace(/^pc\//, '')
            : null;
        if (focusPath && focusPath !== deps.getState().session.activePcPath && deps.selectPcPage) {
          deps.selectPcPage(focusPath, p.targetId, undefined, { preserveFollow: true });
        } else {
          deps.studio.actions.focusTarget({
            targetId: p.targetId,
            select: true,
          });
        }
      } else if (cmd === 'undo') {
        host?.authoring?.undo?.();
      } else if (cmd === 'redo') {
        host?.authoring?.redo?.();
      }
    },
  });

  return () => {
    disposed = true;
    engineReloadGen += 1;
    restoreBaseline();
    disconnect();
  };
}
