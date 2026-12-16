import {
  defineSelectionPure,
  type SelectionPickData,
  type SelectionSnapshot,
} from './selection.gen.ts';
import type { EditingScope, NodeRef } from './types.gen.ts';

export interface DesignerCoreSelectionKernel {
  readonly selectEntity: (
    currentIds: ReadonlyArray<string>,
    entityId: string | null,
    additive: boolean,
  ) => ReadonlyArray<string>;
  readonly removeEntity: (
    currentIds: ReadonlyArray<string>,
    entityId: string,
  ) => ReadonlyArray<string>;
}

function applySelectionResult(
  data: SelectionPickData,
  nextIds: ReadonlyArray<string>,
  ref: NodeRef | null,
) {
  data.entityIds = [...nextIds];
  data.entityId = nextIds[0] ?? null;
  data.selectedRef = nextIds.length > 0 ? ref : null;
  if (nextIds.length === 0) {
    data.focusedEntityId = null;
  }
}

function commonPickPassiveHandlers() {
  return {
    entityHovered(
      _st: unknown,
      ev: { readonly entityId: string | null },
      data: SelectionPickData,
    ) {
      data.hoveredEntityId = ev.entityId;
    },
    scopeEntered(
      _st: unknown,
      ev: { readonly scope: EditingScope },
      data: SelectionPickData,
    ) {
      data.scopeStack = [...data.scopeStack, ev.scope];
    },
    scopeExited(_st: unknown, _ev: unknown, data: SelectionPickData) {
      if (data.scopeStack.length > 0) {
        data.scopeStack = data.scopeStack.slice(0, -1);
      }
    },
    scopeReset(_st: unknown, _ev: unknown, data: SelectionPickData) {
      data.scopeStack = [];
    },
    pinSelected(
      _st: unknown,
      ev: { readonly pinId: string | null },
      data: SelectionPickData,
    ) {
      data.pinId = ev.pinId;
    },
  };
}

export const selectionPure = defineSelectionPure<{
  readonly designerCoreKernel: DesignerCoreSelectionKernel;
}>({
  pick: {
    empty: {
      entitySelected(_st, ev, next, data, kernels) {
        const nextIds = kernels.designerCoreKernel.selectEntity(
          data.entityIds,
          ev.entityId,
          ev.additive,
        );
        applySelectionResult(data, nextIds, ev.ref);
        return nextIds.length > 0 ? next.selected() : next.stay();
      },
      marqueeUpdated(_st, ev, next, data) {
        const nextIds = [...new Set(ev.entityIds.filter(Boolean))];
        applySelectionResult(data, nextIds, data.selectedRef);
        return nextIds.length > 0 ? next.selected() : next.stay();
      },
      ...commonPickPassiveHandlers(),
    },
    selected: {
      entitySelected(_st, ev, next, data, kernels) {
        const nextIds = kernels.designerCoreKernel.selectEntity(
          data.entityIds,
          ev.entityId,
          ev.additive,
        );
        applySelectionResult(data, nextIds, ev.ref);
        return nextIds.length > 0 ? next.selected() : next.empty();
      },
      entitySelectionRemoved(_st, ev, next, data, kernels) {
        const nextIds = kernels.designerCoreKernel.removeEntity(data.entityIds, ev.entityId);
        applySelectionResult(data, nextIds, nextIds.length > 0 ? data.selectedRef : null);
        return nextIds.length > 0 ? next.selected() : next.empty();
      },
      selectionCleared(_st, _ev, next, data) {
        applySelectionResult(data, [], null);
        return next.empty();
      },
      marqueeUpdated(_st, ev, next, data) {
        const base = ev.additive ? data.entityIds : [];
        const nextIds = [...new Set([...base, ...ev.entityIds.filter(Boolean)])];
        applySelectionResult(data, nextIds, nextIds.length > 0 ? data.selectedRef : null);
        return nextIds.length > 0 ? next.selected() : next.empty();
      },
      ...commonPickPassiveHandlers(),
    },
    properties: {
      'entityId always equals entityIds[0] or null and matches pick state'(
        _before,
        after: SelectionSnapshot,
      ) {
        const ids = after.pickData.entityIds;
        const primary = after.pickData.entityId;
        if (after.pick.state === 'empty') {
          return ids.length === 0 && primary === null;
        }
        return ids.length > 0 && primary === ids[0];
      },
    },
  },
  marquee: {
    idle: {
      marqueeStarted(_st, _ev, next) {
        return next.dragging();
      },
    },
    dragging: {
      marqueeFinished(_st, _ev, next, data) {
        data.origin = null;
        return next.idle();
      },
      marqueeCancelled(_st, _ev, next, data) {
        data.origin = null;
        return next.idle();
      },
      selectionCleared(_st, _ev, next, data) {
        data.origin = null;
        return next.idle();
      },
    },
    properties: {
      'marqueeCancelled and marqueeFinished always return marquee to idle'(
        _before,
        after: SelectionSnapshot,
        ev,
      ) {
        if (ev.type === 'marqueeCancelled' || ev.type === 'marqueeFinished') {
          return after.marquee.state === 'idle' && after.marqueeData.origin === null;
        }
        return true;
      },
    },
  },
  pinDraft: {
    idle: {
      pinDraftStarted(_st, ev, next, data) {
        data.draft = ev.draftPin;
        return next.drafting();
      },
    },
    drafting: {
      pinDraftStarted(_st, ev, data) {
        data.draft = ev.draftPin;
      },
      pinDraftCancelled(_st, _ev, next, data) {
        data.draft = null;
        return next.idle();
      },
      pinDraftSubmitted(_st, _ev, next, data) {
        data.draft = null;
        return next.idle();
      },
      scopeReset(_st, _ev, next, data) {
        data.draft = null;
        return next.idle();
      },
    },
    properties: {
      'pinDraftCancelled always returns pinDraft to idle and clears draft'(
        _before,
        after: SelectionSnapshot,
        ev,
      ) {
        if (ev.type !== 'pinDraftCancelled') return true;
        return after.pinDraft.state === 'idle' && after.pinDraftData.draft === null;
      },
    },
  },
  views: {
    ui(reads) {
      const p = reads.pick.data;
      return {
        entityId: p.entityId,
        entityIds: p.entityIds,
        selectedRef: p.selectedRef,
        marqueeActive: reads.marquee.state.state === 'dragging',
        scopeDepth: p.scopeStack.length,
        scopeStack: p.scopeStack,
        focusedEntityId: p.focusedEntityId,
        hoveredEntityId: p.hoveredEntityId,
        pinId: p.pinId,
        draftPin: reads.pinDraft.state.state === 'drafting' ? reads.pinDraft.data.draft : null,
      };
    },
  },
});
