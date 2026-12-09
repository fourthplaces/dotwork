import {
  DesignPopover,
  InspectorDiagnosticsBar,
  PcPropertiesPanel,
  RightDesignerPanel,
  StatesSection,
  ThreadView,
  TransitionSection,
  TriggersPlaybackSection,
  type EntityStatesScope,
  type InspectorDiagnosticEntry,
  type LiveChatOptionsProps,
  type PcInspectorAttrItem,
  type PcInspectorDiagnosticItem,
  type PcInspectorPseudoStyleGroup,
  type PcInspectorStyleItem,
  type PcInspectorUsedByItem,
  type SaveColorTokenRequest,
  type SaveColorTokenResult,
  type ThreadViewActivePeer,
  type ThreadViewEntry,
} from '@dotwork/ui';
import type { InspectorControlValue, VariantItem } from '@dotwork/stage-protocol';
import { summarizeVariationChanges } from '../session/agentUi.ts';
import { resolveCanonicalColorTokenTarget } from '../session/pcColorTokens.ts';
import { resolveEditableBatchPcTargets } from '../session/pcActions.ts';
import { resolvePcNodeByRuntimeId } from '../session/pcLayerTree.ts';
import {
  attachDiagnosticsToSections,
  collectInspectorDiagnostics,
  isPropDiagnosticCode,
  matchAttrDiagnostic,
  matchStyleDiagnostic,
} from '../session/pcDiagnostics.ts';
import {
  filterDoodleStrokesForDoc,
  type PcEvaluatedValue,
  type PcExpr,
  type PcMutationOp,
  type PcProjectIndex,
} from '../session/types.ts';
import { useDotwork, useSend } from '../app/hooks.ts';

function formatPcValue(val: PcEvaluatedValue): string {
  if (val.tokenRef) return val.tokenRef;
  if (val.propRef) return val.propRef;
  const v = val.value;
  if (v === null || v === undefined) return '';
  if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') return String(v);
  try {
    return JSON.stringify(v);
  } catch {
    return String(v);
  }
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
import {
  enterComponentWorkshop,
  toVariantIdentifier,
} from '../app/componentWorkshop.ts';
import {
  selectActiveBranch,
  selectActiveComponentScope,
  selectActiveProject,
  selectActiveScope,
  selectActiveVariantCombo,
  selectEntityRows,
  selectNodeDisplayLabel,
  selectInspectorSections,
  selectScopedNotes,
} from '../app/selectors.ts';

export function RightPanel(props: {
  hideChat?: boolean;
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
} = {}) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const activeBranch = useDotwork(selectActiveBranch);
  const open = useDotwork((s) => s.workspace.rightPanelOpen);
  const width = useDotwork((s) => s.workspace.rightPanelWidth);
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const activeTab = useDotwork((s) => s.workspace.rightPanelTab);
  const designPopover = useDotwork((s) => s.workspace.designPopover);
  const sessionSources = useDotwork((s) => s.stage.sessionSources);
  const staging = useDotwork((s) => s.session.staging);
  const liveAgentSteps = useDotwork((s) => s.session.liveAgentSteps);
  const scope = useDotwork(selectActiveScope);
  const notes = useDotwork(selectScopedNotes);
  const inspectorSections = useDotwork(selectInspectorSections);
  const attachments = useDotwork((s) => s.notes.attachments);
  const turn = useDotwork((s) => s.designer.turn);
  const queuedMessages = useDotwork((s) => s.designer.queuedMessages);
  const collaborators = useDotwork((s) => s.session.collaborators);
  const readCursorsByThread = useDotwork((s) => s.session.readCursorsByThread);
  const doodleStrokes = useDotwork((s) => s.session.doodleStrokes);
  const doodleColor = useDotwork((s) => s.session.doodleColor);
  const doodlesDimmed = useDotwork((s) => s.session.doodlesDimmed);
  const activePcPath = useDotwork((s) => s.session.activePcPath);
  const activeSceneIndex = useDotwork((s) => s.stage.sceneIndex);
  const runtimeLayers = useDotwork((s) => s.stage.runtimeLayers);
  const selectedEntityId = useDotwork((s) => s.selection.entityId);
  const selectedEntityIds = useDotwork((s) => s.selection.entityIds);
  const isMultiSelect = selectedEntityIds.length > 1;
  const multiSelectedItems = useDotwork((s) => {
    const ids = s.selection.entityIds;
    if (ids.length <= 1) return [];
    return ids.map((id) => {
      const node = resolvePcNodeByRuntimeId(s.session.pcTree, id, s.stage.sceneIndex);
      const label = selectNodeDisplayLabel(s, id) ?? node?.label ?? id;
      const badge = node?.isFallbackPreview
        ? 'read-only'
        : node?.kind === 'slot' || node?.kind === 'insert'
          ? 'slot'
          : node?.isDocumentRoot
            ? 'root'
            : null;
      return { id, label, badge };
    });
  });
  const sessionCanUndo = useDotwork((s) => s.stage.sessionCanUndo);
  const authoringCanUndo = useDotwork((s) => s.stage.authoringCanUndo);
  const playtest = useDotwork((s) => s.stage.playtest);
  const rollMode = useDotwork((s) => s.stage.rollMode);
  const lastCueFlash = useDotwork((s) => s.stage.lastCueFlash);
  const morphAlpha = useDotwork((s) => s.stage.morphAlpha);
  const pcInspectedNode = useDotwork((s) => s.stage.pcInspectedNode);
  const pcInterface = useDotwork((s) => s.stage.pcInterface);
  const workspacePcDiagnostics = useDotwork((s) => s.stage.pcDiagnostics);
  const pcTree = useDotwork((s) => s.session.pcTree);
  const pcPages = useDotwork((s) => s.session.pcPages);
  const stageRects = useDotwork((s) => s.stage.rects);
  const activeDocVariants = useDotwork((s) => s.stage.activeDocVariants);
  const storePcProjectIndex = useDotwork((s) => s.session.pcProjectIndex);
  const entityRows = useDotwork(selectEntityRows);
  const activeCompScope = useDotwork(selectActiveComponentScope);
  const variantComboForEdit = useDotwork(selectActiveVariantCombo);
  const selectedDisplayLabel = useDotwork((s) => selectNodeDisplayLabel(s, s.selection.entityId));

  if (!project || !scope || previewMode) return null;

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

  const handleInspectorChange = (
    targetId: string | null,
    controlId: string,
    value: InspectorControlValue,
    coalesceKey?: string,
  ) =>
    send({
      type: 'ui/inspectorControlChanged',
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
      send,
    });
  };

  // When an instance (e.g. `TheBoat boat`) is selected, offer a 1-click jump to its Component Workshop
  const instanceComponent = (() => {
    if (!selectedPcNode || selectedPcNode.kind !== 'instance' || !selectedPcNode.componentRef) {
      return null;
    }
    const compName = selectedPcNode.componentRef;
    return {
      name: compName,
      onGoToComponent: () => {
        enterComponentWorkshop({
          componentName: compName,
          componentSourceId: selectedPcNode.componentSourceId,
          componentFile: selectedPcNode.sourceFile,
          returnEntityId: selectedEntityId,
          activePcPath: activeEntryFile,
          pcTree,
          pcInterface,
          entityRows,
          project,
          stageRects,
          send,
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

  const statesSection = (
    <StatesSection
      isEntityScope={isEntityScope && !selectedComponentInterface}
      scopeLabel={selectedComponentInterface?.name ?? null}
      instanceComponent={selectedComponentInterface ? null : instanceComponent}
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
      onTogglePopover={(popover) => send({ type: 'ui/designPopoverToggled', popover })}
      onSelectVariant={(variantIndex) => send({ type: 'ui/sceneTapped', sceneIndex: variantIndex })}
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
          send({
            type: 'ui/componentVariantToggled',
            name,
            ...(groupDecl?.states?.length ? { exclusiveGroupStates: groupDecl.states } : {}),
          });
          return;
        }
        if (variantId.startsWith('docVariant:')) {
          send({ type: 'ui/docVariantToggled', name: variantId.slice('docVariant:'.length) });
          return;
        }
        send({ type: 'ui/variantToggled', variantId, active, group });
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
            send({ type: 'ui/componentVariantsReset' });
            for (const name of compNames) {
              send({ type: 'ui/componentVariantToggled', name, stack: true });
            }
          }
          if (docNames.length > 0) {
            send({ type: 'ui/variantsReset' });
            for (const name of docNames) {
              send({ type: 'ui/docVariantToggled', name });
            }
          }
          return;
        }
        send({ type: 'ui/variantComboSelected', variantIds });
      }}
      onRemoveVariantCombo={(comboId) =>
        send({ type: 'ui/variantComboRemoved', comboId })
      }
      onResetVariants={() => {
        if (activeCompScope) {
          send({ type: 'ui/componentVariantsReset' });
        }
        send({ type: 'ui/variantsReset' });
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
            send({ type: 'ui/componentVariantToggled', name });
          }
          return;
        }
        send({ type: 'ui/variantSaved', label });
      }}
      onRenameVariant={
        selectedComponentInterface
          ? undefined
          : (variantId, label) => send({ type: 'ui/variantRenamed', variantId, label })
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
              send({ type: 'ui/componentVariantToggled', name: activeName, stack: true });
            }
          }
          return;
        }
        send({ type: 'ui/variantRemoved', variantId });
      }}
      onOpenVariantAsCanvas={(variantId) => send({ type: 'ui/variantOpenedAsCanvas', variantId })}
    />
  );

  const transitionSection =
    transitionSections.length > 0 ? (
      <TransitionSection
        title={transitionTitle}
        summary={transitionSummary}
        sections={transitionSections}
        onChange={handleInspectorChange}
      />
    ) : null;

  const dialsFooter =
    playtest && hasPlaybackSection ? (
      <TriggersPlaybackSection
        stateSections={stateSections}
        drivers={playbackDrivers}
        cues={playbackCues}
        crossingFlash={crossingFlash}
        flashedCueId={lastCueFlash?.cueId ?? null}
        onInspectorChange={handleInspectorChange}
        onDriverChange={(driver, value) =>
          send({ type: 'ui/driverChanged', driver, value })
        }
        onFireCue={(cueId) => send({ type: 'ui/cueFired', cueId })}
      />
    ) : undefined;

  const activePopoverNode =
    designPopover &&
    (designPopover === 'explore' || transitionSections.length > 0) ? (
      <DesignPopover
        kind={designPopover}
        playtest={playtest}
        rollMode={rollMode}
        morphAlpha={morphAlpha}
        transitionSections={transitionSections}
        transitionTitle={transitionTitle}
        onClose={() => send({ type: 'ui/designPopoverToggled', popover: null })}
        onChangeRollMode={(mode) => send({ type: 'ui/rollModeChanged', mode })}
        onRoll={() => send({ type: 'ui/paramsRolled', mode: rollMode })}
        onSweep={(count, explore) => send({ type: 'ui/candidateSwept', count, explore })}
        onPreviewCandidate={(candidateId) => send({ type: 'ui/candidatePreviewed', candidateId })}
        onApplyCandidate={(candidateId, subset) =>
          send({ type: 'ui/candidateApplied', candidateId, subset })
        }
        onPromoteCandidate={(candidateId, label) =>
          send({ type: 'ui/candidatePromoted', candidateId, label })
        }
        onMorphCandidates={(fromId, toId, t) =>
          send({ type: 'ui/candidateMorphed', fromId, toId, t })
        }
        onSaveCurrentVariant={(label) => send({ type: 'ui/variantSaved', label })}
        onInspectorChange={handleInspectorChange}
      />
    ) : null;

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

  const canonicalColorTarget = resolveCanonicalColorTokenTarget(
    pcInterface,
    pcPages,
    activeEntryFile,
  );
  const colorTokenTargetLabel = canonicalColorTarget?.displayFile ?? null;

  const activePcNode = pcInspectedNode;
  const activePcSourceId = pcInspectedNode?.sourceId ?? null;
  const pcIsReadOnly = Boolean(pcInspectedNode?.isReadOnly);
  const pcIsFallbackPreview = Boolean(pcInspectedNode?.isFallbackPreview);
  // Shadow children inside a component instance are `isReadOnly` to protect the defining component,
  // but caller-side `override <path>` style edits/resets remain writable via `ownerInstanceSourceId`.
  const canOverrideShadowChild = Boolean(
    activePcNode?.ownerInstanceSourceId && !pcIsFallbackPreview,
  );
  const pcStyleIsReadOnly = pcIsReadOnly && !canOverrideShadowChild;
  const pcSlotInfo = pcInspectedNode?.slotInfo ?? null;
  const pcTextValue =
    pcInspectedNode?.text !== undefined && pcInspectedNode?.text !== null
      ? formatPcValue(pcInspectedNode.text)
      : null;
  const pcWarnings = (pcInspectedNode?.warnings ?? []).map((w) => {
    if (w.kind === 'duplicateInsert') {
      return {
        kind: w.kind,
        message: `Duplicate insert "${w.slotName}" (renderer keeps the last insert).`,
      };
    }
    if (w.kind === 'shadowedDirectChildren') {
      return {
        kind: w.kind,
        message: 'Direct children are shadowed by an explicit `insert children` block.',
      };
    }
    return {
      kind: w.kind,
      message: `Unknown slot "${w.slotName}" is not declared on this component.`,
    };
  });

  const rawNodeDiagnostics = pcInspectedNode?.diagnostics ?? [];
  const pcDiagnostics: PcInspectorDiagnosticItem[] = rawNodeDiagnostics.map(
    (d) => ({
      severity:
        d.severity === 'error' ? 'error' : d.severity === 'info' ? 'info' : 'warning',
      code: d.code,
      message: d.message,
      hint: d.hint ?? null,
      line: d.line,
    }),
  );

  const annotatedDesignSections = attachDiagnosticsToSections(designSections, rawNodeDiagnostics);
  const annotatedPropertiesSections = attachDiagnosticsToSections(
    propertiesSections,
    rawNodeDiagnostics,
  );
  const inspectorDiagnostics = collectInspectorDiagnostics(
    workspacePcDiagnostics,
    activeEntryFile,
    rawNodeDiagnostics,
  );

  const handleJumpToDiagnostic = (item: InspectorDiagnosticEntry) => {
    const activeNorm = (activeEntryFile ?? '').trim().replace(/^\/+/, '').replace(/^pc\//, '');
    if (item.file && item.file !== activeNorm && props.onSelectPcPage) {
      props.onSelectPcPage(item.rawFile || item.file);
    }
    send({
      type: 'ui/rightTabSelected',
      tab: isPropDiagnosticCode(item.code) ? 'properties' : 'design',
    });
  };

  const diagnosticsBanner =
    inspectorDiagnostics.length > 0 ? (
      <InspectorDiagnosticsBar
        diagnostics={inspectorDiagnostics}
        onJumpToDiagnostic={handleJumpToDiagnostic}
      />
    ) : null;

  const pcStyles: PcInspectorStyleItem[] = activePcNode
    ? Object.entries(activePcNode.styles ?? {}).map(([property, val]) => {
        const cls = classifyPcOrigin(val);
        const displayValue = formatPcValue(val);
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
          diagnostic: matchStyleDiagnostic(property, displayValue, rawNodeDiagnostics),
        };
      })
    : [];

  const pcPseudoStyles: PcInspectorPseudoStyleGroup[] = activePcNode?.pseudoStyles
    ? Object.entries(activePcNode.pseudoStyles).map(([pseudo, decls]) => ({
        pseudo,
        styles: Object.entries(decls).map(([property, val]) => {
          const cls = classifyPcOrigin(val);
          const displayValue = formatPcValue(val);
          return {
            property,
            displayValue,
            originKind: cls.kind,
            originSummary: cls.summary,
            removable:
              !pcIsReadOnly &&
              (val.origin.kind === 'baseStyle' || val.origin.kind === 'variantStyle'),
            diagnostic: matchStyleDiagnostic(property, displayValue, rawNodeDiagnostics),
          };
        }),
      }))
    : [];

  const pcAttrs: PcInspectorAttrItem[] = activePcNode
    ? Object.entries(activePcNode.args ?? {}).map(([name, val]) => {
        const cls = classifyPcOrigin(val);
        const displayValue = formatPcValue(val);
        return {
          name,
          displayValue,
          originSummary: cls.summary,
          diagnostic: matchAttrDiagnostic(name, displayValue, rawNodeDiagnostics),
        };
      })
    : [];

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

  const pcTokenSuggestions = (pcInterface?.tokens ?? []).map((t) => t.name);

  const pcPanelSharedProps = {
    nodeId: activePcSourceId,
    nodeName: activePcNode?.name ?? '',
    nodeTag: activePcNode?.tag ?? null,
    activeVariantCombo: variantComboForEdit,
    frameBounds: isRootFrameSelection ? selectedFrameRect : null,
    styles: pcStyles,
    pseudoStyles: pcPseudoStyles,
    attributes: pcAttrs,
    usedBy: pcUsedBy,
    tokenSuggestions: pcTokenSuggestions,
    isReadOnly: pcStyleIsReadOnly,
    isFallbackPreview: pcIsFallbackPreview,
    slotInfo: pcSlotInfo,
    textValue: pcInspectedNode?.kind === 'text' && hasStructuredStyleSections ? null : pcTextValue,
    warnings: pcWarnings,
    // When the top banner already displays errors/warnings, keep only `info` items in the node card
    // so errors/warnings are never duplicated while node `info` diagnostics remain visible.
    diagnostics:
      inspectorDiagnostics.length > 0
        ? pcDiagnostics.filter((d) => d.severity === 'info')
        : pcDiagnostics,
    suppressDiagnosticsCard:
      inspectorDiagnostics.length > 0 && !pcDiagnostics.some((d) => d.severity === 'info'),
    styleSectionTitle: hasStructuredStyleSections ? 'All Declarations' : 'Style',
    defaultStyleCollapsed: hasStructuredStyleSections,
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
    onSetPseudoStyleDecl: props.onPcLayerMutate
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
    onRemovePseudoStyleDecl: props.onPcLayerMutate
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
  };

  const pcDesignNode =
    activePcNode ? <PcPropertiesPanel mode="design" {...pcPanelSharedProps} /> : null;
  const pcPropertiesNode =
    activePcNode || pcUsedBy.length > 0 ? (
      <PcPropertiesPanel mode="properties" {...pcPanelSharedProps} />
    ) : null;

  const combinedPropertiesFooter =
    pcPropertiesNode || dialsFooter ? (
      <>
        {pcPropertiesNode}
        {dialsFooter}
      </>
    ) : undefined;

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
            <ThreadView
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
                send({
                  type: 'ui/messageSubmitted',
                  projectId: project.id,
                  text,
                  isRule: false,
                  entityId: targetEntityId,
                  pinId: pin.id,
                  attachments: [],
                })
              }
              onTypingChange={(typing) =>
                send({ type: 'ui/typingChanged', threadId: pin.id, typing })
              }
              onToggleResolve={() =>
                send({
                  type: 'ui/pinResolved',
                  threadId: pin.id,
                  resolved: !pin.resolved,
                })
              }
              onCancelActive={() => {
                send({ type: 'ui/turnCancelled' });
                send({ type: 'ui/pinCancelRequested', threadId: pin.id });
              }}
              onRevertTx={(txId, txGroupId) =>
                send({ type: 'ui/pinRevertRequested', txId, txGroupId })
              }
              onAnswerPrompt={(entryId, promptId, answer) =>
                send({
                  type: 'ui/promptAnswered',
                  entryId,
                  promptId,
                  selectedIds: answer.selectedIds,
                  value: answer.value,
                  note: answer.note,
                })
              }
              onSelectGallery={(entryId, galleryId, itemId) =>
                send({ type: 'ui/galleryItemSelected', entryId, galleryId, itemId })
              }
              onReact={(entryId, emoji) =>
                send({ type: 'ui/entryReacted', entryId, emoji })
              }
              seenBy={Object.keys(readCursorsByThread[pin.id] ?? {})
                .map(
                  (pid) =>
                    collaborators.find((c) => c.id === pid || c.principalId === pid)?.name ?? null,
                )
                .filter((n): n is string => Boolean(n))}
              onUploadFile={(file) =>
                send({ type: 'ui/threadFileUploadRequested', threadId: pin.id, file })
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

  const batchSummary = isMultiSelect
    ? resolveEditableBatchPcTargets(pcTree, selectedEntityIds, activeSceneIndex)
    : { targets: [], skippedCount: 0 };
  const nonPcDeletableIds =
    isMultiSelect && !pcTree
      ? selectedEntityIds.filter((id) => entityRows.some((e) => e.id === id))
      : [];
  const batchDeleteCount = batchSummary.targets.length || nonPcDeletableIds.length;
  const multiSelectionCard = isMultiSelect ? (
    <div
      data-testid="multi-selection-panel"
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 12,
        padding: '12px 14px',
      }}
    >
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 8,
        }}
      >
        <span
          style={{
            fontSize: 12,
            fontWeight: 600,
            color: 'var(--dw-ink, #f4f5f7)',
          }}
        >
          {selectedEntityIds.length} items selected
        </span>
        <button
          type="button"
          onClick={() => send({ type: 'ui/entitySelected', entityId: null })}
          style={{
            padding: '3px 8px',
            borderRadius: 6,
            border: '1px solid var(--dw-line, rgba(255,255,255,0.12))',
            background: 'transparent',
            color: 'var(--dw-ink-muted, #9aa0ae)',
            fontSize: 11,
            cursor: 'pointer',
          }}
        >
          Clear
        </button>
      </div>

      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
        {multiSelectedItems.map((item) => (
          <div
            key={item.id}
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 5,
              padding: '3px 7px',
              borderRadius: 999,
              background: 'var(--dw-surface-2, rgba(255,255,255,0.06))',
              border: '1px solid var(--dw-line, rgba(255,255,255,0.12))',
              fontSize: 11,
              color: 'var(--dw-ink, #f4f5f7)',
              maxWidth: '100%',
            }}
          >
            <button
              type="button"
              title={`Solo select ${item.label}`}
              onClick={() => send({ type: 'ui/entitySelected', entityId: item.id })}
              style={{
                background: 'none',
                border: 'none',
                padding: 0,
                color: 'inherit',
                font: 'inherit',
                cursor: 'pointer',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
            >
              {item.label}
            </button>
            {item.badge ? (
              <span
                style={{
                  fontSize: 9,
                  textTransform: 'uppercase',
                  letterSpacing: '0.04em',
                  color: 'var(--dw-ink-muted, #9aa0ae)',
                  opacity: 0.85,
                }}
              >
                {item.badge}
              </span>
            ) : null}
            <button
              type="button"
              aria-label={`Remove ${item.label} from selection`}
              onClick={() => send({ type: 'ui/entitySelectionRemoved', entityId: item.id })}
              style={{
                background: 'none',
                border: 'none',
                padding: '0 2px',
                color: 'var(--dw-ink-muted, #9aa0ae)',
                fontSize: 12,
                lineHeight: 1,
                cursor: 'pointer',
              }}
            >
              ×
            </button>
          </div>
        ))}
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
        {!props.hideChat ? (
          <button
            type="button"
            data-testid="multi-select-ask-ai"
            onClick={() => send({ type: 'ui/rightTabSelected', tab: 'chat' })}
            style={{
              width: '100%',
              padding: '7px 10px',
              borderRadius: 8,
              border: '1px solid rgba(96, 149, 255, 0.45)',
              background: 'rgba(96, 149, 255, 0.14)',
              color: 'var(--dw-ink, #f4f5f7)',
              fontSize: 12,
              fontWeight: 600,
              cursor: 'pointer',
            }}
          >
            Ask AI about these {selectedEntityIds.length}
          </button>
        ) : null}

        <div style={{ display: 'flex', gap: 6 }}>
          {batchSummary.targets.length > 0 && props.onPcLayerMutate ? (
            <button
              type="button"
              data-testid="multi-select-duplicate"
              onClick={() => {
                props.onPcLayerMutate!(
                  batchSummary.targets.map((t) => ({ op: 'duplicateNode', nodeId: t.sourceId })),
                  `Duplicate ${batchSummary.targets.length} items`,
                );
              }}
              style={{
                flex: 1,
                padding: '6px 8px',
                borderRadius: 7,
                border: '1px solid var(--dw-line, rgba(255,255,255,0.12))',
                background: 'var(--dw-surface-2, rgba(255,255,255,0.06))',
                color: 'var(--dw-ink, #f4f5f7)',
                fontSize: 11,
                fontWeight: 500,
                cursor: 'pointer',
              }}
            >
              Duplicate ({batchSummary.targets.length})
            </button>
          ) : null}
          {batchDeleteCount > 0 ? (
            <button
              type="button"
              data-testid="multi-select-delete"
              onClick={() => {
                if (batchSummary.targets.length > 0 && props.onPcLayerMutate) {
                  props.onPcLayerMutate(
                    batchSummary.targets.map((t) => ({ op: 'deleteNode', nodeId: t.sourceId })),
                    `Delete ${batchSummary.targets.length} items`,
                  );
                  send({ type: 'ui/entitySelected', entityId: null });
                } else {
                  for (const id of nonPcDeletableIds) {
                    send({ type: 'ui/entityDeleted', entityId: id });
                  }
                }
              }}
              style={{
                flex: 1,
                padding: '6px 8px',
                borderRadius: 7,
                border: '1px solid rgba(248, 113, 113, 0.35)',
                background: 'rgba(248, 113, 113, 0.1)',
                color: '#f87171',
                fontSize: 11,
                fontWeight: 500,
                cursor: 'pointer',
              }}
            >
              Delete ({batchDeleteCount})
            </button>
          ) : null}
        </div>

        {batchSummary.skippedCount > 0 ? (
          <div
            style={{
              fontSize: 11,
              color: 'var(--dw-ink-muted, #9aa0ae)',
              lineHeight: 1.4,
            }}
          >
            {batchSummary.skippedCount} read-only/slot item(s) excluded from batch edits. Click any
            chip to inspect individually.
          </div>
        ) : (
          <div
            style={{
              fontSize: 11,
              color: 'var(--dw-ink-muted, #9aa0ae)',
              lineHeight: 1.4,
            }}
          >
            Shift-click canvas or layers to add/remove. Click a chip to solo-inspect.
          </div>
        )}
      </div>
    </div>
  ) : null;

  return (
    <RightDesignerPanel
      open={open}
      width={width}
      onResize={(nextWidth) => send({ type: 'ui/panelResized', side: 'right', width: nextWidth })}
      activeTab={props.hideChat && activeTab === 'chat' ? 'design' : activeTab}
      hideChat={props.hideChat}
      scopeTitle={isMultiSelect ? `${selectedEntityIds.length} items selected` : scopeTitle}
      canStepBack={isMultiSelect || scope.kind !== 'project'}
      messages={syncedNotes}
      pinnedThreadView={pinnedThreadView}
      typingLabels={activeThreadTypingLabels}
      seenBy={activeThreadSeenBy}
      onUploadFile={(file) =>
        send({ type: 'ui/threadFileUploadRequested', threadId: pinId ?? 'main', file })
      }
      onComposerTyping={(typing) =>
        send({ type: 'ui/typingChanged', threadId: pinId ?? 'main', typing })
      }
      doodleStrokeCount={filterDoodleStrokesForDoc(doodleStrokes, activePcPath).length}
      doodleColor={doodleColor}
      doodlesDimmed={doodlesDimmed}
      selectedLayerLabel={
        isMultiSelect
          ? `${selectedEntityIds.length} items selected`
          : scope.kind === 'selectedEntity' || scope.kind === 'focusedEntity'
            ? scopeTitle
            : selectedDisplayLabel
      }
      onClearSelectedLayer={() => send({ type: 'ui/nodeRefSelected', ref: null })}
      onClearDoodles={() => send({ type: 'ui/doodleClearRequested' })}
      onToggleDoodlesDimmed={() => send({ type: 'ui/doodlesDimmedToggled' })}
      canUndoEdit={sessionCanUndo || authoringCanUndo || activeBranch.cursor > 0}
      onUndoEdit={() => send({ type: 'ui/historyUndone' })}
      resolveBlobUrl={props.resolveBlobUrl}
      onAnswerPrompt={(entryId, promptId, answer) =>
        send({
          type: 'ui/promptAnswered',
          entryId,
          promptId,
          selectedIds: answer.selectedIds,
          value: answer.value,
          note: answer.note,
        })
      }
      onSelectGallery={(entryId, galleryId, itemId) =>
        send({ type: 'ui/galleryItemSelected', entryId, galleryId, itemId })
      }
      onReact={(entryId, emoji) =>
        send({ type: 'ui/entryReacted', entryId, emoji })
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
        send({
          type: 'ui/messageQueued',
          projectId: project.id,
          entityId: targetEntityId,
          pinId,
          text,
          attachments,
        })
      }
      onRemoveQueuedMessage={(queueId) => send({ type: 'ui/queuedMessageRemoved', queueId })}
      onSteerQueuedMessage={(queueId) => {
        const item = queuedMessages.find((m) => m.id === queueId);
        if (!item) return;
        send({
          type: 'ui/queuedMessageSteered',
          queueId,
          projectId: item.projectId,
          entityId: item.entityId,
          pinId: item.pinId,
          text: item.text,
          attachments: item.attachments,
        });
      }}
      onCancelTurn={() => send({ type: 'ui/turnCancelled' })}
      inspectorSections={isMultiSelect ? [] : annotatedDesignSections}
      propertiesSections={isMultiSelect ? [] : annotatedPropertiesSections}
      diagnosticsBanner={diagnosticsBanner}
      statesSection={isMultiSelect ? undefined : statesSection}
      transitionSection={isMultiSelect ? undefined : transitionSection}
      designPopover={isMultiSelect ? null : activePopoverNode}
      dialsFooter={isMultiSelect ? multiSelectionCard : (pcDesignNode ?? undefined)}
      propertiesFooter={isMultiSelect ? undefined : combinedPropertiesFooter}
      onSaveColorToken={props.onSaveColorToken}
      colorTokenTargetLabel={colorTokenTargetLabel}
      onSelectTab={(tab) => send({ type: 'ui/rightTabSelected', tab })}
      onInspectorChange={handleInspectorChange}
      onInspectorReset={(targetId, controlId) =>
        send({ type: 'ui/inspectorControlReset', targetId, controlId })
      }
      onInspectorLockToggle={(targetId, controlId, locked) =>
        send({
          type: 'ui/inspectorLockToggled',
          targetId,
          controlId,
          locked,
        })
      }
      onToggleOpen={() => send({ type: 'ui/panelToggled', side: 'right' })}
      onControlDragStateChange={props.onControlDragStateChange}
      onStepBack={() => send({ type: 'ui/scopeBackPressed' })}
      pinResolveAction={
        scope.kind === 'pin'
          ? {
              resolved: Boolean(scope.pin.resolved),
              claimedBy: scope.pin.activeClaim?.holder ?? null,
              onToggle: () =>
                send({
                  type: 'ui/pinResolved',
                  threadId: scope.pin.id,
                  resolved: !scope.pin.resolved,
                }),
            }
          : null
      }
      onSendMessage={(text) =>
        send({
          type: 'ui/messageSubmitted',
          projectId: project.id,
          text,
          isRule: false,
          entityId: targetEntityId,
          pinId,
          attachments,
        })
      }
      onSendQuickReply={(text) =>
        send({
          type: 'ui/messageSubmitted',
          projectId: project.id,
          text,
          isRule: false,
          entityId: null,
          pinId: null,
          attachments,
        })
      }
      onResynthesizeFromSources={(text) =>
        send({
          type: 'ui/messageSubmitted',
          projectId: project.id,
          text,
          isRule: false,
          entityId: null,
          pinId: null,
          attachments,
        })
      }
      onAddAttachment={(file) =>
        send({ type: 'ui/attachmentAdded', name: file.name, url: file.url, kind: file.kind })
      }
      onRemoveAttachment={(attachmentId) => send({ type: 'ui/attachmentRemoved', attachmentId })}
      onPickChoice={(noteId, replyId, choiceId) => {
        const note = notes.find((n) => n.id === noteId);
        const reply = note?.replies.find((r) => r.id === replyId);
        const choice = reply?.choices?.find((c) => c.id === choiceId);
        send({
          type: 'ui/variationPicked',
          noteId,
          replyId,
          choiceId,
          choiceLabel: choice?.label,
          choiceUrl: choice?.url,
        });
      }}
      onFlagRefinement={(text) =>
        send({
          type: 'ui/refinementFlagged',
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
