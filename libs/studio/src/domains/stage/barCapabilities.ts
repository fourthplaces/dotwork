import type {
  CanvasToolSpec,
  ControlBarLensSpec,
  EngineCapabilities,
  NodeBarCapabilities,
  NodeTimelineCapability,
  PcMutationOp,
  PlaytestTimelineSnapshot,
  TimelineEditCommand,
} from '@dotwork/stage-protocol';

export type ResolveBarCapabilitiesInput = {
  /** Root document / surface capabilities. */
  rootCapabilities: EngineCapabilities | null;
  rootScopeId?: string;
  rootScopeLabel?: string;
  /** Optional capabilities of a `<Mount>`ed child engine when the selection sits inside a child mount. */
  mountedCapabilities?: EngineCapabilities | null;
  mountedScopeId?: string | null;
  mountedScopeLabel?: string | null;
  /** Currently selected node ID & label (if any). */
  selectedNodeId?: string | null;
  selectedNodeLabel?: string | null;
  /** Unified canvas tools already resolved for the active surface/page. */
  canvasTools?: readonly CanvasToolSpec[];
  /** Active playtest timeline snapshot (if the active scope reports a timeline). */
  playtestTimeline?: PlaytestTimelineSnapshot | null;
  /** Whether the owning host currently reports a resettable simulation. */
  hasPlaytest?: boolean;
  /** Optional per-node capability override from `host.describeNodeCapabilities(selectedNodeId)`. */
  nodeOverride?: Partial<NodeBarCapabilities> | null;
  /** Whether Studio's AI Direct prompt is available in the current session. */
  hasDirectPrompt?: boolean;
  /** Live resting status indicators for collapsed lenses. */
  activeCanvasToolId?: string;
  timelinePlaying?: boolean;
  autoKey?: boolean;
  doodleStrokeCount?: number;
};

export type ResolvedBarCapabilities = {
  /** Merged capabilities for the current scope (Document -> Mounted Child -> Selected Node). */
  resolved: NodeBarCapabilities;
  /** Ordered list of capability-gated lenses to surface in the unified Morphing Control Bar. */
  lenses: ControlBarLensSpec[];
  /** Effective scrubbable timeline snapshot (null when the active scope has no timeline). */
  timeline: PlaytestTimelineSnapshot | null;
};

function deriveTimelineCapability(
  caps: EngineCapabilities | null,
  scopeId: string,
  scopeLabel: string,
  playtestTimeline: PlaytestTimelineSnapshot | null | undefined,
): NodeTimelineCapability | null {
  const declared = caps?.timeline;
  const hasReportedTimeline = Boolean(playtestTimeline && playtestTimeline.durationSeconds > 0);
  if (!declared && !hasReportedTimeline) return null;
  const scrubbable = Boolean(declared?.scrubbable || hasReportedTimeline);
  const editableKeyframes = Boolean(declared?.editableKeyframes);
  if (!scrubbable && !editableKeyframes) return null;
  return {
    scopeId,
    scopeLabel,
    scrubbable,
    editableKeyframes: declared?.editableKeyframes,
    editableMarkers: declared?.editableMarkers,
    editableTiming: declared?.editableTiming,
    easingPresets: declared?.easingPresets,
  };
}

/**
 * Pure, target-agnostic resolver for Studio's Unified Morphing Control Bar.
 *
 * Resolution chain (most specific wins):
 *   1. Root document / surface capabilities (`EngineCapabilities`)
 *   2. Mounted child engine capabilities (`<Mount>` target if selection is a child mount)
 *   3. Selected node refinement (`host.describeNodeCapabilities(nodeId)`)
 *
 * Zero engine-ID hardcoding (`if (targetId === ...)`). Every lens and edit control
 * appears strictly when the active scope honestly supports it.
 */
export function resolveActiveBarCapabilities(
  input: ResolveBarCapabilitiesInput,
): ResolvedBarCapabilities {
  const effectiveCaps = input.mountedCapabilities ?? input.rootCapabilities;
  const scopeId =
    input.mountedScopeId ??
    input.rootScopeId ??
    effectiveCaps?.targetId ??
    'stage';
  const scopeLabel =
    input.selectedNodeLabel?.trim() ||
    input.mountedScopeLabel?.trim() ||
    input.rootScopeLabel?.trim() ||
    effectiveCaps?.label ||
    'Scene';

  const baseTools = input.canvasTools ?? [];
  const baseTimeline = deriveTimelineCapability(
    effectiveCaps,
    scopeId,
    scopeLabel,
    input.playtestTimeline,
  );
  const baseSimulation =
    input.hasPlaytest && effectiveCaps?.clockModel === 'simulation'
      ? { scopeId, canReset: true }
      : null;

  const override = input.nodeOverride ?? null;

  const canvasTools = override?.canvasTools !== undefined ? override.canvasTools : baseTools;
  const timeline =
    override?.timeline !== undefined
      ? override.timeline
      : baseTimeline;
  const simulation =
    override?.simulation !== undefined ? override.simulation : baseSimulation;

  const mergedCustomLenses: ControlBarLensSpec[] = [
    ...(effectiveCaps?.customLenses ?? []),
    ...(override?.customLenses ?? []),
  ];

  const resolved: NodeBarCapabilities = {
    canvasTools,
    timeline,
    simulation,
    customLenses: mergedCustomLenses.length > 0 ? mergedCustomLenses : undefined,
  };

  const lenses: ControlBarLensSpec[] = [];

  if (canvasTools.length > 1) {
    const nonSelectToolActive = Boolean(
      input.activeCanvasToolId && input.activeCanvasToolId !== 'select',
    );
    lenses.push({
      id: 'canvas',
      label: 'Canvas tools',
      icon: 'canvas',
      activeDot: nonSelectToolActive,
    });
  }

  const validTimeline =
    timeline &&
    input.playtestTimeline &&
    input.playtestTimeline.durationSeconds > 0
      ? input.playtestTimeline
      : null;

  if (timeline && (validTimeline || timeline.editableKeyframes)) {
    lenses.push({
      id: 'animate',
      label: timeline.editableKeyframes ? 'Animate' : 'Timeline',
      icon: 'animate',
      activeDot: Boolean(input.timelinePlaying || input.autoKey),
    });
  }

  for (const custom of mergedCustomLenses) {
    if (!lenses.some((l) => l.id === custom.id)) {
      lenses.push(custom);
    }
  }

  if (input.hasDirectPrompt) {
    lenses.push({
      id: 'direct',
      label: 'Direct with AI',
      icon: 'direct',
      shortcut: '⌘J',
      badgeCount: (input.doodleStrokeCount ?? 0) > 0 ? input.doodleStrokeCount : undefined,
      activeDot: (input.doodleStrokeCount ?? 0) > 0,
    });
  }

  return {
    resolved,
    lenses,
    timeline: validTimeline,
  };
}

/**
 * Pure translator from universal Studio `TimelineEditCommand` to algebraic Paperclip AST
 * `PcMutationOp`s for `blend-<Component>-<blendIndex>` scopes.
 * Returns `null` for non-Paperclip timelines (e.g. Lottie) so those route to `host.applyTimelineEdit`.
 */
export function translateTimelineEditToPcOp(
  command: TimelineEditCommand,
  timeline: PlaytestTimelineSnapshot | null | undefined,
): { ops: PcMutationOp[]; label: string } | null {
  const scopeMatch = /^blend-(.+)-(\d+)$/.exec(command.scopeId);
  if (!scopeMatch) return null;
  const component = scopeMatch[1]!;
  const blendIndex = Number(scopeMatch[2]);
  if (!Number.isInteger(blendIndex) || blendIndex < 0) return null;

  const durationSeconds = Math.max(0.05, timeline?.durationSeconds ?? 2.0);
  const toPct = (secs: number) =>
    Math.round(Math.max(0, Math.min(100, (secs / durationSeconds) * 100)));

  switch (command.kind) {
    case 'setTiming': {
      const ops: PcMutationOp[] = [];
      if (command.loopMode) {
        const kw =
          command.loopMode === 'once'
            ? 'once'
            : command.loopMode === 'pingpong'
              ? 'pingpong'
              : 'infinite';
        ops.push({
          op: 'setBlendProp',
          component,
          blendIndex,
          property: 'loop',
          value: { kind: 'keyword', value: kw },
        });
      }
      if (typeof command.durationSeconds === 'number' && command.durationSeconds > 0) {
        ops.push({
          op: 'setBlendProp',
          component,
          blendIndex,
          property: 'duration',
          value: {
            kind: 'measurement',
            value: {
              value: Math.round(command.durationSeconds * 100) / 100,
              unit: 's',
            },
          },
        });
      }
      return ops.length > 0 ? { ops, label: 'Update timeline timing' } : null;
    }
    case 'retimeMarker': {
      const m = /^stop-\d+-(\d+)-(.+)$/.exec(command.markerId);
      if (!m) return null;
      const stopIndex = Number(m[1]);
      const rawLabel = m[2]!;
      const marker = timeline?.markers?.find((item) => item.id === command.markerId);
      const state = (marker?.label ?? rawLabel) === 'base' ? '*' : (marker?.label ?? rawLabel);
      const pct = toPct(command.timeSeconds);
      return {
        ops: [
          {
            op: 'upsertBlendStop',
            component,
            blendIndex,
            stopIndex,
            at: { kind: 'measurement', value: { value: pct, unit: '%' } },
            state,
          },
        ],
        label: `Retime ${marker?.label ?? state} to ${pct}%`,
      };
    }
    case 'addKeyframe': {
      const pct = toPct(command.timeSeconds);
      const state = `beat${pct}`;
      return {
        ops: [
          {
            op: 'upsertBlendStop',
            component,
            blendIndex,
            stopIndex: null,
            at: { kind: 'measurement', value: { value: pct, unit: '%' } },
            state,
          },
        ],
        label: `Add beat ${state} at ${pct}%`,
      };
    }
    case 'deleteMarker': {
      const m = /^stop-\d+-(\d+)-/.exec(command.markerId);
      if (!m) return null;
      const stopIndex = Number(m[1]);
      return {
        ops: [
          {
            op: 'removeBlendStop',
            component,
            blendIndex,
            stopIndex,
          },
        ],
        label: 'Delete timeline beat',
      };
    }
    default:
      return null;
  }
}
