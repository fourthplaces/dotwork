import {
  defineSelectionPure,
  type SelectionPickData,
  type SelectionSnapshot,
} from './selection.gen.ts';
import type {
  CoreMarqueeHit,
  CoreSelectionContext,
  DraftPin,
  EditingScope,
  MarqueeOriginSnapshot,
  NodeRef,
  PcEvaluatedValue,
} from './types.gen.ts';

export interface SelectionCoreSnapshot {
  readonly entityId: string | null;
  readonly entityIds: ReadonlyArray<string>;
  readonly selectedRef: NodeRef | null;
  readonly marqueeOrigin: MarqueeOriginSnapshot | null;
  readonly scopeStack: ReadonlyArray<EditingScope>;
  readonly focusedEntityId: string | null;
  readonly hoveredEntityId: string | null;
  readonly pinId: string | null;
  readonly draftPin: DraftPin | null;
}

export interface DesignerCoreSelectionKernel {
  readonly transition: (
    prev: SelectionCoreSnapshot,
    coreEvent: Readonly<Record<string, unknown>>,
    ctx?: CoreSelectionContext,
  ) => { readonly changed: boolean; readonly state: SelectionCoreSnapshot };
  readonly reconcile: <T>(prev: T, next: T) => T;
}

function snapshotPick(data: SelectionPickData): SelectionCoreSnapshot {
  return {
    entityId: data.entityId,
    entityIds: data.entityIds,
    selectedRef: data.selectedRef,
    marqueeOrigin: data.marqueeOrigin,
    scopeStack: data.scopeStack,
    focusedEntityId: data.focusedEntityId,
    hoveredEntityId: data.hoveredEntityId,
    pinId: data.pinId,
    draftPin: data.draftPin,
  };
}

function sameStringArray(a: ReadonlyArray<string>, b: ReadonlyArray<string>): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

function applyCoreState(
  data: SelectionPickData,
  nextState: SelectionCoreSnapshot,
  reconcile: <T>(prev: T, next: T) => T,
): void {
  const nextIds = [...nextState.entityIds];
  if (!sameStringArray(data.entityIds, nextIds)) data.entityIds = nextIds;
  const primary = nextIds[0] ?? null;
  if (data.entityId !== primary) data.entityId = primary;
  data.selectedRef = reconcile(data.selectedRef, nextState.selectedRef);
  data.marqueeOrigin = reconcile(data.marqueeOrigin, nextState.marqueeOrigin);
  data.scopeStack = reconcile(data.scopeStack, [...nextState.scopeStack]);
  if (data.focusedEntityId !== nextState.focusedEntityId) {
    data.focusedEntityId = nextState.focusedEntityId;
  }
  if (data.hoveredEntityId !== nextState.hoveredEntityId) {
    data.hoveredEntityId = nextState.hoveredEntityId;
  }
  if (data.pinId !== nextState.pinId) data.pinId = nextState.pinId;
  data.draftPin = reconcile(data.draftPin, nextState.draftPin);
}

function runCore(
  data: SelectionPickData,
  kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
  coreEvent: Readonly<Record<string, unknown>>,
  ctx?: CoreSelectionContext | null,
): boolean {
  const prev = snapshotPick(data);
  const res = kernels.designerCoreKernel.transition(prev, coreEvent, ctx ?? undefined);
  if (res.changed) {
    applyCoreState(data, res.state, kernels.designerCoreKernel.reconcile);
  }
  return data.entityIds.length > 0;
}

function buildPickHandlers<TEmptyRet>(
  toEmpty: (next: { readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet }) => TEmptyRet,
) {
  function pickResult<TSelRet>(
    hasSelection: boolean,
    next: {
      readonly selected: () => TSelRet;
      readonly empty?: () => TEmptyRet;
      readonly stay?: () => TEmptyRet;
    },
  ): TSelRet | TEmptyRet {
    return hasSelection ? next.selected() : toEmpty(next);
  }
  return {
    entitySelected<TSelRet>(
      _st: unknown,
      ev: {
        readonly entityId: string | null;
        readonly ref: NodeRef | null;
        readonly mode: 'replace' | 'toggle';
        readonly ctx: CoreSelectionContext | null;
      },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(
        data,
        kernels,
        { type: 'entitySelected', entityId: ev.entityId, ref: ev.ref, mode: ev.mode },
        ev.ctx,
      );
      return pickResult(has, next);
    },
    entitySelectionRemoved<TSelRet>(
      _st: unknown,
      ev: { readonly entityId: string; readonly ctx: CoreSelectionContext | null },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(
        data,
        kernels,
        { type: 'entitySelectionRemoved', entityId: ev.entityId },
        ev.ctx,
      );
      return pickResult(has, next);
    },
    entityDeleted<TSelRet>(
      _st: unknown,
      ev: { readonly entityId: string; readonly ctx: CoreSelectionContext | null },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(data, kernels, { type: 'entityDeleted', entityId: ev.entityId }, ev.ctx);
      return pickResult(has, next);
    },
    canvasSelected<TSelRet>(
      _st: unknown,
      _ev: unknown,
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(data, kernels, { type: 'canvasSelected' });
      return pickResult(has, next);
    },
    selectionReset(
      _st: unknown,
      _ev: unknown,
      next: { readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      runCore(data, kernels, { type: 'resetAll' });
      data.entityIds = [];
      data.entityId = null;
      return toEmpty(next);
    },
    activePathReset(
      _st: unknown,
      _ev: unknown,
      next: { readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      runCore(data, kernels, { type: 'resetActivePath' });
      data.entityIds = [];
      data.entityId = null;
      return toEmpty(next);
    },
    entityHovered(
      _st: unknown,
      ev: { readonly entityId: string | null },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      runCore(data, kernels, { type: 'entityHovered', entityId: ev.entityId });
    },
    scopePushed<TSelRet>(
      _st: unknown,
      ev: {
        readonly scope: EditingScope;
        readonly inspectedMountArgs: Record<string, PcEvaluatedValue> | null;
      },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(
        data,
        kernels,
        { type: 'scopePushed', scope: ev.scope },
        ev.inspectedMountArgs ? { inspectedMountArgs: ev.inspectedMountArgs } : undefined,
      );
      return pickResult(has, next);
    },
    componentScopeEntered<TSelRet>(
      _st: unknown,
      ev: { readonly root: EditingScope | null; readonly scope: EditingScope },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(data, kernels, {
        type: 'componentScopeEntered',
        root: ev.root,
        scope: ev.scope,
      });
      return pickResult(has, next);
    },
    componentScopeViewModeChanged(
      _st: unknown,
      ev: { readonly viewMode: 'context' | 'isolated' },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      runCore(data, kernels, { type: 'componentScopeViewModeChanged', viewMode: ev.viewMode });
    },
    componentVariantToggled(
      _st: unknown,
      ev: {
        readonly name: string;
        readonly exclusiveGroupStates: ReadonlyArray<string> | null;
        readonly stack: boolean;
      },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      runCore(data, kernels, {
        type: 'componentVariantToggled',
        name: ev.name,
        exclusiveGroupStates: ev.exclusiveGroupStates ?? undefined,
        stack: ev.stack,
      });
    },
    componentVariantsReset(
      _st: unknown,
      _ev: unknown,
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      runCore(data, kernels, { type: 'componentVariantsReset' });
    },
    scopePopped<TSelRet>(
      _st: unknown,
      _ev: unknown,
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(data, kernels, { type: 'scopePopped' });
      return pickResult(has, next);
    },
    scopeReset<TSelRet>(
      _st: unknown,
      ev: { readonly root: EditingScope | null },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(data, kernels, { type: 'scopeReset', root: ev.root });
      return pickResult(has, next);
    },
    scopeRemapped<TSelRet>(
      _st: unknown,
      ev: { readonly idRemap: Record<string, string>; readonly validVirtIds: ReadonlyArray<string> | null },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(data, kernels, {
        type: 'scopeRemapped',
        idRemap: ev.idRemap,
        validVirtIds: ev.validVirtIds,
      });
      return pickResult(has, next);
    },
    entityFocusToggled<TSelRet>(
      _st: unknown,
      ev: { readonly entityId: string; readonly preserveSelection: boolean },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(data, kernels, {
        type: 'entityFocusToggled',
        entityId: ev.entityId,
        preserveSelection: ev.preserveSelection,
      });
      return pickResult(has, next);
    },
    entityFocusExited<TSelRet>(
      _st: unknown,
      _ev: unknown,
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(data, kernels, { type: 'entityFocusExited' });
      return pickResult(has, next);
    },
    entityIsolateStarted<TSelRet>(
      _st: unknown,
      _ev: unknown,
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(data, kernels, { type: 'entityIsolateStarted' });
      return pickResult(has, next);
    },
    entityIsolateEnded<TSelRet>(
      _st: unknown,
      _ev: unknown,
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(data, kernels, { type: 'entityIsolateEnded' });
      return pickResult(has, next);
    },
    marqueeStarted<TSelRet>(
      _st: unknown,
      ev: {
        readonly additive: boolean;
        readonly hits: ReadonlyArray<CoreMarqueeHit>;
        readonly ctx: CoreSelectionContext | null;
      },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(
        data,
        kernels,
        { type: 'marqueeStarted', additive: ev.additive, hits: ev.hits },
        ev.ctx,
      );
      return pickResult(has, next);
    },
    marqueeUpdated<TSelRet>(
      _st: unknown,
      ev: {
        readonly additive: boolean;
        readonly hits: ReadonlyArray<CoreMarqueeHit>;
        readonly ctx: CoreSelectionContext | null;
      },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(
        data,
        kernels,
        { type: 'marqueeUpdated', additive: ev.additive, hits: ev.hits },
        ev.ctx,
      );
      return pickResult(has, next);
    },
    marqueeCommitted<TSelRet>(
      _st: unknown,
      ev: {
        readonly additive: boolean;
        readonly hits: ReadonlyArray<CoreMarqueeHit>;
        readonly ctx: CoreSelectionContext | null;
      },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(
        data,
        kernels,
        { type: 'marqueeCommitted', additive: ev.additive, hits: ev.hits },
        ev.ctx,
      );
      return pickResult(has, next);
    },
    marqueeCancelled<TSelRet>(
      _st: unknown,
      ev: { readonly validEntityIds: ReadonlyArray<string> | null },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(
        data,
        kernels,
        { type: 'marqueeCancelled' },
        ev.validEntityIds ? { validEntityIds: [...ev.validEntityIds] } : undefined,
      );
      return pickResult(has, next);
    },
    batchSelected<TSelRet>(
      _st: unknown,
      ev: {
        readonly additive: boolean;
        readonly hits: ReadonlyArray<CoreMarqueeHit>;
        readonly ctx: CoreSelectionContext | null;
      },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      if (ev.hits.length === 0) {
        data.marqueeOrigin = null;
        return pickResult(data.entityIds.length > 0, next);
      }
      const has = runCore(
        data,
        kernels,
        { type: 'batchSelected', additive: ev.additive, hits: ev.hits },
        ev.ctx,
      );
      return pickResult(has, next);
    },
    pinSelected<TSelRet>(
      _st: unknown,
      ev: { readonly pinId: string | null; readonly targetEntityId: string | null },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
    ) {
      data.pinId = ev.pinId;
      data.draftPin = null;
      if (ev.pinId && ev.targetEntityId) {
        data.entityId = ev.targetEntityId;
        data.entityIds = [ev.targetEntityId];
        data.selectedRef = null;
      }
      return pickResult(data.entityIds.length > 0, next);
    },
    pinDraftStarted<TSelRet>(
      _st: unknown,
      ev: {
        readonly draftPin: DraftPin;
        readonly entityId: string | null;
        readonly selectedRef: NodeRef | null;
      },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
    ) {
      data.draftPin = ev.draftPin;
      data.entityId = ev.entityId;
      data.entityIds = ev.entityId ? [ev.entityId] : [];
      data.selectedRef = ev.entityId ? ev.selectedRef : null;
      data.hoveredEntityId = null;
      data.pinId = null;
      return pickResult(data.entityIds.length > 0, next);
    },
    pinDraftDismissed<TSelRet>(
      _st: unknown,
      _ev: unknown,
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(data, kernels, { type: 'draftPinDismissed' });
      return pickResult(has, next);
    },
    pinClosed(_st: unknown, _ev: unknown, data: SelectionPickData) {
      data.pinId = null;
    },
    componentLiveInstanceClicked<TSelRet>(
      _st: unknown,
      ev: { readonly entityId: string | null },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
    ) {
      const nextId = ev.entityId ?? data.entityId;
      data.entityId = nextId;
      data.entityIds = nextId ? [nextId] : [];
      data.selectedRef = null;
      return pickResult(data.entityIds.length > 0, next);
    },
    targetFocusedSelected<TSelRet>(
      _st: unknown,
      ev: { readonly entityId: string; readonly ctx: CoreSelectionContext | null },
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(
        data,
        kernels,
        { type: 'entitySelected', entityId: ev.entityId, mode: 'replace' },
        ev.ctx,
      );
      data.focusedEntityId = null;
      return pickResult(has, next);
    },
    unwindRequested<TSelRet>(
      _st: unknown,
      _ev: unknown,
      next: { readonly selected: () => TSelRet; readonly empty?: () => TEmptyRet; readonly stay?: () => TEmptyRet },
      data: SelectionPickData,
      kernels: { readonly designerCoreKernel: DesignerCoreSelectionKernel },
    ) {
      const has = runCore(data, kernels, { type: 'unwindOneLayer' });
      return pickResult(has, next);
    },
  };
}

export const selectionPure = defineSelectionPure<{
  readonly designerCoreKernel: DesignerCoreSelectionKernel;
}>({
  pick: {
    empty: buildPickHandlers((next) => next.stay!()),
    selected: buildPickHandlers((next) => next.empty!()),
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
      marqueeCommitted(_st, _ev, next) {
        return next.idle();
      },
      marqueeCancelled(_st, _ev, next) {
        return next.idle();
      },
      selectionReset(_st, _ev, next) {
        return next.idle();
      },
      activePathReset(_st, _ev, next) {
        return next.idle();
      },
      unwindRequested(_st, _ev, next) {
        return next.idle();
      },
    },
    properties: {
      'marqueeCancelled and marqueeCommitted always return marquee to idle'(
        _before,
        after: SelectionSnapshot,
        ev,
      ) {
        if (ev.type === 'marqueeCancelled' || ev.type === 'marqueeCommitted') {
          return after.marquee.state === 'idle' && after.pickData.marqueeOrigin === null;
        }
        return true;
      },
    },
  },
  pinDraft: {
    idle: {
      pinDraftStarted(_st, _ev, next) {
        return next.drafting();
      },
    },
    drafting: {
      pinDraftStarted() {},
      pinDraftDismissed(_st, _ev, next) {
        return next.idle();
      },
      pinSelected(_st, _ev, next) {
        return next.idle();
      },
      selectionReset(_st, _ev, next) {
        return next.idle();
      },
      activePathReset(_st, _ev, next) {
        return next.idle();
      },
      unwindRequested(_st, _ev, next) {
        return next.idle();
      },
    },
    properties: {
      'pinDraftDismissed always returns pinDraft to idle and clears draft'(
        _before,
        after: SelectionSnapshot,
        ev,
      ) {
        if (ev.type !== 'pinDraftDismissed') return true;
        return after.pinDraft.state === 'idle' && after.pickData.draftPin === null;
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
        marqueeOrigin: p.marqueeOrigin,
        marqueeActive: reads.marquee.state.state === 'dragging',
        scopeDepth: p.scopeStack.length,
        scopeStack: p.scopeStack,
        focusedEntityId: p.focusedEntityId,
        hoveredEntityId: p.hoveredEntityId,
        pinId: p.pinId,
        draftPin: p.draftPin,
      };
    },
  },
});
