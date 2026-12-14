import type {
  Box,
  EngineSelectionManipulator,
  InspectorSection,
  PcGraphInterface,
  PcLayerTree,
  PcMutationOp,
  SelectionManipulatorContext,
  SelectionTransformPlan,
  Size,
} from '@dotwork/stage-protocol';

export interface MultiSelectMoveItem {
  id: string;
  label: string;
  box: Box;
}

export interface MultiSelectMoveContext {
  manipulator: EngineSelectionManipulator | null;
  items: readonly MultiSelectMoveItem[];
  stageSize: Size;
  zoom: number;
  inspectorSections: readonly InspectorSection[];
  inspectorSectionsForItem?: (entityId: string) => readonly InspectorSection[];
  pcInterface?: PcGraphInterface | null;
  pcTree?: PcLayerTree | null;
  rects?: Readonly<Record<string, Box>>;
}

function buildItemCtx(
  item: MultiSelectMoveItem,
  ctx: MultiSelectMoveContext,
): SelectionManipulatorContext {
  return {
    entityId: item.id,
    entityLabel: item.label,
    box: item.box,
    stageSize: ctx.stageSize,
    zoom: ctx.zoom || 1,
    inspectorSections: ctx.inspectorSectionsForItem
      ? ctx.inspectorSectionsForItem(item.id)
      : ctx.inspectorSections,
    pcInterface: ctx.pcInterface,
    pcTree: ctx.pcTree,
    rects: ctx.rects as Record<string, Box> | undefined,
  };
}

/**
 * Returns true when at least one item in a multi-selection supports direct Move
 * (e.g., multiple marquee-selected artboards or positioned canvas entities).
 */
export function canMoveSelectedGroup(ctx: MultiSelectMoveContext): boolean {
  if (!ctx.manipulator || ctx.items.length < 2) return false;
  return ctx.items.some((item) => ctx.manipulator!.describeSelection(buildItemCtx(item, ctx)).canMove);
}

/**
 * Plan an atomic group move or arrow-key nudge across all movable items in a multi-selection.
 * Merges Paperclip `pcMutate` ops into a single transaction so Undo/Redo reverts the entire group
 * move in one step, and collects any engine control updates cleanly.
 */
export function planMultiSelectionMove(
  ctx: MultiSelectMoveContext,
  args: {
    dxWorld: number;
    dyWorld: number;
    mode: 'move' | 'nudge';
    coalesceKey?: string;
  },
): SelectionTransformPlan[] {
  if (!ctx.manipulator || ctx.items.length === 0) return [];
  if (Math.abs(args.dxWorld) < 1e-4 && Math.abs(args.dyWorld) < 1e-4) return [];

  const scale = Math.max(0.1, ctx.zoom || 1);
  const pcOps: PcMutationOp[] = [];
  const controlUpdates: Array<Extract<SelectionTransformPlan, { kind: 'controls' }>['updates'][number]> = [];
  let movedCount = 0;

  for (const item of ctx.items) {
    const itemCtx = buildItemCtx(item, ctx);
    const caps = ctx.manipulator.describeSelection(itemCtx);
    if (!caps.canMove) continue;

    const plan =
      args.mode === 'nudge'
        ? ctx.manipulator.planTransform(
            {
              kind: 'nudge',
              dxPx: args.dxWorld,
              dyPx: args.dyWorld,
              dxNorm: args.dxWorld / Math.max(1, ctx.stageSize.width),
              dyNorm: args.dyWorld / Math.max(1, ctx.stageSize.height),
            },
            itemCtx,
          )
        : ctx.manipulator.planTransform(
            {
              kind: 'move',
              dxScreen: args.dxWorld * scale,
              dyScreen: args.dyWorld * scale,
              phase: 'end',
              startBox: item.box,
              coalesceKey: args.coalesceKey ?? `group-move:${item.id}`,
            },
            itemCtx,
          );

    if (!plan) continue;
    movedCount += 1;
    if (plan.kind === 'pcMutate') {
      pcOps.push(...plan.ops);
    } else if (plan.kind === 'controls') {
      controlUpdates.push(...plan.updates);
    }
  }

  const plans: SelectionTransformPlan[] = [];
  if (pcOps.length > 0) {
    const verb = args.mode === 'nudge' ? 'Nudge' : 'Move';
    plans.push({
      kind: 'pcMutate',
      label: `${verb} ${movedCount} ${movedCount === 1 ? 'item' : 'items'}`,
      ops: pcOps,
    });
  }
  if (controlUpdates.length > 0) {
    plans.push({
      kind: 'controls',
      updates: controlUpdates,
    });
  }
  return plans;
}
