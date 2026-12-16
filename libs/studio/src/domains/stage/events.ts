import type { RenderedEntity } from '@dotwork/particle-host/protocol';
import type {
  BoardCanvasItem,
  Box,
  CompiledMountArtifact,
  ComputedNodeState,
  InspectorControlValue,
  InspectorSection,
  InstanceRect,
  LayerNode,
  NodeRect,
  PersistedBoardSnapshot,
  PlaytestStateSnapshot,
  RollMode,
  SelectionGesturePhase,
  Swatch,
  TimelineEditCommand,
} from '@dotwork/stage-protocol';
import type { ActiveDockLens, SelectedTimelineItem } from './state.ts';

export type StageEvent =
  | { type: 'ui/playToggled' }
  | { type: 'ui/timelinePlayToggled' }
  | { type: 'ui/timelineSeeked'; timeSeconds: number; cueId?: string }
  | {
      type: 'stage/timelineTicked';
      timeSeconds: number;
      ended?: boolean;
      direction?: 'forward' | 'reverse';
    }
  | { type: 'ui/dockLensChanged'; lens: ActiveDockLens }
  | { type: 'ui/autoKeyToggled'; enabled?: boolean }
  | { type: 'ui/timelineItemSelected'; item: SelectedTimelineItem | null }
  | { type: 'ui/timelineEditRequested'; command: TimelineEditCommand }
  | { type: 'ui/timelineSelected'; timelineId: string }
  | { type: 'ui/entityVisibilityToggled'; entityId: string }
  | { type: 'ui/entityDeleted'; entityId: string }
  | {
      type: 'ui/inspectorControlChanged';
      targetId: string | null;
      controlId: string;
      value: InspectorControlValue;
      coalesceKey?: string;
      /** Canvas selection gesture phase when the change comes from a manipulator plan. */
      gesturePhase?: SelectionGesturePhase;
    }
  | { type: 'ui/historyUndone' }
  | { type: 'ui/historyRedone' }
  | { type: 'ui/historyScrubbed'; cursor: number }
  | { type: 'ui/sceneTapped'; sceneIndex: number }
  | { type: 'ui/cueFired'; cueId: string }
  | { type: 'ui/driverChanged'; driver: string; value: number }
  | { type: 'ui/simReset' }
  | { type: 'ui/paramsRolled'; mode?: RollMode; groupId?: string | null }
  | { type: 'ui/rollModeChanged'; mode: RollMode }
  | { type: 'ui/variantSaved'; label?: string }
  | { type: 'ui/variantToggled'; variantId: string; active: boolean; group?: string | null }
  | { type: 'ui/variantComboSelected'; variantIds: string[] }
  | { type: 'ui/variantComboRemoved'; comboId: string }
  | { type: 'ui/variantsReset' }
  | { type: 'ui/candidatePromoted'; candidateId: string; label?: string }
  | { type: 'ui/variantRenamed'; variantId: string; label: string }
  | { type: 'ui/variantRemoved'; variantId: string }
  | { type: 'ui/variantOpenedAsCanvas'; variantId: string }
  | { type: 'ui/inspectorLockToggled'; targetId: string | null; controlId: string; locked: boolean }
  | { type: 'ui/candidateSwept'; count: number; explore: boolean }
  | { type: 'ui/candidatePreviewed'; candidateId: string | null }
  | { type: 'ui/candidateApplied'; candidateId: string; subset?: string[] }
  | { type: 'ui/candidateMorphed'; fromId: string; toId: string; t: number }
  | { type: 'ui/canvasAdded' }
  | { type: 'ui/canvasDuplicated'; canvasId: string }
  | { type: 'ui/canvasRemoved'; canvasId: string }
  | { type: 'ui/canvasSelected'; canvasId: string }
  | { type: 'ui/canvasMoved'; canvasId: string; x: number; y: number }
  | { type: 'ui/canvasLayerToggled'; canvasId: string; layerId: string }
  | { type: 'ui/canvasLayerActivated'; canvasId: string; layerId: string }
  | {
      type: 'stage/loaded';
      sceneIndex: number;
      entities: RenderedEntity[];
      rects: Record<string, Box>;
      palette: Swatch[];
      dotCount: number;
    }
  | { type: 'stage/hostAttached'; hasAuthoring: boolean; hostGeneration?: number }
  | { type: 'stage/hostDetached'; hostGeneration: number }
  | { type: 'stage/loadProgress'; detail: string; value: number }
  | { type: 'stage/loadFailed'; said: string }
  | { type: 'stage/rectsCaptured'; rects: Record<string, Box> }
  | { type: 'stage/nodeRectsCaptured'; nodeRects: Record<string, NodeRect> }
  | { type: 'stage/instanceRectsCaptured'; instanceRects: Record<string, InstanceRect[]> }
  | { type: 'stage/playtestSynced'; playtest: PlaytestStateSnapshot }
  | { type: 'stage/inspectorUpdated'; sections: InspectorSection[] }
  | { type: 'stage/layersSynced'; surfaceId: string; layers: LayerNode[] }
  | { type: 'stage/boardSynced'; canvases: BoardCanvasItem[]; activeCanvasId: string }
  | {
      type: 'stage/boardSnapshotted';
      projectId: string;
      hostGeneration?: number;
      snapshot: PersistedBoardSnapshot;
    }
  | { type: 'stage/historySynced'; canUndo: boolean; canRedo: boolean }
  | {
      type: 'stage/sessionSynced';
      history: Array<{ id: string; label: string; by: 'user' | 'ai' }>;
      cursor: number;
      canUndo: boolean;
      canRedo: boolean;
      sources: Array<{ id: string; filename: string; thumbUrl: string | null }>;
    }
  | {
      type: 'stage/synthesisProgress';
      label: string;
      detail: string;
      value: number | null;
      done?: boolean;
    }
  | { type: 'stage/cueFlashed'; cueId: string; source: 'manual' | 'crossing' }
  | { type: 'ui/inspectorControlReset'; targetId: string | null; controlId: string }
  | { type: 'ui/pcComponentInserted'; componentName: string }
  | { type: 'stage/pcInterfaceSynced'; pcInterface: import('../../session/types.ts').PcGraphInterface | null }
  | { type: 'stage/pcInspectedSynced'; pcInspectedNode: import('../../session/types.ts').PcInspectedNode | null }
  | {
      type: 'ui/styleMixinSelected';
      mixin: { file: string; name: string; activeVariant?: string | null } | null;
    }
  | {
      type: 'stage/pcStyleMixinInspectedSynced';
      pcInspectedStyleMixin: import('../../session/types.ts').PcInspectedStyleMixin | null;
    }
  | { type: 'stage/computedSynced'; byNodeId: Record<string, ComputedNodeState>; selectionRev?: number }
  | { type: 'stage/pcDiagnosticsSynced'; diagnostics: import('../../session/types.ts').PcDiagnosticItem[] }
  | { type: 'stage/mountedArtifactsSynced'; artifacts: Record<string, CompiledMountArtifact>; merge?: boolean }
  | { type: 'ui/docVariantToggled'; name: string; exclusivePeers?: string[] }
  | { type: 'ui/previewViewportWidthSelected'; widthPx: number | null }
  | { type: 'stage/liveControlCommitted'; key: string; seq: number }
  | { type: 'stage/holdTransformRouteSynced'; route: { projectId: string; path: string } | null }
  /** A routed hold transform finished (persisted + Book resynced, or failed); drops its preview up to `seq`. */
  | { type: 'stage/holdTransformSettled'; key: string; seq: number }
  | { type: 'stage/cutoutFinished'; ok: boolean; text: string }
  | { type: 'stage/exportFinished'; ok: boolean; text: string }
  | {
      type: 'stage/wsCommandPatchProposed';
      callId: string;
      projectId: string | null;
      proposal: {
        readonly setScene?: string | null;
        readonly setRoles?: Readonly<Record<string, string>>;
        readonly setParams?: Readonly<Record<string, unknown>>;
        readonly fireCue?: string | null;
      };
      draggingControls?: readonly string[];
    }
  | { type: 'stage/controlDragReleased'; controlId: string }
  | {
      type: 'stage/variationPreviewRequested';
      projectId: string | null;
      patch: {
        readonly setScene?: string | null;
        readonly setRoles?: Readonly<Record<string, string>>;
        readonly setParams?: Readonly<Record<string, unknown>>;
        readonly fireCue?: string | null;
      } | null;
      apply?: boolean;
    };
