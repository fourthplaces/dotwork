// Encapsulated Paperclip `target html` StageHost + AuthoringHost implementation.
// Plugs into any `RenderEngineRegistry` identically to GPU Skins and Brushwork.

import type {
  BackingComponentModule,
  CodeRuntimeError,
  RenderMode,
} from '@dotwork/code-runtime';
import type {
  AuthoringHost,
  CanvasToolCommitPlan,
  CanvasToolGesture,
  CanvasToolSpec,
  CapturedFrameResult,
  CompiledMountArtifact,
  ComputedNodeState,
  DropActionSpec,
  DropSourceKind,
  EngineCapabilities,
  InspectorControlValue,
  NodeBarCapabilities,
  PlaytestKeyframe,
  PlaytestStateSnapshot,
  PlaytestTimelineMarker,
  PlaytestTimelineSnapshot,
  RenderEngineHostContext,
  RenderEnginePlugin,
  RendererCommand,
  RendererFact,
  StageHost,
  SurfaceId,
  TimelineChoice,
  TimelineLoopMode,
  VariantItem,
} from '@dotwork/stage-protocol';
import { createHtmlInteractionHost } from './interaction.ts';
import { htmlPcStyleSchema } from './htmlStyleSchema.ts';
import { htmlSelectionManipulator } from './selectionManipulator.ts';
import { HtmlPatchSurface } from './patcher.ts';
import { createHtmlPreviewProvider } from './previewProvider.ts';
import type { HtmlCompiledTimeline, HtmlCssOutput, HtmlPatch } from './types.ts';

export const HTML_ENGINE_CAPABILITIES: EngineCapabilities = {
  targetId: 'html',
  label: 'HTML / CSS / React',
  categoryLabel: 'HTML',
  pluralLabel: 'HTML',
  surfaceKind: 'dom',
  rectSpace: 'world-px',
  defaultEntryFile: 'card.pc',
  defaultElementTag: 'div',
  clockModel: 'static',
  modes: [
    { id: 'design', label: 'Design', pointer: 'studio', clock: 'paused' },
    { id: 'preview', label: 'Preview', pointer: 'content', clock: 'running' },
  ],
  interaction: {
    hitTest: true,
    drillIn: true,
    geometryCadence: 'on-layout',
    measurements: ['insets', 'spacing', 'distance'],
    dropPlacements: ['inside', 'before', 'after'],
  },
  composition: {
    mountable: true,
    acceptsChildTargets: [],
  },
  workshop: {
    dimInContext: true,
    isolate: true,
    scopedVariants: true,
  },
  previewPolicy: {
    poster: 'static',
    cost: 'cheap',
  },
  supportsNodeRects: true,
  supportsComputedProps: true,
  supportsVariants: true,
  supportsTimeline: false,
  supportsScenes: false,
  supportsDrivers: true,
  supportsCues: false,
  supportsRollSweep: false,
  supportsCutout: false,
  supportsMultiSurface: true,
  supportsChildMounts: true,
  supportsBundleExport: true,
  supportsFrameCapture: true,
};

export const HTML_CANVAS_TOOLS: readonly CanvasToolSpec[] = [
  { id: 'select', label: 'Select', icon: 'select', shortcut: 'V', cursor: 'default' },
  { id: 'frame', label: 'Container', icon: 'box', shortcut: 'F', cursor: 'crosshair' },
  { id: 'text', label: 'Text', icon: 'text', shortcut: 'T', cursor: 'text' },
];

export function htmlDropActions(kind: DropSourceKind): DropActionSpec[] {
  if (kind === 'image' || kind === 'pdf' || kind === 'svg') {
    return [
      {
        id: 'embed-image',
        label: 'Embed Image Layer',
        description: 'Embed directly into the HTML layout and extract shared tokens to theme.pc',
        defaultAction: true,
        styleId: 'html-card',
      },
    ];
  }
  if (kind === 'video') {
    return [
      {
        id: 'embed-video',
        label: 'Embed Video Element',
        description: 'Insert a looping HTML video element',
        defaultAction: true,
        styleId: 'html-card',
      },
    ];
  }
  return [];
}

export interface HtmlStageHostOptions {
  useShadowDom?: boolean;
  renderMode?: RenderMode;
  resolveBackingModule?: (
    src: string,
    target: string,
    opts?: { beatId?: string; scriptHash?: string },
  ) => Promise<BackingComponentModule | null> | BackingComponentModule | null;
  resolveAssetUrl?: (relPath: string, beatId?: string) => string;
  onCodeError?: (err: CodeRuntimeError) => void;
  onRequestAiFix?: (err: CodeRuntimeError) => void;
  /** Invoked if a patch-only `applyPatches` arrives before initial payload hydration. */
  onNeedsHydrate?: () => void;
}

export function createHtmlStageHost(
  ctx: RenderEngineHostContext,
  options?: HtmlStageHostOptions,
): StageHost {
  const listeners = new Set<(fact: RendererFact) => void>();
  const surfaces = new Map<SurfaceId, HtmlPatchSurface>();
  const observers = new Map<SurfaceId, ResizeObserver>();
  let latestPayload: HtmlCssOutput | null = isHtmlCssOutput(ctx.initialPayload)
    ? ctx.initialPayload
    : null;
  let latestMountedArtifacts: Record<string, CompiledMountArtifact> = {};
  let activeMountScopeVirtId: string | null = null;
  let forcedVariants: Record<string, boolean> = {};
  let activeDocVariants = new Set<string>();
  let selectedNodeId: string | null = null;
  let selectedNodeIds: string[] = [];
  let lastSelectionRev: number | undefined = undefined;
  const selectedTimelineByComponent = new Map<string, string>();
  let currentRenderMode: RenderMode = options?.renderMode ?? 'canvas';
  let currentZoom = 1;
  let timelineTimeSeconds = 0;
  let disposed = false;
  let pendingRectsRaf: number | null = null;
  let pendingTimelineSyncRaf: number | null = null;
  let documentRevision = 0;
  let layoutEpoch = 0;
  const bumpLayoutEpoch = () => {
    layoutEpoch += 1;
  };

  const htmlNodeContainsId = (node: HtmlCssOutput['components'][number]['root'], id: string): boolean => {
    if ('sourceId' in node && node.sourceId === id) return true;
    if ('virtId' in node && node.virtId === id) return true;
    if (node.kind === 'element' && node.children) {
      return node.children.some((ch) => htmlNodeContainsId(ch, id));
    }
    return false;
  };

  /** Resolve a selected `virtId` (definition node, child, repeated instance, or slot) to `{ sourceId, componentName }`. */
  const resolveSelectionContext = (
    forNodeId?: string | null,
  ): { virtId: string | null; sourceId: string | null; componentName: string | null } => {
    const targetNodeId = forNodeId !== undefined ? forNodeId : selectedNodeId;
    if (!targetNodeId) return { virtId: null, sourceId: null, componentName: null };

    // 1. Live DOM metadata first (authoritative for repeated component instances & shadow children)
    for (const s of surfaces.values()) {
      const meta = s.resolveNodeMeta(targetNodeId);
      if (meta) {
        const ownerComp =
          (meta.componentRefName
            ? latestPayload?.components.find((c) => c.name === meta.componentRefName)
            : null) ??
          latestPayload?.components.find(
            (c) =>
              htmlNodeContainsId(c.root, meta.virtId) ||
              htmlNodeContainsId(c.root, meta.sourceId),
          ) ??
          null;
        return {
          virtId: meta.virtId,
          sourceId: meta.sourceId,
          componentName: ownerComp?.name ?? meta.componentRefName ?? null,
        };
      }
    }

    // 2. Fallback to compiled payload component trees (works before DOM attach / in headless tests)
    const ownerComp = latestPayload?.components.find(
      (c) => c.name === targetNodeId || htmlNodeContainsId(c.root, targetNodeId),
    );
    return {
      virtId: targetNodeId,
      sourceId: targetNodeId,
      componentName: ownerComp?.name ?? null,
    };
  };

  const resolveComponentTimelines = (forNodeId?: string | null): {
    timelines: HtmlCompiledTimeline[];
    sourceId: string | null;
    componentName: string | null;
  } => {
    const all = latestPayload?.timelines;
    if (!all || all.length === 0) return { timelines: [], sourceId: null, componentName: null };
    const timeDriven = all.filter(
      (t) => t.driver === 'time' && Number.isFinite(t.durationSeconds) && t.durationSeconds > 0,
    );
    if (timeDriven.length === 0) return { timelines: [], sourceId: null, componentName: null };

    // Zero Phantom Selection: never fall back to `timeDriven[0]` when nothing is selected!
    const ctx = resolveSelectionContext(forNodeId);
    if (!ctx.virtId) return { timelines: [], sourceId: null, componentName: null };

    if (ctx.componentName) {
      const byComp = timeDriven.filter((t) => t.componentName === ctx.componentName);
      if (byComp.length > 0) {
        return { timelines: byComp, sourceId: ctx.sourceId, componentName: ctx.componentName };
      }
    }
    if (ctx.sourceId) {
      const direct = timeDriven.filter((t) =>
        t.keyframes.some((kf) => kf.nodeId === ctx.sourceId || kf.nodeId === ctx.virtId),
      );
      if (direct.length > 0) {
        return {
          timelines: direct,
          sourceId: ctx.sourceId,
          componentName: direct[0]!.componentName,
        };
      }
    }
    return { timelines: [], sourceId: ctx.sourceId, componentName: ctx.componentName };
  };

  const resolveActiveTimeline = (forNodeId?: string | null): HtmlCompiledTimeline | null => {
    const { timelines, sourceId, componentName } = resolveComponentTimelines(forNodeId);
    if (timelines.length === 0) return null;

    // 1. If a specific animated child is selected (e.g. `ringMid` -> `orbitMid`), prefer the blend animating it
    //    unless the user explicitly chose a different blend on this component via `selectTimeline`.
    const explicitId = componentName ? selectedTimelineByComponent.get(componentName) : undefined;
    if (explicitId) {
      const explicit = timelines.find((t) => t.id === explicitId);
      if (explicit) return explicit;
    }
    if (sourceId) {
      const direct = timelines.find((t) =>
        t.keyframes.some((kf) => kf.nodeId === sourceId),
      );
      if (direct) return direct;
    }
    return timelines[0] ?? null;
  };

  const collectAllTimeKeyframeNames = (): Set<string> => {
    const names = new Set<string>();
    for (const tl of latestPayload?.timelines ?? []) {
      if (tl.driver === 'time') {
        for (const k of tl.keyframeNames) names.add(k);
      }
    }
    return names;
  };

  const syncSurfaceAnimations = (surface: HtmlPatchSurface) => {
    const kfSet = collectAllTimeKeyframeNames();
    if (kfSet.size === 0) return;
    if (currentRenderMode === 'preview') {
      surface.seekAnimations(null, kfSet);
      return;
    }
    const tl = resolveActiveTimeline();
    if (!tl) {
      // Freeze all animations at rest (0s) in Design mode even when nothing is selected
      surface.seekAnimations(0, kfSet);
      return;
    }
    const clamped = Math.max(0, Math.min(tl.durationSeconds, timelineTimeSeconds));
    surface.seekAnimations(clamped, new Set(tl.keyframeNames));
  };

  const syncAllSurfaceAnimations = (scheduleFollowup = false) => {
    if (collectAllTimeKeyframeNames().size === 0) return;
    for (const s of surfaces.values()) {
      syncSurfaceAnimations(s);
    }
    if (scheduleFollowup && typeof requestAnimationFrame === 'function') {
      if (pendingTimelineSyncRaf !== null && typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(pendingTimelineSyncRaf);
      }
      pendingTimelineSyncRaf = requestAnimationFrame(() => {
        pendingTimelineSyncRaf = null;
        if (disposed) return;
        for (const s of surfaces.values()) {
          syncSurfaceAnimations(s);
        }
      });
    }
  };

  const interaction = createHtmlInteractionHost({
    surfaces,
    registry: ctx.registry,
    getRevision: () => documentRevision,
    getLayoutEpoch: () => layoutEpoch,
    getActiveMountScope: () => activeMountScopeVirtId,
  });

  const emit = (fact: RendererFact) => {
    if (disposed) return;
    for (const fn of listeners) fn(fact);
  };

  const emitComputedForIds = (
    ids: readonly string[],
    selectionRev?: number,
    emitLegacySections = true,
  ) => {
    const byNodeId: Record<string, ComputedNodeState> = {};
    let firstComputed: ComputedNodeState | null = null;
    let emittedSections = false;
    for (const id of ids) {
      if (!id) continue;
      for (const s of surfaces.values()) {
        const { computed, sections } = s.inspectNode(id);
        if (computed) {
          const tagged: ComputedNodeState = {
            ...computed,
            revision: documentRevision,
            ...(selectionRev !== undefined ? { selectionRev } : {}),
          };
          byNodeId[id] = tagged;
          if (!firstComputed) firstComputed = tagged;
          if (emitLegacySections && ids.length === 1 && sections.length > 0) {
            emit({ kind: 'inspectorUpdated', sections });
            emittedSections = true;
          }
          break;
        }
      }
    }
    if (emitLegacySections && !emittedSections) {
      emit({ kind: 'inspectorUpdated', sections: [] });
    }
    emit({ kind: 'computedBatchUpdated', byNodeId, selectionRev });
    if (firstComputed) {
      emit({ kind: 'computedUpdated', state: firstComputed });
    }
  };

  const emitRectsForSurface = (surface: HtmlPatchSurface) => {
    bumpLayoutEpoch();
    const { nodeRects, boxes, instanceRects } = surface.measureNodeRects();
    emit({ kind: 'nodeRectsUpdated', rects: nodeRects });
    emit({ kind: 'instanceRectsUpdated', instanceRects });
    emit({ kind: 'rectsUpdated', rects: boxes });
    if (selectedNodeIds.length > 0) {
      emitComputedForIds(selectedNodeIds, lastSelectionRev, true);
    }
  };

  const emitRectsAll = () => {
    for (const s of surfaces.values()) {
      emitRectsForSurface(s);
    }
  };

  /** Coalesce Shadow DOM rect measurements to 1 animation frame during rapid streaming patches. */
  const scheduleEmitRectsAll = () => {
    bumpLayoutEpoch();
    if (typeof requestAnimationFrame !== 'function') {
      emitRectsAll();
      return;
    }
    if (pendingRectsRaf !== null) return;
    pendingRectsRaf = requestAnimationFrame(() => {
      pendingRectsRaf = null;
      if (!disposed) emitRectsAll();
    });
  };

  const buildTimelineSnapshot = (): PlaytestTimelineSnapshot | null => {
    const tl = resolveActiveTimeline();
    if (!tl) return null;
    const clampedTime = Math.max(0, Math.min(tl.durationSeconds, timelineTimeSeconds));
    const loopMode: TimelineLoopMode =
      tl.loopMode === 'once' || tl.loopMode === 'pingpong' ? tl.loopMode : 'loop';
    const markers: PlaytestTimelineMarker[] = [];
    for (let i = 0; i < tl.stops.length; i++) {
      const stop = tl.stops[i]!;
      // Skip the closing 100% return-to-base stop as a duplicate chip; it stays visible as a keyframe diamond.
      if (i === tl.stops.length - 1 && stop.percent >= 99.9 && (stop.state === '*' || stop.state === 'base')) {
        continue;
      }
      const nextStop = tl.stops[i + 1];
      markers.push({
        id: stop.id,
        label: stop.label,
        timeSeconds: stop.timeSeconds,
        durationSeconds: nextStop ? Math.max(0, nextStop.timeSeconds - stop.timeSeconds) : undefined,
      });
    }
    const keyframes: PlaytestKeyframe[] = tl.keyframes.map((kf) => ({
      id: kf.id,
      nodeId: kf.nodeId,
      timeSeconds: kf.timeSeconds,
      properties: kf.properties,
      easing: kf.easing,
    }));
    return {
      durationSeconds: tl.durationSeconds,
      currentTimeSeconds: clampedTime,
      loopMode,
      markers,
      keyframes,
    };
  };

  const buildPlaytestSnapshot = (): PlaytestStateSnapshot | null => {
    if (!latestPayload) return null;
    const selectedComponentName = resolveSelectionContext().componentName;
    const variants = extractVariantsFromPayload(
      latestPayload,
      forcedVariants,
      selectedComponentName,
    );
    const timeline = buildTimelineSnapshot();
    return {
      scenes: [],
      activeSceneIndex: 0,
      cues: [],
      drivers: [],
      calm: false,
      supportsCutout: false,
      supportsExportBundle: true,
      supportsRoll: false,
      supportsSweep: false,
      supportsSaveVariant: false,
      supportsMultiSurface: false,
      variants,
      candidates: [],
      previewCandidateId: null,
      timeline,
    };
  };

  const emitPlaytest = () => {
    const playtest = buildPlaytestSnapshot();
    if (playtest) {
      emit({ kind: 'playtestSynced', playtest });
    }
  };

  const attachSurfaceElement = (surfaceId: SurfaceId, container: HTMLElement | null) => {
    const existing = surfaces.get(surfaceId);
    if (existing) {
      existing.dispose();
      surfaces.delete(surfaceId);
    }
    const existingObs = observers.get(surfaceId);
    if (existingObs) {
      existingObs.disconnect();
      observers.delete(surfaceId);
    }
    if (!container || disposed) return;

    const surface = new HtmlPatchSurface(container, {
      registry: ctx.registry,
      useShadowDom: options?.useShadowDom,
      renderMode: options?.renderMode,
      initialMountedArtifacts: latestMountedArtifacts,
      resolveBackingModule: options?.resolveBackingModule,
      resolveAssetUrl: options?.resolveAssetUrl,
      onCodeError: options?.onCodeError,
      onRequestAiFix: options?.onRequestAiFix,
      onVariantsChanged: (next) => {
        forcedVariants = { ...next };
        emitPlaytest();
      },
    });
    surfaces.set(surfaceId, surface);
    surface.setZoom(currentZoom);
    if (activeMountScopeVirtId) {
      surface.setActiveMountScope(activeMountScopeVirtId);
    }

    if (latestPayload) {
      surface.renderInitial(latestPayload);
      surface.setDocVariants([...activeDocVariants]);
      surface.setForcedVariants(forcedVariants);
      syncAllSurfaceAnimations(true);
      emitRectsForSurface(surface);
      emitPlaytest();
    } else if (activeDocVariants.size > 0) {
      surface.setDocVariants([...activeDocVariants]);
    }

    if (typeof ResizeObserver === 'function') {
      const ro = new ResizeObserver(() => scheduleEmitRectsAll());
      ro.observe(container);
      observers.set(surfaceId, ro);
    }
  };

  const authoring: AuthoringHost = {
    setControl: (controlId: string, value: InspectorControlValue) => {
      if (controlId === 'renderMode' && (value === 'canvas' || value === 'preview' || value === 'export')) {
        currentRenderMode = value;
        for (const s of surfaces.values()) {
          s.setRenderMode(value);
        }
        syncAllSurfaceAnimations(false);
        return;
      }
      if (controlId === 'activeMountScope') {
        activeMountScopeVirtId = typeof value === 'string' && value.length > 0 ? value : null;
        for (const s of surfaces.values()) {
          s.setActiveMountScope(activeMountScopeVirtId);
        }
        return;
      }
      if (controlId === 'previewViewportWidth') {
        const w = typeof value === 'number' && Number.isFinite(value) && value > 0 ? value : null;
        for (const s of surfaces.values()) {
          s.setPreviewViewportWidth(w);
        }
        scheduleEmitRectsAll();
        return;
      }
      if (controlId === 'docVariants') {
        const list =
          typeof value === 'string'
            ? value.split(/\s+/).filter(Boolean)
            : [];
        activeDocVariants = new Set(list);
        for (const s of surfaces.values()) {
          s.setDocVariants([...activeDocVariants]);
        }
        scheduleEmitRectsAll();
        return;
      }
      if (controlId.startsWith('docVariant:')) {
        const name = controlId.slice('docVariant:'.length).trim();
        if (name) {
          if (Boolean(value)) activeDocVariants.add(name);
          else activeDocVariants.delete(name);
          for (const s of surfaces.values()) {
            s.setDocVariants([...activeDocVariants]);
          }
          scheduleEmitRectsAll();
        }
        return;
      }
      if (controlId.startsWith('variant:')) {
        const name = controlId.slice('variant:'.length);
        forcedVariants = { ...forcedVariants, [name]: Boolean(value) };
        for (const s of surfaces.values()) {
          s.setForcedVariants(forcedVariants);
        }
        scheduleEmitRectsAll();
        emitPlaytest();
      }
    },
    setLayerState: (layerId, stateId) => {
      forcedVariants = { ...forcedVariants, [layerId]: stateId === 'on' || stateId === 'true' };
      for (const s of surfaces.values()) s.setForcedVariants(forcedVariants);
      scheduleEmitRectsAll();
      emitPlaytest();
    },
    previewControl: (controlId, value, targetEntityId) => {
      let handled = false;
      for (const s of surfaces.values()) {
        if (s.previewControl(controlId, value, targetEntityId)) {
          handled = true;
        }
      }
      if (handled) scheduleEmitRectsAll();
      return handled;
    },
    clearPreviewControl: () => {
      bumpLayoutEpoch();
      for (const s of surfaces.values()) {
        s.clearPreviewStyles();
      }
    },
    setDragInflation: (active) => {
      for (const s of surfaces.values()) {
        s.setDragInflation(active);
      }
      scheduleEmitRectsAll();
    },
    attachSurfaceElement,
  };

  const send = (command: RendererCommand) => {
    if (disposed) return;
    switch (command.kind) {
      case 'applyPayload': {
        if (
          command.payload &&
          typeof command.payload === 'object' &&
          (command.payload as { __dwScriptContext?: unknown }).__dwScriptContext === true
        ) {
          const sc = command.payload as {
            historyBeatId?: string;
            scriptHashes?: Record<string, string>;
          };
          for (const s of surfaces.values()) {
            s.setScriptContext({ beatId: sc.historyBeatId, scriptHashes: sc.scriptHashes });
          }
          break;
        }
        if (isHtmlCssOutput(command.payload)) {
          documentRevision += 1;
          latestPayload = command.payload;
          for (const s of surfaces.values()) {
            s.renderInitial(latestPayload);
            s.setForcedVariants(forcedVariants);
          }
          syncAllSurfaceAnimations(true);
          emitRectsAll();
          emitPlaytest();
        }
        break;
      }
      case 'applyPatches': {
        const patches = command.patches as HtmlPatch[];
        const fallback = isHtmlCssOutput(command.fallbackPayload) ? command.fallbackPayload : null;
        if (!latestPayload) {
          if (fallback) {
            latestPayload = fallback;
            for (const s of surfaces.values()) {
              s.renderInitial(latestPayload);
              s.setForcedVariants(forcedVariants);
            }
            syncAllSurfaceAnimations(true);
            emitRectsAll();
            emitPlaytest();
          } else {
            options?.onNeedsHydrate?.();
          }
          break;
        }
        for (const s of surfaces.values()) {
          s.applyPatches(patches);
        }
        if (fallback) {
          latestPayload = fallback;
          syncAllSurfaceAnimations(true);
          emitPlaytest();
        }
        scheduleEmitRectsAll();
        break;
      }
      case 'updateMountedArtifacts': {
        latestMountedArtifacts = { ...latestMountedArtifacts, ...command.artifacts };
        for (const s of surfaces.values()) {
          s.updateMountedArtifacts(command.artifacts);
        }
        scheduleEmitRectsAll();
        break;
      }
      case 'setHighlight': {
        for (const s of surfaces.values()) {
          s.setHighlight(command.entityIds, command.mode ?? 'dim');
        }
        break;
      }
      case 'setVariants': {
        if (command.targetId) {
          for (const s of surfaces.values()) {
            s.setScopedVariants(command.targetId, command.variants);
          }
          scheduleEmitRectsAll();
          break;
        }
        forcedVariants = { ...forcedVariants, ...command.variants };
        for (const s of surfaces.values()) {
          s.clearScopedVariants();
          s.setForcedVariants(forcedVariants);
        }
        scheduleEmitRectsAll();
        emitPlaytest();
        break;
      }
      case 'setMode': {
        bumpLayoutEpoch();
        const nextMode = command.mode === 'preview' ? 'preview' : 'canvas';
        currentRenderMode = nextMode;
        for (const s of surfaces.values()) {
          s.setRenderMode(nextMode);
        }
        syncAllSurfaceAnimations(false);
        break;
      }
      case 'seek': {
        bumpLayoutEpoch();
        const tl = resolveActiveTimeline();
        const maxDur = tl?.durationSeconds ?? Number.POSITIVE_INFINITY;
        timelineTimeSeconds = Math.max(0, Math.min(maxDur, command.timeSeconds));
        const kfSet = tl ? new Set(tl.keyframeNames) : undefined;
        for (const s of surfaces.values()) {
          s.seekAnimations(timelineTimeSeconds, kfSet);
        }
        if (selectedNodeIds.length > 0) {
          emitComputedForIds(selectedNodeIds, lastSelectionRev, false);
        }
        break;
      }
      case 'selectTimeline': {
        const compName = resolveSelectionContext().componentName;
        if (compName && command.timelineId) {
          const { timelines } = resolveComponentTimelines();
          const chosen = timelines.find((t) => t.id === command.timelineId);
          if (chosen) {
            selectedTimelineByComponent.set(compName, chosen.id);
            timelineTimeSeconds = 0;
            if (currentRenderMode !== 'preview') {
              const kfSet = new Set(chosen.keyframeNames);
              for (const s of surfaces.values()) {
                s.seekAnimations(0, kfSet);
              }
            }
            emitPlaytest();
          }
        }
        break;
      }
      case 'setPlaying': {
        for (const s of surfaces.values()) {
          s.getMountManager().setPlaying(Boolean(command.playing));
        }
        break;
      }
      case 'resetSim': {
        for (const s of surfaces.values()) {
          s.getMountManager().resetSim();
        }
        break;
      }
      case 'inspectNode':
      case 'inspectNodes': {
        const prevTimelineId = resolveActiveTimeline()?.id ?? null;
        const prevCompName = resolveSelectionContext().componentName;
        const nextIds =
          command.kind === 'inspectNodes'
            ? command.nodeIds.filter(Boolean)
            : command.nodeId
              ? [command.nodeId]
              : [];
        selectedNodeIds = [...nextIds];
        selectedNodeId = nextIds[0] ?? null;
        lastSelectionRev = command.selectionRev;

        const nextCtx = resolveSelectionContext();
        // If user clicked a specific child directly animated by a named blend, clear any stale
        // manual blend pin on that component so clicking `ringMid` auto-focuses `orbitMid`.
        if (nextCtx.componentName && nextCtx.sourceId) {
          const { timelines } = resolveComponentTimelines();
          const directHit = timelines.find((t) =>
            t.keyframes.some((kf) => kf.nodeId === nextCtx.sourceId),
          );
          if (directHit) {
            selectedTimelineByComponent.delete(nextCtx.componentName);
          }
        }

        const nextTl = resolveActiveTimeline();
        const nextTimelineId = nextTl?.id ?? null;
        const nextCompName = nextCtx.componentName;
        if (nextTimelineId !== prevTimelineId || nextCompName !== prevCompName) {
          timelineTimeSeconds = 0;
          if (nextTl && currentRenderMode !== 'preview') {
            const kfSet = new Set(nextTl.keyframeNames);
            for (const s of surfaces.values()) {
              s.seekAnimations(0, kfSet);
            }
          }
          emitPlaytest();
        }
        emitComputedForIds(selectedNodeIds, command.selectionRev, true);
        break;
      }
      case 'setViewport': {
        if (typeof command.zoom === 'number' && Number.isFinite(command.zoom) && command.zoom > 0) {
          currentZoom = command.zoom;
          for (const s of surfaces.values()) {
            s.setZoom(currentZoom);
          }
        }
        break;
      }
      case 'setControl': {
        authoring.setControl?.(command.controlId, command.value);
        break;
      }
      case 'captureFrames': {
        void captureFrame({ format: 'png' }).then((captured) => {
          emit({
            kind: 'framesCaptured',
            requestId: command.requestId,
            frames: captured ? [captured.dataUrl] : [],
          });
        });
        break;
      }
      case 'dispose': {
        dispose();
        break;
      }
      default:
        break;
    }
  };

  const dispose = () => {
    if (disposed) return;
    disposed = true;
    if (pendingRectsRaf !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(pendingRectsRaf);
      pendingRectsRaf = null;
    }
    if (pendingTimelineSyncRaf !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(pendingTimelineSyncRaf);
      pendingTimelineSyncRaf = null;
    }
    for (const ro of observers.values()) ro.disconnect();
    observers.clear();
    for (const s of surfaces.values()) s.dispose();
    surfaces.clear();
    listeners.clear();
  };

  const captureFrame = async (opts?: {
    width?: number;
    height?: number;
    format?: 'png' | 'webp' | 'svg';
  }): Promise<CapturedFrameResult | null> => {
    const primary = surfaces.values().next().value;
    if (primary) {
      await primary.waitForFontsReady();
      const captured = await primary.capturePng({
        width: opts?.width,
        height: opts?.height,
      });
      if (captured) return captured;
    }
    if (!latestPayload) return null;
    const width = Math.max(64, Math.round(opts?.width ?? 640));
    const height = Math.max(64, Math.round(opts?.height ?? 400));
    const css = (latestPayload.css ?? '').replace(/</g, '&lt;');
    const rawTitle = latestPayload.components[0]?.name ?? 'HTML Canvas';
    const title = rawTitle
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}"><foreignObject width="100%" height="100%"><div xmlns="http://www.w3.org/1999/xhtml" style="width:100%;height:100%;background:#0a0a0d;color:#f3f2ed;font-family:Inter,-apple-system,sans-serif;padding:16px;box-sizing:border-box;"><style>${css}</style><div>${title}</div></div></foreignObject></svg>`;
    const dataUrl = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
    return { dataUrl, width, height, format: 'svg' };
  };

  const describeNodeCapabilities = (
    nodeId: string | null,
  ): Partial<NodeBarCapabilities> | null => {
    const { timelines, sourceId } = resolveComponentTimelines(nodeId);
    const tl = resolveActiveTimeline(nodeId);
    if (!tl) return { timeline: null };
    const choices: TimelineChoice[] | undefined =
      timelines.length > 1
        ? timelines.map((t) => ({
            id: t.id,
            label: t.name ?? t.componentName,
            durationSeconds: t.durationSeconds,
          }))
        : undefined;
    return {
      timeline: {
        scopeId: tl.id,
        scopeLabel: tl.name ? `${tl.componentName} · ${tl.name}` : tl.componentName,
        ...(choices ? { choices } : {}),
        ...(sourceId ? { activeSourceIds: [sourceId] } : {}),
        scrubbable: true,
        editableKeyframes: true,
        editableMarkers: true,
        editableTiming: true,
      },
    };
  };

  return {
    send,
    subscribe(listener) {
      listeners.add(listener);
      const playtest = buildPlaytestSnapshot();
      if (playtest) listener({ kind: 'playtestSynced', playtest });
      return () => listeners.delete(listener);
    },
    captureFrame,
    dispose,
    authoring,
    interaction,
    describeNodeCapabilities,
  };
}

/** Typed Paperclip `Expr::Measurement` wire value (`{ kind: 'measurement', value: { value, unit } }`). */
function pxExpr(value: number) {
  return { kind: 'measurement', value: { value, unit: 'px' } } as const;
}

/**
 * Translate a completed `Container` / `Text` / `Image` tool gesture into ONE ordered Paperclip
 * mutation batch inserting a uniquely named element into `context.parentId` (an AST element id)
 * and styling it with canonical camelCase declarations + typed `Expr` values.
 */
function buildHtmlToolGestureOps(
  gesture: CanvasToolGesture,
  context: { targetId: string; parentId: string },
): CanvasToolCommitPlan | null {
  const { toolId, start, end, surfaceSize } = gesture;
  if (toolId !== 'frame' && toolId !== 'box' && toolId !== 'text' && toolId !== 'image') {
    return null;
  }
  const surfW = surfaceSize?.width ?? 960;
  const surfH = surfaceSize?.height ?? 600;
  const wPx = Math.max(80, Math.round(Math.abs(end[0] - start[0]) * surfW));
  const hPx = Math.max(48, Math.round(Math.abs(end[1] - start[1]) * surfH));
  const uid = Math.random().toString(36).slice(2, 7);

  if (toolId === 'text') {
    // `name` doubles as the post-commit lookup key: client ids do not survive the file reparse.
    const id = `text_${uid}`;
    return {
      label: 'Insert Text',
      ops: [
        {
          op: 'insertChildElement',
          parentId: context.parentId,
          element: {
            id,
            tag: 'p',
            name: id,
            args: [],
            styles: [],
            overrides: [],
            children: [
              {
                kind: 'text',
                id: `${id}_t`,
                value: { kind: 'str', value: 'New text' },
                span: { start: 0, end: 0, line: 0, col: 0 },
              },
            ],
            span: { start: 0, end: 0, line: 0, col: 0 },
          },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'fontSize',
          value: pxExpr(16),
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'color',
          value: { kind: 'hexColor', value: '#f3f7ff' },
        },
      ],
    };
  }

  const id = `${toolId}_${uid}`;
  return {
    label:
      toolId === 'image' ? 'Insert Image' : toolId === 'frame' ? 'Insert Container' : 'Insert Box',
    ops: [
      {
        op: 'insertChildElement',
        parentId: context.parentId,
        element: {
          id,
          tag: toolId === 'image' ? 'img' : 'div',
          name: id,
          args: [],
          styles: [],
          overrides: [],
          children: [],
        },
      },
      {
        op: 'setElementStyleDecl',
        elementId: id,
        property: 'width',
        value: pxExpr(wPx),
      },
      {
        op: 'setElementStyleDecl',
        elementId: id,
        property: 'height',
        value: pxExpr(hPx),
      },
      {
        op: 'setElementStyleDecl',
        elementId: id,
        property: 'borderRadius',
        value: pxExpr(12),
      },
      {
        op: 'setElementStyleDecl',
        elementId: id,
        property: 'background',
        // rgba(148, 189, 255, 0.14) as an 8-digit hex color literal.
        value: { kind: 'hexColor', value: '#94bdff24' },
      },
    ],
  };
}

export const htmlEnginePlugin: RenderEnginePlugin = {
  targetId: 'html',
  capabilities: HTML_ENGINE_CAPABILITIES,
  pcStyleSchema: htmlPcStyleSchema,
  selectionManipulator: htmlSelectionManipulator,
  canvasTools: HTML_CANVAS_TOOLS,
  buildToolGestureOps: buildHtmlToolGestureOps,
  dropActions: htmlDropActions,
  createHost: (ctx) => createHtmlStageHost(ctx),
  createPreviewProvider: () => createHtmlPreviewProvider(),
};

function humanizeVariantName(raw: string): string {
  return raw
    .split(/[-_.\s]+/)
    .filter(Boolean)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(' ');
}

function formatTriggerLabels(triggers: unknown): string[] {
  if (!Array.isArray(triggers)) return [];
  const labels: string[] = [];
  for (const combo of triggers) {
    if (!Array.isArray(combo)) continue;
    const parts: string[] = [];
    for (const atom of combo) {
      if (!atom || typeof atom !== 'object') continue;
      const obj = atom as Record<string, unknown>;
      const kind = obj['kind'];
      const val = obj['value'];
      if (kind === 'str' && typeof val === 'string') {
        parts.push(val);
      } else if (kind === 'reference' && val && typeof val === 'object') {
        const segs = (val as Record<string, unknown>)['segments'];
        if (Array.isArray(segs)) parts.push(segs.map(String).join('.'));
      } else if (kind === 'call' && val && typeof val === 'object') {
        const fnName = (val as Record<string, unknown>)['name'];
        if (typeof fnName === 'string') parts.push(`${fnName}()`);
      } else if (kind === 'compare' && val && typeof val === 'object') {
        const cmp = val as Record<string, unknown>;
        const left = (cmp['left'] as Record<string, unknown> | undefined)?.['segments'];
        const op = cmp['op'];
        if (Array.isArray(left) && typeof op === 'string') {
          parts.push(`${left.map(String).join('.')} ${op}`);
        }
      }
    }
    if (parts.length > 0) labels.push(parts.join(' + '));
  }
  return labels;
}

function extractVariantsFromPayload(
  payload: HtmlCssOutput,
  forcedVariants: Record<string, boolean>,
  selectedComponentName: string | null = null,
): VariantItem[] {
  const comps = payload.components ?? [];
  // On multi-artboard files with empty selection (`selectedComponentName === null`), never leak
  // artboard #1's component-local variants into the global Top Bar (Zero Phantom Selection).
  if (!selectedComponentName && comps.length > 1) return [];

  // Collect pose-only `blend`-driven variant states per component so triggerless animation beats
  // (e.g. `outerHalf`, `totality`, `diamond`) stay in the Animation Bar and never pollute the Top Bar.
  const blendStatesByComp = new Map<string, Set<string>>();
  for (const tl of payload.timelines ?? []) {
    let set = blendStatesByComp.get(tl.componentName);
    if (!set) {
      set = new Set<string>();
      blendStatesByComp.set(tl.componentName, set);
    }
    for (const st of tl.stops ?? []) {
      if (st.state && st.state !== '*' && st.state !== 'base') {
        set.add(st.state);
      }
    }
  }

  const out: VariantItem[] = [];
  const seen = new Set<string>();
  for (const comp of comps) {
    if (selectedComponentName && comp.name !== selectedComponentName) continue;
    const blendStates = blendStatesByComp.get(comp.name);
    for (const raw of comp.variants ?? []) {
      if (!raw || typeof raw !== 'object') continue;
      const decl = raw as Record<string, unknown>;
      const kindObj = (decl['kind'] && typeof decl['kind'] === 'object'
        ? decl['kind']
        : decl) as Record<string, unknown>;
      const kind = kindObj['kind'];
      const triggers = formatTriggerLabels(kindObj['triggers']);
      if (kind === 'boolean' && typeof kindObj['name'] === 'string') {
        const name = kindObj['name'];
        // Skip triggerless pose-only animation beats (they belong in the Animation Bar)
        if (triggers.length === 0 && blendStates?.has(name)) continue;
        if (seen.has(`flag:${name}`)) continue;
        seen.add(`flag:${name}`);
        out.push({
          id: name,
          label: humanizeVariantName(name),
          lifecycle: 'builtIn',
          kind: 'flag',
          group: null,
          triggers: triggers.length > 0 ? triggers : undefined,
          active: Boolean(forcedVariants[name]),
        });
      } else if (kind === 'exclusive' && typeof kindObj['group'] === 'string') {
        const group = kindObj['group'];
        const states = Array.isArray(kindObj['states'])
          ? kindObj['states'].filter((s): s is string => typeof s === 'string')
          : [];
        const initial = typeof kindObj['initial'] === 'string' ? kindObj['initial'] : states[0] ?? '';
        const anyForced = states.some((st) => forcedVariants[st] === true);
        for (const st of states) {
          if (triggers.length === 0 && blendStates?.has(st)) continue;
          if (seen.has(`group:${group}:${st}`)) continue;
          seen.add(`group:${group}:${st}`);
          out.push({
            id: st,
            label: humanizeVariantName(st),
            lifecycle: 'builtIn',
            kind: 'exclusive',
            group,
            triggers: triggers.length > 0 ? triggers : undefined,
            active: anyForced ? forcedVariants[st] === true : st === initial,
          });
        }
      }
    }
  }
  return out;
}

function isHtmlCssOutput(val: unknown): val is HtmlCssOutput {
  if (!val || typeof val !== 'object') return false;
  const obj = val as Record<string, unknown>;
  return Array.isArray(obj['components']) && Array.isArray(obj['rules']);
}
