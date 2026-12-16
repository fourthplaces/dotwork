// Pure Layer 1 Stage mutation & reconciliation helpers for `stage.machine` (`kernels: [stageKernel]`).
// Zero Proxy / CoW, zero I/O, zero cross-domain imports (Walls 6 & 7).

import { DEFAULT_STYLE_KNOBS, type BookDocument } from '@dotwork/particle-host/protocol';
import type {
  Box,
  InspectorControlValue,
  NodeRect,
  PersistedBoardSnapshot,
} from '@dotwork/stage-protocol';
import { getInspectorAdapter } from '../../app/inspector.ts';
import { reconcileKeyedValue, reconcileValue } from '../../app/reconcile.ts';
import {
  applyHoldTransformPreviews,
  asBackplateSize,
  asHoldTransform,
  findBookHold,
  findUniqueBackplate,
  findUniqueVisibleBackplate,
  holdTransformKey,
  mergeHoldTransform,
  type PendingHoldTransform,
} from '../../session/brushworkTransform.ts';
import { prettyEntityName, projectBook, resolveBranchStateAtCursor } from './projectBook.ts';
import type {
  DesignerPatch,
  OpEntry,
  PatchOp,
  ProjectOverrides,
  StageState,
  VariationBranch,
} from './state.ts';

export interface StageProjectRef {
  readonly id: string;
  readonly title: string;
  readonly defaultLook: string;
  readonly targetId?: string;
  readonly pipeline?: {
    readonly sketch?: string | null;
    readonly illustration?: string | null;
    readonly canvas?: boolean;
  } | null;
}

function defaultBranchForProject(
  proj: StageProjectRef | null,
): { activeBranchId: string; branch: VariationBranch } {
  const autoOnly =
    !proj?.pipeline?.canvas && Boolean(proj?.pipeline?.illustration || proj?.pipeline?.sketch);
  if (autoOnly) {
    const imgUrl = proj?.pipeline?.illustration ?? proj?.pipeline?.sketch ?? null;
    return {
      activeBranchId: 'v1',
      branch: {
        id: 'v1',
        label: proj?.title ?? 'Study',
        sourceImageUrl: imgUrl,
        baseKind: 'auto-image',
        look: proj?.defaultLook || 'brushed',
        knobs: { ...DEFAULT_STYLE_KNOBS },
        history: [],
        cursor: 0,
      },
    };
  }
  return {
    activeBranchId: 'crafted',
    branch: {
      id: 'crafted',
      label: proj?.title ?? 'Crafted',
      sourceImageUrl: null,
      baseKind: 'crafted',
      look: proj?.defaultLook || 'brushed',
      knobs: { ...DEFAULT_STYLE_KNOBS },
      history: [],
      cursor: 0,
    },
  };
}

function cloneOverrides(ov: ProjectOverrides): ProjectOverrides {
  const branches: Record<string, VariationBranch> | undefined = ov.branches
    ? Object.fromEntries(
        Object.entries(ov.branches).map(([k, br]) => [
          k,
          {
            ...br,
            knobs: { ...br.knobs },
            ...(br.styleOverrides ? { styleOverrides: { ...br.styleOverrides } } : {}),
            history: [...br.history],
          },
        ]),
      )
    : undefined;
  return {
    ...ov,
    knobs: { ...ov.knobs },
    hiddenEntityIds: [...ov.hiddenEntityIds],
    entityTints: { ...ov.entityTints },
    entityTransforms: { ...ov.entityTransforms },
    designerPatches: [...ov.designerPatches],
    ...(branches ? { branches } : {}),
  };
}

export function ensureProjectOverrides(
  map: Record<string, ProjectOverrides>,
  projectId: string,
  proj: StageProjectRef | null,
): { nextMap: Record<string, ProjectOverrides>; overrides: ProjectOverrides } {
  const existing = map[projectId];
  if (existing) {
    const cloned = cloneOverrides(existing);
    if (!cloned.branches || Object.keys(cloned.branches).length === 0) {
      const def = defaultBranchForProject(proj);
      const migrated: OpEntry[] = [];
      for (const [i, p] of (cloned.designerPatches ?? []).entries()) {
        migrated.push({
          id: p.id ?? `migrated-${i}`,
          at: '',
          by: 'ai',
          label: p.summary || 'AI edit',
          look: p.look,
          ops: p.ops ?? [],
        });
      }
      for (const hid of cloned.hiddenEntityIds ?? []) {
        migrated.push({
          id: `migrated-hide-${hid}`,
          at: '',
          by: 'user',
          label: `Hid ${prettyEntityName(hid)}`,
          ops: [{ op: 'set_visibility', entityId: hid, hidden: true }],
        });
      }
      def.branch.look = cloned.look || def.branch.look;
      def.branch.knobs = { ...DEFAULT_STYLE_KNOBS, ...(cloned.knobs ?? {}) };
      def.branch.history = migrated;
      def.branch.cursor = migrated.length;
      cloned.activeBranchId = cloned.activeBranchId || def.activeBranchId;
      cloned.branches = { [def.branch.id]: def.branch };
    }
    return {
      nextMap: { ...map, [projectId]: cloned },
      overrides: cloned,
    };
  }

  const def = defaultBranchForProject(proj);
  const created: ProjectOverrides = {
    look: def.branch.look,
    knobs: { ...DEFAULT_STYLE_KNOBS },
    hiddenEntityIds: [],
    entityTints: {},
    entityTransforms: {},
    designerPatches: [],
    canvasSource: def.branch.baseKind === 'auto-image' ? 'auto' : 'crafted',
    autoImageUrl: def.branch.sourceImageUrl ?? proj?.pipeline?.illustration ?? null,
    autoImageLabel: def.branch.label,
    activeBranchId: def.activeBranchId,
    branches: { [def.branch.id]: def.branch },
  };
  return {
    nextMap: { ...map, [projectId]: created },
    overrides: created,
  };
}

function getOrCreateActiveBranch(
  ov: ProjectOverrides,
  proj: StageProjectRef | null,
): VariationBranch {
  const bid = ov.activeBranchId || 'crafted';
  if (!ov.branches) ov.branches = {};
  if (!ov.branches[bid]) {
    const def = defaultBranchForProject(proj);
    ov.branches[bid] = { ...def.branch, id: bid };
  }
  return ov.branches[bid]!;
}

function appendOpEntry(branch: VariationBranch, entry: OpEntry): void {
  if (
    entry.coalesceKey &&
    branch.cursor === branch.history.length &&
    branch.history.length > 0 &&
    branch.history[branch.history.length - 1]?.coalesceKey === entry.coalesceKey
  ) {
    branch.history[branch.history.length - 1] = entry;
    return;
  }
  if (branch.cursor < branch.history.length) {
    branch.history = branch.history.slice(0, branch.cursor);
  }
  branch.history.push(entry);
  branch.cursor = branch.history.length;
}

export function purgeSessionOverridesMap(
  map: Record<string, ProjectOverrides>,
  projectId: string | null | undefined,
): Record<string, ProjectOverrides> {
  if (!projectId || !map[projectId]) return map;
  return {
    ...map,
    [projectId]: {
      look: 'brushed',
      knobs: { ...DEFAULT_STYLE_KNOBS },
      hiddenEntityIds: [],
      entityTints: {},
      entityTransforms: {},
      designerPatches: [],
      canvasSource: 'crafted',
      autoImageUrl: null,
      autoImageLabel: null,
      activeBranchId: 'crafted',
      branches: undefined,
    },
  };
}

export function hydrateStageStores(
  prevOverrides: Record<string, ProjectOverrides>,
  prevBoards: Record<string, PersistedBoardSnapshot>,
  incomingOverrides: Record<string, ProjectOverrides>,
  incomingBoards: Record<string, PersistedBoardSnapshot> | null | undefined,
  purgeProjectId: string | null,
): {
  overridesByProject: Record<string, ProjectOverrides>;
  renderBoardsByProject: Record<string, PersistedBoardSnapshot>;
} {
  let overridesByProject: Record<string, ProjectOverrides> = { ...prevOverrides };
  for (const [pid, ov] of Object.entries(incomingOverrides)) {
    const clonedBranches: Record<string, VariationBranch> = {};
    if (ov.branches && typeof ov.branches === 'object') {
      for (const [bid, br] of Object.entries(ov.branches)) {
        if (!br || typeof br !== 'object') continue;
        const hist = Array.isArray(br.history)
          ? br.history.map((e) => ({ ...e, ops: [...(e.ops ?? [])] }))
          : [];
        const cur =
          typeof br.cursor === 'number' ? Math.max(0, Math.min(hist.length, br.cursor)) : hist.length;
        clonedBranches[bid] = {
          id: br.id || bid,
          label: br.label || bid,
          sourceImageUrl: br.sourceImageUrl ?? null,
          baseKind: br.baseKind === 'auto-image' ? 'auto-image' : 'crafted',
          look: br.look || ov.look || 'brushed',
          knobs: { ...DEFAULT_STYLE_KNOBS, ...(br.knobs ?? {}) },
          styleOverrides: br.styleOverrides ? { ...br.styleOverrides } : undefined,
          history: hist,
          cursor: cur,
        };
      }
    }
    overridesByProject[pid] = {
      look: ov.look || 'brushed',
      knobs: { ...DEFAULT_STYLE_KNOBS, ...(ov.knobs ?? {}) },
      hiddenEntityIds: [...(ov.hiddenEntityIds ?? [])],
      entityTints: { ...(ov.entityTints ?? {}) },
      entityTransforms: { ...(ov.entityTransforms ?? {}) },
      designerPatches: [...(ov.designerPatches ?? [])],
      canvasSource: ov.canvasSource || 'crafted',
      autoImageUrl: ov.autoImageUrl ?? null,
      autoImageLabel: ov.autoImageLabel ?? null,
      activeBranchId: ov.activeBranchId,
      branches: Object.keys(clonedBranches).length > 0 ? clonedBranches : undefined,
    };
  }
  if (purgeProjectId) {
    overridesByProject = purgeSessionOverridesMap(overridesByProject, purgeProjectId);
  }
  const renderBoardsByProject: Record<string, PersistedBoardSnapshot> = { ...prevBoards };
  if (incomingBoards && typeof incomingBoards === 'object') {
    for (const [pid, snap] of Object.entries(incomingBoards)) {
      if (snap && typeof snap === 'object' && Array.isArray(snap.surfaces)) {
        renderBoardsByProject[pid] = snap;
      }
    }
  }
  return { overridesByProject, renderBoardsByProject };
}

export function applyVariationPick(
  overridesByProject: Record<string, ProjectOverrides>,
  projectId: string,
  proj: StageProjectRef | null,
  choiceId: string,
  choiceUrl: string | null,
  choiceLabel: string | null,
  isSessionDoc: boolean,
): {
  overridesByProject: Record<string, ProjectOverrides>;
  switchedBranch: { label: string; baseKind: 'crafted' | 'auto-image' } | null;
} {
  if (isSessionDoc) {
    return {
      overridesByProject: purgeSessionOverridesMap(overridesByProject, projectId),
      switchedBranch: null,
    };
  }
  const { nextMap, overrides: ov } = ensureProjectOverrides(overridesByProject, projectId, proj);
  if (!ov.branches) ov.branches = {};
  const bid =
    proj?.pipeline?.canvas && choiceId !== 'crafted' && ov.activeBranchId === choiceId
      ? 'crafted'
      : choiceId;
  if (!ov.branches[bid]) {
    const label = bid === 'crafted' ? (proj?.title ?? 'Crafted') : (choiceLabel ?? bid);
    ov.branches[bid] = {
      id: bid,
      label,
      sourceImageUrl: bid === 'crafted' ? null : choiceUrl,
      baseKind: bid === 'crafted' ? 'crafted' : choiceUrl ? 'auto-image' : 'crafted',
      look: ov.look || 'brushed',
      knobs: { ...DEFAULT_STYLE_KNOBS },
      history: [],
      cursor: 0,
    };
  }
  if (ov.activeBranchId !== bid) {
    ov.activeBranchId = bid;
    return {
      overridesByProject: nextMap,
      switchedBranch: { label: ov.branches[bid]!.label, baseKind: ov.branches[bid]!.baseKind },
    };
  }
  return { overridesByProject: nextMap, switchedBranch: null };
}

export function remapStageRects(
  rects: Record<string, Box>,
  nodeRects: Record<string, NodeRect>,
  idRemap: Record<string, string>,
): { rects: Record<string, Box>; nodeRects: Record<string, NodeRect> } {
  const remapKey = (id: string): string => {
    if (idRemap[id]) return idRemap[id]!;
    const scopeIdx = id.indexOf('::');
    const prefix = scopeIdx >= 0 ? id.slice(0, scopeIdx + 2) : '';
    const rest = scopeIdx >= 0 ? id.slice(scopeIdx + 2) : id;
    const suffixMatch = rest.match(/(@\d+)$/);
    const suffix = suffixMatch ? suffixMatch[1]! : '';
    const base = suffix ? rest.slice(0, -suffix.length) : rest;
    const mappedBase = idRemap[base];
    return mappedBase ? `${prefix}${mappedBase}${suffix}` : id;
  };
  let nextRects = rects;
  if (Object.keys(rects).length > 0) {
    const out: Record<string, Box> = {};
    for (const [k, box] of Object.entries(rects)) out[remapKey(k)] = box;
    nextRects = out;
  }
  let nextNodeRects = nodeRects;
  if (Object.keys(nodeRects).length > 0) {
    const out: Record<string, NodeRect> = {};
    for (const [k, nr] of Object.entries(nodeRects)) {
      const nk = remapKey(k);
      const nextSrc = nr.sourceId ? remapKey(nr.sourceId) : nr.sourceId;
      out[nk] =
        nk === k && nextSrc === nr.sourceId
          ? nr
          : { ...nr, nodeId: nk, ...(nextSrc !== undefined ? { sourceId: nextSrc } : {}) };
    }
    nextNodeRects = out;
  }
  return { rects: nextRects, nodeRects: nextNodeRects };
}

export type ReadonlyInspectorControlValue =
  | InspectorControlValue
  | readonly [number, number];

function toMutableControlValue(v: ReadonlyInspectorControlValue): InspectorControlValue {
  return Array.isArray(v) ? [v[0], v[1]] : (v as InspectorControlValue);
}

export interface StageMutationSlice {
  readonly sceneIndex: number;
  readonly baseBook: BookDocument | null;
  readonly runtimePaintings: Record<string, Record<string, unknown>>;
  readonly overridesByProject: Record<string, ProjectOverrides>;
  readonly hasAuthoring: boolean;
  readonly holdTransformRoute: { readonly projectId: string; readonly path: string } | null;
  readonly pendingHoldTransforms: Record<string, PendingHoldTransform>;
  readonly liveControlOverrides: Readonly<
    Record<string, { readonly value: ReadonlyInspectorControlValue; readonly seq: number }>
  >;
  readonly liveControlSeq: number;
  readonly authoringCanUndo: boolean;
  readonly authoringCanRedo: boolean;
  readonly sessionCanUndo: boolean;
  readonly sessionCanRedo: boolean;
  readonly sessionHistoryLength: number;
}

export interface StageMutationPatch {
  readonly sceneIndex?: number;
  readonly runtimePaintings?: Record<string, Record<string, unknown>>;
  readonly overridesByProject?: Record<string, ProjectOverrides>;
  readonly pendingHoldTransforms?: Record<string, PendingHoldTransform>;
  readonly liveControlOverrides?: StageState['liveControlOverrides'];
  readonly liveControlSeq?: number;
}

export function applyVariantSave(
  st: StageMutationSlice,
  projectId: string | null,
  proj: StageProjectRef | null,
  labelRaw: string | null,
  evId: string,
  evAt: string,
  isSessionDoc: boolean,
): StageMutationPatch | null {
  if (!projectId || !st.baseBook || st.baseBook.renderModuleId) return null;
  const nextIdx = st.baseBook.scenes.length;
  const label = labelRaw?.trim() || `State ${nextIdx + 1}`;
  if (st.holdTransformRoute?.projectId === projectId) {
    const key = holdTransformKey(st.sceneIndex, '__scene_op__');
    const seq = st.liveControlSeq + 1;
    return {
      liveControlSeq: seq,
      pendingHoldTransforms: {
        ...st.pendingHoldTransforms,
        [key]: {
          projectId,
          sceneIndex: st.sceneIndex,
          entityId: '__scene_op__',
          sceneOp: { kind: 'add', label, fromSceneIndex: st.sceneIndex },
          seq,
        },
      },
      sceneIndex: nextIdx,
    };
  }
  if (isSessionDoc) return null;
  const { nextMap, overrides: ov } = ensureProjectOverrides(st.overridesByProject, projectId, proj);
  const projected = projectBook(st.baseBook, st.sceneIndex, ov, null, st.runtimePaintings);
  const localNextIdx = projected.scenes.length;
  const sceneId = `state-${evId.replace(/[^a-zA-Z0-9_-]/g, '').slice(0, 10) || String(localNextIdx + 1)}`;
  const localLabel = labelRaw?.trim() || `State ${localNextIdx + 1}`;
  const br = getOrCreateActiveBranch(ov, proj);
  appendOpEntry(br, {
    id: `op-${evId}`,
    at: evAt,
    by: 'user',
    label: `Added ${localLabel}`,
    ops: [{ op: 'add_scene', sceneId, label: localLabel, fromSceneIndex: st.sceneIndex }],
  });
  return { overridesByProject: nextMap, sceneIndex: localNextIdx };
}

export function applyVariantRename(
  st: StageMutationSlice,
  projectId: string | null,
  proj: StageProjectRef | null,
  variantId: string,
  labelRaw: string,
  evId: string,
  evAt: string,
  isSessionDoc: boolean,
): StageMutationPatch | null {
  const clean = labelRaw.trim();
  if (!projectId || !clean || !st.baseBook || st.baseBook.renderModuleId) return null;
  if (st.holdTransformRoute?.projectId === projectId) {
    const idx = st.baseBook.scenes.findIndex(
      (sc, i) =>
        (sc as { id?: string }).id === variantId ||
        sc.name === variantId ||
        `scene-${i}` === variantId,
    );
    if (idx >= 0) {
      const key = holdTransformKey(st.sceneIndex, '__scene_op__');
      const seq = st.liveControlSeq + 1;
      return {
        liveControlSeq: seq,
        pendingHoldTransforms: {
          ...st.pendingHoldTransforms,
          [key]: {
            projectId,
            sceneIndex: st.sceneIndex,
            entityId: '__scene_op__',
            sceneOp: { kind: 'rename', sceneIndex: idx, label: clean },
            seq,
          },
        },
      };
    }
  }
  if (isSessionDoc) return null;
  const { nextMap, overrides: ov } = ensureProjectOverrides(st.overridesByProject, projectId, proj);
  const projected = projectBook(st.baseBook, st.sceneIndex, ov, null, st.runtimePaintings);
  const exists = projected.scenes.some((sc) => (sc as { id?: string }).id === variantId);
  if (!exists) return null;
  const br = getOrCreateActiveBranch(ov, proj);
  appendOpEntry(br, {
    id: `op-${evId}`,
    at: evAt,
    by: 'user',
    label: `Renamed to ${clean}`,
    ops: [{ op: 'rename_scene', sceneId: variantId, label: clean }],
  });
  return { overridesByProject: nextMap };
}

export function applyVariantRemove(
  st: StageMutationSlice,
  projectId: string | null,
  proj: StageProjectRef | null,
  variantId: string,
  evId: string,
  evAt: string,
  isSessionDoc: boolean,
): StageMutationPatch | null {
  if (!projectId || !st.baseBook || st.baseBook.renderModuleId) return null;
  if (st.holdTransformRoute?.projectId === projectId && st.baseBook.scenes.length > 1) {
    const idx = st.baseBook.scenes.findIndex(
      (sc, i) =>
        (sc as { id?: string }).id === variantId ||
        sc.name === variantId ||
        `scene-${i}` === variantId,
    );
    if (idx >= 0) {
      const key = holdTransformKey(st.sceneIndex, '__scene_op__');
      const seq = st.liveControlSeq + 1;
      const remaining = Math.max(1, st.baseBook.scenes.length - 1);
      const nextSceneIndex =
        st.sceneIndex >= remaining
          ? remaining - 1
          : st.sceneIndex > idx
            ? Math.max(0, st.sceneIndex - 1)
            : st.sceneIndex;
      return {
        liveControlSeq: seq,
        pendingHoldTransforms: {
          ...st.pendingHoldTransforms,
          [key]: {
            projectId,
            sceneIndex: st.sceneIndex,
            entityId: '__scene_op__',
            sceneOp: { kind: 'remove', sceneIndex: idx },
            seq,
          },
        },
        sceneIndex: nextSceneIndex,
      };
    }
  }
  if (isSessionDoc) return null;
  const { nextMap, overrides: ov } = ensureProjectOverrides(st.overridesByProject, projectId, proj);
  const projected = projectBook(st.baseBook, st.sceneIndex, ov, null, st.runtimePaintings);
  const matchIdx = projected.scenes.findIndex(
    (sc) =>
      (sc as { id?: string; custom?: boolean }).id === variantId &&
      Boolean((sc as { custom?: boolean }).custom),
  );
  if (matchIdx < 0) return null;
  const matchLabel = projected.scenes[matchIdx]?.name || variantId;
  const br = getOrCreateActiveBranch(ov, proj);
  appendOpEntry(br, {
    id: `op-${evId}`,
    at: evAt,
    by: 'user',
    label: `Removed ${matchLabel}`,
    ops: [{ op: 'remove_scene', sceneId: variantId }],
  });
  const remaining = Math.max(1, projected.scenes.length - 1);
  const nextSceneIndex =
    st.sceneIndex >= remaining
      ? remaining - 1
      : st.sceneIndex > matchIdx
        ? Math.max(0, st.sceneIndex - 1)
        : st.sceneIndex;
  return { overridesByProject: nextMap, sceneIndex: nextSceneIndex };
}

export function applyEntityVisibilityToggle(
  st: StageMutationSlice,
  projectId: string | null,
  proj: StageProjectRef | null,
  entityId: string,
  evId: string,
  evAt: string,
  isSessionDoc: boolean,
): StageMutationPatch | null {
  if (!projectId) return null;
  if (st.holdTransformRoute?.projectId === projectId && st.baseBook) {
    const sceneHolds = st.baseBook.scenes?.[st.sceneIndex]?.holds;
    const hold = findBookHold(sceneHolds, entityId);
    const bp = !hold ? findUniqueBackplate(st.baseBook, entityId) : null;
    if (hold || bp) {
      const key = holdTransformKey(st.sceneIndex, entityId);
      const pending = st.pendingHoldTransforms[key];
      const currentlyHidden = hold
        ? pending?.hold?.visible !== undefined
          ? !pending.hold.visible
          : (hold as Record<string, unknown>).visible === false ||
            (hold as Record<string, unknown>).alpha === 0
        : pending?.backplate?.visible !== undefined
          ? !pending.backplate.visible
          : bp!.visible === false;
      const nextVisible = currentlyHidden;
      const seq = st.liveControlSeq + 1;
      return {
        liveControlSeq: seq,
        pendingHoldTransforms: {
          ...st.pendingHoldTransforms,
          [key]: hold
            ? {
                projectId,
                sceneIndex: st.sceneIndex,
                entityId,
                hold: { ...(pending?.hold ?? {}), visible: nextVisible },
                seq,
              }
            : {
                projectId,
                sceneIndex: st.sceneIndex,
                entityId,
                backplate: { ...(pending?.backplate ?? {}), visible: nextVisible },
                seq,
              },
        },
      };
    }
  }
  if (isSessionDoc) return null;
  const { nextMap, overrides: ov } = ensureProjectOverrides(st.overridesByProject, projectId, proj);
  const { hiddenIds } = resolveBranchStateAtCursor(ov, st.sceneIndex);
  const nextHidden = !hiddenIds.has(entityId);
  const br = getOrCreateActiveBranch(ov, proj);
  appendOpEntry(br, {
    id: `op-${evId}`,
    at: evAt,
    by: 'user',
    sceneIndex: st.sceneIndex,
    label: `${nextHidden ? 'Hid' : 'Showed'} ${prettyEntityName(entityId)}`,
    ops: [{ op: 'set_visibility', entityId, hidden: nextHidden }],
  });
  return { overridesByProject: nextMap };
}

export function applyEntityDelete(
  st: StageMutationSlice,
  projectId: string | null,
  proj: StageProjectRef | null,
  entityId: string,
  evId: string,
  evAt: string,
  isSessionDoc: boolean,
): StageMutationPatch | null {
  if (!projectId) return null;
  if (st.holdTransformRoute?.projectId === projectId && st.baseBook) {
    const sceneHolds = st.baseBook.scenes?.[st.sceneIndex]?.holds;
    const hold = findBookHold(sceneHolds, entityId);
    const bp = !hold ? findUniqueBackplate(st.baseBook, entityId) : null;
    if (hold || bp) {
      const key = holdTransformKey(st.sceneIndex, entityId);
      const seq = st.liveControlSeq + 1;
      return {
        liveControlSeq: seq,
        pendingHoldTransforms: {
          ...st.pendingHoldTransforms,
          [key]: hold
            ? { projectId, sceneIndex: st.sceneIndex, entityId, hold: { delete: true }, seq }
            : { projectId, sceneIndex: st.sceneIndex, entityId, backplate: { delete: true }, seq },
        },
      };
    }
  }
  if (isSessionDoc) return null;
  const { nextMap, overrides: ov } = ensureProjectOverrides(st.overridesByProject, projectId, proj);
  const br = getOrCreateActiveBranch(ov, proj);
  appendOpEntry(br, {
    id: `op-${evId}`,
    at: evAt,
    by: 'user',
    sceneIndex: st.sceneIndex,
    label: `Deleted ${prettyEntityName(entityId)}`,
    ops: [{ op: 'remove_entity', entityId }],
  });
  return { overridesByProject: nextMap };
}

export function applyLayerDepthAdjust(
  st: StageMutationSlice,
  projectId: string | null,
  openProjectId: string | null,
  proj: StageProjectRef | null,
  layerId: string,
  depth: number,
  evId: string,
  evAt: string,
  isSessionDoc: boolean,
): StageMutationPatch | null {
  if (!openProjectId || openProjectId !== projectId) return null;
  const rounded = Math.round(depth * 100) / 100;
  if (st.holdTransformRoute?.projectId === openProjectId && st.baseBook) {
    const sceneHolds = st.baseBook.scenes?.[st.sceneIndex]?.holds;
    const hold = findBookHold(sceneHolds, layerId);
    const bp = !hold ? findUniqueBackplate(st.baseBook, layerId) : null;
    if (hold || bp) {
      const key = holdTransformKey(st.sceneIndex, layerId);
      const prev = st.pendingHoldTransforms[key];
      const seq = st.liveControlSeq + 1;
      return {
        liveControlSeq: seq,
        pendingHoldTransforms: {
          ...st.pendingHoldTransforms,
          [key]: hold
            ? {
                projectId: openProjectId,
                sceneIndex: st.sceneIndex,
                entityId: layerId,
                hold: mergeHoldTransform(prev?.hold, hold.at, { depth: rounded }),
                seq,
              }
            : {
                projectId: openProjectId,
                sceneIndex: st.sceneIndex,
                entityId: layerId,
                backplate: { ...(prev?.backplate ?? {}), depth: rounded },
                seq,
              },
        },
      };
    }
  }
  if (isSessionDoc) return null;
  const { nextMap, overrides: ov } = ensureProjectOverrides(
    st.overridesByProject,
    openProjectId,
    proj,
  );
  const br = getOrCreateActiveBranch(ov, proj);
  const coalesceKey = `layer-depth:${st.sceneIndex}:${layerId}`;
  const last = br.cursor > 0 ? br.history[br.cursor - 1] : null;
  const nextEntry: OpEntry = {
    id: `op-${evId}`,
    at: evAt,
    by: 'user',
    sceneIndex: st.sceneIndex,
    label: `Depth ${prettyEntityName(layerId)} (${rounded > 0 ? `+${rounded}` : rounded})`,
    coalesceKey,
    ops: [{ op: 'update_hold', entityId: layerId, hold: { depth: rounded } }],
  };
  if (last && last.coalesceKey === coalesceKey) {
    br.history[br.cursor - 1] = nextEntry;
  } else {
    appendOpEntry(br, nextEntry);
  }
  return { overridesByProject: nextMap };
}

export function applyInspectorControlChange(
  st: StageMutationSlice,
  projectId: string | null,
  proj: StageProjectRef | null,
  ev: {
    readonly targetId: string | null;
    readonly controlId: string;
    readonly value: ReadonlyInspectorControlValue;
    readonly coalesceKey: string | null;
    readonly gesturePhase: 'start' | 'update' | 'end' | 'cancel' | null;
    readonly id: string;
    readonly at: string;
  },
  isSessionDoc: boolean,
): StageMutationPatch | null {
  const val = toMutableControlValue(ev.value);
  if (ev.controlId.startsWith('pc.') || ev.controlId.startsWith('schemaArg.')) {
    const key = `${ev.targetId ?? ''}|${ev.controlId}`;
    const seq = st.liveControlSeq + 1;
    const nextOverrides: StageState['liveControlOverrides'] = {};
    for (const [k, entry] of Object.entries(st.liveControlOverrides)) {
      nextOverrides[k] = { value: toMutableControlValue(entry.value), seq: entry.seq };
    }
    nextOverrides[key] = { value: val, seq };
    return {
      liveControlSeq: seq,
      liveControlOverrides: nextOverrides,
    };
  }
  if (!projectId || !st.baseBook) return null;
  const { nextMap, overrides: ov } = ensureProjectOverrides(st.overridesByProject, projectId, proj);
  const { branch, look, styleOverrides } = resolveBranchStateAtCursor(ov, st.sceneIndex);
  const routed = st.holdTransformRoute?.projectId === projectId;
  const projected =
    routed || isSessionDoc
      ? applyHoldTransformPreviews(st.baseBook, st.pendingHoldTransforms, projectId)
      : projectBook(st.baseBook, st.sceneIndex, ov, null);

  if (
    routed &&
    ev.targetId &&
    ev.controlId === 'entity.size' &&
    !findBookHold(projected.scenes[st.sceneIndex]?.holds, ev.targetId) &&
    findUniqueVisibleBackplate(projected, ev.targetId)
  ) {
    const key = holdTransformKey(st.sceneIndex, ev.targetId);
    if (ev.gesturePhase === 'cancel') {
      if (!(key in st.pendingHoldTransforms)) return null;
      const nextPending = { ...st.pendingHoldTransforms };
      delete nextPending[key];
      return { pendingHoldTransforms: nextPending };
    }
    const size = asBackplateSize(val);
    if (size !== null) {
      const seq = st.liveControlSeq + 1;
      return {
        liveControlSeq: seq,
        pendingHoldTransforms: {
          ...st.pendingHoldTransforms,
          [key]: {
            projectId,
            sceneIndex: st.sceneIndex,
            entityId: ev.targetId,
            backplateSize: size,
            seq,
          },
        },
      };
    }
    return null;
  }

  const adapter = getInspectorAdapter(proj?.targetId);
  if (!adapter) return null;
  const patch = adapter.translateChange(
    projected,
    st.sceneIndex,
    { look, knobs: branch.knobs, overrides: styleOverrides },
    ev.targetId,
    ev.controlId,
    val,
  );
  if (!patch) return null;

  if (routed && !ev.targetId && patch.kind === 'style') {
    const key = holdTransformKey(st.sceneIndex, '__book_look__');
    if (ev.gesturePhase === 'cancel') {
      if (!(key in st.pendingHoldTransforms)) return null;
      const nextPending = { ...st.pendingHoldTransforms };
      delete nextPending[key];
      return { pendingHoldTransforms: nextPending };
    }
    const prev = st.pendingHoldTransforms[key];
    const prevStyle = prev && 'bookStyle' in prev && prev.bookStyle ? prev.bookStyle : undefined;
    const seq = st.liveControlSeq + 1;
    return {
      liveControlSeq: seq,
      pendingHoldTransforms: {
        ...st.pendingHoldTransforms,
        [key]: {
          projectId,
          sceneIndex: st.sceneIndex,
          entityId: '__book_look__',
          ...(patch.resetOverrides ? { resetBookStyle: true } : {}),
          ...(patch.overrides
            ? { bookStyle: { ...(patch.resetOverrides ? {} : prevStyle), ...patch.overrides } }
            : prevStyle && !patch.resetOverrides
              ? { bookStyle: prevStyle }
              : {}),
          seq,
        },
      },
    };
  }

  if (st.hasAuthoring && patch.kind === 'style') return null;

  const transform = routed && patch.kind === 'hold' ? asHoldTransform(patch.hold) : null;
  if (transform && patch.kind === 'hold') {
    const key = holdTransformKey(st.sceneIndex, patch.entityId);
    if (ev.gesturePhase === 'cancel') {
      if (!(key in st.pendingHoldTransforms)) return null;
      const nextPending = { ...st.pendingHoldTransforms };
      delete nextPending[key];
      return { pendingHoldTransforms: nextPending };
    }
    const current = findBookHold(projected.scenes[st.sceneIndex]?.holds, patch.entityId);
    if (current) {
      const seq = st.liveControlSeq + 1;
      return {
        liveControlSeq: seq,
        pendingHoldTransforms: {
          ...st.pendingHoldTransforms,
          [key]: {
            projectId,
            sceneIndex: st.sceneIndex,
            entityId: patch.entityId,
            hold: mergeHoldTransform(st.pendingHoldTransforms[key]?.hold, current.at, transform),
            seq,
          },
        },
      };
    }
    return null;
  }

  if (isSessionDoc || routed) return null;

  const toOp = (p: Exclude<typeof patch, { kind: 'batch' }>): PatchOp => {
    if (p.kind === 'style') {
      return {
        op: 'set_style',
        look: p.look,
        overrides: p.overrides,
        resetOverrides: p.resetOverrides,
      };
    }
    if (p.kind === 'hold') {
      return { op: 'update_hold', entityId: p.entityId, hold: p.hold };
    }
    return { op: 'update_entity', entityId: p.entityId, entity: p.entity };
  };

  const ops: PatchOp[] = patch.kind === 'batch' ? patch.patches.map(toOp) : [toOp(patch)];
  const br = getOrCreateActiveBranch(ov, proj);
  appendOpEntry(br, {
    id: `op-${ev.id}`,
    at: ev.at,
    by: 'user',
    sceneIndex: st.sceneIndex,
    label: patch.label,
    coalesceKey: ev.coalesceKey ? `${st.sceneIndex}:${ev.coalesceKey}` : undefined,
    ops,
  });
  return { overridesByProject: nextMap };
}

export function applyDesignerPatchProposal(
  st: StageMutationSlice,
  projectId: string,
  proj: StageProjectRef | null,
  patch: DesignerPatch,
  paintings: Record<string, Record<string, unknown>> | null,
  evId: string,
  evAt: string,
  isSessionDoc: boolean,
): StageMutationPatch | null {
  const nextPaintings = paintings ? { ...st.runtimePaintings, ...paintings } : undefined;
  if (isSessionDoc) {
    return nextPaintings ? { runtimePaintings: nextPaintings } : null;
  }
  const { nextMap, overrides: ov } = ensureProjectOverrides(st.overridesByProject, projectId, proj);
  const br = getOrCreateActiveBranch(ov, proj);
  if (patch.ops.length > 0 || patch.look) {
    const firstOp = patch.ops[0];
    const firstTarget = firstOp && 'entityId' in firstOp ? firstOp.entityId : undefined;
    const fallbackLabel = patch.look
      ? `Look: ${patch.look}`
      : firstTarget
        ? `Updated ${prettyEntityName(firstTarget)}`
        : 'AI edit';
    appendOpEntry(br, {
      id: `op-${evId}`,
      at: evAt,
      by: 'ai',
      sceneIndex: st.sceneIndex,
      label: patch.summary || fallbackLabel,
      look: patch.look,
      ops: patch.ops,
    });
  }
  return {
    ...(nextPaintings ? { runtimePaintings: nextPaintings } : {}),
    overridesByProject: nextMap,
  };
}

export function applyLocalHistoryStep(
  st: StageMutationSlice,
  projectId: string | null,
  proj: StageProjectRef | null,
  op: 'undo' | 'redo' | 'scrub',
  cursor: number | null,
  isSessionDoc: boolean,
): StageMutationPatch | null {
  if (!projectId || isSessionDoc) return null;
  if (op === 'undo' && (st.authoringCanUndo || st.sessionCanUndo)) return null;
  if (op === 'redo' && (st.authoringCanRedo || st.sessionCanRedo)) return null;
  if (op === 'scrub' && st.sessionHistoryLength > 0) return null;

  const { nextMap, overrides: ov } = ensureProjectOverrides(st.overridesByProject, projectId, proj);
  const br = getOrCreateActiveBranch(ov, proj);
  if (op === 'undo') {
    if (br.cursor > 0) br.cursor -= 1;
  } else if (op === 'redo') {
    if (br.cursor < br.history.length) br.cursor += 1;
  } else if (op === 'scrub' && cursor !== null) {
    br.cursor = Math.max(0, Math.min(br.history.length, Math.round(cursor)));
  }

  let nextSceneIndex = st.sceneIndex;
  if (op !== 'scrub' && st.baseBook && !st.baseBook.renderModuleId) {
    const projected = projectBook(st.baseBook, 0, ov, null, st.runtimePaintings);
    nextSceneIndex = Math.max(0, Math.min(st.sceneIndex, Math.max(0, projected.scenes.length - 1)));
  }
  return { overridesByProject: nextMap, sceneIndex: nextSceneIndex };
}

export { reconcileKeyedValue, reconcileValue };
