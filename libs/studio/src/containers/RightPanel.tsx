import { useCallback, useMemo } from 'react';
import {
  CanvasMinimap,
  IconButton,
  IconPanelRight,
  PcPropertiesPanel,
  PcStyleMixinInspector,
  RightDesignerPanel,
  type CanvasMinimapFrame,
  type EntityStatesScope,
  type LiveChatOptionsProps,
  type PcInspectorAttrItem,
  type PcInspectorGlobalStyleGroup,
  type PcInspectorPseudoStyleGroup,
  type PcInspectorStyleItem,
  type PcInspectorUsedByItem,
  type PcTargetSibling,
  type PreviewEnvProps,
  type SaveColorTokenRequest,
  type SaveColorTokenResult,
  type ThreadViewActivePeer,
  type ThreadViewEntry,
} from '@dotwork/ui';
import {
  DesignPopoverHost,
  MultiSelectionHost,
  StatesSectionHost,
  TransitionSectionHost,
  TriggersPlaybackHost,
} from './RightSectionsHosts.tsx';
import type {
  InspectorControlValue,
  Point,
  RenderEngineRegistry,
  VariantItem,
} from '@dotwork/stage-protocol';
import { isDomSurfaceProject } from '../session/peerSelection.ts';
import { ThreadViewHost } from './StageBarsHosts.tsx';
import { summarizeVariationChanges } from '../session/agentUi.ts';
import { resolveCanonicalColorTokenTarget } from '../session/pcColorTokens.ts';
import { resolveEditableBatchPcTargets } from '../session/pcActions.ts';
import { extractColorTokenSwatches } from '../session/pcExpr.ts';
import { bareComponentName, resolvePcNodeByRuntimeId } from '../session/pcLayerTree.ts';
import {
  buildControlProvenanceFromReconciled,
  reconcileProperty,
} from '../domains/stage/propResolution.ts';
import {
  filterDoodleStrokesForDoc,
  type PcEvaluatedValue,
  type PcExpr,
  type PcMutationOp,
  type PcProjectIndex,
} from '../session/types.ts';
import {
  useActiveBranch,
  useActiveComponentScope,
  useActiveProject,
  useActiveScope,
  useActiveVariantCombo,
  useCanvasView,
  useCanUndo,
  useDesignerTurn,
  useDesignerView,
  useEntityRows,
  useInspectorSections,
  useMultiSelectedItems,
  useNotesSlice,
  useScopedNotes,
  useSelectedNodeDisplayLabel,
  useSelectionView,
  useSessionSlice,
  useStageSlice,
  useStudio,
  useStudioShellView,
} from '../app/hooks.ts';
import { getEngineCapabilities } from '../app/inspector.ts';
import {
  enterComponentWorkshop,
  toVariantIdentifier,
} from '../app/componentWorkshop.ts';

const COMMA_JOINED_STYLE_PROPS = new Set([
  'font-family',
  'fontFamily',
  'transition',
  'box-shadow',
  'boxShadow',
  'text-shadow',
  'textShadow',
  'background-image',
  'backgroundImage',
]);

function formatPcRawValue(v: unknown, propName?: string): string {
  if (v === null || v === undefined) return '';
  if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') return String(v);
  if (Array.isArray(v)) {
    const sep = propName && COMMA_JOINED_STYLE_PROPS.has(propName) ? ', ' : ' ';
    return v
      .map((item) => formatPcRawValue(item, propName))
      .filter((s) => s.length > 0)
      .join(sep);
  }
  if (typeof v === 'object') {
    const obj = v as Record<string, unknown>;
    if (typeof obj.kind === 'string' && obj.kind.length > 0) {
      const positional: Array<[number, unknown]> = [];
      const named: Array<[string, unknown]> = [];
      for (const [k, val] of Object.entries(obj)) {
        if (k === 'kind') continue;
        const m = /^arg(\d+)$/.exec(k);
        if (m) {
          positional.push([Number(m[1]), val]);
        } else {
          named.push([k, val]);
        }
      }
      positional.sort((a, b) => a[0] - b[0]);
      const parts = [
        ...positional.map(([, val]) => formatPcRawValue(val)),
        ...named.map(([k, val]) => `${k}: ${formatPcRawValue(val)}`),
      ];
      return `${obj.kind}(${parts.join(', ')})`;
    }
    const entries = Object.entries(obj);
    if (entries.length > 0) {
      return entries.map(([k, val]) => `${k}: ${formatPcRawValue(val)}`).join(', ');
    }
  }
  try {
    return JSON.stringify(v);
  } catch {
    return String(v);
  }
}

function formatPcValue(val: PcEvaluatedValue, propName?: string): string {
  if (val.tokenRef) return val.tokenRef;
  if (val.propRef) return val.propRef;
  return formatPcRawValue(val.value, propName);
}

function classifyPcOrigin(val: PcEvaluatedValue): {
  kind: 'local' | 'inherited' | 'overridden' | 'token';
  summary: string;
} {
  const o = val.origin;
  if (o.kind === 'override') {
    return {
      kind: 'overridden',
      summary: val.tokenRef
        ? `Override at ${o.path.join('.')} · Token ${val.tokenRef}`
        : `Override at ${o.path.join('.')}`,
    };
  }
  if (val.tokenRef) {
    return { kind: 'token', summary: `Token ${val.tokenRef}` };
  }
  switch (o.kind) {
    case 'inheritedComponentStyle':
      return { kind: 'inherited', summary: `Inherited from ${o.component}` };
    case 'mixin':
      return { kind: 'inherited', summary: `Inherited from mixin ${o.mixinPath}` };
    case 'propDefault':
      return { kind: 'inherited', summary: `Prop default "${o.propName}"` };
    case 'variantStyle':
      return {
        kind: 'overridden',
        summary: `Overridden in variant ${o.combo.join(' + ') || 'active'}`,
      };
    case 'instanceArg':
      return { kind: 'overridden', summary: `Instance arg "${o.argName}"` };
    case 'elementArg':
      return { kind: 'local', summary: `Element attr "${o.argName}"` };
    default:
      return { kind: 'local', summary: 'Local base style' };
  }
}

function parseRawToPcExpr(raw: string): PcExpr {
  const s = raw.trim();
  if (/^#[0-9a-fA-F]{3,8}$/.test(s)) return { kind: 'hexColor', value: s };
  if (s === 'true' || s === 'false') return { kind: 'bool', value: s === 'true' };
  if (/^-?\d+(?:\.\d+)?$/.test(s)) return { kind: 'number', value: Number(s) };
  if (/^[a-zA-Z_][a-zA-Z0-9_]*(\.[a-zA-Z_][a-zA-Z0-9_]*)+$/.test(s)) {
    return { kind: 'var', value: { segments: s.split('.') } };
  }
  return { kind: 'str', value: s };
}

/**
 * Isolated right-rail canvas minimap subscriber.
 * Subscribes directly to `s.canvas.transform` so panning/zooming never re-renders `RightPanel`
 * or `RightDesignerPanel`. Docks below the right inspector panel (with a gap) and stays visible
 * in the bottom-right corner even when the right sidebar is collapsed.
 */
function RightRailMinimap(props: { engineRegistry?: RenderEngineRegistry }) {
  const studio = useStudio();
  const project = useActiveProject();
  const transform = useCanvasView((v) => v.transform);
  const stageSize = useCanvasView((v) => v.size);
  const leftPanelOpen = useStudioShellView((v) => v.leftPanelOpen);
  const rightPanelOpen = useStudioShellView((v) => v.rightPanelOpen);
  const leftPanelWidth = useStudioShellView((v) => v.leftPanelWidth);
  const rightPanelWidth = useStudioShellView((v) => v.rightPanelWidth);
  const stageRects = useStageSlice((v) => v.rects);
  const canvasFrames = useCanvasView((v) => v.frames);
  const activeFrameId = useCanvasView((v) => v.activeFrameId);
  const pcInterface = useStageSlice((v) => v.pcInterface);
  const pcTree = useSessionSlice((v) => v.pcTree);
  const selectedEntityId = useSelectionView((v) => v.entityId);
  const selectedEntityIds = useSelectionView((v) => v.entityIds);

  const rootTargetId = project?.targetId ?? pcTree?.target ?? null;
  const rootPlugin =
    rootTargetId && props.engineRegistry ? props.engineRegistry.get(rootTargetId) ?? null : null;
  const isSurfaceEngine = isDomSurfaceProject(project);

  const minimapFrames: CanvasMinimapFrame[] = useMemo(() => {
    if (rootPlugin?.selectionManipulator?.buildFrameHeaders) {
      const headers = rootPlugin.selectionManipulator.buildFrameHeaders({
        rects: stageRects,
        pcInterface,
        pcTree,
        selectedEntityId,
      });
      if (headers.length > 0) {
        const selSet = selectedEntityIds.length > 1 ? new Set(selectedEntityIds) : null;
        return headers.map((fh) => ({
          id: fh.id,
          label: fh.label,
          box: fh.box,
          selected: fh.selected || Boolean(selSet?.has(fh.id)),
        }));
      }
    }
    if (canvasFrames.length > 0) {
      return canvasFrames.map((f) => ({
        id: f.id,
        label: f.title,
        box: { x: f.x, y: f.y, width: f.width, height: f.height },
        selected: f.id === activeFrameId,
      }));
    }
    if (isSurfaceEngine) {
      let minX = Number.POSITIVE_INFINITY;
      let minY = Number.POSITIVE_INFINITY;
      let maxX = Number.NEGATIVE_INFINITY;
      let maxY = Number.NEGATIVE_INFINITY;
      for (const b of Object.values(stageRects)) {
        if (!b || b.width <= 0 || b.height <= 0) continue;
        minX = Math.min(minX, b.x);
        minY = Math.min(minY, b.y);
        maxX = Math.max(maxX, b.x + b.width);
        maxY = Math.max(maxY, b.y + b.height);
      }
      if (Number.isFinite(minX) && maxX > minX && maxY > minY) {
        return [
          {
            id: 'stage-content',
            box: { x: minX, y: minY, width: maxX - minX, height: maxY - minY },
            selected: false,
          },
        ];
      }
    } else if (stageSize.width > 0 && stageSize.height > 0) {
      return [
        {
          id: 'stage-content',
          box: { x: 0, y: 0, width: stageSize.width, height: stageSize.height },
          selected: false,
        },
      ];
    }
    return [];
  }, [
    rootPlugin,
    stageRects,
    pcInterface,
    pcTree,
    selectedEntityId,
    selectedEntityIds,
    canvasFrames,
    activeFrameId,
    isSurfaceEngine,
    stageSize.width,
    stageSize.height,
  ]);

  const wide = stageSize.width > 720;
  const leftInset = leftPanelOpen && wide ? leftPanelWidth || 280 : 0;
  const rightInset = rightPanelOpen && wide ? rightPanelWidth || 280 : 0;

  const handleNavigate = useCallback(
    (worldCenter: Point) => {
      const z = Math.max(0.05, transform.z || 1);
      const visLeft = leftInset;
      const visRight = Math.max(visLeft + 80, stageSize.width - rightInset);
      const visCenterX = (visLeft + visRight) / 2;
      const visCenterY = stageSize.height / 2;
      studio.actions.setTransform({
        x: Math.round(visCenterX - worldCenter.x * z),
        y: Math.round(visCenterY - worldCenter.y * z),
        z,
      });
    },
    [leftInset, rightInset, studio, stageSize.height, stageSize.width, transform.z],
  );

  const handleFitAll = useCallback(() => {
    studio.actions.resetZoom();
  }, [studio]);

  if (minimapFrames.length === 0) return null;

  return (
    <CanvasMinimap
      frames={minimapFrames}
      transform={transform}
      stageSize={stageSize}
      leftInset={leftInset}
      rightInset={rightInset}
      variant={rightPanelOpen ? 'panel' : 'floating'}
      width={rightPanelOpen ? rightPanelWidth || 280 : 184}
      height={rightPanelOpen ? 116 : 104}
      onNavigate={handleNavigate}
      onFitAll={handleFitAll}
    />
  );
}

type RightPanelProps = {
  hideChat?: boolean;
  engineRegistry?: RenderEngineRegistry;
  onControlDragStateChange?: (controlId: string, dragging: boolean) => void;
  onPreviewVariation?: (variationId: string | null) => void;
  onKeepVariation?: (variationId: string, label: string) => void;
  onDismissVariations?: () => void;
  onPcLayerMutate?: (op: PcMutationOp | PcMutationOp[], label?: string) => void;
  onOverridePcSlot?: (instanceId: string, slotName: string) => void;
  pcProjectIndex?: PcProjectIndex | null;
  activePcPagePath?: string | null;
  onSelectPcPage?: (path: string, focusComponent?: string, focusNodeId?: string) => void;
  onSaveColorToken?: (
    req: SaveColorTokenRequest,
  ) => Promise<SaveColorTokenResult | void> | SaveColorTokenResult | void;
  onSendFeedback?: (
    message: string,
    options?: { category?: string; fileGithubIssue?: boolean; contextText?: string },
  ) => Promise<{ id: string; githubIssueUrl?: string | null } | void> | void;
  resolveBlobUrl?: (sha256: string) => string;
};

/**
 * Outer visibility & active-tab gate:
 * - Collapsed / Preview: subscribes to ZERO of the 56 inspector or chat slices.
 * - Chat tab: mounts `RightPanelChat` with ZERO inspector/computed/rect subscriptions.
 * - Design / Properties tabs: mounts `RightPanelInspector` with ZERO chat/notes/turn/collaborator
 *   subscriptions, so streaming AI chat tokens never re-render the inspector.
 */
export function RightPanel(props: RightPanelProps = {}) {
  const studio = useStudio();
  const hasProject = Boolean(useActiveProject());
  const hasScope = Boolean(useActiveScope());
  const hasProjectAndScope = hasProject && hasScope;
  const open = useStudioShellView((v) => v.rightPanelOpen);
  const previewMode = useStudioShellView((v) => v.previewMode);
  const rawTab = useStudioShellView((v) => v.rightPanelTab);

  if (!hasProjectAndScope || previewMode) return null;

  if (!open) {
    return (
      <>
        <div className="dw-panel-reveal dw-panel-reveal--right">
          <IconButton
            title="Show panel (⌘])"
            onClick={() => studio.contexts.studioShell.in.panelToggled({ side: 'right' })}
          >
            <IconPanelRight />
          </IconButton>
        </div>
        <div className="dw-right-rail-minimap-float">
          <RightRailMinimap engineRegistry={props.engineRegistry} />
        </div>
      </>
    );
  }

  const effectiveTab = props.hideChat && rawTab === 'chat' ? 'design' : rawTab;
  if (effectiveTab === 'chat') {
    return <RightPanelChat {...props} />;
  }
  return <RightPanelInspector {...props} activeTab={effectiveTab} />;
}

const EMPTY_INSPECTOR_SECTIONS: import('@dotwork/stage-protocol').InspectorSection[] = [];
const EMPTY_MESSAGES: import('@dotwork/ui').ThreadMessage[] = [];
const EMPTY_ATTACHMENTS: import('@dotwork/ui').ChatAttachmentItem[] = [];
const NOOP_INSPECTOR_CHANGE = () => {};

/**
 * Isolated Chat-tab container: subscribes ONLY to Room/Chat/Swarm/Staging/Doodle slices —
 * ZERO subscriptions to `inspectorSections`, `pcInspectedNode`, `computedByVirtId`, `stage.rects`,
 * `playtest`, or `pcTree`!
 */
function RightPanelChat(props: RightPanelProps) {
  const studio = useStudio();
  const project = useActiveProject();
  const activeBranch = useActiveBranch();
  const width = useStudioShellView((v) => v.rightPanelWidth);
  const sessionSources = useStageSlice((v) => v.sessionSources);
  const staging = useSessionSlice((v) => v.staging);
  const liveAgentSteps = useSessionSlice((v) => v.liveAgentSteps);
  const activeSwarm = useSessionSlice((v) => v.activeSwarm);
  const scope = useActiveScope();
  const notes = useScopedNotes();
  const attachments = useNotesSlice((v) => v.attachments);
  const turn = useDesignerTurn();
  const responderMode = useDesignerView((v) => v.responderMode);
  const designerReady = useDesignerView((v) => v.ready);
  const availableModels = useDesignerView((v) => v.availableModels);
  const runSettings = useDesignerView((v) => v.runSettings);
  const queuedMessages = useDesignerView((v) => v.queuedMessages);
  const collaborators = useSessionSlice((v) => v.collaborators);
  const readCursorsByThread = useSessionSlice((v) => v.readCursorsByThread);
  const doodleStrokes = useSessionSlice((v) => v.doodleStrokes);
  const doodleColor = useSessionSlice((v) => v.doodleColor);
  const doodlesDimmed = useSessionSlice((v) => v.doodlesDimmed);
  const activePcPath = useSessionSlice((v) => v.activePcPath);
  const selectedEntityCount = useSelectionView((v) => v.entityIds.length);
  const isMultiSelect = selectedEntityCount > 1;
  const canUndoEdit = useCanUndo();
  const selectedDisplayLabel = useSelectedNodeDisplayLabel();

  if (!project || !scope) return null;

  const syncedNotes = notes.map((n) =>
    n.isSeed
      ? {
          ...n,
          replies: n.replies.map((r) =>
            r.choices?.length
              ? {
                  ...r,
                  selectedChoiceId: r.choices.some((c) => c.id === activeBranch.id)
                    ? activeBranch.id
                    : r.selectedChoiceId,
                }
              : r,
          ),
        }
      : n,
  );

  const scopeTitle =
    scope.kind === 'pin'
      ? scope.entityName
        ? `Pin · ${scope.entityName}`
        : 'Pin'
      : scope.kind === 'focusedEntity' || scope.kind === 'selectedEntity'
        ? scope.entity.name
        : selectedDisplayLabel ?? scope.project.title;

  const targetEntityId =
    scope.kind === 'pin'
      ? scope.pin.entityId ?? null
      : scope.kind === 'focusedEntity' || scope.kind === 'selectedEntity'
        ? scope.entity.id
        : null;

  const pinId = scope.kind === 'pin' ? scope.pin.id : null;

  const liveOptions: LiveChatOptionsProps | null =
    staging.proposals.length > 0
      ? {
          items: staging.proposals.map((p) => ({
            id: p.id,
            label: p.label,
            rationale: p.rationale,
            badges: summarizeVariationChanges(p),
          })),
          activeId: staging.previewingId ?? null,
          onToggle: (id) => props.onPreviewVariation?.(id),
          onKeep: (id) => {
            const keptProp = staging.proposals.find((p) => p.id === id);
            props.onKeepVariation?.(id, keptProp?.label ?? id);
          },
          onDismiss: () => props.onDismissVariations?.(),
        }
      : null;

  const pinnedThreadView =
    scope.kind === 'pin'
      ? (() => {
          const pin = scope.pin;
          const activePeers: ThreadViewActivePeer[] = [
            ...(pin.activeParticipants ?? []).map((p) => ({
              id: p.sessionId,
              name: p.name,
              color: p.color,
              status: p.status,
              label: p.label ?? null,
            })),
          ];
          const entries: ThreadViewEntry[] = (pin.replies ?? []).map((r): ThreadViewEntry => ({
            id: r.id,
            author: r.author,
            authorName: r.authorName ?? (r.author === 'user' ? 'You' : 'Designer'),
            kind: r.kind ?? 'message',
            text: r.text,
            rev: r.rev ?? null,
            txId: r.txId ?? null,
            txGroupId: r.txGroupId ?? null,
            streaming: r.streaming,
            step: r.step
              ? {
                  id: r.id,
                  action: r.step.action,
                  summary: r.step.summary,
                  detail: r.step.detail ?? null,
                  status: r.step.status,
                }
              : null,
            quickReplies: r.quickReplies?.map((q) => ({ label: q.label, prompt: q.prompt })),
            attachments: r.attachments,
            blocks: r.blocks,
            reactions: r.reactions,
          }));
          const workingLabel =
            activePeers[0]?.label ??
            activePeers[0]?.status ??
            (turn?.pinId === pin.id ? (turn.phase === 'watching' ? 'Watching…' : 'Working…') : null);
          return (
            <ThreadViewHost
              variant="panel"
              threadId={pin.id}
              title={pin.text}
              rootText={pin.text}
              rootAuthorName="You"
              resolved={Boolean(pin.resolved)}
              claimedBy={pin.activeClaim?.holder ?? null}
              entries={entries}
              activePeers={activePeers}
              workingLabel={workingLabel}
              resolveBlobUrl={props.resolveBlobUrl}
              onReply={(text) =>
                studio.actions.submitMessage({
                  projectId: project.id,
                  text,
                  isRule: false,
                  entityId: targetEntityId,
                  pinId: pin.id,
                  attachments: [],
                })
              }
              onTypingChange={(typing) =>
                studio.contexts.notes.in.typingChanged({ threadId: pin.id, typing })
              }
              onToggleResolve={() => studio.actions.resolvePin(pin.id, !pin.resolved)}
              onCancelActive={() => {
                studio.actions.cancelTurn();
                studio.actions.cancelPin(pin.id);
              }}
              onRevertTx={(txId, txGroupId) => studio.actions.revertPin(txId, txGroupId)}
              onAnswerPrompt={(entryId, promptId, answer) =>
                studio.contexts.notes.in.promptAnswerRequested({
                  entryId,
                  promptId,
                  selectedIds: answer.selectedIds ?? null,
                  value: answer.value ?? null,
                  note: answer.note ?? null,
                })
              }
              onSelectGallery={(entryId, galleryId, itemId) =>
                studio.contexts.notes.in.gallerySelectRequested({ entryId, galleryId, itemId })
              }
              onReact={(entryId, emoji) =>
                studio.contexts.notes.in.entryReactRequested({ entryId, emoji })
              }
              seenBy={Object.keys(readCursorsByThread[pin.id] ?? {})
                .map(
                  (pid) =>
                    collaborators.find((c) => c.id === pid || c.principalId === pid)?.name ?? null,
                )
                .filter((n): n is string => Boolean(n))}
              onUploadFile={(file) =>
                studio.contexts.notes.in.threadUploadRequested({ threadId: pin.id, file })
              }
            />
          );
        })()
      : undefined;

  const activeThreadTypingLabels = collaborators
    .filter((c) => c.typingThreadId === (pinId ?? 'main'))
    .map((c) => `${c.name} is typing…`);
  const activeThreadSeenBy = Object.keys(readCursorsByThread[pinId ?? 'main'] ?? {})
    .map(
      (pid) =>
        collaborators.find((c) => c.id === pid || c.principalId === pid)?.name ?? null,
    )
    .filter((n): n is string => Boolean(n));

  return (
    <RightDesignerPanel
      open
      width={width}
      onResize={(nextWidth) =>
        studio.contexts.studioShell.in.panelResized({ side: 'right', width: nextWidth })
      }
      belowPanel={<RightRailMinimap engineRegistry={props.engineRegistry} />}
      activeTab="chat"
      hideChat={props.hideChat}
      scopeTitle={isMultiSelect ? `${selectedEntityCount} items selected` : scopeTitle}
      canStepBack={isMultiSelect || scope.kind !== 'project'}
      messages={syncedNotes}
      pinnedThreadView={pinnedThreadView}
      typingLabels={activeThreadTypingLabels}
      seenBy={activeThreadSeenBy}
      onUploadFile={(file) =>
        studio.contexts.notes.in.threadUploadRequested({ threadId: pinId ?? 'main', file })
      }
      onComposerTyping={(typing) =>
        studio.contexts.notes.in.typingChanged({ threadId: pinId ?? 'main', typing })
      }
      doodleStrokeCount={filterDoodleStrokesForDoc(doodleStrokes, activePcPath).length}
      doodleColor={doodleColor}
      doodlesDimmed={doodlesDimmed}
      selectedLayerLabel={
        isMultiSelect
          ? `${selectedEntityCount} items selected`
          : scope.kind === 'selectedEntity' || scope.kind === 'focusedEntity'
            ? scopeTitle
            : selectedDisplayLabel
      }
      onClearSelectedLayer={() => studio.actions.selectEntity(null)}
      onClearDoodles={() => studio.actions.clearDoodle()}
      onToggleDoodlesDimmed={() => studio.contexts.session.in.doodlesDimmedToggled({ dimmed: null })}
      canUndoEdit={canUndoEdit}
      onUndoEdit={() => studio.actions.undo()}
      resolveBlobUrl={props.resolveBlobUrl}
      onAnswerPrompt={(entryId, promptId, answer) =>
        studio.contexts.notes.in.promptAnswerRequested({
          entryId,
          promptId,
          selectedIds: answer.selectedIds ?? null,
          value: answer.value ?? null,
          note: answer.note ?? null,
        })
      }
      onSelectGallery={(entryId, galleryId, itemId) =>
        studio.contexts.notes.in.gallerySelectRequested({ entryId, galleryId, itemId })
      }
      onReact={(entryId, emoji) =>
        studio.contexts.notes.in.entryReactRequested({ entryId, emoji })
      }
      pendingAttachments={attachments}
      projectSources={sessionSources}
      liveOptions={liveOptions}
      liveAgentSteps={liveAgentSteps}
      onSendFeedback={props.onSendFeedback}
      workingPhase={turn?.phase ?? null}
      agentBusy={
        Boolean(turn) ||
        collaborators.some(
          (c) =>
            c.kind === 'agent' &&
            (c.activity?.status === 'thinking' || c.activity?.status === 'proposing'),
        )
      }
      queuedMessages={queuedMessages
        .filter((m) => m.projectId === project.id && m.pinId === pinId)
        .map((m) => ({
          id: m.id,
          text: m.text,
          attachmentCount: m.attachments.length,
        }))}
      onQueueMessage={(text) =>
        studio.actions.queueMessage({
          projectId: project.id,
          entityId: targetEntityId,
          pinId,
          text,
          attachments,
        })
      }
      onRemoveQueuedMessage={(queueId) =>
        studio.contexts.designer.in.queuedMessageRemoved({ id: queueId })
      }
      onSteerQueuedMessage={(queueId) => {
        const item = queuedMessages.find((m) => m.id === queueId);
        if (!item) return;
        studio.actions.steerQueuedMessage({
          queueId,
          projectId: item.projectId,
          entityId: item.entityId,
          pinId: item.pinId,
          text: item.text,
          attachments: item.attachments,
        });
      }}
      onCancelTurn={() => studio.actions.cancelTurn()}
      activeSwarm={activeSwarm}
      onCancelSwarmWorker={(runId, workerId) =>
        studio.contexts.designer.in.swarmWorkerCancelled({ runId, workerId })
      }
      runSettings={runSettings}
      availableModels={availableModels}
      onUpdateRunSettings={(patch) =>
        studio.contexts.designer.in.runSettingsPatched({ patch })
      }
      responderMode={responderMode}
      responderStatusLabel={(() => {
        const liveAgent = collaborators.find((c) => c.kind === 'agent');
        if (responderMode === 'built-in') {
          return designerReady ? 'Built-in Fast · ready' : 'Built-in Fast · offline';
        }
        if (responderMode === 'external-agent') {
          return liveAgent ? `${liveAgent.name} · live-push` : 'External Agent · queued in Room';
        }
        if (responderMode === 'room-only') {
          return 'Room Thread · note only';
        }
        return liveAgent
          ? `Auto → ${liveAgent.name} · live-push`
          : designerReady
            ? 'Auto → Built-in Fast'
            : 'Auto → Room · queued';
      })()}
      onSelectResponderMode={(mode) =>
        studio.contexts.designer.in.responderModeChanged({ mode })
      }
      inspectorSections={EMPTY_INSPECTOR_SECTIONS}
      propertiesSections={EMPTY_INSPECTOR_SECTIONS}
      diagnosticsBanner={null}
      onSelectTab={(tab) => studio.contexts.studioShell.in.rightTabSelected({ tab })}
      onInspectorChange={NOOP_INSPECTOR_CHANGE}
      onToggleOpen={() => studio.contexts.studioShell.in.panelToggled({ side: 'right' })}
      onStepBack={() => studio.contexts.selection.in.unwindRequested()}
      pinResolveAction={
        scope.kind === 'pin'
          ? {
              resolved: Boolean(scope.pin.resolved),
              claimedBy: scope.pin.activeClaim?.holder ?? null,
              onToggle: () => studio.actions.resolvePin(scope.pin.id, !scope.pin.resolved),
            }
          : null
      }
      onSendMessage={(text) =>
        studio.actions.submitMessage({
          projectId: project.id,
          text,
          isRule: false,
          entityId: targetEntityId,
          pinId,
          attachments,
        })
      }
      onSendQuickReply={(text) =>
        studio.actions.submitMessage({
          projectId: project.id,
          text,
          isRule: false,
          entityId: null,
          pinId: null,
          attachments,
        })
      }
      onResynthesizeFromSources={(text) =>
        studio.actions.submitMessage({
          projectId: project.id,
          text,
          isRule: false,
          entityId: null,
          pinId: null,
          attachments,
        })
      }
      onAddAttachment={(file) =>
        studio.contexts.notes.in.attachmentAdded({
          id: `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
          name: file.name,
          url: file.url,
          kind: file.kind ?? null,
        })
      }
      onRemoveAttachment={(attachmentId) =>
        studio.contexts.notes.in.attachmentRemoved({ attachmentId })
      }
      onPickChoice={(noteId, replyId, choiceId) => {
        const note = notes.find((n) => n.id === noteId);
        const reply = note?.replies.find((r) => r.id === replyId);
        const choice = reply?.choices?.find((c) => c.id === choiceId);
        studio.actions.pickVariation({
          noteId,
          replyId,
          choiceId,
          choiceLabel: choice?.label ?? null,
          choiceUrl: choice?.url ?? null,
        });
      }}
      onFlagRefinement={(text) =>
        studio.actions.flagRefinement({
          projectId: project.id,
          projectTitle: project.title,
          entityId: targetEntityId,
          title: text.slice(0, 80),
          userRequest: text,
          whyBlocked: `Flagged from ${scopeTitle}.`,
        })
      }
    />
  );
}

/**
 * Isolated Design / Properties inspector container: subscribes ONLY to styling, Paperclip AST,
 * playtest, and layout slices — ZERO subscriptions to Chat messages, AI turn/swarm streams,
 * collaborators, or doodles!
 */
function RightPanelInspector(props: RightPanelProps & { activeTab: 'design' | 'properties' }) {
  const studio = useStudio();
  const project = useActiveProject();
  const width = useStudioShellView((v) => v.rightPanelWidth);
  const activeTab = props.activeTab;
  const designPopover = useStudioShellView((v) => v.designPopover);
  const scope = useActiveScope();
  const inspectorSections = useInspectorSections();
  const activeSceneIndex = useStageSlice((v) => v.sceneIndex);
  const runtimeLayers = useStageSlice((v) => v.runtimeLayers);
  const selectedEntityId = useSelectionView((v) => v.entityId);
  const selectedEntityIds = useSelectionView((v) => v.entityIds);
  const isMultiSelect = selectedEntityIds.length > 1;
  const multiSelectedItems = useMultiSelectedItems();
  const playtest = useStageSlice((v) => v.playtest);
  const rollMode = useStageSlice((v) => v.rollMode);
  const lastCueFlash = useStageSlice((v) => v.lastCueFlash);
  const morphAlpha = useStageSlice((v) => v.morphAlpha);
  const pcInspectedNode = useStageSlice((v) => v.pcInspectedNode);
  const computedByVirtId = useStageSlice((v) => v.computedByVirtId);
  const computedSelectionRev = useStageSlice((v) => v.computedSelectionRev);
  const selectedStyleMixin = useStageSlice((v) => v.selectedStyleMixin);
  const pcInspectedStyleMixin = useStageSlice((v) => v.pcInspectedStyleMixin);
  const pcInterface = useStageSlice((v) => v.pcInterface);
  const pcTree = useSessionSlice((v) => v.pcTree);
  const pcPages = useSessionSlice((v) => v.pcPages);
  const stageRects = useStageSlice((v) => v.rects);
  const activeDocVariants = useStageSlice((v) => v.activeDocVariants);
  const previewViewportWidth = useStageSlice((v) => v.previewViewportWidth);
  const pcDiagnostics = useStageSlice((v) => v.pcDiagnostics);
  const storePcProjectIndex = useSessionSlice((v) => v.pcProjectIndex);
  const entityRows = useEntityRows();
  const activeCompScope = useActiveComponentScope();
  const variantComboForEdit = useActiveVariantCombo();
  const selectedDisplayLabel = useSelectedNodeDisplayLabel();

  const activePcNode = selectedEntityId ? pcInspectedNode : null;
  const pcIsReadOnly = Boolean(activePcNode?.isReadOnly);
  const pcIsFallbackPreview = Boolean(activePcNode?.isFallbackPreview);
  // Shadow children inside a component instance are `isReadOnly` to protect the defining component,
  // but caller-side `override <path>` style edits/resets remain writable via `ownerInstanceSourceId`.
  const canOverrideShadowChild = Boolean(
    activePcNode?.ownerInstanceSourceId && !pcIsFallbackPreview,
  );
  const pcStyleIsReadOnly = pcIsReadOnly && !canOverrideShadowChild;
  const inspectedComputed = activePcNode
    ? (computedByVirtId[activePcNode.virtId] ??
        (activePcNode.sourceId ? computedByVirtId[activePcNode.sourceId] : undefined) ??
        null)
    : null;

  const {
    pcStyles,
    pcInheritedAndInactiveStyles,
    pcPseudoStyles,
    pcGlobalStyles,
    pcAttrs,
  } = useMemo(() => {
    const lookupStack = (prop: string) => {
      const stacks = activePcNode?.propertyStacks;
      if (!stacks) return null;
      if (stacks[prop]) return stacks[prop];
      const kebab = prop.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase();
      return stacks[kebab] ?? null;
    };

    const styles: PcInspectorStyleItem[] = activePcNode
      ? Object.entries(activePcNode.styles ?? {}).map(([property, val]) => {
          const cls = classifyPcOrigin(val);
          const displayValue = formatPcValue(val, property);
          const stack = lookupStack(property);
          const provenanceDetail = stack
            ? buildControlProvenanceFromReconciled(
                reconcileProperty({
                  propKey: property,
                  tag: activePcNode.tag,
                  stack,
                  allStacks: activePcNode.propertyStacks,
                  authored: val,
                  computed: inspectedComputed,
                  expectedNodeId: activePcNode.virtId,
                  expectedRevision: activePcNode.revision,
                  expectedSelectionRev: computedSelectionRev > 0 ? computedSelectionRev : undefined,
                  editable: !pcStyleIsReadOnly,
                }),
              )
            : null;
          return {
            property,
            displayValue,
            originKind: cls.kind,
            originSummary: cls.summary,
            removable:
              !pcStyleIsReadOnly &&
              (val.origin.kind === 'baseStyle' ||
                val.origin.kind === 'variantStyle' ||
                (val.origin.kind === 'override' && Boolean(activePcNode.ownerInstanceSourceId))),
            provenanceDetail,
          };
        })
      : [];

    const authoredStyleKeySet = new Set(
      styles.flatMap((s) => [s.property, s.property.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase()]),
    );

    const inheritedAndInactive: PcInspectorStyleItem[] = activePcNode?.propertyStacks
      ? Object.entries(activePcNode.propertyStacks)
          .filter(([propKey, stack]) => {
            if (authoredStyleKeySet.has(propKey)) return false;
            const hasInactive = Boolean(stack.inactive && stack.inactive.length > 0);
            const hasNonLocalLayer = (stack.layers ?? []).some(
              (l) =>
                l.origin.kind === 'ancestorInherited' ||
                l.origin.kind === 'slotAmbient' ||
                l.origin.kind === 'platformDefault' ||
                l.origin.kind === 'mixin' ||
                l.origin.kind === 'inheritedComponentStyle',
            );
            return hasInactive || hasNonLocalLayer;
          })
          .map(([propKey, stack]) => {
            const reconciled = reconcileProperty({
              propKey,
              tag: activePcNode.tag,
              stack,
              allStacks: activePcNode.propertyStacks,
              authored: null,
              computed: inspectedComputed,
              expectedNodeId: activePcNode.virtId,
              expectedRevision: activePcNode.revision,
              expectedSelectionRev: computedSelectionRev > 0 ? computedSelectionRev : undefined,
              editable: !pcStyleIsReadOnly,
            });
            const provenanceDetail = buildControlProvenanceFromReconciled(reconciled);
            const displayValue =
              reconciled.effectiveValue ??
              (reconciled.inactive.length > 0
                ? `inactive (${reconciled.inactive.length})`
                : '—');
            return {
              property: propKey,
              displayValue,
              originKind: 'inherited' as const,
              originSummary: provenanceDetail.label,
              removable: false,
              provenanceDetail,
            };
          })
      : [];

    const pseudoStyles: PcInspectorPseudoStyleGroup[] = activePcNode?.pseudoStyles
      ? Object.entries(activePcNode.pseudoStyles).map(([pseudo, decls]) => {
          const pseudoStacks = activePcNode.pseudoPropertyStacks?.[pseudo];
          return {
            pseudo,
            styles: Object.entries(decls).map(([property, val]) => {
              const cls = classifyPcOrigin(val);
              const displayValue = formatPcValue(val, property);
              const kebab = property.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase();
              const stack = pseudoStacks?.[property] ?? pseudoStacks?.[kebab] ?? null;
              const provenanceDetail = stack
                ? buildControlProvenanceFromReconciled(
                    reconcileProperty({
                      propKey: property,
                      tag: activePcNode.tag,
                      stack,
                      authored: val,
                      computed: null,
                      editable: !pcIsReadOnly,
                    }),
                  )
                : null;
              return {
                property,
                displayValue,
                originKind: cls.kind,
                originSummary: cls.summary,
                removable:
                  !pcIsReadOnly &&
                  (val.origin.kind === 'baseStyle' || val.origin.kind === 'variantStyle'),
                provenanceDetail,
              };
            }),
          };
        })
      : [];

    const globalStyles: PcInspectorGlobalStyleGroup[] = activePcNode?.globalStyles
      ? Object.entries(activePcNode.globalStyles).map(([target, decls]) => ({
          target,
          styles: Object.entries(decls).map(([property, val]) => {
            const cls = classifyPcOrigin(val);
            const displayValue = formatPcValue(val, property);
            return {
              property,
              displayValue,
              originKind: cls.kind,
              originSummary: cls.summary,
              removable:
                !pcIsReadOnly &&
                (val.origin.kind === 'baseStyle' || val.origin.kind === 'variantStyle'),
            };
          }),
        }))
      : [];

    const attrs: PcInspectorAttrItem[] = activePcNode
      ? Object.entries(activePcNode.args ?? {}).map(([name, val]) => {
          const cls = classifyPcOrigin(val);
          const displayValue = formatPcValue(val);
          return {
            name,
            displayValue,
            originSummary: cls.summary,
          };
        })
      : [];

    return {
      pcStyles: styles,
      pcInheritedAndInactiveStyles: inheritedAndInactive,
      pcPseudoStyles: pseudoStyles,
      pcGlobalStyles: globalStyles,
      pcAttrs: attrs,
    };
  }, [activePcNode, inspectedComputed, computedSelectionRev, pcStyleIsReadOnly, pcIsReadOnly]);

  const pcTokenSuggestions = useMemo(
    () => (pcInterface?.tokens ?? []).map((t) => t.name),
    [pcInterface?.tokens],
  );

  if (!project || !scope) return null;

  const scopeTitle =
    scope.kind === 'pin'
      ? scope.entityName
        ? `Pin · ${scope.entityName}`
        : 'Pin'
      : scope.kind === 'focusedEntity' || scope.kind === 'selectedEntity'
        ? scope.entity.name
        : selectedDisplayLabel ?? scope.project.title;

  const targetEntityId =
    scope.kind === 'pin'
      ? scope.pin.entityId ?? null
      : scope.kind === 'focusedEntity' || scope.kind === 'selectedEntity'
        ? scope.entity.id
        : null;

  const handleInspectorChange = (
    targetId: string | null,
    controlId: string,
    value: InspectorControlValue,
    coalesceKey?: string,
  ) =>
    studio.actions.changeInspectorControl({
      targetId,
      controlId,
      value,
      coalesceKey,
    });

  const isEntityScope = scope.kind === 'focusedEntity' || scope.kind === 'selectedEntity';

  // Lift any engine-declared `placement: 'primary'` select control into the top selector when an entity is selected
  let entityStates: EntityStatesScope | null = null;
  let liftedControlId: string | null = null;
  if (isEntityScope) {
    for (const sec of inspectorSections) {
      const primaryCtrl = sec.controls.find(
        (c) => c.kind === 'select' && c.placement === 'primary',
      );
      if (primaryCtrl && primaryCtrl.kind === 'select' && primaryCtrl.options.length > 0) {
        liftedControlId = primaryCtrl.id;
        entityStates = {
          title: primaryCtrl.label,
          scopeLabel: scope.entity.name,
          activeValue: primaryCtrl.value,
          options: primaryCtrl.options,
          onSelect: (val) =>
            handleInspectorChange(sec.targetId ?? targetEntityId, primaryCtrl.id, val),
        };
        break;
      }
    }
  }

  // Filter lifted primary controls out of generic dials; sections with `role: 'scenes'` live in Left Sidebar.
  // Keep Framer-style progressive optional sections even when inactive (`controls: []`).
  const allControlSections = inspectorSections
    .filter((s) => !s.role || s.role === 'inputs' || s.role === 'dials')
    .map((sec) => {
      if (!liftedControlId) return sec;
      const remaining = sec.controls.filter((c) => c.id !== liftedControlId);
      return remaining.length === sec.controls.length ? sec : { ...sec, controls: remaining };
    })
    .filter((sec) => sec.controls.length > 0 || Boolean(sec.optional));

  // Target-agnostic 3-tab routing:
  // - Design tab: visual styling sections (`tab === 'design'`, `replacesRawStyles`, or `role === 'dials'`)
  // - Properties tab: component props, instance args, mounted engine inputs (`tab === 'properties'` or `role === 'inputs'`)
  const designSections = allControlSections.filter(
    (sec) => sec.tab === 'design' || (!sec.tab && (Boolean(sec.replacesRawStyles) || sec.role === 'dials')),
  );
  const propertiesSections = allControlSections.filter(
    (sec) => sec.tab === 'properties' || (!sec.tab && !sec.replacesRawStyles && sec.role !== 'dials'),
  );
  const hasStructuredStyleSections = designSections.some((s) => Boolean(s.replacesRawStyles));

  const transitionSections = inspectorSections.filter((s) => s.role === 'transition');
  const stateSections = inspectorSections.filter((s) => s.role === 'state');
  const transitionSummary =
    transitionSections.length === 0
      ? null
      : (transitionSections[0]?.summary ?? 'Edit');
  const transitionTitle =
    isEntityScope ? `Transition · ${scope.entity.name}` : 'Transition';

  const crossingFlash = lastCueFlash?.source === 'crossing';
  const playbackDrivers = playtest?.drivers ?? [];
  const playbackCues = playtest?.cues ?? [];
  const hasPlaybackSection =
    stateSections.length > 0 || playbackDrivers.length > 0 || playbackCues.length > 0;

  const activeEntryFile = props.activePcPagePath ?? pcTree?.entry ?? pcInterface?.entry ?? null;

  // Detect whether current selection sits inside a reusable Paperclip component definition (e.g. `TheBoat`)
  const selectedPcNode = selectedEntityId
    ? resolvePcNodeByRuntimeId(pcTree, selectedEntityId, activeSceneIndex)
    : null;
  const selectedComponentNode = (() => {
    if (!pcTree || !selectedPcNode) return null;
    const containsVirt = (node: typeof selectedPcNode, targetVirt: string): boolean => {
      if (node.virtId === targetVirt) return true;
      return (node.children ?? []).some((ch) => containsVirt(ch, targetVirt));
    };
    return (
      pcTree.nodes.find(
        (n) =>
          n.kind === 'component' &&
          !n.isDocumentRoot &&
          containsVirt(n, selectedPcNode.virtId),
      ) ?? null
    );
  })();
  const selectedComponentInterface =
    (activeCompScope?.componentName
      ? pcInterface?.components?.find((c) => c.name === activeCompScope.componentName) ?? null
      : null) ??
    (selectedComponentNode
      ? pcInterface?.components?.find((c) => c.name === selectedComponentNode.label) ?? null
      : null);

  const activeCompVariants =
    activeCompScope &&
    selectedComponentInterface &&
    activeCompScope.componentName === selectedComponentInterface.name
      ? (activeCompScope.activeVariants ?? [])
      : [];

  const ensureComponentWorkshopEntered = (
    compName: string,
    compSourceId?: string | null,
    returnEntityId?: string | null,
  ) => {
    if (activeCompScope?.componentName === compName) return;
    enterComponentWorkshop({
      componentName: compName,
      componentSourceId: compSourceId,
      returnEntityId,
      activePcPath: activeEntryFile,
      pcTree,
      pcInterface,
      entityRows,
      project,
      stageRects,
      studio,
    });
  };

  // When an instance (including a root-is-instance wrapper component like `Density01_Current { render DensityColumn(...) }`
  // or a deep-selected shadow child inside an instance) is selected, offer a 1-click jump to its Component Workshop.
  const instanceComponent = (() => {
    const extractShadowOwnerId = (): string | null => {
      if (pcInspectedNode?.ownerInstanceSourceId) return pcInspectedNode.ownerInstanceSourceId;
      if (!selectedEntityId) return null;
      const afterScope = selectedEntityId.includes('::')
        ? selectedEntityId.slice(selectedEntityId.indexOf('::') + 2)
        : selectedEntityId;
      if (afterScope.includes('/')) return afterScope.split('/')[0]!.replace(/@\d+$/, '');
      if (afterScope.includes('.')) return afterScope.split('.')[0]!.replace(/@\d+$/, '');
      return null;
    };
    const shadowOwnerId = extractShadowOwnerId();
    const ownerNode =
      selectedPcNode &&
      (selectedPcNode.kind === 'instance' || selectedPcNode.kind === 'component') &&
      selectedPcNode.componentRef
        ? selectedPcNode
        : shadowOwnerId
          ? resolvePcNodeByRuntimeId(pcTree, shadowOwnerId, activeSceneIndex)
          : null;
    if (
      !ownerNode ||
      (ownerNode.kind !== 'instance' && ownerNode.kind !== 'component') ||
      !ownerNode.componentRef
    ) {
      return null;
    }
    const compName = ownerNode.componentRef;
    const bareName = bareComponentName(compName);
    const compMeta = pcInterface?.components?.find(
      (c) => c.name === bareName || c.name === compName,
    );
    const inspectedMatches =
      pcInspectedNode &&
      (pcInspectedNode.virtId === ownerNode.virtId ||
        pcInspectedNode.ownerInstanceVirtId === ownerNode.virtId);
    const resolvedFile =
      (inspectedMatches ? pcInspectedNode.componentFile : null) ??
      compMeta?.file ??
      ownerNode.sourceFile ??
      activeEntryFile ??
      null;
    return {
      name: compName,
      file: resolvedFile,
      propCount: compMeta?.props?.length ?? 0,
      variantCount: compMeta?.variants?.length ?? 0,
      onGoToComponent: () => {
        enterComponentWorkshop({
          componentName: compName,
          componentSourceId: ownerNode.componentSourceId,
          componentFile:
            (inspectedMatches ? pcInspectedNode.componentFile : null) ?? ownerNode.sourceFile,
          returnEntityId: selectedEntityId,
          activeVariants:
            inspectedMatches && pcInspectedNode.activeVariants?.length
              ? pcInspectedNode.activeVariants
              : undefined,
          activePcPath: activeEntryFile,
          pcTree,
          pcInterface,
          entityRows,
          project,
          stageRects,
          studio,
          onSelectPcPage: props.onSelectPcPage,
          fallbackSelectEntity: true,
        });
      },
    };
  })();

  const docVariants = pcInterface?.docVariants ?? [];
  const baseVariants = playtest?.variants ?? [];
  const componentVariants: VariantItem[] = selectedComponentInterface
    ? (selectedComponentInterface.variants ?? []).flatMap((v): VariantItem[] => {
        if (v.kind === 'exclusive' && v.states && v.states.length > 0) {
          return v.states.map((st): VariantItem => ({
            id: `compVariant:${st}`,
            label: st,
            group: v.group ?? v.name,
            lifecycle: selectedComponentInterface.readOnly ? 'builtIn' : 'saved',
            active: activeCompVariants.includes(st),
          }));
        }
        return [
          {
            id: `compVariant:${v.name}`,
            label: v.name,
            lifecycle: selectedComponentInterface.readOnly ? 'builtIn' : 'saved',
            kind: 'flag',
            active: activeCompVariants.includes(v.name),
            triggers: v.triggers,
          },
        ];
      })
    : [];

  const mergedVariants = selectedComponentInterface
    ? [
        ...componentVariants,
        ...docVariants
          .filter((dv) => !componentVariants.some((cv) => cv.label === dv.name))
          .map((dv) => ({
            id: `docVariant:${dv.name}`,
            label: dv.name.charAt(0).toUpperCase() + dv.name.slice(1),
            lifecycle: 'builtIn' as const,
            kind: 'flag' as const,
            active: activeDocVariants.includes(dv.name),
          })),
      ]
    : [
        ...baseVariants,
        ...docVariants
          .filter((dv) => !baseVariants.some((v) => v.id === dv.name || v.id === `docVariant:${dv.name}`))
          .map((dv) => ({
            id: `docVariant:${dv.name}`,
            label: dv.name.charAt(0).toUpperCase() + dv.name.slice(1),
            lifecycle: 'builtIn' as const,
            kind: 'flag' as const,
            active: activeDocVariants.includes(dv.name),
          })),
      ];

  const stripPrefixLabel = (name: string, prefix: string): string => {
    const rest = name.startsWith(prefix) ? name.slice(prefix.length) : name;
    return rest ? rest.charAt(0).toUpperCase() + rest.slice(1) : name;
  };
  const pageDocVariants = docVariants
    .filter((dv) => /^page[A-Z]/.test(dv.name) && dv.name !== 'pageWhite')
    .map((dv) => ({ id: dv.name, label: stripPrefixLabel(dv.name, 'page') }));
  const accentDocVariants = docVariants
    .filter((dv) => /^accent[A-Z]/.test(dv.name) && dv.name !== 'accentWhite')
    .map((dv) => ({ id: dv.name, label: stripPrefixLabel(dv.name, 'accent') }));
  const hasDarkDocVariant = docVariants.some((dv) => dv.name === 'dark');
  const isPaperclipTarget = Boolean(pcInterface || pcPages.length > 0);
  const previewEnv: PreviewEnvProps | null = isPaperclipTarget
    ? {
        activeDocVariants,
        hasDarkVariant: hasDarkDocVariant,
        pageVariants: pageDocVariants,
        accentVariants: accentDocVariants,
        previewViewportWidth,
        onToggleDocVariant: (name, exclusivePeers) =>
          studio.contexts.stage.in.docVariantToggled({
            name,
            exclusivePeers: exclusivePeers ?? null,
          }),
        onSelectViewportWidth: (widthPx) =>
          studio.contexts.stage.in.previewViewportWidthSelected({ widthPx: widthPx ?? null }),
      }
    : null;

  const statesSection = (
    <StatesSectionHost
      isEntityScope={isEntityScope && !selectedComponentInterface}
      scopeLabel={selectedComponentInterface?.name ?? null}
      previewEnv={previewEnv}
      instanceComponent={
        instanceComponent &&
        !pcInspectedNode?.isExternal &&
        bareComponentName(instanceComponent.name) !== selectedComponentInterface?.name
          ? instanceComponent
          : null
      }
      entityStates={selectedComponentInterface ? null : entityStates}
      variants={mergedVariants}
      variantCombos={selectedComponentInterface ? [] : (playtest?.variantCombos ?? [])}
      supportsExplore={
        selectedComponentInterface
          ? false
          : Boolean(playtest && (playtest.supportsRoll || playtest.supportsSweep))
      }
      supportsSave={
        selectedComponentInterface
          ? Boolean(props.onPcLayerMutate) && !selectedComponentInterface.readOnly
          : Boolean(playtest?.supportsSaveVariant)
      }
      supportsMultiSurface={
        selectedComponentInterface ? false : Boolean(playtest?.supportsMultiSurface)
      }
      activePopover={designPopover}
      onTogglePopover={(popover) =>
        studio.contexts.studioShell.in.designPopoverToggled({ popover })
      }
      onSelectVariant={(variantIndex) => studio.actions.tapScene(variantIndex)}
      onToggleVariant={(variantId, active, group) => {
        if (variantId.startsWith('compVariant:') && selectedComponentInterface) {
          const name = variantId.slice('compVariant:'.length);
          const groupDecl = group
            ? (selectedComponentInterface.variants ?? []).find(
                (v) => v.kind === 'exclusive' && (v.group === group || v.name === group),
              )
            : undefined;
          ensureComponentWorkshopEntered(
            selectedComponentInterface.name,
            selectedComponentNode?.sourceId ?? null,
            selectedEntityId,
          );
          studio.contexts.selection.in.componentVariantToggled({
            name,
            exclusiveGroupStates: groupDecl?.states?.length ? groupDecl.states : null,
            stack: false,
          });
          return;
        }
        if (variantId.startsWith('docVariant:')) {
          studio.contexts.stage.in.docVariantToggled({
            name: variantId.slice('docVariant:'.length),
            exclusivePeers: null,
          });
          return;
        }
        studio.actions.toggleVariant(variantId, active, group ?? undefined);
      }}
      onSelectVariantCombo={(variantIds) => {
        const compNames = variantIds
          .filter((id) => id.startsWith('compVariant:'))
          .map((id) => id.slice('compVariant:'.length));
        const docNames = variantIds
          .filter((id) => id.startsWith('docVariant:'))
          .map((id) => id.slice('docVariant:'.length));
        if (compNames.length > 0 || docNames.length > 0 || selectedComponentInterface) {
          if (selectedComponentInterface) {
            ensureComponentWorkshopEntered(
              selectedComponentInterface.name,
              selectedComponentNode?.sourceId ?? null,
              selectedEntityId,
            );
            studio.contexts.selection.in.componentVariantsReset();
            for (const name of compNames) {
              studio.contexts.selection.in.componentVariantToggled({
                name,
                exclusiveGroupStates: null,
                stack: true,
              });
            }
          }
          if (docNames.length > 0) {
            studio.actions.resetVariants();
            for (const name of docNames) {
              studio.contexts.stage.in.docVariantToggled({ name, exclusivePeers: null });
            }
          }
          return;
        }
        studio.actions.selectVariantCombo(variantIds);
      }}
      onRemoveVariantCombo={(comboId) => studio.actions.removeVariantCombo(comboId)}
      onResetVariants={() => {
        if (activeCompScope) {
          studio.contexts.selection.in.componentVariantsReset();
        }
        studio.actions.resetVariants();
      }}
      onSaveCurrentVariant={(label) => {
        if (selectedComponentInterface && props.onPcLayerMutate) {
          const name = toVariantIdentifier(
            label,
            selectedComponentInterface.variants?.length ?? 0,
          );
          props.onPcLayerMutate(
            { op: 'addVariant', component: selectedComponentInterface.name, name },
            `Add variant ${name}`,
          );
          ensureComponentWorkshopEntered(
            selectedComponentInterface.name,
            selectedComponentNode?.sourceId ?? null,
            selectedEntityId,
          );
          if (!activeCompVariants.includes(name)) {
            studio.contexts.selection.in.componentVariantToggled({
              name,
              exclusiveGroupStates: null,
              stack: false,
            });
          }
          return;
        }
        studio.actions.saveVariant(label);
      }}
      onRenameVariant={
        selectedComponentInterface
          ? undefined
          : (variantId, label) => studio.actions.renameVariant(variantId, label)
      }
      onRemoveVariant={(variantId) => {
        if (selectedComponentInterface && variantId.startsWith('compVariant:') && props.onPcLayerMutate) {
          const clicked = variantId.slice('compVariant:'.length);
          const ownerDecl = (selectedComponentInterface.variants ?? []).find(
            (v) =>
              v.name === clicked ||
              (v.kind === 'exclusive' && Array.isArray(v.states) && v.states.includes(clicked)),
          );
          const declName = ownerDecl?.name ?? clicked;
          props.onPcLayerMutate(
            { op: 'removeVariant', component: selectedComponentInterface.name, name: declName },
            `Remove variant ${declName}`,
          );
          const toDeactivate =
            ownerDecl?.kind === 'exclusive' && Array.isArray(ownerDecl.states)
              ? ownerDecl.states
              : [declName];
          for (const activeName of toDeactivate) {
            if (activeCompVariants.includes(activeName)) {
              studio.contexts.selection.in.componentVariantToggled({
                name: activeName,
                exclusiveGroupStates: null,
                stack: true,
              });
            }
          }
          return;
        }
        studio.actions.removeVariant(variantId);
      }}
      onOpenVariantAsCanvas={(variantId) => studio.actions.openVariantAsCanvas(variantId)}
    />
  );

  const transitionSection =
    transitionSections.length > 0 ? (
      <TransitionSectionHost
        title={transitionTitle}
        summary={transitionSummary}
        sections={transitionSections}
        onChange={handleInspectorChange}
      />
    ) : null;

  const dialsFooter =
    playtest && hasPlaybackSection ? (
      <TriggersPlaybackHost
        stateSections={stateSections}
        drivers={playbackDrivers}
        cues={playbackCues}
        crossingFlash={crossingFlash}
        flashedCueId={lastCueFlash?.cueId ?? null}
        onInspectorChange={handleInspectorChange}
        onDriverChange={(driver, value) => studio.actions.changeDriver(driver, value)}
        onFireCue={(cueId) => studio.actions.fireCue(cueId)}
      />
    ) : undefined;

  const activePopoverNode =
    designPopover &&
    (designPopover === 'explore' || transitionSections.length > 0) ? (
      <DesignPopoverHost
        kind={designPopover}
        playtest={playtest}
        rollMode={rollMode}
        morphAlpha={morphAlpha}
        transitionSections={transitionSections}
        transitionTitle={transitionTitle}
        onClose={() => studio.contexts.studioShell.in.designPopoverToggled({ popover: null })}
        onChangeRollMode={(mode) => studio.contexts.stage.in.rollModeChanged({ mode })}
        onRoll={() => studio.actions.rollParams(rollMode)}
        onSweep={(count, explore) => studio.actions.sweepCandidates(count, explore)}
        onPreviewCandidate={(candidateId) => studio.actions.previewCandidate(candidateId)}
        onApplyCandidate={(candidateId, subset) =>
          studio.actions.applyCandidate(candidateId, subset)
        }
        onPromoteCandidate={(candidateId, label) =>
          studio.actions.promoteCandidate(candidateId, label)
        }
        onMorphCandidates={(fromId, toId, t) => studio.actions.morphCandidates(fromId, toId, t)}
        onSaveCurrentVariant={(label) => studio.actions.saveVariant(label)}
        onInspectorChange={handleInspectorChange}
      />
    ) : null;

  const canonicalColorTarget = resolveCanonicalColorTokenTarget(
    pcInterface,
    pcPages,
    activeEntryFile,
  );
  const colorTokenTargetLabel = canonicalColorTarget?.displayFile ?? null;

  const activePcSourceId = activePcNode?.sourceId ?? null;
  const pcSlotInfo = pcInspectedNode?.slotInfo ?? null;
  const pcTextValue =
    pcInspectedNode?.text !== undefined && pcInspectedNode?.text !== null
      ? formatPcValue(pcInspectedNode.text)
      : null;

  const handleActivateVariant = (variantNames: string[]) => {
    for (const rawName of variantNames) {
      const name = rawName.includes('.') ? rawName.split('.').pop()! : rawName;
      if (!name) continue;
      const isCompVariant = Boolean(
        selectedComponentInterface?.variants?.some(
          (v) => v.name === name || (v.states ?? []).includes(name),
        ),
      );
      if (isCompVariant) {
        if (!activeCompVariants.includes(name)) {
          studio.contexts.selection.in.componentVariantToggled({
            name,
            exclusiveGroupStates: null,
            stack: variantNames.length > 1,
          });
        }
      } else if (docVariants.some((dv) => dv.name === name) || !selectedComponentInterface) {
        if (!activeDocVariants.includes(name)) {
          studio.contexts.stage.in.docVariantToggled({ name, exclusivePeers: null });
        }
      } else if (!activeCompVariants.includes(name)) {
        studio.contexts.selection.in.componentVariantToggled({
          name,
          exclusiveGroupStates: null,
          stack: variantNames.length > 1,
        });
      }
    }
  };

  // Compiler & lint warnings/errors flow straight to AI (`session_brief` / `designer_turn`)
  // instead of surfacing IDE diagnostic chrome in the Designer UI.
  const pcGlobalTargetSuggestions: string[] = (() => {
    switch (pcInterface?.target) {
      case 'swiftui':
        return ['Button', 'TextField', 'Toggle', 'Label', 'Picker', 'List', 'ProgressView'];
      case 'compose':
        return ['Text', 'Link'];
      default:
        return ['a', 'h1, h2', 'blockquote', 'code', 'p', 'button'];
    }
  })();

  const selectedFrameRect =
    targetEntityId && stageRects[targetEntityId] ? stageRects[targetEntityId] : null;
  const isRootFrameSelection = Boolean(targetEntityId && /^frame:\d+$/.test(targetEntityId));

  const effectivePcProjectIndex = props.pcProjectIndex ?? storePcProjectIndex;

  const pcUsedBy: PcInspectorUsedByItem[] = (() => {
    const out: PcInspectorUsedByItem[] = [];
    if (!activeEntryFile) return out;
    const selectedCompName =
      pcTree?.nodes.find((n) => n.sourceId === activePcSourceId)?.label ??
      (activePcNode?.tag && /^[A-Z]/.test(activePcNode.tag) ? activePcNode.tag : null);

    if (selectedCompName && effectivePcProjectIndex?.componentUsedBy) {
      const hits = effectivePcProjectIndex.componentUsedBy[`${activeEntryFile}::${selectedCompName}`];
      for (const h of hits ?? []) {
        out.push({ file: h.file, component: h.component, nodeId: h.nodeId ?? null });
      }
    }
    if (out.length === 0 && effectivePcProjectIndex?.importersByFile) {
      for (const importer of effectivePcProjectIndex.importersByFile[activeEntryFile] ?? []) {
        out.push({ file: importer, component: null });
      }
    }
    return out;
  })();

  const activeImplementsContract =
    pcInspectedNode?.implementsContract ?? selectedComponentInterface?.implements ?? null;
  const activeComponentNameForSwitch =
    selectedComponentInterface?.name ?? pcInspectedNode?.componentRef ?? pcInspectedNode?.name ?? '';
  const TARGET_DISPLAY_LABELS: Record<string, string> = {
    html: 'Web',
    swiftui: 'iOS',
    compose: 'Android',
  };
  const pcTargetSiblings: PcTargetSibling[] = activeImplementsContract
    ? pcPages
        .filter((p) => Boolean(p.target) && p.target in TARGET_DISPLAY_LABELS)
        .map((p) => ({
          target: p.target,
          label: TARGET_DISPLAY_LABELS[p.target] ?? p.label ?? p.target,
          file: p.path,
          componentName: activeComponentNameForSwitch,
          active: p.active || p.path === activeEntryFile,
          errorCount: pcDiagnostics.filter(
            (d) =>
              d.severity === 'error' &&
              (d.file === p.path || d.file.endsWith(`/${p.path}`)),
          ).length,
        }))
    : [];

  const pcPanelSharedProps = {
    nodeId: activePcSourceId,
    nodeName: activePcNode?.name ?? '',
    nodeTag: activePcNode?.tag ?? null,
    activeVariantCombo: variantComboForEdit,
    implementsContract: activeImplementsContract,
    targetSiblings: pcTargetSiblings,
    modes: pcInspectedNode?.modes ?? [],
    availableModes: pcInspectedNode?.availableModes ?? [],
    frameBounds: isRootFrameSelection ? selectedFrameRect : null,
    styles: pcStyles,
    inheritedAndInactiveStyles: pcInheritedAndInactiveStyles,
    pseudoStyles: pcPseudoStyles,
    globalStyles: pcGlobalStyles,
    globalTargetSuggestions: pcGlobalTargetSuggestions,
    attributes: pcAttrs,
    usedBy: pcUsedBy,
    tokenSuggestions: pcTokenSuggestions,
    isReadOnly: pcStyleIsReadOnly,
    isFallbackPreview: pcIsFallbackPreview,
    externalInfo: activePcNode?.isExternal
      ? {
          source: activePcNode.externalSource || activePcNode.componentFile || 'External library',
          editableStyleGroups: activePcNode.editableStyleGroups ?? [],
        }
      : null,
    slotInfo: pcSlotInfo,
    textValue: pcInspectedNode?.kind === 'text' && hasStructuredStyleSections ? null : pcTextValue,
    warnings: [],
    diagnostics: [],
    suppressDiagnosticsCard: true,
    styleSectionTitle:
      activePcNode?.kind === 'slot'
        ? 'Ambient Style'
        : hasStructuredStyleSections
          ? 'All Declarations'
          : 'Style',
    defaultStyleCollapsed: activePcNode?.kind === 'slot' ? false : hasStructuredStyleSections,
    onSwitchTarget: props.onSelectPcPage
      ? (file: string, compName: string) => props.onSelectPcPage!(file, compName || undefined)
      : undefined,
    onSetModes:
      props.onPcLayerMutate && !pcIsReadOnly
        ? (elementId: string, nextModes: string[]) => {
            if (nextModes.length === 0) {
              props.onPcLayerMutate!(
                { op: 'removeElementArg', elementId, arg: 'mode' },
                'Clear frame mode',
              );
              return;
            }
            const toModeExpr = (ref: string): PcExpr => ({
              kind: 'var',
              value: { segments: ref.split('.').filter(Boolean) },
            });
            const value: PcExpr =
              nextModes.length === 1
                ? toModeExpr(nextModes[0]!)
                : { kind: 'list', value: nextModes.map(toModeExpr) };
            props.onPcLayerMutate!(
              { op: 'setElementArg', elementId, arg: 'mode', value },
              `Set mode: ${nextModes.join(', ')}`,
            );
          }
        : undefined,
    onOverrideSlot: props.onOverridePcSlot,
    onResetSlot: props.onPcLayerMutate
      ? (insertId: string, slotName: string) =>
          props.onPcLayerMutate!({ op: 'deleteNode', nodeId: insertId }, `Reset ${slotName} slot`)
      : undefined,
    onSetTextValue:
      props.onPcLayerMutate && pcInspectedNode?.kind === 'text'
        ? (textId: string, nextText: string) =>
            props.onPcLayerMutate!(
              { op: 'setTextValue', textId, value: { kind: 'str', value: nextText } },
              'Edit text',
            )
        : undefined,
    onRenameNode:
      props.onPcLayerMutate && !pcIsReadOnly
        ? (nodeId: string, nextName: string) =>
            props.onPcLayerMutate!(
              { op: 'renameNode', nodeId, name: nextName },
              `Rename to ${nextName}`,
            )
        : undefined,
    onSetFrameBounds:
      props.onPcLayerMutate && !pcIsReadOnly
        ? (nodeId: string, bounds: { x: number; y: number; width: number; height: number }) =>
            props.onPcLayerMutate!(
              {
                op: 'setFrameBounds',
                targetId: nodeId,
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
              },
              'Resize frame',
            )
        : undefined,
    onSetStyleDecl: props.onPcLayerMutate
      ? (elementId: string, property: string, rawValue: string) => {
          const existingDecl = activePcNode?.styles?.[property];
          const ownerInstId = activePcNode?.ownerInstanceSourceId ?? null;
          const overridePath =
            existingDecl?.origin.kind === 'override'
              ? existingDecl.origin.path
              : ownerInstId && activePcNode?.name
                ? [activePcNode.name]
                : null;
          if (ownerInstId && overridePath && overridePath.length > 0) {
            props.onPcLayerMutate!(
              {
                op: 'setOverrideStyleDecl',
                instanceId: ownerInstId,
                path: overridePath,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                property,
                value: parseRawToPcExpr(rawValue),
              },
              `Override ${property}`,
            );
            return;
          }
          if (activePcNode?.kind === 'slot') {
            props.onPcLayerMutate!(
              {
                op: 'setSlotStyleDecl',
                slotId: elementId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                property,
                value: parseRawToPcExpr(rawValue),
              },
              `Set slot ${property}`,
            );
            return;
          }
          props.onPcLayerMutate!(
            {
              op: 'setElementStyleDecl',
              elementId,
              ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
              property,
              value: parseRawToPcExpr(rawValue),
            },
            `Set ${property}`,
          );
        }
      : undefined,
    onRemoveStyleDecl: props.onPcLayerMutate
      ? (elementId: string, property: string) => {
          const existingDecl = activePcNode?.styles?.[property];
          const ownerInstId = activePcNode?.ownerInstanceSourceId ?? null;
          if (ownerInstId && existingDecl?.origin.kind === 'override') {
            props.onPcLayerMutate!(
              {
                op: 'removeOverrideStyleDecl',
                instanceId: ownerInstId,
                path: existingDecl.origin.path,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                property,
              },
              `Reset override ${property}`,
            );
            return;
          }
          if (activePcNode?.kind === 'slot') {
            props.onPcLayerMutate!(
              {
                op: 'removeSlotStyleDecl',
                slotId: elementId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                property,
              },
              `Remove slot ${property}`,
            );
            return;
          }
          props.onPcLayerMutate!(
            {
              op: 'removeElementStyleDecl',
              elementId,
              ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
              property,
            },
            `Remove ${property}`,
          );
        }
      : undefined,
    onSetPseudoStyleDecl:
      props.onPcLayerMutate &&
      !activePcNode?.isExternal &&
      (props.engineRegistry?.get(project?.targetId ?? pcInterface?.target ?? '')?.capabilities
        .supportsComputedProps ??
        getEngineCapabilities(project?.targetId ?? pcInterface?.target)?.supportsComputedProps ??
        true)
        ? (elementId: string, pseudo: string, property: string, rawValue: string) =>
            props.onPcLayerMutate!(
              {
                op: 'setElementPseudoStyleDecl',
                elementId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                pseudo,
                property,
                value: parseRawToPcExpr(rawValue),
              },
              `Set ${pseudo} ${property}`,
            )
        : undefined,
    onRemovePseudoStyleDecl:
      props.onPcLayerMutate &&
      !activePcNode?.isExternal &&
      (props.engineRegistry?.get(project?.targetId ?? pcInterface?.target ?? '')?.capabilities
        .supportsComputedProps ??
        getEngineCapabilities(project?.targetId ?? pcInterface?.target)?.supportsComputedProps ??
        true)
        ? (elementId: string, pseudo: string, property: string) =>
            props.onPcLayerMutate!(
              {
                op: 'removeElementPseudoStyleDecl',
                elementId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                pseudo,
                property,
              },
              `Remove ${pseudo} ${property}`,
            )
        : undefined,
    onSetGlobalStyleDecl:
      props.onPcLayerMutate && !activePcNode?.isExternal
        ? (nodeId: string, globalTarget: string, property: string, rawValue: string) =>
            props.onPcLayerMutate!(
              {
                op: 'setNodeGlobalStyleDecl',
                nodeId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                globalTarget,
                property,
                value: parseRawToPcExpr(rawValue),
              },
              `Set global "${globalTarget}" ${property}`,
            )
        : undefined,
    onRemoveGlobalStyleDecl:
      props.onPcLayerMutate && !activePcNode?.isExternal
        ? (nodeId: string, globalTarget: string, property: string) =>
            props.onPcLayerMutate!(
              {
                op: 'removeNodeGlobalStyleDecl',
                nodeId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                globalTarget,
                property,
              },
              `Remove global "${globalTarget}" ${property}`,
            )
        : undefined,
    onSetAttr: props.onPcLayerMutate
      ? (elementId: string, arg: string, rawValue: string) =>
          props.onPcLayerMutate!(
            {
              op: 'setElementArg',
              elementId,
              arg,
              value: parseRawToPcExpr(rawValue),
            },
            `Set ${arg}`,
          )
      : undefined,
    onRemoveAttr: props.onPcLayerMutate
      ? (elementId: string, arg: string) =>
          props.onPcLayerMutate!(
            { op: 'removeElementArg', elementId, arg },
            `Remove ${arg}`,
          )
      : undefined,
    onJumpToUsage: props.onSelectPcPage
      ? (file: string, comp?: string | null, nodeId?: string | null) =>
          props.onSelectPcPage!(file, comp ?? undefined, nodeId ?? undefined)
      : undefined,
    onActivateVariant: handleActivateVariant,
    onJumpToSource: props.onSelectPcPage
      ? (file: string, comp?: string | null) => props.onSelectPcPage!(file, comp ?? undefined)
      : undefined,
  };

  const pcDesignNode =
    activePcNode ? <PcPropertiesPanel mode="design" {...pcPanelSharedProps} /> : null;
  const pcPropertiesNode =
    activePcNode || pcUsedBy.length > 0 ? (
      <PcPropertiesPanel mode="properties" {...pcPanelSharedProps} />
    ) : null;

  const styleMixinInspectorNode =
    selectedStyleMixin && pcInspectedStyleMixin
      ? (() => {
          const mixin = pcInspectedStyleMixin;
          const activeVar = selectedStyleMixin.activeVariant ?? null;
          const activeCombo = activeVar ? activeVar.split('+').filter(Boolean) : [];
          const mapDecls = (rec: Record<string, PcEvaluatedValue>): PcInspectorStyleItem[] =>
            Object.entries(rec).map(([property, val]) => {
              const cls = classifyPcOrigin(val);
              return {
                property,
                displayValue: formatPcValue(val),
                originKind: cls.kind,
                originSummary: cls.summary,
                removable: val.origin.kind === 'baseStyle' || val.origin.kind === 'variantStyle',
              };
            });
          const mixinStyles = mapDecls(mixin.styles ?? {});
          const mixinPseudos: PcInspectorPseudoStyleGroup[] = Object.entries(
            mixin.pseudoStyles ?? {},
          ).map(([pseudo, decls]) => ({ pseudo, styles: mapDecls(decls) }));
          const mixinGlobals: PcInspectorGlobalStyleGroup[] = Object.entries(
            mixin.globalStyles ?? {},
          ).map(([target, decls]) => ({ target, styles: mapDecls(decls) }));
          const mixinTargetSuggestions =
            mixin.target === 'swiftui'
              ? ['Button', 'TextField', 'Toggle', 'Label', 'Picker', 'List', 'ProgressView']
              : mixin.target === 'compose'
                ? ['Text', 'Link']
                : ['a', 'h1, h2', 'blockquote', 'code', 'p', 'button', '> li'];
          const portableTriggers = [
            'hover',
            'focus',
            'active',
            'focusVisible',
            'focusWithin',
            'disabled',
            'checked',
            'open',
            'dark',
            'highContrast',
            'reducedMotion',
            'reducedTransparency',
            'rtl',
          ];
          const docVariantNames = (pcInterface?.docVariants ?? []).map((v) => v.name);
          const availableStateOptions = Array.from(new Set([...portableTriggers, ...docVariantNames]));

          // Build a live preview swatch CSS object from evaluated values
          const previewCss: Record<string, string | number> = {};
          const previewKeys: Record<string, string> = {
            background: 'background',
            backgroundColor: 'backgroundColor',
            'background-color': 'backgroundColor',
            color: 'color',
            border: 'border',
            borderColor: 'borderColor',
            'border-color': 'borderColor',
            borderWidth: 'borderWidth',
            'border-width': 'borderWidth',
            borderStyle: 'borderStyle',
            borderRadius: 'borderRadius',
            'border-radius': 'borderRadius',
            padding: 'padding',
            fontSize: 'fontSize',
            'font-size': 'fontSize',
            fontWeight: 'fontWeight',
            'font-weight': 'fontWeight',
            letterSpacing: 'letterSpacing',
            lineHeight: 'lineHeight',
            boxShadow: 'boxShadow',
            'box-shadow': 'boxShadow',
            opacity: 'opacity',
          };
          for (const [k, val] of Object.entries(mixin.styles ?? {})) {
            const cssKey = previewKeys[k];
            if (!cssKey) continue;
            const raw = val.value;
            if (typeof raw === 'string' && raw.trim()) {
              previewCss[cssKey] = raw;
            } else if (typeof raw === 'number' && Number.isFinite(raw)) {
              previewCss[cssKey] = raw;
            }
          }
          if (previewCss.borderColor && !previewCss.borderStyle) {
            previewCss.borderStyle = 'solid';
            if (!previewCss.borderWidth) previewCss.borderWidth = '1px';
          }

          return (
            <PcStyleMixinInspector
              name={mixin.name}
              sourceFile={mixin.sourceFile}
              isPublic={mixin.isPublic}
              target={mixin.target}
              reuseCount={mixin.reuseCount}
              extendsList={mixin.extends}
              activeVariant={activeVar}
              nestedVariants={mixin.nestedVariants ?? []}
              availableStateOptions={availableStateOptions}
              styles={mixinStyles}
              pseudoStyles={mixinPseudos}
              globalStyles={mixinGlobals}
              globalTargetSuggestions={mixinTargetSuggestions}
              tokenSuggestions={pcTokenSuggestions}
              previewCss={previewCss as React.CSSProperties}
              onSelectVariant={(nextVar) =>
                studio.contexts.stage.in.styleMixinSelected({
                  mixin: { ...selectedStyleMixin, activeVariant: nextVar },
                })
              }
              onClose={() => studio.contexts.stage.in.styleMixinSelected({ mixin: null })}
              onSetDecl={
                props.onPcLayerMutate
                  ? (property, rawValue) =>
                      props.onPcLayerMutate!(
                        {
                          op: 'setStyleMixinNestedDecl',
                          mixinName: mixin.name,
                          ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                          property,
                          value: parseRawToPcExpr(rawValue),
                        },
                        `Set ${mixin.name}.${property}`,
                      )
                  : undefined
              }
              onRemoveDecl={
                props.onPcLayerMutate
                  ? (property) =>
                      props.onPcLayerMutate!(
                        {
                          op: 'removeStyleMixinNestedDecl',
                          mixinName: mixin.name,
                          ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                          property,
                        },
                        `Remove ${mixin.name}.${property}`,
                      )
                  : undefined
              }
              onSetPseudoDecl={
                props.onPcLayerMutate
                  ? (pseudo, property, rawValue) =>
                      props.onPcLayerMutate!(
                        {
                          op: 'setStyleMixinNestedDecl',
                          mixinName: mixin.name,
                          ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                          pseudo,
                          property,
                          value: parseRawToPcExpr(rawValue),
                        },
                        `Set ${mixin.name}${pseudo}.${property}`,
                      )
                  : undefined
              }
              onRemovePseudoDecl={
                props.onPcLayerMutate
                  ? (pseudo, property) =>
                      props.onPcLayerMutate!(
                        {
                          op: 'removeStyleMixinNestedDecl',
                          mixinName: mixin.name,
                          ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                          pseudo,
                          property,
                        },
                        `Remove ${mixin.name}${pseudo}.${property}`,
                      )
                  : undefined
              }
              onSetGlobalDecl={
                props.onPcLayerMutate
                  ? (globalTarget, property, rawValue) =>
                      props.onPcLayerMutate!(
                        {
                          op: 'setStyleMixinNestedDecl',
                          mixinName: mixin.name,
                          ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                          globalTarget,
                          property,
                          value: parseRawToPcExpr(rawValue),
                        },
                        `Set ${mixin.name} global "${globalTarget}".${property}`,
                      )
                  : undefined
              }
              onRemoveGlobalDecl={
                props.onPcLayerMutate
                  ? (globalTarget, property) =>
                      props.onPcLayerMutate!(
                        {
                          op: 'removeStyleMixinNestedDecl',
                          mixinName: mixin.name,
                          ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                          globalTarget,
                          property,
                        },
                        `Remove ${mixin.name} global "${globalTarget}".${property}`,
                      )
                  : undefined
              }
            />
          );
        })()
      : null;

  const combinedPropertiesFooter =
    pcPropertiesNode || dialsFooter ? (
      <>
        {pcPropertiesNode}
        {dialsFooter}
      </>
    ) : undefined;

  const batchSummary = isMultiSelect
    ? resolveEditableBatchPcTargets(pcTree, selectedEntityIds, activeSceneIndex)
    : { targets: [], skippedCount: 0 };
  const nonPcDeletableIds =
    isMultiSelect && !pcTree
      ? selectedEntityIds.filter((id) => entityRows.some((e) => e.id === id))
      : [];
  const batchDeleteCount = batchSummary.targets.length || nonPcDeletableIds.length;
  const multiSelectionCard = isMultiSelect ? (
    <MultiSelectionHost
      items={multiSelectedItems}
      hideChat={props.hideChat}
      duplicateCount={props.onPcLayerMutate ? batchSummary.targets.length : 0}
      deleteCount={batchDeleteCount}
      skippedCount={batchSummary.skippedCount}
      onClear={() => studio.actions.selectEntity(null)}
      onSoloSelect={(id) => studio.actions.selectEntity(id)}
      onRemoveItem={(id) => studio.actions.removeEntitySelection(id)}
      onAskAi={() => studio.contexts.studioShell.in.rightTabSelected({ tab: 'chat' })}
      onDuplicate={
        batchSummary.targets.length > 0 && props.onPcLayerMutate
          ? () => {
              props.onPcLayerMutate!(
                batchSummary.targets.map((t) => ({ op: 'duplicateNode', nodeId: t.sourceId })),
                `Duplicate ${batchSummary.targets.length} items`,
              );
            }
          : undefined
      }
      onDelete={
        batchDeleteCount > 0
          ? () => {
              if (batchSummary.targets.length > 0 && props.onPcLayerMutate) {
                props.onPcLayerMutate(
                  batchSummary.targets.map((t) => ({ op: 'deleteNode', nodeId: t.sourceId })),
                  `Delete ${batchSummary.targets.length} items`,
                );
                studio.actions.selectEntity(null);
              } else {
                for (const id of nonPcDeletableIds) {
                  studio.actions.deleteEntity(id);
                }
              }
            }
          : undefined
      }
    />
  ) : null;

  const pageArtboards = (() => {
    const comps = (pcInterface?.components ?? []).filter(
      (c) => !c.file || !pcInterface?.entry || c.file === pcInterface.entry,
    );
    return comps.map((c, idx) => {
      const frameId = `frame:${idx}`;
      const rect = stageRects[frameId] ?? null;
      return {
        id: frameId,
        name: c.name,
        width: rect ? Math.round(rect.width) : null,
        height: rect ? Math.round(rect.height) : null,
        rect,
      };
    });
  })();

  const pageColorTokens = extractColorTokenSwatches(pcInterface).slice(0, 18);

  const pageOverviewNode =
    !isMultiSelect &&
    !pcDesignNode &&
    designSections.length === 0 &&
    (pageArtboards.length > 0 || pageColorTokens.length > 0) ? (
      <div className="dw-page-overview" data-testid="right-page-overview">
        <div className="dw-page-overview-head">
          <div className="dw-page-overview-title-wrap">
            <span className="dw-page-overview-kicker">Page</span>
            <span className="dw-page-overview-file">
              {(activeEntryFile ?? project.title).replace(/^pc\//, '')}
            </span>
          </div>
          <button
            type="button"
            className="dw-page-overview-fit"
            title="Fit all artboards (⌘0)"
            onClick={() => studio.actions.resetZoom()}
          >
            Fit all
          </button>
        </div>

        {pageArtboards.length > 0 ? (
          <div className="dw-page-overview-section">
            <div className="dw-page-overview-label">
              <span>Artboards</span>
              <span>{pageArtboards.length}</span>
            </div>
            <div className="dw-page-overview-list">
              {pageArtboards.map((art) => (
                <button
                  key={art.id}
                  type="button"
                  className="dw-page-overview-row"
                  onClick={() => {
                    studio.actions.selectEntity(art.id);
                    if (art.rect) {
                      studio.actions.centerBox(art.rect, true);
                    }
                  }}
                >
                  <span className="dw-page-overview-row-name">{art.name}</span>
                  {art.width && art.height ? (
                    <span className="dw-page-overview-row-dims">
                      {art.width} × {art.height}
                    </span>
                  ) : null}
                </button>
              ))}
            </div>
          </div>
        ) : null}

        {pageColorTokens.length > 0 ? (
          <div className="dw-page-overview-section">
            <div className="dw-page-overview-label">
              <span>Palette Tokens</span>
              <span>{pageColorTokens.length}</span>
            </div>
            <div className="dw-page-overview-swatches">
              {pageColorTokens.map((tok) => (
                <span
                  key={tok.name}
                  className="dw-page-overview-swatch"
                  title={`${tok.name}: ${tok.value}`}
                  style={{ background: tok.value }}
                />
              ))}
            </div>
          </div>
        ) : null}
      </div>
    ) : null;

  return (
    <RightDesignerPanel
      open
      width={width}
      onResize={(nextWidth) =>
        studio.contexts.studioShell.in.panelResized({ side: 'right', width: nextWidth })
      }
      belowPanel={<RightRailMinimap engineRegistry={props.engineRegistry} />}
      activeTab={activeTab}
      hideChat={props.hideChat}
      scopeTitle={
        isMultiSelect
          ? `${selectedEntityIds.length} items selected`
          : selectedStyleMixin
            ? `style ${selectedStyleMixin.name}`
            : scopeTitle
      }
      canStepBack={isMultiSelect || Boolean(selectedStyleMixin) || scope.kind !== 'project'}
      messages={EMPTY_MESSAGES}
      pendingAttachments={EMPTY_ATTACHMENTS}
      workingPhase={null}
      onSendFeedback={props.onSendFeedback}
      inspectorSections={isMultiSelect || styleMixinInspectorNode ? [] : designSections}
      propertiesSections={isMultiSelect || styleMixinInspectorNode ? [] : propertiesSections}
      diagnosticsBanner={null}
      statesSection={isMultiSelect || styleMixinInspectorNode ? undefined : statesSection}
      transitionSection={isMultiSelect || styleMixinInspectorNode ? undefined : transitionSection}
      designPopover={isMultiSelect || styleMixinInspectorNode ? null : activePopoverNode}
      dialsFooter={
        isMultiSelect
          ? multiSelectionCard
          : (styleMixinInspectorNode ?? pcDesignNode ?? pageOverviewNode ?? undefined)
      }
      propertiesFooter={isMultiSelect ? undefined : combinedPropertiesFooter}
      onSaveColorToken={props.onSaveColorToken}
      colorTokenTargetLabel={colorTokenTargetLabel}
      onSelectTab={(tab) => studio.contexts.studioShell.in.rightTabSelected({ tab })}
      onInspectorChange={handleInspectorChange}
      onInspectorReset={(targetId, controlId) =>
        studio.actions.resetInspectorControl(targetId, controlId)
      }
      onInspectorLockToggle={(_targetId, controlId, locked) =>
        studio.actions.toggleInspectorLock(controlId, locked)
      }
      onActivateVariant={handleActivateVariant}
      onJumpToSource={
        props.onSelectPcPage
          ? (file, comp) => props.onSelectPcPage!(file, comp ?? undefined)
          : undefined
      }
      onToggleOpen={() => studio.contexts.studioShell.in.panelToggled({ side: 'right' })}
      onControlDragStateChange={props.onControlDragStateChange}
      onStepBack={() => {
        if (selectedStyleMixin) {
          studio.contexts.stage.in.styleMixinSelected({ mixin: null });
        } else {
          studio.contexts.selection.in.unwindRequested();
        }
      }}
      onSendMessage={NOOP_INSPECTOR_CHANGE}
      onAddAttachment={NOOP_INSPECTOR_CHANGE}
      onRemoveAttachment={NOOP_INSPECTOR_CHANGE}
      onPickChoice={NOOP_INSPECTOR_CHANGE}
      onFlagRefinement={NOOP_INSPECTOR_CHANGE}
    />
  );
}
