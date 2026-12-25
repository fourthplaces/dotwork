// Pure named selectors over DotworkState.
// ALL derived views and filtering live here (Unplug frontend.md Rule 1).
// Every derived selector delegates to WeakMap-chained `memoize(...)` over its minimal
// true input slices so untouched Immer paths guarantee O(1) cache hits and `Object.is`
// referential stability across unrelated dispatches (e.g. 120Hz `canvas.transform` ticks).

import {
  DEFAULT_STYLE_KNOBS,
  isWorldPxRectSpace,
  normalizedBoxToStage,
} from '@dotwork/particle-host/protocol';
import type {
  BookDocument,
  Box,
  InspectorSection,
  NodeRef,
  RenderStyle,
  RenderedEntity,
} from '@dotwork/particle-host/protocol';
import {
  resolvePeerSelectionBoxes,
  type ResolvedPeerSelection,
} from '../session/peerSelection.ts';
import { findMountedArtifactEntry, resolvePcNodeByRuntimeId } from '../session/pcLayerTree.ts';
import type { DotworkState } from './state.ts';
import type { EditingScope } from '../domains/selection/state.ts';
import {
  getEngineCapabilities,
  getInspectorAdapter,
  getInspectorRegistryVersion,
  getPcStyleSchema,
} from './inspector.ts';
import { memoize } from './memo.ts';
import {
  buildMountedInterfaceSections,
  buildPcInspectorSections,
  enrichSectionsWithTokenSwatches,
  extractColorTokenSwatches,
} from '../session/pcInspector.ts';
import type { ProjectSummary } from '../domains/workspace/state.ts';
import type { ProjectOverrides, VariationBranch } from '../domains/stage/state.ts';
import {
  listBookEntities,
  projectBook,
  resolveActiveBranch,
  resolveBranchStateAtCursor,
} from '../domains/stage/projectBook.ts';
import { enrichSectionsWithPropertyStacks } from '../domains/stage/propResolution.ts';
import type { NoteItem } from '../domains/notes/state.ts';

export type EntityRow = RenderedEntity & {
  hidden: boolean;
  selected: boolean;
  focused: boolean;
};

export type ActiveScope =
  | { kind: 'pin'; pin: NoteItem; entityName: string | null }
  | { kind: 'focusedEntity'; entity: RenderedEntity }
  | { kind: 'selectedEntity'; entity: RenderedEntity }
  | { kind: 'project'; project: ProjectSummary };

const EMPTY_ENTITY_ROWS: EntityRow[] = [];
const EMPTY_EXTRA_BOXES: Array<{ id: string; label: string; box: Box }> = [];
const EMPTY_NOTES: NoteItem[] = [];
const EMPTY_PEER_SELECTIONS: ResolvedPeerSelection[] = [];
const EMPTY_SECTIONS: InspectorSection[] = [];
const EMPTY_STRINGS: string[] = [];

const memoActiveProject = memoize(
  (
    projects: DotworkState['workspace']['projects'],
    openProjectId: string | null,
  ): ProjectSummary | null =>
    openProjectId ? projects.find((p) => p.id === openProjectId) ?? null : null,
);

export const selectActiveProject = (s: DotworkState): ProjectSummary | null =>
  memoActiveProject(s.workspace.projects, s.workspace.openProjectId);

const memoActiveOverrides = memoize(
  (
    proj: ProjectSummary | null,
    existing: ProjectOverrides | undefined,
    isSessionDoc: boolean,
  ): ProjectOverrides => {
    const autoOnly =
      !proj?.pipeline?.canvas && Boolean(proj?.pipeline?.illustration || proj?.pipeline?.sketch);
    if (isSessionDoc) {
      // `.pc` session documents have ONE authoritative source (`.pc` on disk/server):
      // never overlay shadow `VariationBranch` history, knobs, look, overrides, or branch routing.
      return {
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
      };
    }
    return {
      look: existing?.look ?? proj?.defaultLook ?? 'brushed',
      knobs: { ...DEFAULT_STYLE_KNOBS, ...(existing?.knobs ?? {}) },
      hiddenEntityIds: existing?.hiddenEntityIds ?? [],
      entityTints: existing?.entityTints ?? {},
      entityTransforms: existing?.entityTransforms ?? {},
      designerPatches: existing?.designerPatches ?? [],
      canvasSource: existing?.canvasSource ?? (autoOnly ? 'auto' : 'crafted'),
      autoImageUrl:
        existing?.autoImageUrl ?? proj?.pipeline?.illustration ?? proj?.pipeline?.sketch ?? null,
      autoImageLabel: existing?.autoImageLabel ?? proj?.title ?? null,
      activeBranchId: existing?.activeBranchId ?? (autoOnly ? 'v1' : 'crafted'),
      branches: existing?.branches,
    };
  },
);

export const selectActiveOverrides = (s: DotworkState): ProjectOverrides => {
  const proj = selectActiveProject(s);
  const existing = proj ? s.stage.overridesByProject[proj.id] : undefined;
  return memoActiveOverrides(proj, existing, selectIsSessionUndoDoc(s));
};

const memoActiveBranch = memoize((ov: ProjectOverrides): VariationBranch => resolveActiveBranch(ov));

export const selectActiveBranch = (s: DotworkState): VariationBranch =>
  memoActiveBranch(selectActiveOverrides(s));

/** True when the active document is backed by a server `.pc` session (single authoritative undo). */
export const selectIsSessionUndoDoc = (s: DotworkState): boolean =>
  Boolean(s.stage.holdTransformRoute) ||
  Boolean(s.session.activePcPath) ||
  s.stage.sessionHistory.length > 0;

/** Canonical UI undo availability matching `stageEngine` `ui/historyUndone` routing 1:1. */
export const selectCanUndo = (s: DotworkState): boolean =>
  selectIsSessionUndoDoc(s)
    ? s.stage.authoringCanUndo || s.stage.sessionCanUndo
    : s.stage.authoringCanUndo || selectActiveBranch(s).cursor > 0;

/** Canonical UI redo availability matching `stageEngine` `ui/historyRedone` routing 1:1. */
export const selectCanRedo = (s: DotworkState): boolean => {
  if (selectIsSessionUndoDoc(s)) {
    return s.stage.authoringCanRedo || s.stage.sessionCanRedo;
  }
  const br = selectActiveBranch(s);
  return s.stage.authoringCanRedo || br.cursor < br.history.length;
};

const memoBranchStateAtCursor = memoize(
  (ov: ProjectOverrides, sceneIndex: number) => resolveBranchStateAtCursor(ov, sceneIndex),
);

const memoBaseEntities = memoize(
  (
    baseBook: DotworkState['stage']['baseBook'],
    sceneIndex: number,
    ov: ProjectOverrides,
    rects: DotworkState['stage']['rects'],
    runtimePaintings: DotworkState['stage']['runtimePaintings'],
    entities: DotworkState['stage']['entities'],
  ): RenderedEntity[] =>
    baseBook
      ? listBookEntities(baseBook, sceneIndex, ov, rects, runtimePaintings)
      : entities,
);

const memoEntityRow = memoize(
  (
    ent: RenderedEntity,
    hidden: boolean,
    selected: boolean,
    focused: boolean,
  ): EntityRow => ({
    ...ent,
    hidden,
    selected,
    focused,
  }),
);

const EMPTY_HIDDEN_IDS = new Set<string>();

function collectAuthoredHiddenHolds(
  holds: Record<string, unknown> | undefined,
  parentHidden: boolean,
  out: Set<string>,
): void {
  if (!holds || typeof holds !== 'object') return;
  for (const [id, raw] of Object.entries(holds)) {
    if (!raw || typeof raw !== 'object') continue;
    const h = raw as Record<string, unknown>;
    const isHidden =
      parentHidden ||
      h.visible === false ||
      (typeof h.alpha === 'number' && Number.isFinite(h.alpha) && h.alpha <= 0);
    if (isHidden) out.add(id);
    if (h.children && typeof h.children === 'object' && !Array.isArray(h.children)) {
      collectAuthoredHiddenHolds(h.children as Record<string, unknown>, isHidden, out);
    }
  }
}

const memoAuthoredHiddenIds = memoize(
  (baseBook: DotworkState['stage']['baseBook'], sceneIndex: number): Set<string> => {
    const scene = baseBook?.scenes?.[sceneIndex];
    if (!scene?.holds) return EMPTY_HIDDEN_IDS;
    const out = new Set<string>();
    collectAuthoredHiddenHolds(scene.holds as Record<string, unknown>, false, out);
    return out.size > 0 ? out : EMPTY_HIDDEN_IDS;
  },
);

const memoEntityRows = memoize(
  (
    source: RenderedEntity[],
    hiddenIds: Set<string>,
    authoredHiddenIds: Set<string>,
    selectedEntityId: string | null,
    focusedEntityId: string | null,
  ): EntityRow[] => {
    if (source.length === 0) return EMPTY_ENTITY_ROWS;
    return source.map((ent) =>
      memoEntityRow(
        ent,
        hiddenIds.has(ent.id) || authoredHiddenIds.has(ent.id),
        selectedEntityId === ent.id,
        focusedEntityId === ent.id,
      ),
    );
  },
);

export const selectEntityRows = (s: DotworkState): EntityRow[] => {
  const ov = selectActiveOverrides(s);
  const { hiddenIds } = memoBranchStateAtCursor(ov, s.stage.sceneIndex);
  const authoredHiddenIds = memoAuthoredHiddenIds(s.stage.baseBook, s.stage.sceneIndex);
  const source = memoBaseEntities(
    s.stage.baseBook,
    s.stage.sceneIndex,
    ov,
    s.stage.rects,
    s.stage.runtimePaintings,
    s.stage.entities,
  );
  return memoEntityRows(
    source,
    hiddenIds,
    authoredHiddenIds,
    s.selection.entityId,
    s.selection.focusedEntityId,
  );
};

const memoFindEntityById = memoize(
  (rows: EntityRow[], id: string | null): RenderedEntity | null =>
    id ? rows.find((e) => e.id === id) ?? null : null,
);

export const selectSelectedEntity = (s: DotworkState): RenderedEntity | null =>
  s.selection.entityId ? memoFindEntityById(selectEntityRows(s), s.selection.entityId) : null;

export const selectFocusedEntity = (s: DotworkState): RenderedEntity | null =>
  s.selection.focusedEntityId
    ? memoFindEntityById(selectEntityRows(s), s.selection.focusedEntityId)
    : null;

const memoNormToActiveSurfaceBox = memoize(
  (
    norm: Box,
    frames: DotworkState['canvas']['frames'],
    activeFrameId: string | null,
    stageSize: DotworkState['canvas']['size'],
  ): Box => {
    if (frames.length > 0) {
      const active = frames.find((f) => f.id === activeFrameId) ?? frames[0];
      if (active) {
        return {
          x: active.x + norm.x * active.width,
          y: active.y + norm.y * active.height,
          width: norm.width * active.width,
          height: norm.height * active.height,
        };
      }
    }
    return normalizedBoxToStage(norm, stageSize);
  },
);

const memoPcNodeLookup = memoize(
  (
    pcTree: DotworkState['session']['pcTree'],
    targetId: string,
    sceneIndex: number | undefined,
  ) => resolvePcNodeByRuntimeId(pcTree, targetId, sceneIndex),
);

/**
 * Single source of truth for resolving any selected/hovered node ID (`virtId`, `sourceId`,
 * slot anchor, or runtime entity ID) into a human-readable display name — never leaking raw
 * hex AST IDs when a Paperclip node name, component name, DOM `data-pc-name`, or tag exists.
 */
export function selectNodeDisplayLabel(
  s: DotworkState,
  targetId: string | null | undefined,
): string | null {
  if (!targetId) return null;

  const pcNode = memoPcNodeLookup(s.session.pcTree, targetId, s.stage.sceneIndex);
  if (pcNode) {
    if (pcNode.kind === 'insert') {
      return `slot ${pcNode.slotName ?? pcNode.label}${pcNode.slotState === 'fallback' ? ' (default)' : ''}`;
    }
    if (pcNode.label) return pcNode.label;
  }

  const vLayer = (s.stage.runtimeLayers ?? []).find((l) => l.id === targetId);
  if (vLayer?.name) return vLayer.name;

  const ent = memoFindEntityById(selectEntityRows(s), targetId);
  if (ent?.name) return ent.name;

  const inspected = s.stage.pcInspectedNode;
  if (inspected) {
    const afterScope = targetId.includes('::') ? targetId.slice(targetId.indexOf('::') + 2) : targetId;
    const dotted = afterScope.replace(/\//g, '.').replace(/@\d+(?=\.|$)/g, '');
    const leaf = dotted.includes('.') ? dotted.slice(dotted.lastIndexOf('.') + 1) : dotted;
    if (
      inspected.virtId === targetId ||
      inspected.virtId === dotted ||
      (inspected.sourceId && (inspected.sourceId === targetId || inspected.sourceId === leaf))
    ) {
      if (inspected.name) return inspected.name;
      if (inspected.tag) return inspected.tag;
    }
  }

  const rectLabel = s.stage.nodeRects[targetId]?.label;
  if (rectLabel) return rectLabel;

  return targetId;
}

const memoSurfacePcBox = memoize(
  (
    targetId: string,
    directBox: Box,
    resolvedId: string,
    label: string,
    color: string,
  ): { entity: RenderedEntity; box: Box } => ({
    entity: {
      id: resolvedId,
      name: label,
      color,
      dots: 0,
      indent: 0,
      bodyShape: null,
      at: [directBox.x, directBox.y],
      size: Math.max(directBox.width, directBox.height),
      isBackdrop: false,
      normRect: directBox,
    },
    box: directBox,
  }),
);

/** Resolve a Paperclip node (`virtId`, `sourceId`, slot anchor, or `frame:N`) into a canvas box for any `world-px` engine. */
function resolveSurfacePcBox(
  s: DotworkState,
  targetId: string | null,
): { entity: RenderedEntity; box: Box } | null {
  if (!targetId) return null;
  const proj = selectActiveProject(s);
  const caps = getEngineCapabilities(proj?.targetId);
  const usesWorldPx = isWorldPxRectSpace(caps ?? (proj ? { surfaceKind: proj.surfaceKind } : null));
  if (!usesWorldPx) return null;
  const pcNode = memoPcNodeLookup(s.session.pcTree, targetId, undefined);
  const runtimeId = s.selection.selectedRef?.runtimeId;
  const directBox =
    (runtimeId &&
    (s.selection.entityId === targetId ||
      s.selection.selectedRef?.sourceId === targetId ||
      s.selection.selectedRef?.virtId === targetId)
      ? s.stage.nodeRects[runtimeId]?.bounds ?? s.stage.rects[runtimeId]
      : undefined) ??
    s.stage.nodeRects[targetId]?.bounds ??
    s.stage.rects[targetId] ??
    (pcNode
      ? s.stage.nodeRects[pcNode.virtId]?.bounds ??
        s.stage.rects[pcNode.virtId] ??
        (pcNode.sourceId
          ? s.stage.nodeRects[pcNode.sourceId]?.bounds ?? s.stage.rects[pcNode.sourceId]
          : undefined)
      : undefined);
  if (!directBox) return null;
  const vLayer = !pcNode
    ? (s.stage.runtimeLayers ?? []).find((l) => l.id === targetId) ?? null
    : null;
  const label = selectNodeDisplayLabel(s, targetId) ?? targetId;
  return memoSurfacePcBox(
    targetId,
    directBox,
    pcNode?.virtId ?? targetId,
    label,
    vLayer?.color || '#6095ff',
  );
}

const memoEntityBoxPair = memoize(
  (entity: RenderedEntity, box: Box): { entity: RenderedEntity; box: Box } => ({ entity, box }),
);

/** Bounding box in stage pixel space for the currently selected entity. */
export const selectSelectedBox = (s: DotworkState): { entity: RenderedEntity; box: Box } | null => {
  const ent = selectSelectedEntity(s);
  if (!ent) {
    return resolveSurfacePcBox(s, s.selection.entityId);
  }
  const { hiddenIds } = memoBranchStateAtCursor(selectActiveOverrides(s), s.stage.sceneIndex);
  if (hiddenIds.has(ent.id)) return null;

  const norm = s.stage.rects[ent.id] ?? ent.normRect;
  if (!norm) return null;
  const box = memoNormToActiveSurfaceBox(
    norm,
    s.canvas.frames,
    s.canvas.activeFrameId,
    s.canvas.size,
  );
  return memoEntityBoxPair(ent, box);
};

const memoDefaultNodeRef = memoize(
  (targetId: string, id: string): NodeRef => ({
    targetId,
    surfaceId: 'main',
    mountPath: [],
    runtimeId: id,
    virtId: id,
    sourceId: id,
  }),
);

/** Canonical derived `NodeRef` for the active selection (single source of truth across Stage & ToolsLayer). */
export const selectSelectedRef = (s: DotworkState): NodeRef | null => {
  const stored = s.selection.selectedRef;
  if (stored && stored.mountPath.length > 0) {
    return stored;
  }
  const id = selectSelectedBox(s)?.entity.id ?? s.selection.entityId;
  if (!id) return null;
  if (stored && (stored.virtId === id || stored.runtimeId === id)) {
    return stored;
  }
  const proj = selectActiveProject(s);
  const caps = getEngineCapabilities(proj?.targetId);
  return memoDefaultNodeRef(proj?.targetId ?? caps?.targetId ?? 'unknown', id);
};

export function sameNodeRef(a: NodeRef | null, b: NodeRef | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    a.targetId === b.targetId &&
    a.surfaceId === b.surfaceId &&
    a.runtimeId === b.runtimeId &&
    a.virtId === b.virtId &&
    a.sourceId === b.sourceId &&
    a.mountPath.length === b.mountPath.length &&
    a.mountPath.every((seg, i) => seg === b.mountPath[i])
  );
}

const memoExtraSelectedBoxes = memoize(
  (
    ids: DotworkState['selection']['entityIds'],
    hiddenIds: Set<string>,
    entities: DotworkState['stage']['entities'],
    rects: DotworkState['stage']['rects'],
    nodeRects: DotworkState['stage']['nodeRects'],
    frames: DotworkState['canvas']['frames'],
    activeFrameId: string | null,
    canvasSize: DotworkState['canvas']['size'],
    proj: ProjectSummary | null,
    pcTree: DotworkState['session']['pcTree'],
    sceneIndex: number,
    runtimeLayers: DotworkState['stage']['runtimeLayers'],
    pcInspectedNode: DotworkState['stage']['pcInspectedNode'],
    selectedRef: DotworkState['selection']['selectedRef'],
    selectedEntityId: string | null,
    entityRows: EntityRow[],
    registryVersion: number,
  ): Array<{ id: string; label: string; box: Box }> => {
    void registryVersion;
    if (ids.length <= 1) return EMPTY_EXTRA_BOXES;
    const caps = getEngineCapabilities(proj?.targetId);
    const usesWorldPx = isWorldPxRectSpace(caps ?? (proj ? { surfaceKind: proj.surfaceKind } : null));
    const out: Array<{ id: string; label: string; box: Box }> = [];
    for (let i = 1; i < ids.length; i += 1) {
      const id = ids[i]!;
      const ent = entities.find((e) => e.id === id);
      if (ent) {
        if (hiddenIds.has(ent.id)) continue;
        const norm = rects[ent.id] ?? ent.normRect;
        if (!norm) continue;
        out.push({
          id: ent.id,
          label: ent.name,
          box: memoNormToActiveSurfaceBox(norm, frames, activeFrameId, canvasSize),
        });
      } else if (usesWorldPx) {
        const pcNode = memoPcNodeLookup(pcTree, id, undefined);
        const runtimeId = selectedRef?.runtimeId;
        const directBox =
          (runtimeId &&
          (selectedEntityId === id ||
            selectedRef?.sourceId === id ||
            selectedRef?.virtId === id)
            ? nodeRects[runtimeId]?.bounds ?? rects[runtimeId]
            : undefined) ??
          nodeRects[id]?.bounds ??
          rects[id] ??
          (pcNode
            ? nodeRects[pcNode.virtId]?.bounds ??
              rects[pcNode.virtId] ??
              (pcNode.sourceId
                ? nodeRects[pcNode.sourceId]?.bounds ?? rects[pcNode.sourceId]
                : undefined)
            : undefined);
        if (directBox) {
          const pcNodeForLabel = memoPcNodeLookup(pcTree, id, sceneIndex);
          const vLayer = (runtimeLayers ?? []).find((l) => l.id === id);
          const row = memoFindEntityById(entityRows, id);
          const label =
            (pcNodeForLabel
              ? pcNodeForLabel.kind === 'insert'
                ? `slot ${pcNodeForLabel.slotName ?? pcNodeForLabel.label}${pcNodeForLabel.slotState === 'fallback' ? ' (default)' : ''}`
                : pcNodeForLabel.label
              : null) ||
            vLayer?.name ||
            row?.name ||
            (pcInspectedNode && (pcInspectedNode.virtId === id || pcInspectedNode.sourceId === id)
              ? pcInspectedNode.name || pcInspectedNode.tag
              : null) ||
            nodeRects[id]?.label ||
            id;
          out.push({ id, label, box: directBox });
        }
      }
    }
    return out.length > 0 ? out : EMPTY_EXTRA_BOXES;
  },
);

/** Secondary boxes in stage pixel space when Batch/AI multi-selection (`entityIds.length > 1`) is active. */
export const selectExtraSelectedBoxes = (
  s: DotworkState,
): Array<{ id: string; label: string; box: Box }> => {
  const ids = s.selection.entityIds;
  if (ids.length <= 1) return EMPTY_EXTRA_BOXES;
  const ov = selectActiveOverrides(s);
  const { hiddenIds } = memoBranchStateAtCursor(ov, s.stage.sceneIndex);
  return memoExtraSelectedBoxes(
    ids,
    hiddenIds,
    s.stage.entities,
    s.stage.rects,
    s.stage.nodeRects,
    s.canvas.frames,
    s.canvas.activeFrameId,
    s.canvas.size,
    selectActiveProject(s),
    s.session.pcTree,
    s.stage.sceneIndex,
    s.stage.runtimeLayers,
    s.stage.pcInspectedNode,
    s.selection.selectedRef,
    s.selection.entityId,
    selectEntityRows(s),
    getInspectorRegistryVersion(),
  );
};

/** Hover preview box in stage pixel space (only when hovering a different entity than selected). */
export const selectHighlightedBox = (
  s: DotworkState,
): { entity: RenderedEntity; box: Box } | null => {
  const hoverId = s.selection.hoveredEntityId;
  if (!hoverId || hoverId === s.selection.entityId || s.selection.entityIds.includes(hoverId)) {
    return null;
  }
  const ent = s.stage.entities.find((e) => e.id === hoverId);
  if (!ent) {
    return resolveSurfacePcBox(s, hoverId);
  }
  const { hiddenIds } = memoBranchStateAtCursor(selectActiveOverrides(s), s.stage.sceneIndex);
  if (hiddenIds.has(ent.id)) return null;
  const norm = s.stage.rects[ent.id] ?? ent.normRect;
  if (!norm) return null;
  const box = memoNormToActiveSurfaceBox(
    norm,
    s.canvas.frames,
    s.canvas.activeFrameId,
    s.canvas.size,
  );
  return memoEntityBoxPair(ent, box);
};

const memoPeerSelectionBoxes = memoize(
  (
    proj: ProjectSummary | null,
    beaconAuthorId: string | null,
    rawCollaborators: DotworkState['session']['collaborators'],
    rects: DotworkState['stage']['rects'],
    pcInterface: DotworkState['stage']['pcInterface'],
    entities: DotworkState['stage']['entities'],
    stageSize: DotworkState['canvas']['size'],
    localActivePcPath: string | null,
    registryVersion: number,
  ): ResolvedPeerSelection[] => {
    void registryVersion;
    if (rawCollaborators.length === 0) return EMPTY_PEER_SELECTIONS;
    const collaborators = beaconAuthorId
      ? rawCollaborators.filter((c) => c.id !== beaconAuthorId)
      : rawCollaborators;
    if (collaborators.length === 0) return EMPTY_PEER_SELECTIONS;
    const out = resolvePeerSelectionBoxes({
      collaborators,
      rects,
      pcInterface,
      entities,
      isSurfaceEngine: isWorldPxRectSpace(
        getEngineCapabilities(proj?.targetId) ?? (proj ? { surfaceKind: proj.surfaceKind } : null),
      ),
      stageSize,
      localActivePcPath,
    });
    return out.length > 0 ? out : EMPTY_PEER_SELECTIONS;
  },
);

/** Live collaborator selection boxes in stage pixel space (shared identically by humans and AI). */
export const selectPeerSelectionBoxes = (s: DotworkState): ResolvedPeerSelection[] =>
  memoPeerSelectionBoxes(
    selectActiveProject(s),
    s.session.activeBeacon?.authorId ?? null,
    s.session.collaborators,
    s.stage.rects,
    s.stage.pcInterface,
    s.stage.entities,
    s.canvas.size,
    s.session.activePcPath,
    getInspectorRegistryVersion(),
  );

const memoActiveScope = memoize(
  (
    proj: ProjectSummary | null,
    pinId: string | null,
    notesItems: DotworkState['notes']['items'],
    showCompleted: boolean,
    entities: DotworkState['stage']['entities'],
    focused: RenderedEntity | null,
    selected: RenderedEntity | null,
  ): ActiveScope | null => {
    if (!proj) return null;
    if (pinId) {
      const pin = notesItems.find((n) => n.id === pinId);
      if (pin && (!pin.resolved || showCompleted)) {
        const entityName = pin.entityId
          ? entities.find((e) => e.id === pin.entityId)?.name ?? pin.entityId
          : null;
        return { kind: 'pin', pin, entityName };
      }
    }
    if (focused) return { kind: 'focusedEntity', entity: focused };
    if (selected) return { kind: 'selectedEntity', entity: selected };
    return { kind: 'project', project: proj };
  },
);

export const selectActiveScope = (s: DotworkState): ActiveScope | null =>
  memoActiveScope(
    selectActiveProject(s),
    s.selection.pinId,
    s.notes.items,
    s.notes.showCompleted,
    s.stage.entities,
    selectFocusedEntity(s),
    selectSelectedEntity(s),
  );

const memoScopedNotes = memoize(
  (
    proj: ProjectSummary | null,
    notesItems: DotworkState['notes']['items'],
    showCompleted: boolean,
    scope: ActiveScope | null,
  ): NoteItem[] => {
    if (!proj) return EMPTY_NOTES;
    const all = notesItems.filter(
      (n) => n.projectId === proj.id && (showCompleted || !n.resolved),
    );
    if (!scope || scope.kind === 'project') return all.length > 0 ? all : EMPTY_NOTES;
    if (scope.kind === 'pin') return [scope.pin];
    const eid = scope.entity.id;
    const filtered = all.filter((n) => n.entityId === eid);
    return filtered.length > 0 ? filtered : EMPTY_NOTES;
  },
);

export const selectScopedNotes = (s: DotworkState): NoteItem[] =>
  memoScopedNotes(
    selectActiveProject(s),
    s.notes.items,
    s.notes.showCompleted,
    selectActiveScope(s),
  );

function normalizePcPinFile(path?: string | null): string {
  return (path ?? '')
    .trim()
    .replace(/\\/g, '/')
    .replace(/^\/+/, '')
    .replace(/^pc\//, '');
}

const memoVisiblePins = memoize(
  (
    projectId: string | null,
    notesItems: DotworkState['notes']['items'],
    showCompleted: boolean,
    activePcFile: string,
  ): NoteItem[] => {
    if (!projectId) return EMPTY_NOTES;
    const out = notesItems.filter((n) => {
      if (n.projectId !== projectId || !n.pin) return false;
      if (!showCompleted && n.resolved) return false;
      // Scope file-anchored pins strictly to the active `.pc` page so pins from other pages
      // never bleed onto the current canvas.
      if (activePcFile && n.anchor && 'file' in n.anchor) {
        const anchorFile = normalizePcPinFile(n.anchor.file);
        if (anchorFile && anchorFile !== activePcFile) return false;
      }
      return true;
    });
    return out.length > 0 ? out : EMPTY_NOTES;
  },
);

export const selectVisiblePins = (s: DotworkState): NoteItem[] => {
  const proj = selectActiveProject(s);
  if (!proj) return EMPTY_NOTES;
  const activePcFile = normalizePcPinFile(
    s.session.activePcPath ?? s.stage.pcInterface?.entry ?? proj.pcPath,
  );
  return memoVisiblePins(proj.id, s.notes.items, s.notes.showCompleted, activePcFile);
};

const memoProjectSources = memoize(
  (items: DotworkState['sources']['items'], pid: string | null) =>
    items.filter((src) => !src.projectId || src.projectId === pid),
);

export const selectProjectSources = (s: DotworkState) =>
  memoProjectSources(s.sources.items, s.workspace.openProjectId);

const memoProjectEscalations = memoize(
  (escalations: DotworkState['designer']['escalations'], pid: string | null) =>
    escalations.filter((e) => e.projectId === pid && e.status === 'open'),
);

export const selectProjectEscalations = (s: DotworkState) =>
  memoProjectEscalations(s.designer.escalations, s.workspace.openProjectId);

const memoProjectedBook = memoize(
  (
    baseBook: DotworkState['stage']['baseBook'],
    sceneIndex: number,
    ov: ProjectOverrides,
    focusedEntityId: string | null,
    runtimePaintings: DotworkState['stage']['runtimePaintings'],
  ): BookDocument | null => {
    if (!baseBook) return null;
    return projectBook(baseBook, sceneIndex, ov, focusedEntityId, runtimePaintings);
  },
);

/**
 * Pure projection of the open project's Book + Studio overrides + Focus isolation
 * into a standard production BookDocument for the encapsulated renderer.
 */
export const selectProjectedBook = (s: DotworkState): BookDocument | null =>
  memoProjectedBook(
    s.stage.baseBook,
    s.stage.sceneIndex,
    selectActiveOverrides(s),
    s.selection.focusedEntityId,
    s.stage.runtimePaintings,
  );

/**
 * Pure projection of the open project's authored Book + committed local overrides
 * at the active branch cursor, explicitly excluding transient inspection focus isolation.
 * Used for offline Scene JSON export so exported documents include all local edits.
 */
export const selectAuthoredBook = (s: DotworkState): BookDocument | null =>
  memoProjectedBook(
    s.stage.baseBook,
    s.stage.sceneIndex,
    selectActiveOverrides(s),
    null,
    s.stage.runtimePaintings,
  );

/**
 * Pure read-only projection of a local offline branch at an explicit `cursor` without
 * mutating the authoritative editing cursor or undo/redo history.
 */
export const selectBookAndStyleAtCursor = (
  s: DotworkState,
  cursor: number,
): { document: BookDocument | null; style: RenderStyle; sceneIndex: number } => {
  const baseOv = selectActiveOverrides(s);
  const activeBranch = resolveActiveBranch(baseOv);
  const clamped = Math.max(0, Math.min(activeBranch.history.length, Math.trunc(cursor)));
  const previewBranch: VariationBranch = { ...activeBranch, cursor: clamped };
  const previewBranches: Record<string, VariationBranch> = {
    ...(baseOv.branches ?? {}),
    [activeBranch.id]: previewBranch,
  };
  const previewOv: ProjectOverrides = {
    ...baseOv,
    activeBranchId: activeBranch.id,
    branches: previewBranches,
  };
  const sceneIndex = s.stage.sceneIndex;
  const document = s.stage.baseBook
    ? projectBook(
        s.stage.baseBook,
        sceneIndex,
        previewOv,
        s.selection.focusedEntityId,
        s.stage.runtimePaintings,
      )
    : null;
  const { branch, look, styleOverrides } = resolveBranchStateAtCursor(previewOv, sceneIndex);
  const effectiveLook = look || 'brushed';
  const style: RenderStyle =
    Object.keys(styleOverrides).length > 0
      ? { look: effectiveLook, knobs: branch.knobs, overrides: styleOverrides }
      : { look: effectiveLook, knobs: branch.knobs };
  return { document, style, sceneIndex };
};

const memoRenderStyle = memoize(
  (ov: ProjectOverrides, sceneIndex: number): RenderStyle => {
    const { branch, look, styleOverrides } = memoBranchStateAtCursor(ov, sceneIndex);
    const effectiveLook = look || 'brushed';
    return Object.keys(styleOverrides).length > 0
      ? { look: effectiveLook, knobs: branch.knobs, overrides: styleOverrides }
      : { look: effectiveLook, knobs: branch.knobs };
  },
);

export const selectRenderStyle = (s: DotworkState): RenderStyle =>
  memoRenderStyle(selectActiveOverrides(s), s.stage.sceneIndex);

/** Active Component Workshop scope when `selection.scopeStack` top is a `'component'` frame. */
export const selectActiveComponentScope = (s: DotworkState): EditingScope | null => {
  const stack = s.selection.scopeStack;
  const top = stack.length > 0 ? stack[stack.length - 1] : null;
  return top?.kind === 'component' ? top : null;
};

const memoActiveVariantCombo = memoize(
  (
    compScope: EditingScope | null,
    playtestVariants: NonNullable<DotworkState['stage']['playtest']>['variants'] | undefined,
    activeDocVariants: string[],
  ): string[] => {
    if (compScope) {
      const merged = Array.from(
        new Set([...(compScope.activeVariants ?? []), ...activeDocVariants]),
      );
      return merged.length > 0 ? merged : EMPTY_STRINGS;
    }
    const activeFlags = (playtestVariants ?? [])
      .filter((v) => v.active && v.kind === 'flag')
      .map((v) => v.id);
    if (activeFlags.length > 0) return activeFlags;
    return activeDocVariants.length > 0 ? activeDocVariants : EMPTY_STRINGS;
  },
);

/**
 * Single canonical source of truth for the active Paperclip variant combo used across
 * `RightPanel`, `DotworkStudio`, `pcSyncEngine`, and `Stage`:
 * - Inside a Component Workshop: component-local `activeVariants` + any global `activeDocVariants`.
 * - Outside: active `playtest.variants` flags (if any), else global `activeDocVariants`.
 */
export const selectActiveVariantCombo = (s: DotworkState): string[] =>
  memoActiveVariantCombo(
    selectActiveComponentScope(s),
    s.stage.playtest?.variants,
    s.stage.activeDocVariants,
  );

/** Build `{ root, scope }` payload for `ui/componentScopeEntered` from granular store slices (no full-state subscription). */
export function buildComponentScopeFromParts(
  parts: {
    pcTree: DotworkState['session']['pcTree'];
    pcInterface: DotworkState['stage']['pcInterface'];
    entityRows: EntityRow[];
    project: ProjectSummary | null;
  },
  componentName: string,
  options?: {
    componentSourceId?: string | null;
    returnEntityId?: string | null;
    activeVariants?: string[];
  },
): { root: EditingScope; scope: EditingScope } | null {
  const { pcTree, pcInterface, entityRows, project } = parts;
  if (!pcTree) return null;
  const bareName = componentName.includes('.')
    ? componentName.slice(componentName.lastIndexOf('.') + 1)
    : componentName;
  const compNode = pcTree.nodes.find(
    (n) =>
      n.kind === 'component' &&
      !n.isDocumentRoot &&
      ((options?.componentSourceId && n.sourceId === options.componentSourceId) ||
        n.label === componentName ||
        n.label === bareName),
  );
  if (!compNode) return null;

  const compIface =
    pcInterface?.components?.find((c) => c.name === compNode.label && !c.isDocumentRoot) ?? null;
  const rowIdsLower = new Map(entityRows.map((r) => [r.id.toLowerCase(), r.id]));

  let liveInstanceEntityId: string | null = null;
  let instanceCount = 0;
  const scanInstances = (nodes: typeof pcTree.nodes) => {
    for (const n of nodes) {
      const refBare = n.componentRef
        ? n.componentRef.includes('.')
          ? n.componentRef.slice(n.componentRef.lastIndexOf('.') + 1)
          : n.componentRef
        : null;
      if (
        (n.kind === 'instance' || n.kind === 'component') &&
        (n.componentRef === compNode.label ||
          refBare === compNode.label ||
          (compNode.sourceId && n.componentSourceId === compNode.sourceId))
      ) {
        instanceCount += 1;
        const hit = rowIdsLower.get(n.label.toLowerCase());
        if (hit && !liveInstanceEntityId) liveInstanceEntityId = hit;
      }
      if (n.children?.length) scanInstances(n.children);
    }
  };
  scanInstances(pcTree.nodes);

  // If entered from a specific live instance id (e.g. "boat"), prefer that exact instance id
  const retLower = options?.returnEntityId?.toLowerCase();
  if (retLower && rowIdsLower.has(retLower)) {
    liveInstanceEntityId = rowIdsLower.get(retLower)!;
  }

  const graphUsageCount = pcInterface?.componentUsages?.[compNode.label]?.length ?? 0;
  const rootTargetId = project?.targetId ?? pcTree.target ?? 'any';
  const rootEntry = pcTree.entry ?? project?.pcPath ?? '';
  const root: EditingScope = {
    kind: 'document',
    instanceVirtId: null,
    artifactKey: null,
    targetId: rootTargetId,
    label: project?.title ?? rootEntry ?? 'Canvas',
    sourceFile: rootEntry,
    readOnly: false,
    usageCount: 1,
  };
  const scope: EditingScope = {
    kind: 'component',
    instanceVirtId: compNode.virtId,
    artifactKey: null,
    targetId: compIface?.target ?? rootTargetId,
    label: compNode.label,
    sourceFile: compIface?.file ?? compNode.sourceFile ?? rootEntry,
    readOnly: Boolean(compIface?.readOnly),
    usageCount: Math.max(instanceCount, graphUsageCount),
    componentName: compNode.label,
    componentVirtId: compNode.virtId,
    componentSourceId: compNode.sourceId ?? null,
    returnEntityId: options?.returnEntityId ?? liveInstanceEntityId ?? null,
    liveInstanceEntityId,
    viewMode: 'context',
    activeVariants: options?.activeVariants ? [...options.activeVariants] : [],
  };
  return { root, scope };
}

/** Build `{ root, scope }` payload for `ui/componentScopeEntered` from canonical Studio state. */
export function buildComponentScope(
  s: DotworkState,
  componentName: string,
  options?: {
    componentSourceId?: string | null;
    returnEntityId?: string | null;
    activeVariants?: string[];
  },
): { root: EditingScope; scope: EditingScope } | null {
  return buildComponentScopeFromParts(
    {
      pcTree: s.session.pcTree,
      pcInterface: s.stage.pcInterface,
      entityRows: selectEntityRows(s),
      project: selectActiveProject(s),
    },
    componentName,
    options,
  );
}

const memoColorTokenSwatches = memoize((pcInterface: DotworkState['stage']['pcInterface']) =>
  extractColorTokenSwatches(pcInterface),
);

const memoBaseInspectorSections = memoize(
  (
    hostSections: InspectorSection[],
    activeCompScope: EditingScope | null,
    targetId: string | null,
    activeProjectTargetId: string | undefined,
    baseBook: DotworkState['stage']['baseBook'],
    sceneIndex: number,
    ov: ProjectOverrides,
    runtimePaintings: DotworkState['stage']['runtimePaintings'],
    registryVersion: number,
  ): InspectorSection[] => {
    void registryVersion;
    const adapter = getInspectorAdapter(activeProjectTargetId);
    if (activeCompScope) {
      return EMPTY_SECTIONS;
    }
    if (targetId && baseBook && adapter) {
      const projected = memoProjectedBook(baseBook, sceneIndex, ov, null, runtimePaintings)!;
      const style = memoRenderStyle(ov, sceneIndex);
      const canvasTransitionSummary = hostSections.find((sec) => sec.role === 'transition')?.summary;
      const entitySections = adapter.inspect(projected, sceneIndex, style, targetId, {
        canvasTransitionSummary,
      });
      const hasEntityTransition = entitySections.some((sec) => sec.role === 'transition');
      return hasEntityTransition
        ? entitySections
        : [...entitySections, ...hostSections.filter((sec) => sec.role === 'transition')];
    }
    if (hostSections.length > 0) {
      return targetId
        ? hostSections
        : hostSections.filter((sec) => sec.scope !== 'entity' && !sec.targetId);
    }
    if (baseBook && adapter) {
      const projected = memoProjectedBook(baseBook, sceneIndex, ov, null, runtimePaintings)!;
      const style = memoRenderStyle(ov, sceneIndex);
      return adapter.inspect(projected, sceneIndex, style, null);
    }
    return EMPTY_SECTIONS;
  },
);

const memoEnrichedInspectorSections = memoize(
  (
    baseSections: InspectorSection[],
    pcInterface: DotworkState['stage']['pcInterface'],
    mountedArtifacts: DotworkState['stage']['mountedArtifacts'],
    scopeStack: DotworkState['selection']['scopeStack'],
    selectedRef: DotworkState['selection']['selectedRef'],
    pcTree: DotworkState['session']['pcTree'],
    pcInspectedNode: DotworkState['stage']['pcInspectedNode'],
    targetId: string | null,
    isVirtualLayerSelected: boolean,
    activeProjectTargetId: string | undefined,
    selectedLabel: string | null,
    inspectedComputed: DotworkState['stage']['computedByVirtId'][string] | null,
    computedSelectionRev: number,
    registryVersion: number,
  ): InspectorSection[] => {
    void registryVersion;
    const tokenSwatches = memoColorTokenSwatches(pcInterface);
    const activeDrilledScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1] : null;
    const callSiteArgs: Record<string, unknown> = {};
    const rawCallSiteArgs =
      (pcInspectedNode?.args && Object.keys(pcInspectedNode.args).length > 0
        ? pcInspectedNode.args
        : activeDrilledScope?.callSiteArgs) ?? null;
    if (rawCallSiteArgs) {
      for (const [k, ev] of Object.entries(rawCallSiteArgs)) {
        callSiteArgs[k] = ev?.value;
      }
    }

    let mountSections: InspectorSection[] = EMPTY_SECTIONS;
    if (activeDrilledScope?.artifactKey && mountedArtifacts[activeDrilledScope.artifactKey]) {
      mountSections = buildMountedInterfaceSections(
        mountedArtifacts[activeDrilledScope.artifactKey]!,
        callSiteArgs,
        true,
        tokenSwatches,
      );
    } else if (targetId && Object.keys(mountedArtifacts).length > 0) {
      const outerMountId = targetId.includes('::')
        ? targetId.split('::')[0]!
        : selectedRef?.mountPath.length
          ? selectedRef.mountPath[0]!
          : targetId;
      const selNode = memoPcNodeLookup(pcTree, outerMountId, undefined);
      const compName =
        selNode?.componentRef ?? selNode?.tagType ?? pcInspectedNode?.tag ?? null;
      const matched = findMountedArtifactEntry(mountedArtifacts, compName)?.[1] ?? null;
      if (matched) {
        mountSections = buildMountedInterfaceSections(matched, callSiteArgs, false, tokenSwatches);
      }
    }

    const activePcNode = !targetId || isVirtualLayerSelected ? null : pcInspectedNode;
    const activeStyleTarget =
      (scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]!.targetId : null) ??
      activeProjectTargetId ??
      pcInterface?.target ??
      null;
    const existingControlIds = new Set<string>();
    for (const sec of mountSections) {
      for (const ctrl of sec.controls) existingControlIds.add(ctrl.id);
    }
    for (const sec of baseSections) {
      for (const ctrl of sec.controls) existingControlIds.add(ctrl.id);
    }
    const pcSections =
      !isVirtualLayerSelected && pcInterface
        ? buildPcInspectorSections(pcInterface, activePcNode, {
            selectedLabel,
            existingControlIds,
          })
        : EMPTY_SECTIONS;

    const styleSchema = getPcStyleSchema(activeStyleTarget);
    const rawEngineStyleSections =
      targetId && !isVirtualLayerSelected && styleSchema && pcInspectedNode
        ? styleSchema.buildSections({
            node: pcInspectedNode,
            iface: pcInterface,
            tokenSwatches,
            computed: inspectedComputed,
          })
        : EMPTY_SECTIONS;

    // Respect `@editableStyleGroups(...)` on external declaration-only components so the Design
    // tab only surfaces editable wrapper style groups (e.g. layout/spacing/sizing) and never
    // offers visual controls (fill/border/typography/effects) that cannot style library internals.
    const allowedStyleGroups =
      pcInspectedNode?.isExternal &&
      Array.isArray(pcInspectedNode.editableStyleGroups) &&
      pcInspectedNode.editableStyleGroups.length > 0
        ? new Set(
            pcInspectedNode.editableStyleGroups.flatMap((g) => {
              const norm = g.trim().toLowerCase();
              if (norm === 'sizing') return ['sizing', 'size'];
              if (norm === 'layout') return ['layout', 'position'];
              if (norm === 'appearance') return ['appearance', 'fill', 'border'];
              return [norm];
            }),
          )
        : null;
    const engineStyleSections = allowedStyleGroups
      ? rawEngineStyleSections.filter((sec) => {
          const tail = sec.id.split('.').pop()?.toLowerCase() ?? '';
          return allowedStyleGroups.has(tail);
        })
      : rawEngineStyleSections;

    const rawMerged =
      mountSections.length > 0 || pcSections.length > 0 || engineStyleSections.length > 0
        ? [...mountSections, ...pcSections, ...engineStyleSections, ...baseSections]
        : baseSections;
    if (rawMerged.length === 0) return EMPTY_SECTIONS;

    const seenSectionIds = new Set<string>();
    const merged = rawMerged.filter((sec) => {
      if (seenSectionIds.has(sec.id)) return false;
      seenSectionIds.add(sec.id);
      return true;
    });
    const enrichedSwatches = enrichSectionsWithTokenSwatches(
      merged,
      tokenSwatches,
      pcInterface?.tokens,
    );
    return enrichSectionsWithPropertyStacks(enrichedSwatches, activePcNode, inspectedComputed, {
      expectedSelectionRev: computedSelectionRev,
    });
  },
);

const memoApplyLiveOverrides = memoize(
  (
    enriched: InspectorSection[],
    liveOverrides: DotworkState['stage']['liveControlOverrides'],
    pcInterface: DotworkState['stage']['pcInterface'],
    targetId: string | null,
  ): InspectorSection[] => {
    if (!liveOverrides || Object.keys(liveOverrides).length === 0) {
      return enriched;
    }
    const tokenSwatches = memoColorTokenSwatches(pcInterface);
    const swatchHexByRef = new Map<string, string>();
    for (const sw of tokenSwatches) {
      swatchHexByRef.set(sw.ref, sw.value);
    }
    let anyChanged = false;
    const nextSections = enriched.map((sec) => {
      const secTarget = sec.targetId ?? targetId ?? '';
      let changed = false;
      const nextControls = sec.controls.map((ctrl) => {
        const ov =
          liveOverrides[`${secTarget}|${ctrl.id}`] ??
          (targetId ? liveOverrides[`${targetId}|${ctrl.id}`] : undefined) ??
          liveOverrides[`|${ctrl.id}`];
        if (!ov) return ctrl;
        const v = ov.value;
        if (ctrl.kind === 'slider' && typeof v === 'number' && Number.isFinite(v)) {
          changed = true;
          return { ...ctrl, value: v };
        }
        if (ctrl.kind === 'angle' && typeof v === 'number' && Number.isFinite(v)) {
          changed = true;
          return { ...ctrl, value: v };
        }
        if (ctrl.kind === 'number' && (typeof v === 'number' || typeof v === 'string')) {
          changed = true;
          return { ...ctrl, value: v };
        }
        if (ctrl.kind === 'color' && typeof v === 'string') {
          const trimmed = v.trim();
          const resolvedColor = swatchHexByRef.get(trimmed) ?? (trimmed || ctrl.value);
          changed = true;
          return { ...ctrl, value: resolvedColor };
        }
        if (ctrl.kind === 'toggle' && typeof v === 'boolean') {
          changed = true;
          return { ...ctrl, value: v };
        }
        if (ctrl.kind === 'select' && typeof v === 'string') {
          changed = true;
          return { ...ctrl, value: v };
        }
        if (ctrl.kind === 'text' && typeof v === 'string') {
          changed = true;
          return { ...ctrl, value: v };
        }
        return ctrl;
      });
      if (changed) {
        anyChanged = true;
        return { ...sec, controls: nextControls };
      }
      return sec;
    });
    return anyChanged ? nextSections : enriched;
  },
);

export const selectInspectorSections = (s: DotworkState): InspectorSection[] => {
  const registryVersion = getInspectorRegistryVersion();
  const activeCompScope = selectActiveComponentScope(s);
  const targetId = s.selection.focusedEntityId ?? s.selection.entityId ?? null;
  const activeProject = selectActiveProject(s);
  const ov = selectActiveOverrides(s);

  const baseSections = memoBaseInspectorSections(
    s.stage.renderInspectorSections,
    activeCompScope,
    targetId,
    activeProject?.targetId,
    s.stage.baseBook,
    s.stage.sceneIndex,
    ov,
    s.stage.runtimePaintings,
    registryVersion,
  );

  const isVirtualLayerSelected = Boolean(
    targetId && (s.stage.runtimeLayers ?? []).some((l) => l.id === targetId),
  );
  const selectedLabel = selectNodeDisplayLabel(s, targetId);
  const inspectedComputed = s.stage.pcInspectedNode
    ? (s.stage.computedByVirtId[s.stage.pcInspectedNode.virtId] ??
        (s.stage.pcInspectedNode.sourceId
          ? s.stage.computedByVirtId[s.stage.pcInspectedNode.sourceId]
          : undefined) ??
        null)
    : null;

  const enriched = memoEnrichedInspectorSections(
    baseSections,
    s.stage.pcInterface,
    s.stage.mountedArtifacts,
    s.selection.scopeStack,
    s.selection.selectedRef,
    s.session.pcTree,
    s.stage.pcInspectedNode,
    targetId,
    isVirtualLayerSelected,
    activeProject?.targetId,
    selectedLabel,
    inspectedComputed,
    s.stage.computedSelectionRev,
    registryVersion,
  );

  return memoApplyLiveOverrides(
    enriched,
    s.stage.liveControlOverrides,
    s.stage.pcInterface,
    targetId,
  );
};

export const selectIsPending = (s: DotworkState): boolean =>
  Object.keys(s.store.pending).length > 0 || s.designer.turn !== null;

const EMPTY_MULTI_SELECTED_ITEMS: Array<{ id: string; label: string; badge: string | null }> = [];

const memoMultiSelectedItems = memoize(
  (
    ids: DotworkState['selection']['entityIds'],
    pcTree: DotworkState['session']['pcTree'],
    sceneIndex: number,
    runtimeLayers: DotworkState['stage']['runtimeLayers'],
    entityRows: EntityRow[],
    pcInspectedNode: DotworkState['stage']['pcInspectedNode'],
    nodeRects: DotworkState['stage']['nodeRects'],
  ): Array<{ id: string; label: string; badge: string | null }> => {
    if (ids.length <= 1) return EMPTY_MULTI_SELECTED_ITEMS;
    return ids.map((id) => {
      const node = memoPcNodeLookup(pcTree, id, sceneIndex);
      const label =
        (node
          ? node.kind === 'insert'
            ? `slot ${node.slotName ?? node.label}${node.slotState === 'fallback' ? ' (default)' : ''}`
            : node.label
          : null) ||
        (runtimeLayers ?? []).find((l) => l.id === id)?.name ||
        memoFindEntityById(entityRows, id)?.name ||
        (pcInspectedNode && (pcInspectedNode.virtId === id || pcInspectedNode.sourceId === id)
          ? pcInspectedNode.name || pcInspectedNode.tag
          : null) ||
        nodeRects[id]?.label ||
        node?.label ||
        id;
      const badge = node?.isFallbackPreview
        ? 'read-only'
        : node?.kind === 'slot' || node?.kind === 'insert'
          ? 'slot'
          : node?.isDocumentRoot
            ? 'root'
            : null;
      return { id, label, badge };
    });
  },
);

export const selectMultiSelectedItems = (
  s: DotworkState,
): Array<{ id: string; label: string; badge: string | null }> => {
  if (s.selection.entityIds.length <= 1) return EMPTY_MULTI_SELECTED_ITEMS;
  return memoMultiSelectedItems(
    s.selection.entityIds,
    s.session.pcTree,
    s.stage.sceneIndex,
    s.stage.runtimeLayers,
    selectEntityRows(s),
    s.stage.pcInspectedNode,
    s.stage.nodeRects,
  );
};
