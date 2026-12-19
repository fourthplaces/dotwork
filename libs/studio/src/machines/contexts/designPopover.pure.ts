import type { RollMode, VariantItem } from '@dotwork/stage-protocol';
import { defineDesignPopoverPure } from './designPopover.gen.ts';

const LETTERS = Object.freeze(['A', 'B', 'C', 'D', 'E', 'F']);

const ROLL_MODE_OPTIONS = Object.freeze([
  Object.freeze({
    id: 'sweet_only' as RollMode,
    label: 'Sweet',
    titleText: 'Stay strictly inside curated sweet ranges',
  }),
  Object.freeze({
    id: 'explore15' as RollMode,
    label: 'Explore',
    titleText: 'Sweet ranges with 15% bounded exploration',
  }),
  Object.freeze({
    id: 'full_range' as RollMode,
    label: 'Wild',
    titleText: 'Full parameter range',
  }),
]);

function getEphemeral(variants: readonly VariantItem[] | undefined): VariantItem[] {
  return (variants ?? []).filter((v) => v.lifecycle === 'ephemeral');
}

function asRollMode(id: string): RollMode {
  if (id === 'sweet_only' || id === 'explore15' || id === 'full_range') return id;
  return 'explore15';
}

export const designPopoverPure = defineDesignPopoverPure({
  flow: {
    active: {
          synced: (_st, ev, data) => {
            data.kind = ev.kind;
            data.playtest = ev.playtest ?? null;
            data.rollMode = ev.rollMode;
            data.morphAlpha = ev.morphAlpha;
            data.transitionSections = ev.transitionSections;
            data.transitionTitle = ev.transitionTitle ?? null;
          },
          closeClicked: (_st, _ev, next) => next.stay(),
          rollModeClicked: (_st, ev, next, data) => {
            data.emitRollMode = asRollMode(ev.id);
            return next.stay();
          },
          rollClicked: (_st, _ev, next) => next.stay(),
          sweepClicked: (_st, _ev, next, data) => {
            data.emitSweepCount = 4;
            data.emitSweepExplore = (data.rollMode ?? 'explore15') !== 'sweet_only';
            return next.stay();
          },
          candPreviewClicked: (_st, ev, next, data) => {
            const active = data.playtest?.previewCandidateId === ev.id;
            data.emitCandidateId = active ? null : ev.id;
            return next.stay();
          },
          candPickClicked: (_st, ev, next, data) => {
            const cands = getEphemeral(data.playtest?.variants);
            const cand = cands.find((c) => c.id === ev.id);
            if (!cand) return next.stay();
            data.pickingId = cand.id;
            data.selectedParamIds = (cand.patches ?? []).map((p) => p.paramId);
            data.emitCandidateId = cand.id;
            return next.picking();
          },
          candApplyClicked: (_st, ev, next, data) => {
            data.emitApplyId = ev.id;
            data.emitSubset = null;
            return next.stay();
          },
          candSaveClicked: (_st, ev, next, data) => {
            data.emitPromoteId = ev.id;
            return next.stay();
          },
          pickAllClicked: () => {},
          pickNoneClicked: () => {},
          pickParamToggled: () => {},
          pickApplyClicked: (_st, _ev, next) => next.stay(),
          morphInput: (_st, ev, next, data) => {
            const cands = getEphemeral(data.playtest?.variants);
            const first = cands[0];
            const second = cands[1];
            const t = Math.max(0, Math.min(1, Number.parseFloat(ev.value) || 0));
            data.morphAlpha = t;
            data.emitFromId = first?.id ?? '';
            data.emitToId = second?.id ?? '';
            data.emitMorphT = t;
            return next.stay();
          },
          exitPreviewClicked: (_st, _ev, next, data) => {
            data.emitCandidateId = null;
            return next.stay();
          },
          saveCurrentClicked: (_st, _ev, next) => next.stay(),
        },
        picking: {
          synced: (_st, ev, next, data) => {
            data.kind = ev.kind;
            data.playtest = ev.playtest ?? null;
            data.rollMode = ev.rollMode;
            data.morphAlpha = ev.morphAlpha;
            data.transitionSections = ev.transitionSections;
            data.transitionTitle = ev.transitionTitle ?? null;
            const cands = getEphemeral(ev.playtest?.variants);
            if (!data.pickingId || !cands.some((c) => c.id === data.pickingId)) {
              data.pickingId = null;
              data.selectedParamIds = [];
              return next.active();
            }
            return next.picking();
          },
          closeClicked: (_st, _ev, next, data) => {
            data.pickingId = null;
            data.selectedParamIds = [];
            return next.active();
          },
          rollModeClicked: (_st, ev, next, data) => {
            data.emitRollMode = asRollMode(ev.id);
            return next.picking();
          },
          rollClicked: (_st, _ev, next) => next.picking(),
          sweepClicked: (_st, _ev, next, data) => {
            data.pickingId = null;
            data.selectedParamIds = [];
            data.emitSweepCount = 4;
            data.emitSweepExplore = (data.rollMode ?? 'explore15') !== 'sweet_only';
            return next.active();
          },
          candPreviewClicked: (_st, ev, next, data) => {
            const active = data.playtest?.previewCandidateId === ev.id;
            data.emitCandidateId = active ? null : ev.id;
            return next.picking();
          },
          candPickClicked: (_st, ev, next, data) => {
            if (data.pickingId === ev.id) {
              data.pickingId = null;
              data.selectedParamIds = [];
              return next.active();
            }
            const cands = getEphemeral(data.playtest?.variants);
            const cand = cands.find((c) => c.id === ev.id);
            if (!cand) {
              data.pickingId = null;
              data.selectedParamIds = [];
              return next.active();
            }
            data.pickingId = cand.id;
            data.selectedParamIds = (cand.patches ?? []).map((p) => p.paramId);
            data.emitCandidateId = cand.id;
            return next.picking();
          },
          candApplyClicked: (_st, ev, next, data) => {
            data.pickingId = null;
            data.selectedParamIds = [];
            data.emitApplyId = ev.id;
            data.emitSubset = null;
            return next.active();
          },
          candSaveClicked: (_st, ev, next, data) => {
            data.pickingId = null;
            data.selectedParamIds = [];
            data.emitPromoteId = ev.id;
            return next.active();
          },
          pickAllClicked: (_st, _ev, data) => {
            const cands = getEphemeral(data.playtest?.variants);
            const cand = cands.find((c) => c.id === data.pickingId);
            data.selectedParamIds = (cand?.patches ?? []).map((p) => p.paramId);
          },
          pickNoneClicked: (_st, _ev, data) => {
            data.selectedParamIds = [];
          },
          pickParamToggled: (_st, ev, data) => {
            const set = new Set(data.selectedParamIds);
            if (set.has(ev.id)) set.delete(ev.id);
            else set.add(ev.id);
            data.selectedParamIds = [...set];
          },
          pickApplyClicked: (_st, _ev, next, data) => {
            const cands = getEphemeral(data.playtest?.variants);
            const cand = cands.find((c) => c.id === data.pickingId);
            const chosen = (cand?.patches ?? [])
              .map((p) => p.paramId)
              .filter((id) => data.selectedParamIds.includes(id));
            if (!cand || chosen.length === 0) return next.stay();
            data.emitApplyId = cand.id;
            data.emitSubset = chosen;
            data.pickingId = null;
            data.selectedParamIds = [];
            return next.active();
          },
          morphInput: (_st, ev, next, data) => {
            const cands = getEphemeral(data.playtest?.variants);
            const first = cands[0];
            const second = cands[1];
            const t = Math.max(0, Math.min(1, Number.parseFloat(ev.value) || 0));
            data.morphAlpha = t;
            data.emitFromId = first?.id ?? '';
            data.emitToId = second?.id ?? '';
            data.emitMorphT = t;
            return next.picking();
          },
          exitPreviewClicked: (_st, _ev, next, data) => {
            data.pickingId = null;
            data.selectedParamIds = [];
            data.emitCandidateId = null;
            return next.active();
          },
          saveCurrentClicked: (_st, _ev, next) => next.picking(),
    },
  },
  views: {
    ui: (_st, d) => {
      const isTransition = d.kind === 'transition';
      const activeRollMode: RollMode = d.rollMode ?? 'explore15';
      const cands = getEphemeral(d.playtest?.variants);
      const pickingCand = d.pickingId ? cands.find((c) => c.id === d.pickingId) ?? null : null;
      const selectedSet = new Set(d.selectedParamIds);
      const patches = pickingCand?.patches ?? [];
      const chosenCount = patches.filter((p) => selectedSet.has(p.paramId)).length;

      return {
        kindAttr: d.kind,
        ariaLabel: isTransition ? 'Transition settings' : 'Explore variations',
        title: isTransition ? d.transitionTitle || 'Transition' : 'Explore',
        pickTitle: pickingCand ? `Pick from ${pickingCand.label}` : '',
        pickApplyLabel: `Apply (${chosenCount})`,
        morphPctText: `${Math.round(d.morphAlpha * 100)}%`,
        morphValueStr: String(d.morphAlpha),
        isTransition,
        isExplore: !isTransition,
        supportsRoll: Boolean(d.playtest?.supportsRoll),
        hasCandidates: cands.length > 0,
        showEmptyHint: cands.length === 0,
        showPickBox: Boolean(pickingCand && patches.length > 0),
        pickApplyDisabled: chosenCount === 0,
        hasMorphPair: cands.length >= 2,
        hasPreviewing: Boolean(d.playtest?.previewCandidateId),
        supportsSave: Boolean(d.playtest?.supportsSaveVariant),
        transitionSections: isTransition ? d.transitionSections : [],
        rollModes: ROLL_MODE_OPTIONS.map((opt) => ({
          id: opt.id,
          label: opt.label,
          titleText: opt.titleText,
          testId: `roll-mode-${opt.id}`,
          active: activeRollMode === opt.id,
        })),
        candidates: cands.map((cand, idx) => ({
          id: cand.id,
          badge: LETTERS[idx] ?? String(idx + 1),
          takeLabel: cand.exploredOutsideSweet ? 'Take ✦' : `Take ${idx + 1}`,
          titleText: cand.label,
          previewTestId: `candidate-preview-${idx}`,
          pickTestId: `candidate-pick-${idx}`,
          applyTestId: `candidate-apply-${idx}`,
          saveTestId: `candidate-save-${idx}`,
          active: d.playtest?.previewCandidateId === cand.id,
          picking: pickingCand?.id === cand.id,
          hasPatches: Boolean(cand.patches && cand.patches.length > 0),
          canSave: Boolean(d.playtest?.supportsSaveVariant),
        })),
        pickParams: patches.map((patch) => {
          const checked = selectedSet.has(patch.paramId);
          return {
            id: patch.paramId,
            label: patch.label,
            valueText: patch.valueText,
            testId: `candidate-pick-param-${patch.paramId}`,
            checkMark: checked ? '✓' : '',
            checked,
          };
        }),
      };
    },
  },
});
