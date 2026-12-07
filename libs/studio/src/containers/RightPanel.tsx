import {
  DesignPopover,
  InspectorView,
  PcPropertiesPanel,
  RightDesignerPanel,
  StatesSection,
  TransitionSection,
  type EntityStatesScope,
  type LiveChatOptionsProps,
  type PcInspectorAttrItem,
  type PcInspectorDiagnosticItem,
  type PcInspectorPseudoStyleGroup,
  type PcInspectorStyleItem,
  type PcInspectorUsedByItem,
} from '@dotwork/ui';
import type { InspectorControlValue } from '@dotwork/stage-protocol';
import { summarizeVariationChanges } from '../session/agentUi.ts';
import { MOTION_FEEL_PRESETS, type MotionFeelPreset } from '../session/motionChoreography.ts';
import type { PcEvaluatedValue, PcExpr, PcMutationOp, PcProjectIndex } from '../session/types.ts';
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
  if (val.tokenRef) {
    return { kind: 'token', summary: `Token ${val.tokenRef}` };
  }
  const o = val.origin;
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
    case 'override':
      return { kind: 'overridden', summary: `Override at ${o.path.join('.')}` };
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
  selectActiveBranch,
  selectActiveProject,
  selectActiveScope,
  selectInspectorSections,
  selectScopedNotes,
} from '../app/selectors.ts';

export function RightPanel(props: {
  hideChat?: boolean;
  onControlDragStateChange?: (controlId: string, dragging: boolean) => void;
  onPreviewVariation?: (variationId: string | null) => void;
  onKeepVariation?: (variationId: string, label: string) => void;
  onDismissVariations?: () => void;
  onApplyMotionPreset?: (preset: MotionFeelPreset) => void;
  onPcLayerMutate?: (op: PcMutationOp | PcMutationOp[], label?: string) => void;
  onOverridePcSlot?: (instanceId: string, slotName: string) => void;
  pcProjectIndex?: PcProjectIndex | null;
  activePcPagePath?: string | null;
  onSelectPcPage?: (path: string, focusComponent?: string, focusNodeId?: string) => void;
  onSendFeedback?: (
    message: string,
    options?: { category?: string; fileGithubIssue?: boolean; contextText?: string },
  ) => Promise<{ id: string; githubIssueUrl?: string | null } | void> | void;
} = {}) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const activeBranch = useDotwork(selectActiveBranch);
  const open = useDotwork((s) => s.workspace.rightPanelOpen);
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const activeTab = useDotwork((s) => s.workspace.rightPanelTab);
  const designPopover = useDotwork((s) => s.workspace.designPopover);
  const sessionSources = useDotwork((s) => s.stage.sessionSources);
  const staging = useDotwork((s) => s.session.staging);
  const liveAgentSteps = useDotwork((s) => s.session.liveAgentSteps);
  const gesturePath = useDotwork((s) => s.session.gesturePath);
  const scope = useDotwork(selectActiveScope);
  const notes = useDotwork(selectScopedNotes);
  const inspectorSections = useDotwork(selectInspectorSections);
  const attachments = useDotwork((s) => s.notes.attachments);
  const turn = useDotwork((s) => s.designer.turn);
  const queuedMessages = useDotwork((s) => s.designer.queuedMessages);
  const collaborators = useDotwork((s) => s.session.collaborators);
  const playtest = useDotwork((s) => s.stage.playtest);
  const rollMode = useDotwork((s) => s.stage.rollMode);
  const lastCueFlash = useDotwork((s) => s.stage.lastCueFlash);
  const morphAlpha = useDotwork((s) => s.stage.morphAlpha);
  const coreMLAvailable = useDotwork((s) => s.stage.coreMLAvailable);
  const cutoutBusy = useDotwork((s) => s.stage.cutoutBusy);
  const pcInspectedNode = useDotwork((s) => s.stage.pcInspectedNode);
  const pcInterface = useDotwork((s) => s.stage.pcInterface);
  const pcTree = useDotwork((s) => s.session.pcTree);
  const stageRects = useDotwork((s) => s.stage.rects);
  const activeDocVariants = useDotwork((s) => s.stage.activeDocVariants);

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
        : scope.project.title;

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
  const dialsSections = inspectorSections
    .filter((s) => !s.role || s.role === 'inputs' || s.role === 'dials')
    .map((sec) => {
      if (!liftedControlId) return sec;
      const remaining = sec.controls.filter((c) => c.id !== liftedControlId);
      return remaining.length === sec.controls.length ? sec : { ...sec, controls: remaining };
    })
    .filter((sec) => sec.controls.length > 0 || Boolean(sec.optional));
  const hasStructuredStyleSections = dialsSections.some((s) => Boolean(s.replacesRawStyles));

  const transitionSections = inspectorSections.filter((s) => s.role === 'transition');
  const stateSections = inspectorSections.filter((s) => s.role === 'state');
  const transitionSummary =
    transitionSections.length === 0
      ? null
      : (transitionSections[0]?.summary ?? 'Edit');
  const transitionTitle =
    isEntityScope ? `Transition · ${scope.entity.name}` : 'Transition';

  const crossingFlash = lastCueFlash?.source === 'crossing';
  const hasPlaybackSection =
    stateSections.length > 0 ||
    (playtest?.drivers?.length ?? 0) > 0 ||
    (playtest?.cues?.length ?? 0) > 0 ||
    Boolean(playtest);

  const statesSection = (
    <StatesSection
      isEntityScope={isEntityScope}
      entityStates={entityStates}
      variants={playtest?.variants ?? []}
      variantCombos={playtest?.variantCombos ?? []}
      supportsExplore={Boolean(playtest && (playtest.supportsRoll || playtest.supportsSweep))}
      supportsSave={Boolean(playtest?.supportsSaveVariant)}
      supportsMultiSurface={Boolean(playtest?.supportsMultiSurface)}
      activePopover={designPopover}
      onTogglePopover={(popover) => send({ type: 'ui/designPopoverToggled', popover })}
      onSelectVariant={(variantIndex) => send({ type: 'ui/sceneTapped', sceneIndex: variantIndex })}
      onToggleVariant={(variantId, active, group) =>
        send({ type: 'ui/variantToggled', variantId, active, group })
      }
      onSelectVariantCombo={(variantIds) =>
        send({ type: 'ui/variantComboSelected', variantIds })
      }
      onRemoveVariantCombo={(comboId) =>
        send({ type: 'ui/variantComboRemoved', comboId })
      }
      onResetVariants={() => send({ type: 'ui/variantsReset' })}
      onSaveCurrentVariant={(label) => send({ type: 'ui/variantSaved', label })}
      onRenameVariant={(variantId, label) => send({ type: 'ui/variantRenamed', variantId, label })}
      onRemoveVariant={(variantId) => send({ type: 'ui/variantRemoved', variantId })}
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

  const dialsFooter = playtest ? (
    <>
      {hasPlaybackSection ? (
        <section className="dw-insp-section" data-testid="design-triggers-section">
          <div className="dw-insp-section-title">Triggers &amp; Playback</div>
          {stateSections.length > 0 ? (
            <InspectorView
              sections={stateSections}
              onChange={handleInspectorChange}
            />
          ) : null}
          <div className="dw-insp-controls">
            {(playtest.drivers ?? []).map((driver) => {
              const pct = Math.round(Math.max(0, Math.min(1, driver.value)) * 100);
              return (
                <div key={driver.id} className="dw-insp-row dw-insp-row--stack">
                  <div className="dw-insp-label-row">
                    <span className="dw-insp-label-wrap">
                      <span className="dw-insp-label">{driver.label}</span>
                      {crossingFlash ? (
                        <span className="dw-playtest-cross-dot" title="Driver threshold crossed" />
                      ) : null}
                    </span>
                    <span className="dw-insp-val">{pct}%</span>
                  </div>
                  <input
                    type="range"
                    className="dw-insp-slider"
                    min={0}
                    max={1}
                    step={0.01}
                    value={driver.value}
                    aria-label={driver.label}
                    data-testid={`design-driver-${driver.id}`}
                    onChange={(e) =>
                      send({
                        type: 'ui/driverChanged',
                        driver: driver.id,
                        value: Number(e.target.value),
                      })
                    }
                  />
                </div>
              );
            })}

            {(playtest.cues ?? []).length > 0 ? (
              <div className="dw-wb-btn-row">
                {playtest.cues.map((cue) => {
                  const flashed = lastCueFlash?.cueId === cue.id;
                  return (
                    <button
                      key={cue.id}
                      type="button"
                      className={`dw-wb-btn${flashed ? ' dw-wb-btn--active' : ''}`}
                      data-testid={`design-cue-${cue.id}`}
                      onClick={() => send({ type: 'ui/cueFired', cueId: cue.id })}
                    >
                      {cue.label}
                    </button>
                  );
                })}
              </div>
            ) : null}

            <div className="dw-insp-row dw-insp-row--inline">
              <span className="dw-insp-label">Calm Mode</span>
              <button
                type="button"
                role="switch"
                aria-checked={playtest.calm}
                data-testid="design-calm"
                className={`dw-insp-switch${playtest.calm ? ' dw-insp-switch--on' : ''}`}
                onClick={() => send({ type: 'ui/calmToggled', calm: !playtest.calm })}
              >
                <span className="dw-insp-switch-thumb" />
              </button>
            </div>
          </div>
        </section>
      ) : null}

      {props.onApplyMotionPreset ? (
        <section className="dw-insp-section" data-testid="design-motion-presets">
          <div className="dw-insp-section-title">Motion Feel Presets</div>
          <div className="dw-motion-preset-grid">
            {MOTION_FEEL_PRESETS.map((preset) => (
              <button
                key={preset.id}
                type="button"
                className="dw-motion-preset-btn"
                title={preset.description}
                data-testid={`motion-preset-${preset.id}`}
                onClick={() => props.onApplyMotionPreset?.(preset)}
              >
                {preset.label}
              </button>
            ))}
          </div>
        </section>
      ) : null}

      <section className="dw-insp-section dw-dials-footer" data-testid="dials-export-footer">
        <div className="dw-insp-section-title">Output</div>
        <div className="dw-wb-btn-row">
          {playtest.supportsCutout && coreMLAvailable ? (
            <button
              type="button"
              className={`dw-wb-btn${cutoutBusy ? ' dw-wb-btn--active' : ''}`}
              disabled={cutoutBusy}
              data-testid="design-cutout"
              title="Run native Core ML foreground subject cutout"
              onClick={() => send({ type: 'ui/cutoutRequested' })}
            >
              {cutoutBusy ? 'Cutout…' : 'Cutout'}
            </button>
          ) : null}
          <button
            type="button"
            className="dw-wb-btn"
            data-testid="design-export-png"
            onClick={() => send({ type: 'ui/stillExportRequested' })}
          >
            PNG
          </button>
          {playtest.supportsExportBundle ? (
            <button
              type="button"
              className="dw-wb-btn"
              data-testid="design-export-bundle"
              onClick={() => send({ type: 'ui/bundleExportRequested' })}
            >
              .rlbundle
            </button>
          ) : null}
          {playtest.supportsExportBundle ? (
            <button
              type="button"
              className="dw-wb-btn"
              data-testid="design-open-embed"
              onClick={() => send({ type: 'ui/embedRequested' })}
            >
              Embed
            </button>
          ) : null}
        </div>
      </section>
    </>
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

  const activeEntryFile = props.activePcPagePath ?? pcTree?.entry ?? pcInterface?.entry ?? null;
  const activeStyleVariantCombo = (playtest?.variants ?? [])
    .filter((v) => v.active && v.kind === 'flag')
    .map((v) => v.id);
  const variantComboForEdit =
    activeStyleVariantCombo.length > 0 ? activeStyleVariantCombo : activeDocVariants;

  const activePcNode = pcInspectedNode;
  const activePcSourceId = pcInspectedNode?.sourceId ?? null;
  const pcIsReadOnly = Boolean(pcInspectedNode?.isReadOnly);
  const pcIsFallbackPreview = Boolean(pcInspectedNode?.isFallbackPreview);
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

  const pcDiagnostics: PcInspectorDiagnosticItem[] = (pcInspectedNode?.diagnostics ?? []).map(
    (d) => ({
      severity:
        d.severity === 'error' ? 'error' : d.severity === 'info' ? 'info' : 'warning',
      code: d.code,
      message: d.message,
      hint: d.hint ?? null,
      line: d.line,
    }),
  );

  const pcStyles: PcInspectorStyleItem[] = activePcNode
    ? Object.entries(activePcNode.styles ?? {}).map(([property, val]) => {
        const cls = classifyPcOrigin(val);
        return {
          property,
          displayValue: formatPcValue(val),
          originKind: cls.kind,
          originSummary: cls.summary,
          removable:
            !pcIsReadOnly &&
            (val.origin.kind === 'baseStyle' || val.origin.kind === 'variantStyle'),
        };
      })
    : [];

  const pcPseudoStyles: PcInspectorPseudoStyleGroup[] = activePcNode?.pseudoStyles
    ? Object.entries(activePcNode.pseudoStyles).map(([pseudo, decls]) => ({
        pseudo,
        styles: Object.entries(decls).map(([property, val]) => {
          const cls = classifyPcOrigin(val);
          return {
            property,
            displayValue: formatPcValue(val),
            originKind: cls.kind,
            originSummary: cls.summary,
            removable:
              !pcIsReadOnly &&
              (val.origin.kind === 'baseStyle' || val.origin.kind === 'variantStyle'),
          };
        }),
      }))
    : [];

  const pcAttrs: PcInspectorAttrItem[] = activePcNode
    ? Object.entries(activePcNode.args ?? {}).map(([name, val]) => {
        const cls = classifyPcOrigin(val);
        return {
          name,
          displayValue: formatPcValue(val),
          originSummary: cls.summary,
        };
      })
    : [];

  const selectedFrameRect =
    targetEntityId && stageRects[targetEntityId] ? stageRects[targetEntityId] : null;
  const isRootFrameSelection = Boolean(targetEntityId && /^frame:\d+$/.test(targetEntityId));

  const storePcProjectIndex = useDotwork((s) => s.session.pcProjectIndex);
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

  const pcPropertiesNode =
    (activePcNode || pcUsedBy.length > 0) ? (
      <PcPropertiesPanel
        nodeId={activePcSourceId}
        nodeName={activePcNode?.name ?? ''}
        nodeTag={activePcNode?.tag ?? null}
        activeVariantCombo={variantComboForEdit}
        frameBounds={isRootFrameSelection ? selectedFrameRect : null}
        styles={pcStyles}
        pseudoStyles={pcPseudoStyles}
        attributes={pcAttrs}
        usedBy={pcUsedBy}
        tokenSuggestions={pcTokenSuggestions}
        isReadOnly={pcIsReadOnly}
        isFallbackPreview={pcIsFallbackPreview}
        slotInfo={pcSlotInfo}
        textValue={pcTextValue}
        warnings={pcWarnings}
        diagnostics={pcDiagnostics}
        styleSectionTitle={hasStructuredStyleSections ? 'All Declarations' : 'Style'}
        defaultStyleCollapsed={hasStructuredStyleSections}
        onOverrideSlot={props.onOverridePcSlot}
        onResetSlot={
          props.onPcLayerMutate
            ? (insertId, slotName) =>
                props.onPcLayerMutate!({ op: 'deleteNode', nodeId: insertId }, `Reset ${slotName} slot`)
            : undefined
        }
        onSetTextValue={
          props.onPcLayerMutate && pcInspectedNode?.kind === 'text'
            ? (textId, nextText) =>
                props.onPcLayerMutate!(
                  { op: 'setTextValue', textId, value: { kind: 'str', value: nextText } },
                  'Edit text',
                )
            : undefined
        }
        onRenameNode={
          props.onPcLayerMutate
            ? (nodeId, nextName) =>
                props.onPcLayerMutate!({ op: 'renameNode', nodeId, name: nextName }, `Rename to ${nextName}`)
            : undefined
        }
        onSetFrameBounds={
          props.onPcLayerMutate
            ? (nodeId, bounds) =>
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
            : undefined
        }
        onSetStyleDecl={
          props.onPcLayerMutate
            ? (elementId, property, rawValue) =>
                props.onPcLayerMutate!(
                  {
                    op: 'setElementStyleDecl',
                    elementId,
                    ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                    property,
                    value: parseRawToPcExpr(rawValue),
                  },
                  `Set ${property}`,
                )
            : undefined
        }
        onRemoveStyleDecl={
          props.onPcLayerMutate
            ? (elementId, property) =>
                props.onPcLayerMutate!(
                  {
                    op: 'removeElementStyleDecl',
                    elementId,
                    ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                    property,
                  },
                  `Remove ${property}`,
                )
            : undefined
        }
        onSetPseudoStyleDecl={
          props.onPcLayerMutate
            ? (elementId, pseudo, property, rawValue) =>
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
            : undefined
        }
        onRemovePseudoStyleDecl={
          props.onPcLayerMutate
            ? (elementId, pseudo, property) =>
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
            : undefined
        }
        onSetAttr={
          props.onPcLayerMutate
            ? (elementId, arg, rawValue) =>
                props.onPcLayerMutate!(
                  {
                    op: 'setElementArg',
                    elementId,
                    arg,
                    value: parseRawToPcExpr(rawValue),
                  },
                  `Set ${arg}`,
                )
            : undefined
        }
        onRemoveAttr={
          props.onPcLayerMutate
            ? (elementId, arg) =>
                props.onPcLayerMutate!(
                  { op: 'removeElementArg', elementId, arg },
                  `Remove ${arg}`,
                )
            : undefined
        }
        onJumpToUsage={
          props.onSelectPcPage
            ? (file, comp, nodeId) =>
                props.onSelectPcPage!(file, comp ?? undefined, nodeId ?? undefined)
            : undefined
        }
      />
    ) : null;

  const combinedDialsFooter =
    pcPropertiesNode || dialsFooter ? (
      <>
        {pcPropertiesNode}
        {dialsFooter}
      </>
    ) : undefined;

  return (
    <RightDesignerPanel
      open={open}
      activeTab={props.hideChat ? 'design' : activeTab}
      hideChat={props.hideChat}
      scopeTitle={scopeTitle}
      canStepBack={scope.kind !== 'project'}
      messages={syncedNotes}
      pendingAttachments={attachments}
      projectSources={sessionSources}
      liveOptions={liveOptions}
      liveAgentSteps={liveAgentSteps}
      activeGesturePathCount={gesturePath.length}
      onClearGesturePath={() => send({ type: 'ui/gesturePathCleared' })}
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
      inspectorSections={dialsSections}
      statesSection={statesSection}
      transitionSection={transitionSection}
      designPopover={activePopoverNode}
      dialsFooter={combinedDialsFooter}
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
