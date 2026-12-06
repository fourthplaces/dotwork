import {
  DesignPopover,
  InspectorView,
  RightDesignerPanel,
  StatesSection,
  TransitionSection,
  type EntityStatesScope,
  type LiveChatOptionsProps,
} from '@dotwork/ui';
import { summarizeVariationChanges } from '../session/agentUi.ts';
import { MOTION_FEEL_PRESETS, type MotionFeelPreset } from '../session/motionChoreography.ts';
import { useDotwork, useSend } from '../app/hooks.ts';
import {
  selectActiveBranch,
  selectActiveProject,
  selectActiveScope,
  selectInspectorSections,
  selectScopedNotes,
} from '../app/selectors.ts';

export function RightPanel(props: {
  onControlDragStateChange?: (controlId: string, dragging: boolean) => void;
  onPreviewVariation?: (variationId: string | null) => void;
  onKeepVariation?: (variationId: string, label: string) => void;
  onDismissVariations?: () => void;
  onApplyMotionPreset?: (preset: MotionFeelPreset) => void;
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
    value: number | string | boolean,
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

  // Filter lifted primary controls out of generic dials; sections with `role: 'scenes'` live in Left Sidebar
  const dialsSections = inspectorSections
    .filter((s) => !s.role || s.role === 'inputs' || s.role === 'dials')
    .map((sec) => {
      if (!liftedControlId) return sec;
      const remaining = sec.controls.filter((c) => c.id !== liftedControlId);
      return remaining.length === sec.controls.length ? sec : { ...sec, controls: remaining };
    })
    .filter((sec) => sec.controls.length > 0);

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

  return (
    <RightDesignerPanel
      open={open}
      activeTab={activeTab}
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
      dialsFooter={dialsFooter}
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
