import type { StageInteractionHost } from '@dotwork/stage-protocol';
import type {
  AuthoringHost,
  InspectorControlValue,
  SurfaceId,
  SurfaceSpawnSource,
} from '../protocol.ts';
import { measureCompiledRects } from '../rectMeasure.ts';
import {
  applyStyleValuesMap,
  cloneJson,
  extractEntitiesForScene,
  type ParticleSurfaceSlot,
} from '../hostHelpers.ts';
import {
  parseStrictHexRgbUnit,
  touchCompiledScene,
  type PreviewHoldPatch,
} from '../mainHostBackplates.ts';
import { createMainHostVariantActions } from '../mainHostVariants.ts';
import {
  MAX_NATIVE_MULTI_BOARDS,
  type MainHostOps,
  type MainHostState,
} from './context.ts';

export function createMainHostAuthoring(state: MainHostState, ops: MainHostOps) {
  function spawnSurfaceInternal(
    requestedId: SurfaceId | undefined,
    source?: SurfaceSpawnSource,
  ) {
    if (!state.book) return;
    ops.clearAllActiveBoardPreviews(true);
    const sceneCount = state.compiled ? state.compiled.count : (state.book.scenes?.length ?? 0);
    const stayNative =
      state.activeEngineMode === 'rust-wasm-gpu' &&
      state.surfaces.size < MAX_NATIVE_MULTI_BOARDS &&
      sceneCount > 0;
    if (!stayNative && (state.activeEngineMode === 'rust-wasm-gpu' || !state.compiled)) {
      const boardLimitOnly =
        state.activeEngineMode === 'rust-wasm-gpu' && state.surfaces.size >= MAX_NATIVE_MULTI_BOARDS;
      ops.fallBackToJs(
        false,
        () => {
          if (!state.compiled || state.activeEngineMode === 'rust-wasm-gpu') return;
          spawnSurfaceInternal(requestedId, source);
        },
        !boardLimitOnly,
      );
      return;
    }
    const finalizeSpawnedSlot = (created: ParticleSurfaceSlot) => {
      ops.switchActiveSurface(created.id, true);
      if (stayNative && state.book) {
        if (!ops.ensureNativeRendererForSlot(created, state.book)) {
          return;
        }
        for (const s of state.surfaces.values()) ops.applyHighlightToSurface(s);
        ops.paintSurface(created);
      }
      ops.emitBoard();
      ops.emitActiveState();
    };
    const ref = state.getActiveSurface();
    const w = ref ? Math.min(480, ref.width) : 440;
    const h = ref ? Math.min(420, ref.height) : 400;
    const pos = state.nextCanvasPosition(w, h);

    if (source?.kind === 'duplicate') {
      const src = state.surfaces.get(source.sourceSurfaceId) ?? ref;
      if (!src) return;
      const dupVariantIds = [...src.activeVariantIds];
      const dupStyle = state.composeStyleForSlot({ ...src, activeVariantIds: dupVariantIds });
      const created = ops.createSurfaceSlot({
        id: requestedId,
        title: `${src.title} Copy`,
        x: pos.x,
        y: pos.y,
        width: src.width,
        height: src.height,
        sceneIndex: src.sceneIndex,
        style: dupStyle,
        activeVariantId: src.activeVariantId,
        activeVariantIds: dupVariantIds,
      });
      finalizeSpawnedSlot(created);
      return;
    }

    if (source?.kind === 'variant') {
      const saved = state.savedVariants.find((v) => v.id === source.variantId);
      if (saved) {
        const variantIds = [saved.id];
        const composed = state.composeStyleForSlot({
          ...(ref ?? {
            id: '',
            title: '',
            x: 0,
            y: 0,
            width: w,
            height: h,
            sceneIndex: saved.sceneIndex,
            style: state.canonicalStyle,
            activeVariantId: saved.id,
            activeVariantIds: variantIds,
            canvas: null,
            painter: null,
            show: null,
          }),
          activeVariantIds: variantIds,
        });
        const created = ops.createSurfaceSlot({
          id: requestedId,
          title: saved.label,
          x: pos.x,
          y: pos.y,
          width: w,
          height: h,
          sceneIndex: saved.sceneIndex,
          style: composed,
          activeVariantId: saved.id,
          activeVariantIds: variantIds,
        });
        finalizeSpawnedSlot(created);
        return;
      }
      const byIdIdx = (state.book.scenes ?? []).findIndex(
        (s) => (s as { id?: string } | undefined)?.id === source.variantId,
      );
      const parsedIdx = Number(source.variantId);
      const byNameIdx = (state.book.scenes ?? []).findIndex((s) => s?.name === source.variantId);
      const targetIdx =
        byIdIdx >= 0
          ? byIdIdx
          : Number.isInteger(parsedIdx) && parsedIdx >= 0 && parsedIdx < sceneCount
            ? parsedIdx
            : byNameIdx >= 0
              ? byNameIdx
              : 0;
      const scTitle = state.book.scenes?.[targetIdx]?.name || `Scene ${targetIdx + 1}`;
      const scKey = state.sceneKeyFor(targetIdx);
      const created = ops.createSurfaceSlot({
        id: requestedId,
        title: scTitle,
        x: pos.x,
        y: pos.y,
        width: w,
        height: h,
        sceneIndex: targetIdx,
        style: cloneJson(state.canonicalStyle),
        activeVariantId: scKey,
        activeVariantIds: [],
      });
      finalizeSpawnedSlot(created);
      return;
    }

    // Default addCanvas: pick next unused scene on multi-scene books, anchored to canonicalStyle
    const usedScenes = new Set([...state.surfaces.values()].map((s) => s.sceneIndex));
    let targetScene = ref?.sceneIndex ?? 0;
    if (sceneCount > 1) {
      for (let i = 0; i < sceneCount; i++) {
        if (!usedScenes.has(i)) {
          targetScene = i;
          break;
        }
      }
    }
    const label =
      sceneCount > 1
        ? state.book.scenes?.[targetScene]?.name || `Scene ${targetScene + 1}`
        : `Canvas ${state.surfaces.size + 1}`;
    const created = ops.createSurfaceSlot({
      id: requestedId,
      title: label,
      x: pos.x,
      y: pos.y,
      width: w,
      height: h,
      sceneIndex: targetScene,
      style: cloneJson(state.canonicalStyle),
      activeVariantId: String(targetScene),
      activeVariantIds: [],
    });
    finalizeSpawnedSlot(created);
  }

  const variantActions = createMainHostVariantActions({
    getBook: () => state.book,
    getActiveSurface: state.getActiveSurface,
    getSurfaces: () => state.surfaces,
    getTick: () => state.tick,
    getRollMode: () => state.rollMode,
    setRollMode: (m) => {
      state.rollMode = m;
    },
    getLockedControls: () => state.lockedControls,
    getCanonicalStyle: () => state.canonicalStyle,
    getSavedVariants: () => state.savedVariants,
    setSavedVariants: (next) => {
      state.savedVariants = next;
    },
    getComboOverrides: () => state.comboOverrides,
    setComboOverrides: (next) => {
      state.comboOverrides = next;
    },
    getCandidates: () => state.candidates,
    setCandidates: (next) => {
      state.candidates = next;
    },
    getPreviewCandidateId: () => state.previewCandidateId,
    setPreviewCandidateId: (id) => {
      state.previewCandidateId = id;
    },
    getEphemeralPreviewBaseline: () => state.ephemeralPreviewBaseline,
    setEphemeralPreviewBaseline: (s) => {
      state.ephemeralPreviewBaseline = s;
    },
    nextRollSeq: () => state.rollSeq++,
    nextSweepSeq: () => state.sweepSeq++,
    nextVariantSeq: () => state.variantSeq++,
    sceneKeyFor: (idx) => state.sceneKeyFor(idx),
    composeStyleForSlot: state.composeStyleForSlot,
    commitSlotStyleEdit: (...args) => ops.commitSlotStyleEdit(...args),
    clearPreview: (...args) => ops.clearPreview(...args),
    applyStyleToSurface: (...args) => ops.applyStyleToSurface(...args),
    paintSurface: (...args) => ops.paintSurface(...args),
    emitBoard: () => ops.emitBoard(),
    emitActiveState: () => ops.emitActiveState(),
  });

  const authoring: AuthoringHost = {
    undo() {
      // Ephemeral Roll/Sweep/style preview cancellation only — durable history lives in `.pc` session undo.
      const slot = state.getActiveSurface();
      if (!slot || state.ephemeralPreviewBaseline === null) return;
      ops.clearPreview(true);
      ops.emitActiveState();
    },
    redo() {
      // No parallel host-side history stack: durable redo lives in `.pc` session history.
    },
    setControl(controlId, value, targetEntityId) {
      if (controlId === 'render.scene') {
        const slot = state.getActiveSurface();
        if (!slot || !state.book) return;
        const scenes = state.book.scenes ?? [];
        const raw = typeof value === 'number' ? value : String(value ?? '');
        let targetIdx = -1;
        if (typeof raw === 'number' && Number.isInteger(raw) && raw >= 0 && raw < scenes.length) {
          targetIdx = raw;
        } else if (typeof raw === 'string' && raw.length > 0) {
          targetIdx = scenes.findIndex((s) => (s as { id?: string })?.id === raw || s?.name === raw);
          if (targetIdx < 0) {
            const parsed = Number(raw);
            if (Number.isInteger(parsed) && parsed >= 0 && parsed < scenes.length) targetIdx = parsed;
          }
        }
        if (targetIdx >= 0) ops.goToSceneOnSlot(slot, targetIdx);
        return;
      }
      if (controlId.startsWith('role.')) {
        const role = controlId.slice('role.'.length);
        if (!role) return;
        const hex = typeof value === 'string' ? value.trim() : '';
        if (hex && !parseStrictHexRgbUnit(hex)) return;
        const prev = state.roleOverrides.get(role);
        if (!hex) {
          state.roleOverrides.delete(role);
        } else {
          state.roleOverrides.set(role, hex);
        }
        if (!ops.syncRoleRemapsToSurfaces()) {
          if (prev === undefined) state.roleOverrides.delete(role);
          else state.roleOverrides.set(role, prev);
          ops.syncRoleRemapsToSurfaces();
          return;
        }
        if (state.activeEngineMode === 'rust-wasm-gpu' && (!state.playing || state.calm)) {
          state.markAllSlotsSnap();
        }
        ops.paintAllSurfaces();
        return;
      }
      if (ops.applyTransitionControl(controlId, value, targetEntityId)) return;
      const slot = state.getActiveSurface();
      if (!slot || !state.book || !controlId.startsWith('style.')) return;
      ops.clearPreview(true);
      const beforeStyle = state.composeStyleForSlot(slot);
      const afterStyle = applyStyleValuesMap(beforeStyle, { [controlId]: value }, state.book, slot.sceneIndex);
      ops.commitSlotStyleEdit(slot, beforeStyle, afterStyle);
    },
    previewControl(controlId, value, targetEntityId) {
      const slot = state.getActiveSurface();
      if (!slot || !state.book) return false;
      const slotNative = state.getSlotNativeRenderer(slot.id);
      if (controlId.startsWith('role.')) {
        const role = controlId.slice('role.'.length);
        if (!role) return false;
        const hex = typeof value === 'string' ? value.trim() : '';
        if (hex && !parseStrictHexRgbUnit(hex)) return false;
        const prev = state.previewRoleOverrides.get(role);
        if (!hex) {
          state.previewRoleOverrides.delete(role);
        } else {
          state.previewRoleOverrides.set(role, hex);
        }
        if (state.activeEngineMode === 'rust-wasm-gpu' && slotNative?.isReady()) {
          if (!hex) {
            slotNative.clearPreviewControl(controlId);
          } else if (!slotNative.previewControl(state.book, slot.sceneIndex, controlId, hex)) {
            if (prev === undefined) state.previewRoleOverrides.delete(role);
            else state.previewRoleOverrides.set(role, prev);
            return false;
          }
          if (!state.playing || state.calm) state.markSlotSnap(slot.id);
          ops.paintSurface(slot);
          return true;
        }
        ops.syncRoleRemapsToSurfaces();
        ops.paintSurface(slot);
        return true;
      }
      if (state.activeEngineMode === 'rust-wasm-gpu' && slotNative?.isReady()) {
        const applied = slotNative.previewControl(
          state.book,
          slot.sceneIndex,
          controlId,
          value,
          targetEntityId ?? undefined,
        );
        if (applied) {
          // Mirror active transactional preview in host state so native -> JS fallback (e.g. a
          // subsequent `role.*` preview) preserves style/entity previews regardless of call order.
          if (controlId.startsWith('style.')) {
            if (!state.ephemeralPreviewBaseline) {
              state.ephemeralPreviewBaseline = state.composeStyleForSlot(slot);
            }
            state.previewStyleControls.set(controlId, value);
            slot.style = applyStyleValuesMap(
              state.ephemeralPreviewBaseline,
              Object.fromEntries(state.previewStyleControls),
              state.book,
              slot.sceneIndex,
            );
          } else if (targetEntityId && typeof value === 'number' && Number.isFinite(value)) {
            const bps = Array.isArray(state.book.backplates) ? state.book.backplates : [];
            if (controlId === 'entity.size' && value > 0 && bps.some((bp) => bp?.id === targetEntityId)) {
              state.previewBackplateSizes.set(targetEntityId, value);
            } else if (
              controlId === 'entity.x' ||
              controlId === 'entity.y' ||
              (controlId === 'entity.size' && value > 0) ||
              controlId === 'entity.depth'
            ) {
              const patch: PreviewHoldPatch = { ...(state.previewHoldTransforms.get(targetEntityId) ?? {}) };
              if (controlId === 'entity.x') patch.x = value;
              else if (controlId === 'entity.y') patch.y = value;
              else if (controlId === 'entity.size') patch.size = value;
              else if (controlId === 'entity.depth') patch.depth = value;
              state.previewHoldTransforms.set(targetEntityId, patch);
            }
          }
          if (!state.playing || state.calm) state.markSlotSnap(slot.id);
          ops.paintSurface(slot);
          ops.emitFreshActiveRects(slot);
          return true;
        }
        return false;
      }
      if (controlId.startsWith('style.')) {
        if (!state.ephemeralPreviewBaseline) {
          state.ephemeralPreviewBaseline = state.composeStyleForSlot(slot);
        }
        state.previewStyleControls.set(controlId, value);
        slot.style = applyStyleValuesMap(
          state.ephemeralPreviewBaseline,
          Object.fromEntries(state.previewStyleControls),
          state.book,
          slot.sceneIndex,
        );
        ops.applyStyleToSurface(slot);
        ops.paintSurface(slot);
        return true;
      }
      if (
        !targetEntityId ||
        typeof value !== 'number' ||
        !Number.isFinite(value) ||
        (controlId !== 'entity.x' &&
          controlId !== 'entity.y' &&
          controlId !== 'entity.size' &&
          controlId !== 'entity.depth')
      ) {
        return false;
      }
      // 1. Book-level Backplate live resize (0ms uniform update, cascades via `parent` chain)
      const bps = Array.isArray(state.book.backplates) ? state.book.backplates : [];
      if (bps.some((bp) => bp?.id === targetEntityId)) {
        if (controlId !== 'entity.size' || value <= 0) return false;
        state.previewBackplateSizes.set(targetEntityId, value);
        ops.applyHighlightToSurface(slot);
        ops.paintSurface(slot);
        return true;
      }
      // 2. Scene hold live transform (0ms holding.frame + descendants + live Thread anchors + picture.touch())
      if (!state.compiled || state.compiled.count <= 0) return false;
      const clampedIdx = Math.max(0, Math.min(slot.sceneIndex, state.compiled.count - 1));
      const patch: PreviewHoldPatch = { ...(state.previewHoldTransforms.get(targetEntityId) ?? {}) };
      if (controlId === 'entity.x') patch.x = value;
      else if (controlId === 'entity.y') patch.y = value;
      else if (controlId === 'entity.size' && value > 0) patch.size = value;
      else if (controlId === 'entity.depth') patch.depth = value;
      else return false;
      state.previewHoldTransforms.set(targetEntityId, patch);
      if (!state.applyPreviewHoldTransformsToCompiled(slot)) return false;

      ops.paintSurface(slot);
      const { entities } = extractEntitiesForScene(state.book, clampedIdx, state.paintingNamed);
      const rects = measureCompiledRects(state.compiled, clampedIdx, entities, slot.width, slot.height);
      state.emit({ kind: 'rectsUpdated', rects });
      return true;
    },
    clearPreviewControl(controlId, targetEntityId) {
      const slot = state.getActiveSurface();
      const hadPreviewRoles = state.previewRoleOverrides.size > 0;
      if (!controlId) {
        state.previewRoleOverrides.clear();
      } else if (controlId.startsWith('role.')) {
        state.previewRoleOverrides.delete(controlId.slice('role.'.length));
      }
      if (hadPreviewRoles) {
        // Always flush JS painters immediately so hidden/fallback painters never retain stale remaps.
        ops.syncRoleRemapsToSurfaces();
      }
      let restoredStyle = false;
      if (!controlId) {
        if (state.ephemeralPreviewBaseline !== null || state.previewStyleControls.size > 0) {
          restoredStyle = true;
          state.previewStyleControls.clear();
          state.ephemeralPreviewBaseline = null;
          state.previewCandidateId = null;
          for (const s of state.surfaces.values()) {
            s.style = state.composeStyleForSlot(s);
            ops.applyStyleToSurface(s);
          }
        }
      } else if (controlId.startsWith('style.')) {
        const hadKey = state.previewStyleControls.delete(controlId);
        if (hadKey || state.ephemeralPreviewBaseline !== null) {
          restoredStyle = true;
          if (state.previewStyleControls.size === 0 && state.previewCandidateId === null) {
            state.ephemeralPreviewBaseline = null;
            for (const s of state.surfaces.values()) {
              s.style = state.composeStyleForSlot(s);
              ops.applyStyleToSurface(s);
            }
          } else if (slot && state.book && state.ephemeralPreviewBaseline) {
            slot.style = applyStyleValuesMap(
              state.ephemeralPreviewBaseline,
              Object.fromEntries(state.previewStyleControls),
              state.book,
              slot.sceneIndex,
            );
            ops.applyStyleToSurface(slot);
          }
        }
      }
      if (targetEntityId) {
        if (!controlId || controlId === 'entity.size') state.previewBackplateSizes.delete(targetEntityId);
        if (!controlId) {
          state.previewHoldTransforms.delete(targetEntityId);
        } else {
          const cur = state.previewHoldTransforms.get(targetEntityId);
          if (cur) {
            if (controlId === 'entity.x') delete cur.x;
            else if (controlId === 'entity.y') delete cur.y;
            else if (controlId === 'entity.size') delete cur.size;
            else if (controlId === 'entity.depth') delete cur.depth;
            if (Object.keys(cur).length === 0) state.previewHoldTransforms.delete(targetEntityId);
          }
        }
      } else {
        state.previewHoldTransforms.clear();
        state.previewBackplateSizes.clear();
      }
      // Always restore compiled frames to baseline first; if partial entity previews remain,
      // re-apply ONLY the remaining fields so cleared axes never stay stale.
      state.restoreBaselineHoldFrames();
      if (state.previewHoldTransforms.size > 0 && slot && state.activeEngineMode !== 'rust-wasm-gpu') {
        state.applyPreviewHoldTransformsToCompiled(slot);
      }
      const slotNative = state.getSlotNativeRenderer(slot?.id);
      if (state.activeEngineMode === 'rust-wasm-gpu' && slotNative?.isReady()) {
        slotNative.clearPreviewControl(controlId ?? undefined, targetEntityId ?? undefined);
        if (slot) {
          if (!state.playing || state.calm) state.markSlotSnap(slot.id);
          ops.paintSurface(slot);
          ops.emitFreshActiveRects(slot);
          if (restoredStyle || hadPreviewRoles) ops.emitActiveState();
        }
        return;
      }
      if (slot) {
        ops.applyHighlightToSurface(slot);
        touchCompiledScene(state.compiled, slot.sceneIndex);
        ops.paintAllSurfaces();
        ops.emitFreshActiveRects(slot);
        if (restoredStyle || hadPreviewRoles) ops.emitActiveState();
      }
    },
    setParam(paramId, value) {
      const cid = paramId.startsWith('style.') ? paramId : `style.${paramId}`;
      authoring.setControl?.(cid, value as InspectorControlValue);
    },
    rollParams(mode, groupId) {
      variantActions.rollParams(mode, groupId);
    },
    toggleParamLock(paramId, locked) {
      const cid = paramId.startsWith('style.') ? paramId : `style.${paramId}`;
      if (locked) state.lockedControls.add(cid);
      else state.lockedControls.delete(cid);
      ops.emitActiveState();
    },
    setLayerState() {},
    setSlotText() {},
    setDemoSample() {},
    setSlotAsset() {},
    readSourceSlot(requestId) {
      state.emit({
        kind: 'exportFailed',
        requestId,
        message: 'Cutout is not applicable to particle scenes.',
      });
    },
    sweepCandidates(count = 4, explore = true, mode) {
      variantActions.sweepCandidates(count, explore, mode);
    },
    previewCandidate(candidateId) {
      variantActions.previewCandidate(candidateId);
    },
    morphCandidates(fromId, toId, t) {
      variantActions.morphCandidates(fromId, toId, t);
    },
    applyCandidate(candidateId, subset) {
      variantActions.applyCandidate(candidateId, subset);
    },
    saveCurrentVariant(label) {
      variantActions.saveCurrentVariant(label);
    },
    promoteCandidate(candidateId, label) {
      variantActions.promoteCandidate(candidateId, label);
    },
    renameVariant(variantId, label) {
      variantActions.renameVariant(variantId, label);
    },
    removeVariant(variantId) {
      variantActions.removeVariant(variantId);
    },
    removeVariantCombo(comboId) {
      variantActions.removeVariantCombo(comboId);
    },
    exportBundle(requestId) {
      state.emit({
        kind: 'exportFailed',
        requestId,
        message: 'Bundle export is available for Render Modules.',
      });
    },
    spawnSurface(surfaceId, source) {
      spawnSurfaceInternal(surfaceId, source);
    },
    addCanvas(presetId) {
      spawnSurfaceInternal(undefined, presetId ? { kind: 'variant', variantId: presetId } : undefined);
    },
    duplicateCanvas(canvasId) {
      spawnSurfaceInternal(undefined, { kind: 'duplicate', sourceSurfaceId: canvasId });
    },
    removeCanvas(canvasId) {
      if (state.surfaces.size <= 1) return;
      const target = state.surfaces.get(canvasId);
      if (!target) return;
      if (state.activeSurfaceId === canvasId) {
        ops.clearAllActiveBoardPreviews(false);
      }
      ops.teardownSlotNativeRenderer(canvasId);
      state.boardContainers.delete(canvasId);
      ops.detachSurfacePainter(target);
      state.surfaces.delete(canvasId);
      state.pendingElements.delete(canvasId);
      if (state.activeSurfaceId === canvasId) {
        state.activeSurfaceId = state.surfaces.keys().next().value ?? '';
      }
      const recoveredNative = ops.tryRecoverNativeBackend();
      for (const s of state.surfaces.values()) ops.applyHighlightToSurface(s);
      ops.paintAllSurfaces();
      if (recoveredNative) {
        const activeSlot = state.getActiveSurface();
        if (activeSlot && state.book) ops.emitFreshActiveRects(activeSlot);
      }
      ops.emitBoard();
      ops.emitActiveState();
    },
    selectCanvas(canvasId) {
      if (!state.surfaces.has(canvasId) || state.activeSurfaceId === canvasId) return;
      ops.switchActiveSurface(canvasId, true);
      for (const s of state.surfaces.values()) ops.applyHighlightToSurface(s);
      ops.paintAllSurfaces();
      const slot = state.getActiveSurface();
      if (slot && state.book) {
        ops.emitFreshActiveRects(slot);
      }
      ops.emitBoard();
      ops.emitActiveState();
    },
    moveCanvas(canvasId, x, y) {
      const target = state.surfaces.get(canvasId);
      if (!target) return;
      target.x = Math.round(x);
      target.y = Math.round(y);
      ops.emitBoard();
    },
    attachSurfaceElement(surfaceId, container) {
      if (surfaceId === 'main') return;
      if (container) {
        state.boardContainers.set(surfaceId, container);
      } else {
        state.boardContainers.delete(surfaceId);
      }
      const slot = state.surfaces.get(surfaceId);
      const slotNative = state.getSlotNativeRenderer(surfaceId);
      if (container && state.activeEngineMode === 'rust-wasm-gpu' && slotNative?.isReady()) {
        slotNative.reparentTo(container);
        state.syncSurfacePixelRendering();
        state.setJsCanvasVisible(false, slot);
        if (slot) ops.paintSurface(slot);
      }
    },
    attachCanvasElement(canvasId, el) {
      const slot =
        state.surfaces.get(canvasId) ??
        (canvasId === 'main' ? state.getActiveSurface() : undefined);
      if (!el) {
        state.pendingElements.delete(canvasId);
        if (slot) ops.detachSurfacePainter(slot);
        return;
      }
      if (!slot) {
        state.pendingElements.set(canvasId, el);
        return;
      }
      if (slot.canvas === el) return;
      ops.detachSurfacePainter(slot);
      slot.canvas = el;
      state.syncSurfacePixelRendering();
      if (state.activeEngineMode === 'rust-wasm-gpu') {
        state.setJsCanvasVisible(false, slot);
        return;
      }
      if (state.compiled) {
        ops.mountCompiledOntoSurface(slot);
        ops.paintSurface(slot);
      }
    },
    getActiveEngineMode() {
      return state.activeEngineMode;
    },
    getNativeGaps() {
      return state.latestNativeGaps;
    },
    pickEntity(xCss: number, yCss: number) {
      const activeNative = state.getActiveNativeRenderer();
      if (state.activeEngineMode === 'rust-wasm-gpu' && activeNative?.isReady()) {
        return activeNative.pickEntity(xCss, yCss, state.dpr);
      }
      return null;
    },
  } as AuthoringHost;

  const interaction: StageInteractionHost = {
    async hitTest(req) {
      return state.geometry.hitTest(req, { filter: (node) => node.role !== 'surface' });
    },
    async hitTestBox(req) {
      return state.geometry.hitTestBox(req, { filter: (node) => node.role !== 'surface' });
    },
    observeSelection(refs, onChange) {
      return state.geometry.observeSelection(refs, onChange);
    },
  };

  return {
    spawnSurfaceInternal,
    authoring,
    interaction,
  };
}
