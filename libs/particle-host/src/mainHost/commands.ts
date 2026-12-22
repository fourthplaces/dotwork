import {
  DEFAULT_STYLE_KNOBS,
  type BookDocument,
  type InspectorControlValue,
  type RendererCommand,
  type RenderStyle,
} from '../protocol.ts';
import { resolveCueTransition } from '../affordances.ts';
import { cloneJson } from '../hostHelpers.ts';
import {
  captureHostFrame,
  handleCaptureFramesCommand,
  handleCaptureOutputCommand,
  type MainHostCaptureContext,
} from '../mainHostCapture.ts';
import type { MainHostOps, MainHostState } from './context.ts';

export function createMainHostCommands(state: MainHostState, ops: MainHostOps) {
  const captureCtx: MainHostCaptureContext = {
    getBook: () => state.book,
    getCompiled: () => state.compiled,
    getActiveSurface: state.getActiveSurface,
    getActiveNativeRenderer: state.getActiveNativeRenderer,
    getFallbackCanvas: () => state.fallbackCanvas,
    getActiveEngineMode: () => state.activeEngineMode,
    getFallbackInFlight: () => state.fallbackInFlight,
    getTick: () => state.tick,
    getDpr: () => state.dpr,
    isPlaying: () => state.playing,
    isCalm: () => state.calm,
    getNativeStoryboardProgress: () => state.nativeStoryboardProgress,
    getNativeTransitionWindow: () => state.nativeTransitionWindow,
    resolveNativeTransitionBetween: (timeSecs) => ops.resolveNativeTransitionBetween(timeSecs),
    setNativeSnapNextFrame: (snap) => {
      if (snap) state.markSlotSnap(state.activeSurfaceId);
      else state.slotSnapNextFrame.delete(state.activeSurfaceId);
    },
    paintSurface: (slot) => ops.paintSurface(slot),
    emit: state.emit,
  };

  function dispose() {
    if (state.disposed) return;
    state.disposed = true;
    ops.stopNativeTransitionPreview();
    state.nativeTransitionWindow = null;
    state.unsubPortableConfig();
    ops.teardownNativeRenderer();
    state.boardContainers.clear();
    ops.stopLoop();
    ops.disposeStoryboardAmbientShow();
    for (const s of state.surfaces.values()) ops.detachSurfacePainter(s);
    state.surfaces.clear();
    state.pendingElements.clear();
    state.compiled = null;
    state.geometry.dispose();
    state.listeners.clear();
  }

  function send(cmd: RendererCommand) {
    if (state.disposed) return;
    const authoring = ops.getAuthoring();
    switch (cmd.kind) {
      case 'mount':
      case 'resize': {
        state.stageWidth = Math.max(320, Math.round(cmd.width));
        state.stageHeight = Math.max(240, Math.round(cmd.height));
        state.dpr = Math.max(1, Math.min(2, cmd.dpr || 1));
        for (const s of state.surfaces.values()) ops.resizeSurfaceBacking(s);
        ops.paintAllSurfaces();
        const active = state.getActiveSurface();
        if (state.book && active) {
          ops.emitFreshActiveRects(active);
        }
        return;
      }
      case 'mountSurface':
      case 'resizeSurface': {
        const target = state.surfaces.get(cmd.surfaceId);
        if (target) {
          target.width = Math.max(120, Math.round(cmd.viewport.width));
          target.height = Math.max(120, Math.round(cmd.viewport.height));
          state.dpr = Math.max(1, Math.min(2, cmd.viewport.dpr || state.dpr));
          ops.resizeSurfaceBacking(target);
          ops.paintSurface(target);
        }
        return;
      }
      case 'unmountSurface':
        authoring.removeCanvas?.(cmd.surfaceId);
        return;
      case 'setActiveSurface':
        authoring.selectCanvas?.(cmd.surfaceId);
        return;
      case 'setMode': {
        state.viewportMode = cmd.mode;
        state.syncSurfacePixelRendering();
        return;
      }
      case 'setViewport': {
        if (typeof cmd.zoom === 'number' && Number.isFinite(cmd.zoom) && cmd.zoom > 0) {
          state.viewportZoom = cmd.zoom;
          state.syncSurfacePixelRendering();
        }
        return;
      }
      case 'setDocument': {
        state.clearLivePreviewState();
        state.savedVariants = [];
        state.comboOverrides = {};
        state.candidates = [];
        state.previewCandidateId = null;
        state.canonicalStyle = cmd.style
          ? cloneJson(cmd.style as RenderStyle)
          : { look: 'brushed', knobs: { ...DEFAULT_STYLE_KNOBS } };
        const incomingBook = cmd.document as BookDocument;
        for (const s of state.surfaces.values()) {
          s.activeVariantIds = [];
          s.activeVariantId = state.sceneKeyFor(s.sceneIndex, incomingBook);
          s.style = state.composeStyleForSlot(s);
        }
        state.roleOverrides.clear();
        state.nativeTransientBlocked = false;
        state.lastCompileSig = '';
        state.userEditedTransition = false;
        ops.stopNativeTransitionPreview();
        state.nativeTransitionWindow = null;
        state.fallbackQueue = [];
        state.fallbackInFlight = null;
        void ops.compileAndSwap(
          incomingBook,
          cmd.sceneIndex ?? 0,
          cmd.style as RenderStyle | undefined,
        );
        return;
      }
      case 'applyPayload': {
        authoring.clearPreviewControl?.();
        state.clearLivePreviewState();
        state.userEditedTransition = false;
        ops.stopNativeTransitionPreview();
        state.nativeTransitionWindow = null;
        const nextBook = cmd.payload as BookDocument | null | undefined;
        if (nextBook && typeof nextBook === 'object' && Array.isArray(nextBook.scenes)) {
          const curIdx = state.getActiveSurface()?.sceneIndex ?? 0;
          const clampedIdx =
            nextBook.scenes.length > 0 ? Math.min(curIdx, nextBook.scenes.length - 1) : 0;
          void ops.compileAndSwap(nextBook, clampedIdx);
        }
        return;
      }
      case 'setScene':
        if (state.book) void ops.compileAndSwap(state.book, cmd.sceneIndex);
        return;
      case 'setStyle': {
        const slot = state.getActiveSurface();
        if (!slot) return;
        ops.clearPreview(false);
        state.canonicalStyle = cloneJson(cmd.style as RenderStyle);
        for (const s of state.surfaces.values()) {
          s.style = state.composeStyleForSlot(s);
          ops.applyStyleToSurface(s);
          ops.paintSurface(s);
        }
        ops.emitActiveState();
        return;
      }
      case 'setHighlight':
        state.highlightIds = cmd.entityIds && cmd.entityIds.length > 0 ? [...cmd.entityIds] : null;
        state.highlightMode = cmd.mode ?? 'dim';
        for (const s of state.surfaces.values()) ops.applyHighlightToSurface(s);
        ops.paintAllSurfaces();
        return;
      case 'setPlaying':
        state.playing = cmd.playing;
        if (state.playing) {
          ops.stopNativeTransitionPreview();
          state.nativeTransitionWindow = null;
          state.nativeStoryboardProgress = null;
          ops.exitStoryboardMode(false);
        }
        if (state.playing && !state.calm && !state.storyboardActive) {
          state.lastFrameMs = 0;
          ops.scheduleFrame();
        } else {
          ops.stopLoop();
          ops.flushDurableLiveRects();
        }
        return;
      case 'seek':
        ops.stopNativeTransitionPreview();
        if (state.storyboardActive) {
          state.storyboardAmbientTick = Math.max(0, Math.round(cmd.timeSeconds * 60));
        } else {
          state.tick = Math.max(0, Math.round(cmd.timeSeconds * 60));
          if (state.nativeTransitionWindow && (!state.playing || state.calm)) {
            state.nativeTransitionWindow.sampling = true;
          }
        }
        ops.paintAllSurfaces();
        ops.flushDurableLiveRects();
        return;
      case 'goToScene': {
        ops.exitStoryboardMode(false);
        const slot = state.getActiveSurface();
        if (!slot) return;
        const builtInCount = state.book?.scenes?.length ?? 0;
        if (cmd.sceneIndex >= builtInCount) {
          const saved = state.savedVariants[cmd.sceneIndex - builtInCount];
          if (saved) {
            slot.title = saved.label;
            ops.goToSceneOnSlot(
              slot,
              saved.sceneIndex,
              cmd.durationSecs,
              saved.id,
              cmd.manner,
              [saved.id],
            );
          }
          return;
        }
        ops.goToSceneOnSlot(slot, cmd.sceneIndex, cmd.durationSecs, null, cmd.manner, []);
        return;
      }
      case 'setVariants': {
        const slot = cmd.surfaceId
          ? (state.surfaces.get(cmd.surfaceId) ?? state.getActiveSurface())
          : state.getActiveSurface();
        if (!slot) return;
        // Target-scoped component variant preview (e.g. Component Workshop):
        // smoothly morph the targeted entity between its compiled forms without touching canvas title/savedVariants.
        if (cmd.targetId) {
          const entities = (state.book?.entities ?? {}) as Record<string, Record<string, unknown>>;
          const targetEnt = entities[cmd.targetId];
          if (state.book && targetEnt) {
            const forms = (targetEnt.forms ?? {}) as Record<string, unknown>;
            const activeNames = Object.entries(cmd.variants)
              .filter(([, on]) => Boolean(on))
              .map(([name]) => name);
            const matchedForm = activeNames.find((n) => n in forms);
            const targetForm = matchedForm ?? ('main' in forms ? 'main' : Object.keys(forms)[0]);
            if (targetForm) {
              const resolved = resolveCueTransition(state.book, slot.sceneIndex, {
                holds: { [cmd.targetId]: { as: targetForm } },
              });
              if (resolved?.statePatch) {
                ops.applyStatePatchOnSlot(
                  slot,
                  resolved.statePatch,
                  resolved.manner,
                  resolved.durationSecs,
                );
              }
            }
          }
          return;
        }
        ops.clearPreview(false);
        const nextActive = state.savedVariants
          .filter((sv) => cmd.variants[sv.id] === true)
          .map((sv) => sv.id);
        slot.activeVariantIds = nextActive;
        slot.activeVariantId = nextActive[0] ?? state.sceneKeyFor(slot.sceneIndex);
        slot.style = state.composeStyleForSlot(slot);
        slot.title =
          nextActive.length > 0
            ? nextActive
                .map((vid) => state.savedVariants.find((v) => v.id === vid)?.label ?? vid)
                .join(' + ')
            : state.book?.scenes?.[slot.sceneIndex]?.name || state.book?.name || 'Canvas 1';
        ops.applyStyleToSurface(slot);
        ops.paintSurface(slot);
        ops.emitBoard();
        ops.emitActiveState();
        return;
      }
      case 'goToVariant': {
        const slot = cmd.surfaceId
          ? (state.surfaces.get(cmd.surfaceId) ?? state.getActiveSurface())
          : state.getActiveSurface();
        if (!slot) return;
        const switchedBoard = slot.id !== state.activeSurfaceId;
        ops.switchActiveSurface(slot.id, true);
        if (switchedBoard) {
          for (const s of state.surfaces.values()) ops.applyHighlightToSurface(s);
          ops.paintAllSurfaces();
        }
        const saved = state.savedVariants.find((v) => v.id === cmd.variantId);
        if (saved) {
          ops.clearPreview(false);
          slot.title = saved.label;
          ops.goToSceneOnSlot(slot, saved.sceneIndex, cmd.durationSecs, saved.id, undefined, [
            saved.id,
          ]);
          return;
        }
        const cand = state.candidates.find((c) => c.id === cmd.variantId);
        if (cand) {
          authoring.previewCandidate?.(cand.id);
          return;
        }
        const byId = (state.book?.scenes ?? []).findIndex(
          (s) => (s as { id?: string } | undefined)?.id === cmd.variantId,
        );
        const parsed = Number(cmd.variantId);
        const byName = (state.book?.scenes ?? []).findIndex((s) => s?.name === cmd.variantId);
        const targetIdx =
          byId >= 0
            ? byId
            : Number.isInteger(parsed) && parsed >= 0 && state.compiled && parsed < state.compiled.count
              ? parsed
              : byName >= 0
                ? byName
                : -1;
        if (targetIdx >= 0) {
          ops.goToSceneOnSlot(slot, targetIdx, cmd.durationSecs);
        }
        return;
      }
      case 'applyControl': {
        const c = cmd.control;
        switch (c.kind) {
          case 'role': {
            authoring.setControl?.(`role.${c.role}`, c.colour);
            return;
          }
          case 'param': {
            if (
              (c.id === 'speed' || c.id === 'tempo') &&
              typeof c.value === 'number' &&
              Number.isFinite(c.value)
            ) {
              state.playbackSpeed = Math.max(0.1, Math.min(3.0, c.value));
              return;
            }
            const slot = state.getActiveSurface();
            if (
              slot &&
              c.id in slot.style.knobs &&
              typeof c.value === 'number' &&
              Number.isFinite(c.value)
            ) {
              ops.clearPreview(true);
              const beforeStyle = state.composeStyleForSlot(slot);
              const afterStyle: RenderStyle = {
                ...beforeStyle,
                knobs: { ...beforeStyle.knobs, [c.id]: c.value },
              };
              ops.commitSlotStyleEdit(slot, beforeStyle, afterStyle);
              return;
            }
            const cid = c.id.startsWith('style.') ? c.id : `style.${c.id}`;
            authoring.setControl?.(cid, c.value as InspectorControlValue);
            return;
          }
          case 'scene': {
            ops.exitStoryboardMode(true);
            const slot = state.getActiveSurface();
            if (!slot || !state.book?.scenes) return;
            const idx = state.book.scenes.findIndex(
              (s) => s?.name === c.id || (s as { id?: string } | undefined)?.id === c.id,
            );
            if (idx >= 0) {
              ops.goToSceneOnSlot(slot, idx, c.request?.durationSecs);
            }
            return;
          }
          case 'cue':
            send({ kind: 'fireCue', cueId: c.id });
            return;
          case 'driver':
            send({ kind: 'setDriver', driver: c.id, value: c.value });
            return;
          case 'playing':
            send({ kind: 'setPlaying', playing: c.playing });
            return;
          case 'calm':
            send({ kind: 'setCalm', calm: c.calm });
            return;
          case 'surface':
            send({
              kind: 'resize',
              width: c.surface.width,
              height: c.surface.height,
              dpr: c.surface.backingScale ?? 1,
            });
            return;
          default:
            return;
        }
      }
      case 'setControl':
        authoring.setControl?.(cmd.controlId, cmd.value);
        return;
      case 'fireCue': {
        const slot = state.getActiveSurface();
        const resolved = slot ? resolveCueTransition(state.book, slot.sceneIndex, cmd.cueId) : null;
        if (slot && resolved) {
          if (resolved.look) {
            state.cueLookOverrides = { ...(state.cueLookOverrides ?? {}), ...resolved.look };
            ops.applyStyleToSurface(slot);
          }
          if (resolved.statePatch) {
            ops.applyStatePatchOnSlot(slot, resolved.statePatch, resolved.manner, resolved.durationSecs);
          } else if (typeof resolved.sceneIndex === 'number') {
            ops.goToSceneOnSlot(slot, resolved.sceneIndex, resolved.durationSecs, null, resolved.manner);
          } else {
            ops.paintAllSurfaces();
          }
        } else {
          state.tick += 8;
          ops.paintAllSurfaces();
        }
        state.emit({ kind: 'cueFired', cueId: cmd.cueId, source: 'manual' });
        return;
      }
      case 'setDriver': {
        const numVal =
          typeof cmd.value === 'boolean'
            ? cmd.value
              ? 1
              : 0
            : typeof cmd.value === 'number' && Number.isFinite(cmd.value)
              ? cmd.value
              : null;
        if (numVal === null) return;
        const prev = state.driverValues[cmd.driver] ?? 0;
        state.driverValues = { ...state.driverValues, [cmd.driver]: numVal };
        if (cmd.driver === 'storyboard') {
          ops.stopNativeTransitionPreview();
          state.nativeTransitionWindow = null;
          ops.scrubStoryboardProgress(numVal);
          if ((prev < 0.5 && numVal >= 0.5) || (prev >= 0.5 && numVal < 0.5)) {
            state.emit({ kind: 'cueFired', cueId: 'midpoint', source: 'crossing' });
          }
          return;
        }
        ops.syncDriverEvaluations(true);
        ops.paintAllSurfaces();
        if (cmd.driver === 'scroll' && ((prev < 0.5 && numVal >= 0.5) || (prev >= 0.5 && numVal < 0.5))) {
          state.emit({ kind: 'cueFired', cueId: 'midpoint', source: 'crossing' });
        }
        ops.emitActiveState();
        return;
      }
      case 'setStyleOverrides': {
        state.hostLookOverrides = cmd.overrides ? { ...cmd.overrides } : null;
        for (const s of state.surfaces.values()) {
          ops.applyStyleToSurface(s);
        }
        ops.paintAllSurfaces();
        ops.emitActiveState();
        return;
      }
      case 'setCalm':
        state.calm = Boolean(cmd.calm);
        if (state.calm) {
          ops.stopLoop();
          ops.flushDurableLiveRects();
        } else if (state.playing) {
          state.lastFrameMs = 0;
          ops.scheduleFrame();
        }
        ops.emitActiveState();
        return;
      case 'resetSim': {
        const hadPreviewRoles = state.previewRoleOverrides.size > 0;
        state.clearLivePreviewState();
        if (hadPreviewRoles) {
          ops.syncRoleRemapsToSurfaces();
        }
        ops.stopNativeTransitionPreview();
        state.nativeTransitionWindow = null;
        state.storyboardActive = false;
        state.storyboardScrubTick = 0;
        state.storyboardBookRef = null;
        state.storyboardTotalTicks = 0;
        state.storyboardAmbientTick = 0;
        state.nativeStoryboardProgress = null;
        ops.disposeStoryboardAmbientShow();
        state.tick = 0;
        state.driverValues = { scroll: 0 };
        state.cueLookOverrides = null;
        state.behaviorBridge.reset();
        ops.syncDriverEvaluations(false);
        if (state.activeEngineMode === 'rust-wasm-gpu' && state.nativeRenderers.size > 0 && state.book) {
          for (const s of state.surfaces.values()) {
            const r = state.getSlotNativeRenderer(s.id);
            if (r) {
              const ok = r.loadBook(state.book, s.sceneIndex);
              if (!ok || state.activeEngineMode !== 'rust-wasm-gpu') {
                return;
              }
            }
          }
          state.markAllSlotsSnap();
          ops.syncNativeLookAndHighlight();
          ops.paintAllSurfaces();
          const activeSlot = state.getActiveSurface();
          if (activeSlot) ops.emitFreshActiveRects(activeSlot);
          ops.emitActiveState();
          if (state.playing && !state.calm) {
            state.lastFrameMs = 0;
            ops.scheduleFrame();
          }
          return;
        }
        if (!state.compiled) return;
        for (const s of state.surfaces.values()) {
          if (s.canvas) ops.mountCompiledOntoSurface(s);
        }
        ops.paintAllSurfaces();
        ops.emitActiveState();
        if (state.playing && !state.calm) {
          state.lastFrameMs = 0;
          ops.scheduleFrame();
        }
        return;
      }
      case 'captureOutput':
        handleCaptureOutputCommand(captureCtx, cmd);
        return;
      case 'captureFrames':
        handleCaptureFramesCommand(captureCtx, cmd);
        return;
      case 'dispose':
        dispose();
        return;
    }
  }

  const captureFrame = (opts?: {
    width?: number;
    height?: number;
    format?: 'png' | 'webp' | 'svg';
    time?: number;
  }) => captureHostFrame(captureCtx, opts);

  return {
    send,
    captureFrame,
    dispose,
  };
}
