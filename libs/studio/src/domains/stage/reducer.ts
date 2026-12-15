import type { Stamped } from '@fourthplaces/machine';
import { DEFAULT_STYLE_KNOBS } from '@dotwork/particle-host/protocol';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { getInspectorAdapter } from '../../app/inspector.ts';
import {
  buildEscapeContext,
  decideEscapeCore,
  type EscapeDecision,
} from '../../app/designerCore.ts';
import { assignReconciled, assignReconciledKeyed } from '../../app/reconcile.ts';
import { selectIsSessionUndoDoc } from '../../app/selectors.ts';
import type { OpEntry, PatchOp, ProjectOverrides, VariationBranch } from './state.ts';
import { prettyEntityName, projectBook, resolveBranchStateAtCursor } from './projectBook.ts';
import {
  applyHoldTransformPreviews,
  asBackplateSize,
  asHoldTransform,
  findBookHold,
  findUniqueBackplate,
  findUniqueVisibleBackplate,
  holdTransformKey,
  mergeHoldTransform,
} from '../../session/brushworkTransform.ts';

function defaultBranchForProject(
  draft: DotworkState,
  projectId: string,
): { activeBranchId: string; branch: VariationBranch } {
  const proj = draft.workspace.projects.find((p) => p.id === projectId);
  const autoOnly = !proj?.pipeline?.canvas && Boolean(proj?.pipeline?.illustration || proj?.pipeline?.sketch);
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

function ensureOverrides(draft: DotworkState, projectId: string): ProjectOverrides {
  const existing = draft.stage.overridesByProject[projectId];
  if (existing) {
    if (!existing.branches || Object.keys(existing.branches).length === 0) {
      const def = defaultBranchForProject(draft, projectId);
      // Migrate any legacy flat patches/hidden IDs into the initial branch history
      const migrated: OpEntry[] = [];
      for (const [i, p] of (existing.designerPatches ?? []).entries()) {
        migrated.push({
          id: p.id ?? `migrated-${i}`,
          at: '',
          by: 'ai',
          label: p.summary || 'AI edit',
          look: p.look,
          ops: p.ops ?? [],
        });
      }
      for (const hid of existing.hiddenEntityIds ?? []) {
        migrated.push({
          id: `migrated-hide-${hid}`,
          at: '',
          by: 'user',
          label: `Hid ${prettyEntityName(hid)}`,
          ops: [{ op: 'set_visibility', entityId: hid, hidden: true }],
        });
      }
      def.branch.look = existing.look || def.branch.look;
      def.branch.knobs = { ...DEFAULT_STYLE_KNOBS, ...(existing.knobs ?? {}) };
      def.branch.history = migrated;
      def.branch.cursor = migrated.length;
      existing.activeBranchId = existing.activeBranchId || def.activeBranchId;
      existing.branches = { [def.branch.id]: def.branch };
    }
    return existing;
  }

  const proj = draft.workspace.projects.find((p) => p.id === projectId);
  const def = defaultBranchForProject(draft, projectId);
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
  draft.stage.overridesByProject[projectId] = created;
  return created;
}

function ensureActiveBranch(draft: DotworkState, projectId: string): VariationBranch {
  const ov = ensureOverrides(draft, projectId);
  const bid = ov.activeBranchId || 'crafted';
  if (!ov.branches) ov.branches = {};
  if (!ov.branches[bid]) {
    const def = defaultBranchForProject(draft, projectId);
    ov.branches[bid] = { ...def.branch, id: bid };
  }
  return ov.branches[bid];
}

function appendOpEntry(branch: VariationBranch, entry: OpEntry) {
  // Coalesce continuous gestures (e.g. dragging a live slider) into a single undoable history entry
  if (
    entry.coalesceKey &&
    branch.cursor === branch.history.length &&
    branch.history.length > 0 &&
    branch.history[branch.history.length - 1]?.coalesceKey === entry.coalesceKey
  ) {
    branch.history[branch.history.length - 1] = entry;
    return;
  }
  // Truncate any redo tail when appending a new edit at an earlier cursor
  if (branch.cursor < branch.history.length) {
    branch.history = branch.history.slice(0, branch.cursor);
  }
  branch.history.push(entry);
  branch.cursor = branch.history.length;
}

function purgeSessionBranchOverrides(st: DotworkState['stage'], projectId: string | null | undefined) {
  if (!projectId) return;
  const ov = st.overridesByProject[projectId];
  if (!ov) return;
  ov.look = 'brushed';
  ov.knobs = { ...DEFAULT_STYLE_KNOBS };
  ov.hiddenEntityIds = [];
  ov.entityTints = {};
  ov.entityTransforms = {};
  ov.designerPatches = [];
  if (ov.branches) {
    for (const br of Object.values(ov.branches)) {
      br.look = 'brushed';
      br.knobs = { ...DEFAULT_STYLE_KNOBS };
      br.history = [];
      br.cursor = 0;
      br.styleOverrides = undefined;
    }
  }
}

export const stageReducer = (
  draft: DotworkState,
  event: Stamped<DotworkEvent>,
  prev: DotworkState = draft,
  escapeDecision?: EscapeDecision,
): void => {
  const st = draft.stage;
  const prevSt = prev.stage;
  switch (event.type) {
    case 'store/hydrated': {
      for (const [pid, ov] of Object.entries(event.overridesByProject)) {
        const clonedBranches: Record<string, VariationBranch> = {};
        if (ov.branches && typeof ov.branches === 'object') {
          for (const [bid, br] of Object.entries(ov.branches)) {
            if (!br || typeof br !== 'object') continue;
            const hist = Array.isArray(br.history) ? br.history.map((e) => ({ ...e, ops: [...(e.ops ?? [])] })) : [];
            const cur = typeof br.cursor === 'number' ? Math.max(0, Math.min(hist.length, br.cursor)) : hist.length;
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
        st.overridesByProject[pid] = {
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
      if (event.renderBoardsByProject && typeof event.renderBoardsByProject === 'object') {
        for (const [pid, snap] of Object.entries(event.renderBoardsByProject)) {
          if (snap && typeof snap === 'object' && Array.isArray(snap.surfaces)) {
            st.renderBoardsByProject[pid] = snap;
          }
        }
      }
      if (st.holdTransformRoute?.projectId) {
        purgeSessionBranchOverrides(st, st.holdTransformRoute.projectId);
      } else if (selectIsSessionUndoDoc(draft) && draft.workspace.openProjectId) {
        purgeSessionBranchOverrides(st, draft.workspace.openProjectId);
      }
      return;
    }
    case 'ui/projectOpened': {
      st.loading = true;
      st.progressText = 'Opening project';
      st.progressDetail = 'Preparing workspace…';
      st.progressValue = 0.08;
      st.liveControlOverrides = {};
      st.holdTransformRoute = null;
      st.pendingHoldTransforms = {};
      st.loadedBranchKey = null;
      st.baseBook = null;
      st.entities = [];
      st.rects = {};
      st.nodeRects = {};
      st.instanceRects = {};
      st.colours = [];
      st.dotCount = 0;
      st.fps = 0;
      st.playtest = null;
      st.timelinePlaying = false;
      st.timelineTimeSeconds = null;
      st.activeDockLens = null;
      st.selectedTimelineItem = null;
      st.renderInspectorSections = [];
      st.runtimeLayers = [];
      st.lastCueFlash = null;
      st.morphAlpha = 0;
      st.cutoutBusy = false;
      st.canvases = [];
      st.activeCanvasId = null;
      st.authoringCanUndo = false;
      st.authoringCanRedo = false;
      if (selectIsSessionUndoDoc(draft)) {
        purgeSessionBranchOverrides(st, event.projectId);
      }
      return;
    }
    case 'ui/homePressed': {
      st.loading = false;
      st.progressText = '';
      st.progressDetail = '';
      st.progressValue = null;
      st.loadedBranchKey = null;
      st.dotCount = 0;
      st.fps = 0;
      st.playtest = null;
      st.timelinePlaying = false;
      st.timelineTimeSeconds = null;
      st.activeDockLens = null;
      st.selectedTimelineItem = null;
      st.renderInspectorSections = [];
      st.runtimeLayers = [];
      st.lastCueFlash = null;
      st.morphAlpha = 0;
      st.cutoutBusy = false;
      st.hasAuthoring = false;
      st.canvases = [];
      st.activeCanvasId = null;
      st.authoringCanUndo = false;
      st.authoringCanRedo = false;
      return;
    }
    case 'ui/variationPicked': {
      const pid = draft.workspace.openProjectId;
      if (!pid) return;
      const proj = draft.workspace.projects.find((p) => p.id === pid);
      const ov = ensureOverrides(draft, pid);
      if (!ov.branches) ov.branches = {};
      const clickedId = event.choiceId;
      // Clicking an already-active study illustration on a crafted scene toggles cleanly back to Crafted.
      const bid =
        proj?.pipeline?.canvas && clickedId !== 'crafted' && ov.activeBranchId === clickedId
          ? 'crafted'
          : clickedId;

      if (!ov.branches[bid]) {
        const note = draft.notes.items.find((n) => n.id === event.noteId);
        const reply = note?.replies.find((r) => r.id === event.replyId);
        const choice = reply?.choices?.find((c) => c.id === bid);
        const url = event.choiceUrl ?? choice?.url ?? null;
        const label = bid === 'crafted' ? (proj?.title ?? 'Crafted') : (event.choiceLabel ?? choice?.label ?? bid);
        ov.branches[bid] = {
          id: bid,
          label,
          sourceImageUrl: bid === 'crafted' ? null : url,
          baseKind: bid === 'crafted' ? 'crafted' : url ? 'auto-image' : 'crafted',
          look: ov.look || 'brushed',
          knobs: { ...DEFAULT_STYLE_KNOBS },
          history: [],
          cursor: 0,
        };
      }

      if (ov.activeBranchId !== bid) {
        ov.activeBranchId = bid;
        st.loading = true;
        st.progressText = `Switching to ${ov.branches[bid].label}`;
        st.progressDetail = ov.branches[bid].baseKind === 'auto-image'
          ? 'Analyzing illustration into 3D primitives…'
          : 'Loading crafted 3D scene…';
        st.progressValue = ov.branches[bid].baseKind === 'auto-image' ? null : 0.15;
      }
      if (selectIsSessionUndoDoc(draft)) {
        purgeSessionBranchOverrides(st, pid);
      }
      return;
    }
    case 'catalog/bookLoadStarted': {
      st.loading = true;
      st.progressText = event.progressText;
      st.progressDetail = event.progressDetail ?? '';
      st.progressValue = event.progressValue ?? null;
      return;
    }
    case 'catalog/bookLoadProgress': {
      if (draft.workspace.openProjectId !== event.projectId) return;
      st.loading = true;
      st.progressDetail = event.detail;
      st.progressValue = event.value;
      return;
    }
    case 'catalog/bookLoaded': {
      if (draft.workspace.openProjectId !== event.projectId) return;
      const branchId = event.branchId || ensureOverrides(draft, event.projectId).activeBranchId || 'crafted';
      st.loadedBranchKey = `${event.projectId}::${branchId}`;
      st.baseBook = event.book;
      st.sceneIndex = event.sceneIndex;
      st.progressDetail = 'Compiling stage on GPU…';
      st.progressValue = 0.70;
      ensureActiveBranch(draft, event.projectId);
      return;
    }
    case 'catalog/bookLoadFailed': {
      st.loading = false;
      st.progressText = '';
      st.progressDetail = '';
      st.progressValue = null;
      return;
    }
    case 'stage/loadProgress': {
      if (!st.loading) return;
      st.progressDetail = event.detail;
      st.progressValue = event.value;
      return;
    }
    case 'stage/loaded': {
      st.loading = false;
      st.progressText = '';
      st.progressDetail = '';
      st.progressValue = null;
      st.sceneIndex = event.sceneIndex;
      st.entities = event.entities;
      st.rects = { ...st.rects, ...event.rects };
      st.colours = event.palette;
      st.dotCount = event.dotCount;
      return;
    }
    case 'stage/loadFailed': {
      st.loading = false;
      st.progressText = '';
      st.progressDetail = '';
      st.progressValue = null;
      return;
    }
    case 'stage/rectsCaptured': {
      assignReconciled(st, prevSt, 'rects', event.rects);
      return;
    }
    case 'stage/nodeRectsCaptured': {
      assignReconciled(st, prevSt, 'nodeRects', event.nodeRects);
      return;
    }
    case 'stage/instanceRectsCaptured': {
      assignReconciled(st, prevSt, 'instanceRects', event.instanceRects);
      return;
    }
    case 'stage/playtestSynced': {
      assignReconciled(st, prevSt, 'playtest', event.playtest);
      st.sceneIndex = event.playtest.activeSceneIndex;
      const hasTimeline = Boolean(
        event.playtest.timeline && event.playtest.timeline.durationSeconds > 0,
      );
      if (!hasTimeline) {
        st.timelinePlaying = false;
        st.timelineTimeSeconds = null;
      } else if (!st.timelinePlaying) {
        st.timelineTimeSeconds = null;
      }
      return;
    }
    case 'stage/hostAttached': {
      st.hasAuthoring = event.hasAuthoring;
      return;
    }
    case 'stage/boardSynced': {
      st.canvases = event.canvases;
      st.activeCanvasId = event.activeCanvasId;
      return;
    }
    case 'stage/boardSnapshotted': {
      st.renderBoardsByProject[event.projectId] = event.snapshot;
      return;
    }
    case 'ui/rollModeChanged': {
      st.rollMode = event.mode;
      return;
    }
    case 'stage/historySynced': {
      st.authoringCanUndo = event.canUndo;
      st.authoringCanRedo = event.canRedo;
      return;
    }
    case 'stage/sessionSynced': {
      st.sessionHistory = event.history;
      st.sessionHistoryCursor = event.cursor;
      st.sessionCanUndo = event.canUndo;
      st.sessionCanRedo = event.canRedo;
      st.sessionSources = event.sources;
      return;
    }
    case 'stage/synthesisProgress': {
      if (event.done) {
        st.progressText = '';
        st.progressDetail = '';
        st.progressValue = null;
      } else {
        st.progressText = event.label;
        st.progressDetail = event.detail;
        st.progressValue = event.value;
      }
      return;
    }
    case 'stage/inspectorUpdated': {
      assignReconciledKeyed(st, prevSt, 'renderInspectorSections', event.sections, (sec) => sec.id);
      return;
    }
    case 'stage/layersSynced': {
      assignReconciledKeyed(st, prevSt, 'runtimeLayers', event.layers, (layer) => layer.id);
      return;
    }
    case 'stage/cueFlashed': {
      st.lastCueFlash = {
        cueId: event.cueId,
        source: event.source,
        seq: (st.lastCueFlash?.seq ?? 0) + 1,
      };
      return;
    }
    case 'stage/capabilitiesChecked': {
      st.coreMLAvailable = event.coreMLAvailable;
      return;
    }
    case 'stage/cutoutFinished': {
      st.cutoutBusy = false;
      return;
    }
    case 'ui/candidateMorphed': {
      st.morphAlpha = Math.max(0, Math.min(1, event.t));
      return;
    }
    case 'ui/playToggled': {
      st.playing = !st.playing;
      return;
    }
    case 'ui/timelinePlayToggled': {
      const tl = st.playtest?.timeline;
      if (!tl || tl.durationSeconds <= 0) {
        st.timelinePlaying = false;
        st.timelineTimeSeconds = null;
        return;
      }
      st.timelinePlaying = !st.timelinePlaying;
      if (st.timelinePlaying && st.timelineTimeSeconds === null) {
        st.timelineTimeSeconds = tl.currentTimeSeconds;
      }
      return;
    }
    case 'ui/timelineSeeked': {
      st.timelinePlaying = false;
      st.timelineTimeSeconds = Math.max(0, event.timeSeconds);
      return;
    }
    case 'stage/timelineTicked': {
      if (st.timelinePlaying) {
        st.timelineTimeSeconds = Math.max(0, event.timeSeconds);
        if (event.ended) {
          st.timelinePlaying = false;
        }
      }
      return;
    }
    case 'ui/scopeRemapped': {
      const remapKey = (id: string): string => {
        if (event.idRemap[id]) return event.idRemap[id]!;
        const scopeIdx = id.indexOf('::');
        const prefix = scopeIdx >= 0 ? id.slice(0, scopeIdx + 2) : '';
        const rest = scopeIdx >= 0 ? id.slice(scopeIdx + 2) : id;
        const suffixMatch = rest.match(/(@\d+)$/);
        const suffix = suffixMatch ? suffixMatch[1]! : '';
        const base = suffix ? rest.slice(0, -suffix.length) : rest;
        const mappedBase = event.idRemap[base];
        return mappedBase ? `${prefix}${mappedBase}${suffix}` : id;
      };
      if (st.rects && Object.keys(st.rects).length > 0) {
        const nextRects: typeof st.rects = {};
        for (const [k, box] of Object.entries(st.rects)) {
          nextRects[remapKey(k)] = box;
        }
        st.rects = nextRects;
      }
      if (st.nodeRects && Object.keys(st.nodeRects).length > 0) {
        const nextNodeRects: typeof st.nodeRects = {};
        for (const [k, nr] of Object.entries(st.nodeRects)) {
          const nk = remapKey(k);
          const nextSrc = nr.sourceId ? remapKey(nr.sourceId) : nr.sourceId;
          nextNodeRects[nk] =
            nk === k && nextSrc === nr.sourceId
              ? nr
              : { ...nr, nodeId: nk, ...(nextSrc !== undefined ? { sourceId: nextSrc } : {}) };
        }
        st.nodeRects = nextNodeRects;
      }
      return;
    }
    case 'ui/dockLensChanged': {
      const next = event.lens;
      st.activeDockLens = next;
      if (next !== 'animate') {
        st.selectedTimelineItem = null;
      }
      return;
    }
    case 'ui/autoKeyToggled': {
      st.autoKey = typeof event.enabled === 'boolean' ? event.enabled : !st.autoKey;
      return;
    }
    case 'ui/timelineItemSelected': {
      st.selectedTimelineItem = event.item;
      return;
    }
    case 'ui/doodleModeChanged': {
      if (event.mode === 'stroke') {
        st.activeDockLens = 'direct';
      }
      return;
    }
    case 'ui/entitySelected': {
      st.selectedTimelineItem = null;
      if (event.entityId || event.ref) {
        st.selectedStyleMixin = null;
        st.pcInspectedStyleMixin = null;
      }
      if (!event.entityId && !event.ref && event.mode !== 'toggle') {
        st.pcInspectedNode = null;
        st.selectedStyleMixin = null;
        st.pcInspectedStyleMixin = null;
        st.computedByVirtId = {};
        st.renderInspectorSections = st.renderInspectorSections.filter(
          (sec) => sec.scope !== 'entity' && !sec.targetId,
        );
      }
      return;
    }
    case 'ui/canvasSelected': {
      st.selectedTimelineItem = null;
      st.pcInspectedNode = null;
      st.selectedStyleMixin = null;
      st.pcInspectedStyleMixin = null;
      st.computedByVirtId = {};
      st.renderInspectorSections = st.renderInspectorSections.filter(
        (sec) => sec.scope !== 'entity' && !sec.targetId,
      );
      return;
    }
    case 'ui/escapePressed': {
      const decision = escapeDecision ?? decideEscapeCore(buildEscapeContext(prev));
      if (decision.kind === 'exitDoodleMode') {
        // Exiting doodle pen via Esc also collapses the auto-opened Direct dock lens cleanly
        if (st.activeDockLens === 'direct') {
          st.activeDockLens = null;
        }
        return;
      }
      if (decision.kind === 'clearTimelineSelection') {
        st.selectedTimelineItem = null;
      } else if (decision.kind === 'closeDockLens') {
        st.activeDockLens = null;
      } else if (decision.kind === 'clearStyleMixin') {
        st.selectedStyleMixin = null;
        st.pcInspectedStyleMixin = null;
      }
      return;
    }
    case 'ui/previewToggled': {
      st.timelinePlaying = false;
      st.timelineTimeSeconds = null;
      st.activeDockLens = null;
      st.selectedTimelineItem = null;
      if (draft.workspace.previewMode) {
        st.playing = true;
      }
      return;
    }
    case 'ui/variantSaved': {
      const pid = draft.workspace.openProjectId;
      if (!pid || !st.baseBook || st.baseBook.renderModuleId) return;
      const nextIdx = st.baseBook.scenes.length;
      const label = event.label?.trim() || `State ${nextIdx + 1}`;
      // Session-backed Brushwork `.pc`: insert a real cloned `Scene` AST node directly into `.pc`.
      if (st.holdTransformRoute?.projectId === pid) {
        const key = holdTransformKey(st.sceneIndex, '__scene_op__');
        st.liveControlSeq += 1;
        st.pendingHoldTransforms[key] = {
          projectId: pid,
          sceneIndex: st.sceneIndex,
          entityId: '__scene_op__',
          sceneOp: { kind: 'add', label, fromSceneIndex: st.sceneIndex },
          seq: st.liveControlSeq,
        };
        st.sceneIndex = nextIdx;
        return;
      }
      if (selectIsSessionUndoDoc(draft)) return;
      const ov = ensureOverrides(draft, pid);
      const projected = projectBook(st.baseBook, st.sceneIndex, ov, null, st.runtimePaintings);
      const localNextIdx = projected.scenes.length;
      const sceneId = `state-${event.id.replace(/[^a-zA-Z0-9_-]/g, '').slice(0, 10) || String(localNextIdx + 1)}`;
      const localLabel = event.label?.trim() || `State ${localNextIdx + 1}`;
      const br = ensureActiveBranch(draft, pid);
      appendOpEntry(br, {
        id: `op-${event.id}`,
        at: event.at,
        by: 'user',
        label: `Added ${localLabel}`,
        ops: [{ op: 'add_scene', sceneId, label: localLabel, fromSceneIndex: st.sceneIndex }],
      });
      st.sceneIndex = localNextIdx;
      return;
    }
    case 'ui/variantRenamed': {
      const pid = draft.workspace.openProjectId;
      const clean = event.label.trim();
      if (!pid || !clean || !st.baseBook || st.baseBook.renderModuleId) return;
      // Session-backed Brushwork `.pc`: rename `Scene(name: ...)` directly in `.pc`.
      if (st.holdTransformRoute?.projectId === pid) {
        const idx = st.baseBook.scenes.findIndex(
          (sc, i) =>
            (sc as { id?: string }).id === event.variantId ||
            sc.name === event.variantId ||
            `scene-${i}` === event.variantId,
        );
        if (idx >= 0) {
          const key = holdTransformKey(st.sceneIndex, '__scene_op__');
          st.liveControlSeq += 1;
          st.pendingHoldTransforms[key] = {
            projectId: pid,
            sceneIndex: st.sceneIndex,
            entityId: '__scene_op__',
            sceneOp: { kind: 'rename', sceneIndex: idx, label: clean },
            seq: st.liveControlSeq,
          };
          return;
        }
      }
      if (selectIsSessionUndoDoc(draft)) return;
      const ov = ensureOverrides(draft, pid);
      const projected = projectBook(st.baseBook, st.sceneIndex, ov, null, st.runtimePaintings);
      const exists = projected.scenes.some(
        (sc) => (sc as { id?: string }).id === event.variantId,
      );
      if (!exists) return;
      const br = ensureActiveBranch(draft, pid);
      appendOpEntry(br, {
        id: `op-${event.id}`,
        at: event.at,
        by: 'user',
        label: `Renamed to ${clean}`,
        ops: [{ op: 'rename_scene', sceneId: event.variantId, label: clean }],
      });
      return;
    }
    case 'ui/variantRemoved': {
      const pid = draft.workspace.openProjectId;
      if (!pid || !st.baseBook || st.baseBook.renderModuleId) return;
      // Session-backed Brushwork `.pc`: delete `Scene` AST node directly in `.pc`.
      if (st.holdTransformRoute?.projectId === pid && st.baseBook.scenes.length > 1) {
        const idx = st.baseBook.scenes.findIndex(
          (sc, i) =>
            (sc as { id?: string }).id === event.variantId ||
            sc.name === event.variantId ||
            `scene-${i}` === event.variantId,
        );
        if (idx >= 0) {
          const key = holdTransformKey(st.sceneIndex, '__scene_op__');
          st.liveControlSeq += 1;
          st.pendingHoldTransforms[key] = {
            projectId: pid,
            sceneIndex: st.sceneIndex,
            entityId: '__scene_op__',
            sceneOp: { kind: 'remove', sceneIndex: idx },
            seq: st.liveControlSeq,
          };
          const remaining = Math.max(1, st.baseBook.scenes.length - 1);
          if (st.sceneIndex >= remaining) {
            st.sceneIndex = remaining - 1;
          } else if (st.sceneIndex > idx) {
            st.sceneIndex = Math.max(0, st.sceneIndex - 1);
          }
          return;
        }
      }
      if (selectIsSessionUndoDoc(draft)) return;
      const ov = ensureOverrides(draft, pid);
      const projected = projectBook(st.baseBook, st.sceneIndex, ov, null, st.runtimePaintings);
      const matchIdx = projected.scenes.findIndex(
        (sc) => (sc as { id?: string; custom?: boolean }).id === event.variantId && Boolean((sc as { custom?: boolean }).custom),
      );
      if (matchIdx < 0) return;
      const matchLabel = projected.scenes[matchIdx]?.name || event.variantId;
      const br = ensureActiveBranch(draft, pid);
      appendOpEntry(br, {
        id: `op-${event.id}`,
        at: event.at,
        by: 'user',
        label: `Removed ${matchLabel}`,
        ops: [{ op: 'remove_scene', sceneId: event.variantId }],
      });
      const remaining = Math.max(1, projected.scenes.length - 1);
      if (st.sceneIndex >= remaining) {
        st.sceneIndex = remaining - 1;
      } else if (st.sceneIndex > matchIdx) {
        st.sceneIndex = Math.max(0, st.sceneIndex - 1);
      }
      return;
    }
    case 'ui/entityVisibilityToggled': {
      const pid = draft.workspace.openProjectId;
      if (!pid) return;
      // Session-backed Brushwork `.pc`: persist visibility (`visible: false` / remove) directly to `.pc`.
      if (st.holdTransformRoute?.projectId === pid && st.baseBook) {
        const sceneHolds = st.baseBook.scenes?.[st.sceneIndex]?.holds;
        const hold = findBookHold(sceneHolds, event.entityId);
        const bp = !hold ? findUniqueBackplate(st.baseBook, event.entityId) : null;
        if (hold || bp) {
          const key = holdTransformKey(st.sceneIndex, event.entityId);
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
          st.liveControlSeq += 1;
          st.pendingHoldTransforms[key] = hold
            ? {
                projectId: pid,
                sceneIndex: st.sceneIndex,
                entityId: event.entityId,
                hold: { ...(pending?.hold ?? {}), visible: nextVisible },
                seq: st.liveControlSeq,
              }
            : {
                projectId: pid,
                sceneIndex: st.sceneIndex,
                entityId: event.entityId,
                backplate: { ...(pending?.backplate ?? {}), visible: nextVisible },
                seq: st.liveControlSeq,
              };
          return;
        }
      }
      if (selectIsSessionUndoDoc(draft)) return;
      const ov = ensureOverrides(draft, pid);
      const { hiddenIds } = resolveBranchStateAtCursor(ov, st.sceneIndex);
      const nextHidden = !hiddenIds.has(event.entityId);
      const br = ensureActiveBranch(draft, pid);
      appendOpEntry(br, {
        id: `op-${event.id}`,
        at: event.at,
        by: 'user',
        sceneIndex: st.sceneIndex,
        label: `${nextHidden ? 'Hid' : 'Showed'} ${prettyEntityName(event.entityId)}`,
        ops: [{ op: 'set_visibility', entityId: event.entityId, hidden: nextHidden }],
      });
      return;
    }
    case 'ui/entityDeleted': {
      const pid = draft.workspace.openProjectId;
      if (!pid) return;
      // Session-backed Brushwork `.pc`: delete the hold or Backplate AST node directly in `.pc`.
      if (st.holdTransformRoute?.projectId === pid && st.baseBook) {
        const sceneHolds = st.baseBook.scenes?.[st.sceneIndex]?.holds;
        const hold = findBookHold(sceneHolds, event.entityId);
        const bp = !hold ? findUniqueBackplate(st.baseBook, event.entityId) : null;
        if (hold || bp) {
          const key = holdTransformKey(st.sceneIndex, event.entityId);
          st.liveControlSeq += 1;
          st.pendingHoldTransforms[key] = hold
            ? {
                projectId: pid,
                sceneIndex: st.sceneIndex,
                entityId: event.entityId,
                hold: { delete: true },
                seq: st.liveControlSeq,
              }
            : {
                projectId: pid,
                sceneIndex: st.sceneIndex,
                entityId: event.entityId,
                backplate: { delete: true },
                seq: st.liveControlSeq,
              };
          return;
        }
      }
      if (selectIsSessionUndoDoc(draft)) return;
      const br = ensureActiveBranch(draft, pid);
      appendOpEntry(br, {
        id: `op-${event.id}`,
        at: event.at,
        by: 'user',
        sceneIndex: st.sceneIndex,
        label: `Deleted ${prettyEntityName(event.entityId)}`,
        ops: [{ op: 'remove_entity', entityId: event.entityId }],
      });
      return;
    }
    case 'ui/layerDepthAdjusted': {
      const pid = draft.workspace.openProjectId;
      if (!pid || pid !== event.projectId) return;
      const rounded = Math.round(event.depth * 100) / 100;
      // Session-backed Brushwork `.pc`: route depth edits directly to `.pc` via `brushwork.entity.transform`.
      if (st.holdTransformRoute?.projectId === pid && st.baseBook) {
        const sceneHolds = st.baseBook.scenes?.[st.sceneIndex]?.holds;
        const hold = findBookHold(sceneHolds, event.layerId);
        const bp = !hold ? findUniqueBackplate(st.baseBook, event.layerId) : null;
        if (hold || bp) {
          const key = holdTransformKey(st.sceneIndex, event.layerId);
          const prev = st.pendingHoldTransforms[key];
          st.liveControlSeq += 1;
          st.pendingHoldTransforms[key] = hold
            ? {
                projectId: pid,
                sceneIndex: st.sceneIndex,
                entityId: event.layerId,
                hold: mergeHoldTransform(prev?.hold, hold.at, { depth: rounded }),
                seq: st.liveControlSeq,
              }
            : {
                projectId: pid,
                sceneIndex: st.sceneIndex,
                entityId: event.layerId,
                backplate: { ...(prev?.backplate ?? {}), depth: rounded },
                seq: st.liveControlSeq,
              };
          return;
        }
      }
      if (selectIsSessionUndoDoc(draft)) return;
      const br = ensureActiveBranch(draft, pid);
      const coalesceKey = `layer-depth:${st.sceneIndex}:${event.layerId}`;
      const last = br.cursor > 0 ? br.history[br.cursor - 1] : null;
      const nextEntry = {
        id: `op-${event.id}`,
        at: event.at,
        by: 'user' as const,
        sceneIndex: st.sceneIndex,
        label: `Depth ${prettyEntityName(event.layerId)} (${rounded > 0 ? `+${rounded}` : rounded})`,
        coalesceKey,
        ops: [{ op: 'update_hold' as const, entityId: event.layerId, hold: { depth: rounded } }],
      };
      if (last && last.coalesceKey === coalesceKey) {
        br.history[br.cursor - 1] = nextEntry;
      } else {
        appendOpEntry(br, nextEntry);
      }
      return;
    }
    case 'session/activePcPathChanged': {
      st.liveControlOverrides = {};
      st.runtimeLayers = [];
      st.pcInspectedNode = null;
      st.computedByVirtId = {};
      st.renderInspectorSections = st.renderInspectorSections.filter(
        (sec) => sec.scope !== 'entity' && !sec.targetId,
      );
      if (event.path && draft.workspace.openProjectId) {
        purgeSessionBranchOverrides(st, draft.workspace.openProjectId);
      }
      return;
    }
    case 'session/pcPagesLoaded': {
      if (event.entries.length > 0 && draft.workspace.openProjectId) {
        purgeSessionBranchOverrides(st, draft.workspace.openProjectId);
      }
      return;
    }
    case 'ui/sceneTapped': {
      st.runtimeLayers = [];
      return;
    }
    case 'stage/holdTransformRouteSynced': {
      st.holdTransformRoute = event.route;
      if (!event.route) {
        st.pendingHoldTransforms = {};
      } else {
        // `.pc` session documents own one canonical server history: purge any stale persisted
        // `VariationBranch.history` op-log entries so `projectBook` never overlays ghost edits.
        purgeSessionBranchOverrides(st, event.route.projectId);
      }
      return;
    }
    case 'stage/holdTransformSettled': {
      const entry = st.pendingHoldTransforms[event.key];
      if (entry && entry.seq <= event.seq) delete st.pendingHoldTransforms[event.key];
      return;
    }
    case 'stage/liveControlCommitted': {
      if (st.liveControlOverrides[event.key]?.seq === event.seq) {
        delete st.liveControlOverrides[event.key];
      }
      return;
    }
    case 'ui/inspectorControlReset': {
      const resetKey = `${event.targetId ?? ''}|${event.controlId}`;
      delete st.liveControlOverrides[resetKey];
      return;
    }
    case 'ui/inspectorControlChanged': {
      if (event.controlId.startsWith('pc.') || event.controlId.startsWith('schemaArg.')) {
        const key = `${event.targetId ?? ''}|${event.controlId}`;
        st.liveControlSeq += 1;
        st.liveControlOverrides[key] = { value: event.value, seq: st.liveControlSeq };
        return;
      }
      const pid = draft.workspace.openProjectId;
      if (!pid || !st.baseBook) return;
      const isSessionDoc = selectIsSessionUndoDoc(draft);
      const ov = ensureOverrides(draft, pid);
      const { branch, look, styleOverrides } = resolveBranchStateAtCursor(ov, st.sceneIndex);
      const routed = st.holdTransformRoute?.projectId === pid;
      // On `.pc` session documents, `st.baseBook` IS the canonical compiled book — never overlay
      // local `VariationBranch.history` via `projectBook`.
      const projected =
        routed || isSessionDoc
          ? applyHoldTransformPreviews(st.baseBook, st.pendingHoldTransforms, pid)
          : projectBook(st.baseBook, st.sceneIndex, ov, null);

      // Session-routed size of a selected Book-level backplate: same transient preview and
      // coalesced commit path as holds. A hold with this id in the current scene always wins.
      if (
        routed &&
        event.targetId &&
        event.controlId === 'entity.size' &&
        !findBookHold(projected.scenes[st.sceneIndex]?.holds, event.targetId) &&
        findUniqueVisibleBackplate(projected, event.targetId)
      ) {
        const key = holdTransformKey(st.sceneIndex, event.targetId);
        if (event.gesturePhase === 'cancel') {
          delete st.pendingHoldTransforms[key];
          return;
        }
        const size = asBackplateSize(event.value);
        if (size !== null) {
          st.liveControlSeq += 1;
          st.pendingHoldTransforms[key] = {
            projectId: pid,
            sceneIndex: st.sceneIndex,
            entityId: event.targetId,
            backplateSize: size,
            seq: st.liveControlSeq,
          };
        }
        return;
      }

      const activeProj = draft.workspace.projects.find((p) => p.id === pid);
      const adapter = getInspectorAdapter(activeProj?.targetId);
      if (!adapter) return;
      const patch = adapter.translateChange(
        projected,
        st.sceneIndex,
        { look, knobs: branch.knobs, overrides: styleOverrides },
        event.targetId,
        event.controlId,
        event.value,
      );
      if (!patch) return;

      // Session-routed Book `style.*` knobs (`glow`, `grain`, `wideBy`, `ground`, `framed`, etc.):
      // persist directly into root `Book { style { ... } }` in `.pc` (even when `st.hasAuthoring`
      // is true, replacing host-held `style.*` state with `.pc` as the single authority!).
      if (routed && !event.targetId && patch.kind === 'style') {
        const key = holdTransformKey(st.sceneIndex, '__book_look__');
        if (event.gesturePhase === 'cancel') {
          delete st.pendingHoldTransforms[key];
          return;
        }
        const prev = st.pendingHoldTransforms[key];
        const prevStyle =
          prev && 'bookStyle' in prev && prev.bookStyle ? prev.bookStyle : undefined;
        st.liveControlSeq += 1;
        st.pendingHoldTransforms[key] = {
          projectId: pid,
          sceneIndex: st.sceneIndex,
          entityId: '__book_look__',
          ...(patch.resetOverrides ? { resetBookStyle: true } : {}),
          ...(patch.overrides
            ? { bookStyle: { ...(patch.resetOverrides ? {} : prevStyle), ...patch.overrides } }
            : prevStyle && !patch.resetOverrides
              ? { bookStyle: prevStyle }
              : {}),
          seq: st.liveControlSeq,
        };
        return;
      }

      if (st.hasAuthoring && patch.kind === 'style') return;

      // Session-routed hold transforms (`at`, `size`, `depth`, `dots`, `brush`, `as`, `palette`):
      // keep only a transient preview; the stage engine persists it via the session command and
      // the canonical Book replaces it.
      const transform = routed && patch.kind === 'hold' ? asHoldTransform(patch.hold) : null;
      if (transform && patch.kind === 'hold') {
        const key = holdTransformKey(st.sceneIndex, patch.entityId);
        if (event.gesturePhase === 'cancel') {
          delete st.pendingHoldTransforms[key];
          return;
        }
        const current = findBookHold(projected.scenes[st.sceneIndex]?.holds, patch.entityId);
        if (current) {
          st.liveControlSeq += 1;
          st.pendingHoldTransforms[key] = {
            projectId: pid,
            sceneIndex: st.sceneIndex,
            entityId: patch.entityId,
            hold: mergeHoldTransform(st.pendingHoldTransforms[key]?.hold, current.at, transform),
            seq: st.liveControlSeq,
          };
        }
        return;
      }

      // `.pc`-backed session documents NEVER write shadow entries into `VariationBranch.history`.
      if (isSessionDoc || routed) return;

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

      const ops: PatchOp[] =
        patch.kind === 'batch' ? patch.patches.map(toOp) : [toOp(patch)];

      const br = ensureActiveBranch(draft, pid);
      appendOpEntry(br, {
        id: `op-${event.id}`,
        at: event.at,
        by: 'user',
        sceneIndex: st.sceneIndex,
        label: patch.label,
        coalesceKey: event.coalesceKey ? `${st.sceneIndex}:${event.coalesceKey}` : undefined,
        ops,
      });
      return;
    }
    case 'designer/patchProposed': {
      if (event.paintings) {
        for (const [pName, pData] of Object.entries(event.paintings)) {
          st.runtimePaintings[pName] = pData;
        }
      }
      if (selectIsSessionUndoDoc(draft)) return;
      const br = ensureActiveBranch(draft, event.projectId);
      if (event.patch.ops.length > 0 || event.patch.look) {
        const firstOp = event.patch.ops[0];
        const firstTarget = firstOp && 'entityId' in firstOp ? firstOp.entityId : undefined;
        const fallbackLabel = event.patch.look
          ? `Look: ${event.patch.look}`
          : firstTarget
            ? `Updated ${prettyEntityName(firstTarget)}`
            : 'AI edit';
        appendOpEntry(br, {
          id: `op-${event.id}`,
          at: event.at,
          by: 'ai',
          sceneIndex: st.sceneIndex,
          label: event.patch.summary || fallbackLabel,
          look: event.patch.look,
          ops: event.patch.ops,
        });
      }
      return;
    }
    case 'ui/historyUndone': {
      if (selectIsSessionUndoDoc(draft) || st.authoringCanUndo || st.sessionCanUndo) return;
      const pid = draft.workspace.openProjectId;
      if (!pid) return;
      const br = ensureActiveBranch(draft, pid);
      if (br.cursor > 0) br.cursor -= 1;
      if (st.baseBook && !st.baseBook.renderModuleId) {
        const ov = ensureOverrides(draft, pid);
        const projected = projectBook(st.baseBook, 0, ov, null, st.runtimePaintings);
        st.sceneIndex = Math.max(0, Math.min(st.sceneIndex, Math.max(0, projected.scenes.length - 1)));
      }
      return;
    }
    case 'ui/historyRedone': {
      if (selectIsSessionUndoDoc(draft) || st.authoringCanRedo || st.sessionCanRedo) return;
      const pid = draft.workspace.openProjectId;
      if (!pid) return;
      const br = ensureActiveBranch(draft, pid);
      if (br.cursor < br.history.length) br.cursor += 1;
      if (st.baseBook && !st.baseBook.renderModuleId) {
        const ov = ensureOverrides(draft, pid);
        const projected = projectBook(st.baseBook, 0, ov, null, st.runtimePaintings);
        st.sceneIndex = Math.max(0, Math.min(st.sceneIndex, Math.max(0, projected.scenes.length - 1)));
      }
      return;
    }
    case 'stage/pcInterfaceSynced': {
      assignReconciled(st, prevSt, 'pcInterface', event.pcInterface);
      return;
    }
    case 'stage/pcInspectedSynced': {
      const prevNode = prevSt.pcInspectedNode;
      const next = event.pcInspectedNode;
      if (
        prevNode &&
        next &&
        prevNode.virtId === next.virtId &&
        prevNode.revision > 0 &&
        next.revision > 0 &&
        next.revision < prevNode.revision
      ) {
        return;
      }
      assignReconciled(st, prevSt, 'pcInspectedNode', next);
      return;
    }
    case 'ui/styleMixinSelected': {
      const prevMixin = st.selectedStyleMixin;
      st.selectedStyleMixin = event.mixin;
      if (
        !event.mixin ||
        !prevMixin ||
        prevMixin.file !== event.mixin.file ||
        prevMixin.name !== event.mixin.name
      ) {
        st.pcInspectedStyleMixin = null;
      }
      return;
    }
    case 'stage/pcStyleMixinInspectedSynced': {
      assignReconciled(st, prevSt, 'pcInspectedStyleMixin', event.pcInspectedStyleMixin);
      return;
    }
    case 'stage/computedSynced': {
      if (
        event.selectionRev !== undefined &&
        event.selectionRev < st.computedSelectionRev
      ) {
        return;
      }
      if (event.selectionRev !== undefined) {
        st.computedSelectionRev = event.selectionRev;
      }
      assignReconciled(st, prevSt, 'computedByVirtId', event.byNodeId);
      return;
    }
    case 'ui/timelineSelected': {
      st.timelinePlaying = false;
      st.timelineTimeSeconds = 0;
      st.selectedTimelineItem = null;
      return;
    }
    case 'stage/pcDiagnosticsSynced': {
      assignReconciled(st, prevSt, 'pcDiagnostics', event.diagnostics);
      return;
    }
    case 'stage/mountedArtifactsSynced': {
      st.mountedArtifacts = event.merge
        ? { ...st.mountedArtifacts, ...event.artifacts }
        : { ...event.artifacts };
      return;
    }
    case 'ui/variantsReset': {
      st.activeDocVariants = [];
      return;
    }
    case 'ui/previewViewportWidthSelected': {
      st.previewViewportWidth =
        typeof event.widthPx === 'number' && Number.isFinite(event.widthPx) && event.widthPx > 0
          ? Math.round(event.widthPx)
          : null;
      return;
    }
    case 'ui/docVariantToggled': {
      const name = event.name.trim();
      if (!name) return;
      const idx = st.activeDocVariants.indexOf(name);
      if (idx >= 0) {
        st.activeDocVariants.splice(idx, 1);
      } else {
        if (event.exclusivePeers && event.exclusivePeers.length > 0) {
          const peerSet = new Set(event.exclusivePeers);
          st.activeDocVariants = st.activeDocVariants.filter((v) => !peerSet.has(v));
        }
        st.activeDocVariants.push(name);
      }
      return;
    }
    case 'ui/historyScrubbed': {
      if (selectIsSessionUndoDoc(draft) || st.sessionHistory.length > 0) return;
      const pid = draft.workspace.openProjectId;
      if (!pid) return;
      const br = ensureActiveBranch(draft, pid);
      br.cursor = Math.max(0, Math.min(br.history.length, Math.round(event.cursor)));
      return;
    }
  }
};
