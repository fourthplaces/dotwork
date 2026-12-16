// Saved-variant, combo-override, Roll, Sweep, and Playtest-candidate authoring actions
// extracted from `mainHost.ts`. Zero back-imports; operates through a narrow typed context.

import {
  exploreControls,
  interpolateControlMaps,
  type BookDocument,
  type RenderStyle,
  type RollMode,
  type SurfaceId,
} from './protocol.ts';
import { inspectSceneSections } from './inspector.ts';
import {
  applyStyleValuesMap,
  cloneJson,
  computeStyleDelta,
  type ParticleEphemeralCandidate,
  type ParticleSavedVariant,
  type ParticleSurfaceSlot,
  type StyleDelta,
} from './hostHelpers.ts';

export interface MainHostVariantContext {
  getBook: () => BookDocument | null;
  getActiveSurface: () => ParticleSurfaceSlot | null;
  getSurfaces: () => ReadonlyMap<SurfaceId, ParticleSurfaceSlot>;
  getTick: () => number;
  getRollMode: () => RollMode;
  setRollMode: (mode: RollMode) => void;
  getLockedControls: () => Set<string>;
  getCanonicalStyle: () => RenderStyle;
  getSavedVariants: () => ParticleSavedVariant[];
  setSavedVariants: (next: ParticleSavedVariant[]) => void;
  getComboOverrides: () => Record<string, StyleDelta>;
  setComboOverrides: (next: Record<string, StyleDelta>) => void;
  getCandidates: () => ParticleEphemeralCandidate[];
  setCandidates: (next: ParticleEphemeralCandidate[]) => void;
  getPreviewCandidateId: () => string | null;
  setPreviewCandidateId: (id: string | null) => void;
  getEphemeralPreviewBaseline: () => RenderStyle | null;
  setEphemeralPreviewBaseline: (style: RenderStyle | null) => void;
  nextRollSeq: () => number;
  nextSweepSeq: () => number;
  nextVariantSeq: () => number;
  sceneKeyFor: (idx: number) => string;
  composeStyleForSlot: (slot: ParticleSurfaceSlot) => RenderStyle;
  commitSlotStyleEdit: (slot: ParticleSurfaceSlot, before: RenderStyle, after: RenderStyle) => void;
  clearPreview: (restoreBaseline: boolean) => void;
  applyStyleToSurface: (slot: ParticleSurfaceSlot) => void;
  paintSurface: (slot: ParticleSurfaceSlot) => number;
  emitBoard: () => void;
  emitActiveState: () => void;
}

export function createMainHostVariantActions(ctx: MainHostVariantContext) {
  return {
    rollParams(mode?: RollMode, groupId?: string | null) {
      const slot = ctx.getActiveSurface();
      const book = ctx.getBook();
      if (!slot || !book) return;
      if (mode) ctx.setRollMode(mode);
      const locked = ctx.getLockedControls();
      const sections = inspectSceneSections(slot.style, locked, (book as { look?: unknown }).look);
      const sample = exploreControls(sections, locked, {
        count: 1,
        mode: ctx.getRollMode(),
        seed: `particle-roll-${ctx.nextRollSeq()}-${ctx.getTick()}`,
        groupId: groupId ?? null,
      })[0];
      if (!sample) return;
      if (!ctx.getEphemeralPreviewBaseline()) {
        ctx.setEphemeralPreviewBaseline(cloneJson(slot.style));
      }
      ctx.setPreviewCandidateId(null);
      slot.style = applyStyleValuesMap(slot.style, sample.values, book, slot.sceneIndex);
      ctx.applyStyleToSurface(slot);
      ctx.paintSurface(slot);
      ctx.emitActiveState();
    },

    sweepCandidates(count = 4, explore = true, mode?: RollMode) {
      const slot = ctx.getActiveSurface();
      const book = ctx.getBook();
      if (!slot || !book) return;
      ctx.clearPreview(true);
      const resolvedMode: RollMode = mode ?? (explore ? ctx.getRollMode() : 'sweet_only');
      if (mode) ctx.setRollMode(mode);
      const locked = ctx.getLockedControls();
      const sections = inspectSceneSections(slot.style, locked, (book as { look?: unknown }).look);
      const sampled = exploreControls(sections, locked, {
        count,
        mode: resolvedMode,
        seed: `particle-sweep-${ctx.nextSweepSeq()}-${ctx.getTick()}`,
        labelPrefix: 'Candidate',
      });
      ctx.setCandidates(
        sampled.map((s) => ({
          id: s.id,
          label: s.label,
          exploredOutsideSweet: s.exploredOutsideSweet,
          values: s.values,
          patches: s.patches,
        })),
      );
      ctx.emitActiveState();
    },

    previewCandidate(candidateId: string | null) {
      const slot = ctx.getActiveSurface();
      const book = ctx.getBook();
      if (!slot || !book) return;
      if (!candidateId) {
        ctx.clearPreview(true);
        ctx.emitActiveState();
        return;
      }
      const cand = ctx.getCandidates().find((c) => c.id === candidateId);
      if (!cand) return;
      let baseline = ctx.getEphemeralPreviewBaseline();
      if (!baseline) {
        baseline = cloneJson(slot.style);
        ctx.setEphemeralPreviewBaseline(baseline);
      }
      ctx.setPreviewCandidateId(cand.id);
      slot.style = applyStyleValuesMap(baseline, cand.values, book, slot.sceneIndex);
      ctx.applyStyleToSurface(slot);
      ctx.paintSurface(slot);
      ctx.emitActiveState();
    },

    morphCandidates(fromId: string, toId: string, t: number) {
      const slot = ctx.getActiveSurface();
      const book = ctx.getBook();
      if (!slot || !book) return;
      const cands = ctx.getCandidates();
      const from = cands.find((c) => c.id === fromId);
      const to = cands.find((c) => c.id === toId);
      if (!from || !to) return;
      let baseline = ctx.getEphemeralPreviewBaseline();
      if (!baseline) {
        baseline = cloneJson(slot.style);
        ctx.setEphemeralPreviewBaseline(baseline);
      }
      ctx.setPreviewCandidateId(to.id);
      const blended = interpolateControlMaps(from.values, to.values, t);
      slot.style = applyStyleValuesMap(baseline, blended, book, slot.sceneIndex);
      ctx.applyStyleToSurface(slot);
      ctx.paintSurface(slot);
    },

    applyCandidate(candidateId: string, subset?: string[]) {
      const slot = ctx.getActiveSurface();
      const book = ctx.getBook();
      if (!slot || !book) return;
      const cand = ctx.getCandidates().find((c) => c.id === candidateId);
      if (!cand) return;
      const beforeStyle = ctx.composeStyleForSlot(slot);
      ctx.clearPreview(false);
      const afterStyle = applyStyleValuesMap(beforeStyle, cand.values, book, slot.sceneIndex, subset);
      ctx.commitSlotStyleEdit(slot, beforeStyle, afterStyle);
    },

    saveCurrentVariant(label?: string) {
      const slot = ctx.getActiveSurface();
      if (!slot) return;
      ctx.clearPreview(false);
      const seq = ctx.nextVariantSeq();
      const id = `take-${seq}`;
      const cleanLabel = label?.trim() || `Variant ${seq}`;
      const delta = computeStyleDelta(ctx.getCanonicalStyle(), slot.style);
      ctx.setSavedVariants([
        ...ctx.getSavedVariants(),
        { id, label: cleanLabel, sceneIndex: slot.sceneIndex, style: cloneJson(slot.style), delta },
      ]);
      slot.activeVariantIds = [id];
      slot.activeVariantId = id;
      slot.style = ctx.composeStyleForSlot(slot);
      slot.title = cleanLabel;
      ctx.applyStyleToSurface(slot);
      ctx.paintSurface(slot);
      ctx.emitBoard();
      ctx.emitActiveState();
    },

    promoteCandidate(candidateId: string, label?: string) {
      const slot = ctx.getActiveSurface();
      const book = ctx.getBook();
      if (!slot || !book) return;
      const cand = ctx.getCandidates().find((c) => c.id === candidateId);
      if (!cand) return;
      const prevBaseline = ctx.getEphemeralPreviewBaseline();
      const base = prevBaseline ? cloneJson(prevBaseline) : cloneJson(slot.style);
      const promotedStyle = applyStyleValuesMap(base, cand.values, book, slot.sceneIndex);
      ctx.clearPreview(false);
      const seq = ctx.nextVariantSeq();
      const id = `take-${seq}`;
      const cleanLabel = label?.trim() || `Variant ${seq}`;
      const delta = computeStyleDelta(ctx.getCanonicalStyle(), promotedStyle);
      ctx.setSavedVariants([
        ...ctx.getSavedVariants(),
        { id, label: cleanLabel, sceneIndex: slot.sceneIndex, style: promotedStyle, delta },
      ]);
      slot.activeVariantIds = [id];
      slot.activeVariantId = id;
      slot.style = ctx.composeStyleForSlot(slot);
      slot.title = cleanLabel;
      ctx.applyStyleToSurface(slot);
      ctx.paintSurface(slot);
      ctx.emitBoard();
      ctx.emitActiveState();
    },

    renameVariant(variantId: string, label: string) {
      const clean = label.trim();
      if (!clean) return;
      const existing = ctx.getSavedVariants();
      const idx = existing.findIndex((v) => v.id === variantId);
      if (idx < 0) return;
      const updated = existing.map((v, i) => (i === idx ? { ...v, label: clean } : v));
      ctx.setSavedVariants(updated);
      for (const s of ctx.getSurfaces().values()) {
        if (s.activeVariantIds.length === 1 && s.activeVariantIds[0] === variantId) {
          s.title = clean;
        } else if (s.activeVariantIds.includes(variantId)) {
          s.title = s.activeVariantIds
            .map((vid) => updated.find((v) => v.id === vid)?.label ?? vid)
            .join(' + ');
        }
      }
      ctx.emitBoard();
      ctx.emitActiveState();
    },

    removeVariant(variantId: string) {
      const slot = ctx.getActiveSurface();
      const existing = ctx.getSavedVariants();
      if (!slot || !existing.some((v) => v.id === variantId)) return;
      ctx.clearPreview(false);
      const remaining = existing.filter((v) => v.id !== variantId);
      ctx.setSavedVariants(remaining);
      const nextCombos: Record<string, StyleDelta> = {};
      for (const [k, v] of Object.entries(ctx.getComboOverrides())) {
        if (!k.split('+').includes(variantId)) nextCombos[k] = v;
      }
      ctx.setComboOverrides(nextCombos);
      const book = ctx.getBook();
      for (const s of ctx.getSurfaces().values()) {
        if (s.activeVariantIds.includes(variantId)) {
          s.activeVariantIds = s.activeVariantIds.filter((id) => id !== variantId);
          s.activeVariantId = s.activeVariantIds[0] ?? ctx.sceneKeyFor(s.sceneIndex);
          s.style = ctx.composeStyleForSlot(s);
          s.title =
            s.activeVariantIds.length > 0
              ? s.activeVariantIds
                  .map((vid) => remaining.find((v) => v.id === vid)?.label ?? vid)
                  .join(' + ')
              : book?.scenes?.[s.sceneIndex]?.name || book?.name || 'Canvas 1';
          ctx.applyStyleToSurface(s);
          ctx.paintSurface(s);
        }
      }
      ctx.emitBoard();
      ctx.emitActiveState();
    },

    removeVariantCombo(comboId: string) {
      const slot = ctx.getActiveSurface();
      const existing = ctx.getComboOverrides();
      if (!slot || !(comboId in existing)) return;
      ctx.clearPreview(false);
      const nextCombos = { ...existing };
      delete nextCombos[comboId];
      ctx.setComboOverrides(nextCombos);
      for (const s of ctx.getSurfaces().values()) {
        s.style = ctx.composeStyleForSlot(s);
        ctx.applyStyleToSurface(s);
        ctx.paintSurface(s);
      }
      ctx.emitActiveState();
    },
  };
}
