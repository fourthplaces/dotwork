// Pure named selectors over DotworkState.
// ALL derived views and filtering live here (Unplug frontend.md Rule 1).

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
import { getEngineCapabilities, getInspectorAdapter, getPcStyleSchema } from './inspector.ts';
import {
  buildMountedInterfaceSections,
  buildPcInspectorSections,
  enrichSectionsWithTokenSwatches,
  extractColorTokenSwatches,
} from '../session/pcInspector.ts';
import type { ProjectSummary } from '../domains/workspace/state.ts';
import type { ProjectOverrides } from '../domains/stage/state.ts';
import {
  listBookEntities,
  projectBook,
  resolveActiveBranch,
  resolveBranchStateAtCursor,
} from '../domains/stage/projectBook.ts';
import { enrichSectionsWithPropertyStacks } from '../domains/stage/propResolution.ts';
import type { VariationBranch } from '../domains/stage/state.ts';
import type { NoteItem } from '../domains/notes/state.ts';

export type EntityRow = RenderedEntity & {
  hidden: boolean;
  selected: boolean;
  hovered: boolean;
  focused: boolean;
};

export type ActiveScope =
  | { kind: 'pin'; pin: NoteItem; entityName: string | null }
  | { kind: 'focusedEntity'; entity: RenderedEntity }
  | { kind: 'selectedEntity'; entity: RenderedEntity }
  | { kind: 'project'; project: ProjectSummary };

export const selectActiveProject = (s: DotworkState): ProjectSummary | null =>
  s.workspace.openProjectId
    ? s.workspace.projects.find((p) => p.id === s.workspace.openProjectId) ?? null
    : null;

export const selectActiveOverrides = (s: DotworkState): ProjectOverrides => {
  const proj = selectActiveProject(s);
  const existing = proj ? s.stage.overridesByProject[proj.id] : undefined;
  const autoOnly = !proj?.pipeline?.canvas && Boolean(proj?.pipeline?.illustration || proj?.pipeline?.sketch);
  return {
    look: existing?.look ?? proj?.defaultLook ?? 'brushed',
    knobs: { ...DEFAULT_STYLE_KNOBS, ...(existing?.knobs ?? {}) },
    hiddenEntityIds: existing?.hiddenEntityIds ?? [],
    entityTints: existing?.entityTints ?? {},
    entityTransforms: existing?.entityTransforms ?? {},
    designerPatches: existing?.designerPatches ?? [],
    canvasSource: existing?.canvasSource ?? (autoOnly ? 'auto' : 'crafted'),
    autoImageUrl: existing?.autoImageUrl ?? proj?.pipeline?.illustration ?? proj?.pipeline?.sketch ?? null,
    autoImageLabel: existing?.autoImageLabel ?? proj?.title ?? null,
    activeBranchId: existing?.activeBranchId ?? (autoOnly ? 'v1' : 'crafted'),
    branches: existing?.branches,
  };
};

export const selectActiveBranch = (s: DotworkState): VariationBranch =>
  resolveActiveBranch(selectActiveOverrides(s));

export const selectEntityRows = (s: DotworkState): EntityRow[] => {
  const ov = selectActiveOverrides(s);
  const { hiddenIds } = resolveBranchStateAtCursor(ov, s.stage.sceneIndex);
  const source = s.stage.baseBook
    ? listBookEntities(s.stage.baseBook, s.stage.sceneIndex, ov, s.stage.rects, s.stage.runtimePaintings)
    : s.stage.entities;
  return source.map((ent) => ({
    ...ent,
    hidden: hiddenIds.has(ent.id),
    selected: s.selection.entityId === ent.id,
    hovered: s.selection.hoveredEntityId === ent.id,
    focused: s.selection.focusedEntityId === ent.id,
  }));
};

export const selectSelectedEntity = (s: DotworkState): RenderedEntity | null =>
  s.selection.entityId
    ? selectEntityRows(s).find((e) => e.id === s.selection.entityId) ?? null
    : null;

export const selectFocusedEntity = (s: DotworkState): RenderedEntity | null =>
  s.selection.focusedEntityId
    ? selectEntityRows(s).find((e) => e.id === s.selection.focusedEntityId) ?? null
    : null;

function normToActiveSurfaceBox(norm: Box, s: DotworkState): Box {
  const frames = s.canvas.frames;
  if (frames.length > 0) {
    const active = frames.find((f) => f.id === s.canvas.activeFrameId) ?? frames[0];
    if (active) {
      return {
        x: active.x + norm.x * active.width,
        y: active.y + norm.y * active.height,
        width: norm.width * active.width,
        height: norm.height * active.height,
      };
    }
  }
  return normalizedBoxToStage(norm, s.canvas.size);
}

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

  const pcNode = resolvePcNodeByRuntimeId(s.session.pcTree, targetId, s.stage.sceneIndex);
  if (pcNode) {
    if (pcNode.kind === 'insert') {
      return `slot ${pcNode.slotName ?? pcNode.label}${pcNode.slotState === 'fallback' ? ' (default)' : ''}`;
    }
    if (pcNode.label) return pcNode.label;
  }

  const vLayer = (s.stage.runtimeLayers ?? []).find((l) => l.id === targetId);
  if (vLayer?.name) return vLayer.name;

  const ent = selectEntityRows(s).find((e) => e.id === targetId);
  if (ent?.name) return ent.name;

  const inspected = s.stage.pcInspectedNode;
  if (inspected && (inspected.virtId === targetId || inspected.sourceId === targetId)) {
    if (inspected.name) return inspected.name;
    if (inspected.tag) return inspected.tag;
  }

  const rectLabel = s.stage.nodeRects[targetId]?.label;
  if (rectLabel) return rectLabel;

  return targetId;
}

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
  const pcNode = resolvePcNodeByRuntimeId(s.session.pcTree, targetId);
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
  return {
    entity: {
      id: pcNode?.virtId ?? targetId,
      name: label,
      color: vLayer?.color || '#6095ff',
      dots: 0,
      indent: 0,
      bodyShape: null,
      at: [directBox.x, directBox.y],
      size: Math.max(directBox.width, directBox.height),
      isBackdrop: false,
      normRect: directBox,
    },
    box: directBox,
  };
}

/** Bounding box in stage pixel space for the currently selected entity. */
export const selectSelectedBox = (s: DotworkState): { entity: RenderedEntity; box: Box } | null => {
  const ent = selectSelectedEntity(s);
  if (!ent) {
    return resolveSurfacePcBox(s, s.selection.entityId);
  }
  const { hiddenIds } = resolveBranchStateAtCursor(selectActiveOverrides(s), s.stage.sceneIndex);
  if (hiddenIds.has(ent.id)) return null;

  const norm = s.stage.rects[ent.id] ?? ent.normRect;
  if (!norm) return null;
  return { entity: ent, box: normToActiveSurfaceBox(norm, s) };
};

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
  return {
    targetId: proj?.targetId ?? caps?.targetId ?? 'unknown',
    surfaceId: 'main',
    mountPath: [],
    runtimeId: id,
    virtId: id,
    sourceId: id,
  };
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

/** Secondary boxes in stage pixel space when Batch/AI multi-selection (`entityIds.length > 1`) is active. */
export const selectExtraSelectedBoxes = (
  s: DotworkState,
): Array<{ id: string; label: string; box: Box }> => {
  const ids = s.selection.entityIds;
  if (ids.length <= 1) return [];
  const { hiddenIds } = resolveBranchStateAtCursor(selectActiveOverrides(s), s.stage.sceneIndex);
  const out: Array<{ id: string; label: string; box: Box }> = [];
  for (let i = 1; i < ids.length; i += 1) {
    const id = ids[i]!;
    const ent = s.stage.entities.find((e) => e.id === id);
    if (ent) {
      if (hiddenIds.has(ent.id)) continue;
      const norm = s.stage.rects[ent.id] ?? ent.normRect;
      if (!norm) continue;
      out.push({ id: ent.id, label: ent.name, box: normToActiveSurfaceBox(norm, s) });
    } else {
      const resolved = resolveSurfacePcBox(s, id);
      if (resolved) {
        out.push({
          id,
          label: selectNodeDisplayLabel(s, id) ?? resolved.entity.name,
          box: resolved.box,
        });
      }
    }
  }
  return out;
};

/** Hover preview box in stage pixel space (only when hovering a different entity than selected). */
export const selectHighlightedBox = (s: DotworkState): { entity: RenderedEntity; box: Box } | null => {
  const hoverId = s.selection.hoveredEntityId;
  if (!hoverId || hoverId === s.selection.entityId || s.selection.entityIds.includes(hoverId)) {
    return null;
  }
  const ent = s.stage.entities.find((e) => e.id === hoverId);
  if (!ent) {
    return resolveSurfacePcBox(s, hoverId);
  }
  const { hiddenIds } = resolveBranchStateAtCursor(selectActiveOverrides(s), s.stage.sceneIndex);
  if (hiddenIds.has(ent.id)) return null;
  const norm = s.stage.rects[ent.id] ?? ent.normRect;
  if (!norm) return null;
  return { entity: ent, box: normToActiveSurfaceBox(norm, s) };
};

/** Live collaborator selection boxes in stage pixel space (shared identically by humans and AI). */
export const selectPeerSelectionBoxes = (s: DotworkState): ResolvedPeerSelection[] => {
  const proj = selectActiveProject(s);
  const beaconAuthorId = s.session.activeBeacon?.authorId ?? null;
  const collaborators = beaconAuthorId
    ? s.session.collaborators.filter((c) => c.id !== beaconAuthorId)
    : s.session.collaborators;
  return resolvePeerSelectionBoxes({
    collaborators,
    rects: s.stage.rects,
    pcInterface: s.stage.pcInterface,
    entities: s.stage.entities,
    isSurfaceEngine: isWorldPxRectSpace(
      getEngineCapabilities(proj?.targetId) ?? (proj ? { surfaceKind: proj.surfaceKind } : null),
    ),
    stageSize: s.canvas.size,
    localActivePcPath: s.session.activePcPath,
  });
};

export const selectActiveScope = (s: DotworkState): ActiveScope | null => {
  const proj = selectActiveProject(s);
  if (!proj) return null;

  if (s.selection.pinId) {
    const pin = s.notes.items.find((n) => n.id === s.selection.pinId);
    if (pin && (!pin.resolved || s.notes.showCompleted)) {
      const entityName = pin.entityId
        ? s.stage.entities.find((e) => e.id === pin.entityId)?.name ?? pin.entityId
        : null;
      return { kind: 'pin', pin, entityName };
    }
  }
  const focused = selectFocusedEntity(s);
  if (focused) return { kind: 'focusedEntity', entity: focused };
  const selected = selectSelectedEntity(s);
  if (selected) return { kind: 'selectedEntity', entity: selected };
  return { kind: 'project', project: proj };
};

export const selectScopedNotes = (s: DotworkState): NoteItem[] => {
  const proj = selectActiveProject(s);
  if (!proj) return [];
  const all = s.notes.items.filter(
    (n) => n.projectId === proj.id && (s.notes.showCompleted || !n.resolved),
  );
  const scope = selectActiveScope(s);
  if (!scope || scope.kind === 'project') return all;
  if (scope.kind === 'pin') return [scope.pin];
  const eid = scope.entity.id;
  return all.filter((n) => n.entityId === eid);
};

function normalizePcPinFile(path?: string | null): string {
  return (path ?? '')
    .trim()
    .replace(/\\/g, '/')
    .replace(/^\/+/, '')
    .replace(/^pc\//, '');
}

export const selectVisiblePins = (s: DotworkState): NoteItem[] => {
  const proj = selectActiveProject(s);
  if (!proj) return [];
  const activePcFile = normalizePcPinFile(
    s.session.activePcPath ?? s.stage.pcInterface?.entry ?? proj.pcPath,
  );
  return s.notes.items.filter((n) => {
    if (n.projectId !== proj.id || !n.pin) return false;
    if (!s.notes.showCompleted && n.resolved) return false;
    // Scope file-anchored pins strictly to the active `.pc` page so pins from other pages
    // never bleed onto the current canvas.
    if (activePcFile && n.anchor && 'file' in n.anchor) {
      const anchorFile = normalizePcPinFile(n.anchor.file);
      if (anchorFile && anchorFile !== activePcFile) return false;
    }
    return true;
  });
};

export const selectProjectSources = (s: DotworkState) => {
  const pid = s.workspace.openProjectId;
  return s.sources.items.filter((src) => !src.projectId || src.projectId === pid);
};

export const selectProjectEscalations = (s: DotworkState) => {
  const pid = s.workspace.openProjectId;
  return s.designer.escalations.filter((e) => e.projectId === pid && e.status === 'open');
};

/**
 * Pure projection of the open project's Book + Studio overrides + Focus isolation
 * into a standard production BookDocument for the encapsulated renderer.
 */
export const selectProjectedBook = (s: DotworkState): BookDocument | null => {
  if (!s.stage.baseBook) return null;
  const ov = selectActiveOverrides(s);
  return projectBook(
    s.stage.baseBook,
    s.stage.sceneIndex,
    ov,
    s.selection.focusedEntityId,
    s.stage.runtimePaintings,
  );
};

export const selectRenderStyle = (s: DotworkState): RenderStyle => {
  const ov = selectActiveOverrides(s);
  const { branch, look, styleOverrides } = resolveBranchStateAtCursor(ov, s.stage.sceneIndex);
  return Object.keys(styleOverrides).length > 0
    ? { look, knobs: branch.knobs, overrides: styleOverrides }
    : { look, knobs: branch.knobs };
};

/** Active Component Workshop scope when `selection.scopeStack` top is a `'component'` frame. */
export const selectActiveComponentScope = (s: DotworkState): EditingScope | null => {
  const stack = s.selection.scopeStack;
  const top = stack.length > 0 ? stack[stack.length - 1] : null;
  return top?.kind === 'component' ? top : null;
};

/**
 * Single canonical source of truth for the active Paperclip variant combo used across
 * `RightPanel`, `DotworkStudio`, `pcSyncEngine`, and `Stage`:
 * - Inside a Component Workshop: component-local `activeVariants` + any global `activeDocVariants`.
 * - Outside: active `playtest.variants` flags (if any), else global `activeDocVariants`.
 */
export const selectActiveVariantCombo = (s: DotworkState): string[] => {
  const compScope = selectActiveComponentScope(s);
  if (compScope) {
    return Array.from(new Set([...(compScope.activeVariants ?? []), ...s.stage.activeDocVariants]));
  }
  const activeFlags = (s.stage.playtest?.variants ?? [])
    .filter((v) => v.active && v.kind === 'flag')
    .map((v) => v.id);
  return activeFlags.length > 0 ? activeFlags : s.stage.activeDocVariants;
};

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

export const selectInspectorSections = (s: DotworkState): InspectorSection[] => {
  const hostSections = s.stage.renderInspectorSections;
  const activeCompScope = selectActiveComponentScope(s);
  const targetId = s.selection.focusedEntityId ?? s.selection.entityId ?? null;
  const activeProject = selectActiveProject(s);
  const adapter = getInspectorAdapter(activeProject?.targetId);

  let baseSections: InspectorSection[];
  if (activeCompScope) {
    // Inside a Component Workshop: never leak Book/document-level scene dials (`Look`, `Impasto`, `Brush`)
    // that write to ephemeral runtime state instead of the Component's `.pc` AST.
    baseSections = [];
  } else if (targetId && s.stage.baseBook && adapter) {
    const ov = selectActiveOverrides(s);
    const projected = projectBook(
      s.stage.baseBook,
      s.stage.sceneIndex,
      ov,
      null,
      s.stage.runtimePaintings,
    );
    const style = selectRenderStyle(s);
    const canvasTransitionSummary = hostSections.find((sec) => sec.role === 'transition')?.summary;
    const entitySections = adapter.inspect(
      projected,
      s.stage.sceneIndex,
      style,
      targetId,
      { canvasTransitionSummary },
    );
    const hasEntityTransition = entitySections.some((sec) => sec.role === 'transition');
    baseSections = hasEntityTransition
      ? entitySections
      : [...entitySections, ...hostSections.filter((sec) => sec.role === 'transition')];
  } else if (hostSections.length > 0) {
    baseSections = targetId
      ? hostSections
      : hostSections.filter((sec) => sec.scope !== 'entity' && !sec.targetId);
  } else if (s.stage.baseBook && adapter) {
    const ov = selectActiveOverrides(s);
    const projected = projectBook(
      s.stage.baseBook,
      s.stage.sceneIndex,
      ov,
      null,
      s.stage.runtimePaintings,
    );
    const style = selectRenderStyle(s);
    baseSections = adapter.inspect(projected, s.stage.sceneIndex, style, null);
  } else {
    baseSections = [];
  }

  const tokenSwatches = extractColorTokenSwatches(s.stage.pcInterface);

  // Layer live mounted child engine interface (outer call-site args OR drilled-in component defaults
  // with "Overridden at call site" provenance badges!).
  const mountedArtifacts = s.stage.mountedArtifacts ?? {};
  const scopeStack = s.selection.scopeStack;
  const activeDrilledScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1] : null;
  const callSiteArgs: Record<string, unknown> = {};
  const rawCallSiteArgs =
    (s.stage.pcInspectedNode?.args && Object.keys(s.stage.pcInspectedNode.args).length > 0
      ? s.stage.pcInspectedNode.args
      : activeDrilledScope?.callSiteArgs) ?? null;
  if (rawCallSiteArgs) {
    for (const [k, ev] of Object.entries(rawCallSiteArgs)) {
      callSiteArgs[k] = ev?.value;
    }
  }
  let mountSections: InspectorSection[] = [];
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
      : s.selection.selectedRef?.mountPath.length
        ? s.selection.selectedRef.mountPath[0]!
        : targetId;
    const selNode = resolvePcNodeByRuntimeId(s.session.pcTree, outerMountId);
    const compName =
      selNode?.componentRef ??
      selNode?.tagType ??
      s.stage.pcInspectedNode?.tag ??
      null;
    const matched = findMountedArtifactEntry(mountedArtifacts, compName)?.[1] ?? null;
    if (matched) {
      mountSections = buildMountedInterfaceSections(matched, callSiteArgs, false, tokenSwatches);
    }
  }

  // When a dynamic virtual sub-layer inside an external asset (e.g. Lottie/Rive/3D) is selected,
  // show the engine's curated virtual-layer sections cleanly instead of stale AST node controls.
  const isVirtualLayerSelected = Boolean(
    targetId && (s.stage.runtimeLayers ?? []).some((l) => l.id === targetId),
  );

  // Layer the target-agnostic Paperclip language layer (inferred typed props + docco controls)
  // AND any engine-registered structured style schema (e.g. Layout/Spacing/Typography/Fill).
  const activePcNode =
    !targetId || isVirtualLayerSelected ? null : s.stage.pcInspectedNode;
  const activeStyleTarget =
    (scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]!.targetId : null) ??
    activeProject?.targetId ??
    s.stage.pcInterface?.target ??
    null;
  const existingControlIds = new Set<string>();
  for (const sec of [...mountSections, ...baseSections]) {
    for (const ctrl of sec.controls) {
      existingControlIds.add(ctrl.id);
    }
  }
  const selectedLabel = selectNodeDisplayLabel(s, targetId);
  const pcSections =
    !isVirtualLayerSelected && s.stage.pcInterface
      ? buildPcInspectorSections(s.stage.pcInterface, activePcNode, {
          selectedLabel,
          existingControlIds,
        })
      : [];

  // Component props live in the Properties tab, so Design always exposes the consistent
  // Figma/Webflow style sections for every editable element and component instance.
  const styleSchema = getPcStyleSchema(activeStyleTarget);
  const inspectedComputed = s.stage.pcInspectedNode
    ? (s.stage.computedByVirtId[s.stage.pcInspectedNode.virtId] ??
        (s.stage.pcInspectedNode.sourceId
          ? s.stage.computedByVirtId[s.stage.pcInspectedNode.sourceId]
          : undefined) ??
        null)
    : null;
  const engineStyleSections =
    targetId && !isVirtualLayerSelected && styleSchema && s.stage.pcInspectedNode
      ? styleSchema.buildSections({
          node: s.stage.pcInspectedNode,
          iface: s.stage.pcInterface,
          tokenSwatches,
          computed: inspectedComputed,
        })
      : [];

  const rawMerged =
    mountSections.length > 0 || pcSections.length > 0 || engineStyleSections.length > 0
      ? [...mountSections, ...pcSections, ...engineStyleSections, ...baseSections]
      : baseSections;
  const seenSectionIds = new Set<string>();
  const merged = rawMerged.filter((sec) => {
    if (seenSectionIds.has(sec.id)) return false;
    seenSectionIds.add(sec.id);
    return true;
  });
  const enrichedSwatches = enrichSectionsWithTokenSwatches(
    merged,
    tokenSwatches,
    s.stage.pcInterface?.tokens,
  );
  const enriched = enrichSectionsWithPropertyStacks(
    enrichedSwatches,
    activePcNode,
    inspectedComputed,
    { expectedSelectionRev: s.stage.computedSelectionRev },
  );
  const liveOverrides = s.stage.liveControlOverrides;
  if (!liveOverrides || Object.keys(liveOverrides).length === 0) {
    return enriched;
  }
  const swatchHexByRef = new Map<string, string>();
  for (const sw of tokenSwatches) {
    swatchHexByRef.set(sw.ref, sw.value);
  }
  return enriched.map((sec) => {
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
    return changed ? { ...sec, controls: nextControls } : sec;
  });
};

export const selectIsPending = (s: DotworkState): boolean =>
  Object.keys(s.store.pending).length > 0 || s.designer.turn !== null;
