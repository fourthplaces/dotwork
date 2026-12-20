// Pure Studio state -> Chat-tab RightPanelSnapshot projection.

import type {
  LiveChatOptionsProps,
  ThreadViewActivePeer,
  ThreadViewEntry,
} from '@dotwork/ui/metal';
import {
  selectActiveBranch,
  selectActiveProject,
  selectActiveScope,
  selectCanUndo,
  selectScopedNotes,
} from '../app/selectors.ts';
import { summarizeVariationChanges } from '../session/agentUi.ts';
import { filterDoodleStrokesForDoc } from '../session/types.ts';
import {
  EMPTY_INSPECTOR_SECTIONS,
  NOOP_INSPECTOR_CHANGE,
  type RightPanelPinnedThreadConfig,
  type RightPanelSnapshot,
} from './rightPanelTypes.ts';
import type { StudioMountEnv } from './studioBindingsTypes.ts';

export interface RightPanelChatHeaderArgs {
  env: StudioMountEnv;
  st: ReturnType<StudioMountEnv['studio']['getState']>;
  project: NonNullable<ReturnType<typeof selectActiveProject>>;
  scope: NonNullable<ReturnType<typeof selectActiveScope>>;
  hideChat: boolean;
  width: number;
  selectedEntityIds: string[];
  isMultiSelect: boolean;
  selectedDisplayLabel: string | null;
  scopeTitle: string;
  targetEntityId: string | null;
}

export function buildRightPanelChatSnapshot(args: RightPanelChatHeaderArgs): RightPanelSnapshot {
  const {
    env,
    st,
    project,
    scope,
    hideChat,
    width,
    selectedEntityIds,
    isMultiSelect,
    selectedDisplayLabel,
    scopeTitle,
    targetEntityId,
  } = args;
  const { studio } = env;

  const activeBranch = selectActiveBranch(st);
  const notes = selectScopedNotes(st);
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
  const pinId = scope.kind === 'pin' ? scope.pin.id : null;
  const designerUi = studio.contexts.designer.views.ui();
  const turn = designerUi.turn;
  const collaborators = st.session.collaborators;
  const readCursorsByThread = st.session.readCursorsByThread;

  const liveOptions: LiveChatOptionsProps | null =
    st.session.staging.proposals.length > 0
      ? {
          items: st.session.staging.proposals.map((p) => ({
            id: p.id,
            label: p.label,
            rationale: p.rationale,
            badges: summarizeVariationChanges(p),
          })),
          activeId: st.session.staging.previewingId ?? null,
          onToggle: (id) => env.onPreviewVariation(id),
          onKeep: (id) => {
            const kept = st.session.staging.proposals.find((p) => p.id === id);
            env.onKeepVariation(id, kept?.label ?? id);
          },
          onDismiss: () => env.onDismissVariations(),
        }
      : null;

  const pinnedThread: RightPanelPinnedThreadConfig | null =
    scope.kind === 'pin'
      ? (() => {
          const pin = scope.pin;
          const activePeers: ThreadViewActivePeer[] = (pin.activeParticipants ?? []).map(
            (p) => ({
              id: p.sessionId,
              name: p.name,
              color: p.color,
              status: p.status,
              label: p.label ?? null,
            }),
          );
          const entries: ThreadViewEntry[] = (pin.replies ?? []).map((r) => ({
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
            (turn?.pinId === pin.id
              ? turn.phase === 'watching'
                ? 'Watching…'
                : 'Working…'
              : null);
          return {
            threadId: pin.id,
            title: pin.text,
            rootText: pin.text,
            rootAuthorName: 'You',
            resolved: Boolean(pin.resolved),
            claimedBy: pin.activeClaim?.holder ?? null,
            entries,
            activePeers,
            workingLabel,
            seenBy: Object.keys(readCursorsByThread[pin.id] ?? {})
              .map(
                (pid) =>
                  collaborators.find((c) => c.id === pid || c.principalId === pid)?.name ?? null,
              )
              .filter((n): n is string => Boolean(n)),
            onReply: (text) =>
              studio.actions.submitMessage({
                projectId: project.id,
                text,
                isRule: false,
                entityId: targetEntityId,
                pinId: pin.id,
                attachments: [],
              }),
            onTypingChange: (typing) =>
              studio.contexts.notes.in.typingChanged({ threadId: pin.id, typing }),
            onToggleResolve: () => studio.actions.resolvePin(pin.id, !pin.resolved),
            onCancelActive: () => {
              studio.actions.cancelTurn();
              studio.actions.cancelPin(pin.id);
            },
            onRevertTx: (txId, txGroupId) => studio.actions.revertPin(txId, txGroupId),
            onUploadFile: (file) =>
              studio.contexts.notes.in.threadUploadRequested({ threadId: pin.id, file }),
          };
        })()
      : null;

  const responderMode = designerUi.responderMode;
  const liveAgent = collaborators.find((c) => c.kind === 'agent');
  const responderStatusLabel =
    responderMode === 'built-in'
      ? designerUi.ready
        ? 'Built-in Fast · ready'
        : 'Built-in Fast · offline'
      : responderMode === 'external-agent'
        ? liveAgent
          ? `${liveAgent.name} · live-push`
          : 'External Agent · queued in Room'
        : responderMode === 'room-only'
          ? 'Room Thread · note only'
          : liveAgent
            ? `Auto → ${liveAgent.name} · live-push`
            : designerUi.ready
              ? 'Auto → Built-in Fast'
              : 'Auto → Room · queued';

  return {
    width,
    onResize: (nextWidth) =>
      studio.contexts.studioShell.in.panelResized({ side: 'right', width: nextWidth }),
    activeTab: 'chat',
    hideChat,
    scopeTitle: isMultiSelect ? `${selectedEntityIds.length} items selected` : scopeTitle,
    canStepBack: isMultiSelect || scope.kind !== 'project',
    onSelectTab: (tab) => studio.contexts.studioShell.in.rightTabSelected({ tab }),
    onToggleOpen: () => studio.contexts.studioShell.in.panelToggled({ side: 'right' }),
    onStepBack: () => studio.contexts.selection.in.unwindRequested(),
    diagnostics: st.stage.pcDiagnostics,
    designSections: EMPTY_INSPECTOR_SECTIONS,
    propertiesSections: EMPTY_INSPECTOR_SECTIONS,
    inspectorCallbacks: { onChange: NOOP_INSPECTOR_CHANGE },
    messages: syncedNotes,
    pinnedThread,
    typingLabels: collaborators
      .filter((c) => c.typingThreadId === (pinId ?? 'main'))
      .map((c) => `${c.name} is typing…`),
    seenBy: Object.keys(readCursorsByThread[pinId ?? 'main'] ?? {})
      .map(
        (pid) =>
          collaborators.find((c) => c.id === pid || c.principalId === pid)?.name ?? null,
      )
      .filter((n): n is string => Boolean(n)),
    onUploadFile: (file) =>
      studio.contexts.notes.in.threadUploadRequested({ threadId: pinId ?? 'main', file }),
    doodleStrokeCount: filterDoodleStrokesForDoc(
      st.session.doodleStrokes,
      st.session.activePcPath,
    ).length,
    doodlesDimmed: st.session.doodlesDimmed,
    selectedLayerLabel: isMultiSelect
      ? `${selectedEntityIds.length} items selected`
      : scope.kind === 'selectedEntity' || scope.kind === 'focusedEntity'
        ? scopeTitle
        : selectedDisplayLabel,
    onClearSelectedLayer: () => studio.actions.selectEntity(null),
    onClearDoodles: () => studio.actions.clearDoodle(),
    onToggleDoodlesDimmed: () =>
      studio.contexts.session.in.doodlesDimmedToggled({ dimmed: null }),
    canUndoEdit: selectCanUndo(st),
    onUndoEdit: () => studio.actions.undo(),
    threadBlockCallbacks: {
      resolveBlobUrl: env.resolveBlobUrl,
      onAnswerPrompt: (entryId, promptId, answer) =>
        studio.contexts.notes.in.promptAnswerRequested({
          entryId,
          promptId,
          selectedIds: answer.selectedIds ?? null,
          value: answer.value ?? null,
          note: answer.note ?? null,
        }),
      onSelectGallery: (entryId, galleryId, itemId) =>
        studio.contexts.notes.in.gallerySelectRequested({ entryId, galleryId, itemId }),
      onReact: (entryId, emoji) =>
        studio.contexts.notes.in.entryReactRequested({ entryId, emoji }),
    },
    pendingAttachments: st.notes.attachments,
    projectSources: st.stage.sessionSources,
    liveOptions,
    liveAgentSteps: st.session.liveAgentSteps,
    onSendFeedback: env.onSendFeedback,
    workingPhase: turn?.phase ?? null,
    agentBusy:
      Boolean(turn) ||
      collaborators.some(
        (c) =>
          c.kind === 'agent' &&
          (c.activity?.status === 'thinking' || c.activity?.status === 'proposing'),
      ),
    queuedMessages: designerUi.queuedMessages
      .filter((m) => m.projectId === project.id && m.pinId === pinId)
      .map((m) => ({ id: m.id, text: m.text, attachmentCount: m.attachments.length })),
    onQueueMessage: (text) =>
      studio.actions.queueMessage({
        projectId: project.id,
        entityId: targetEntityId,
        pinId,
        text,
        attachments: st.notes.attachments,
      }),
    onRemoveQueuedMessage: (queueId) =>
      studio.contexts.designer.in.queuedMessageRemoved({ id: queueId }),
    onSteerQueuedMessage: (queueId) => {
      const item = designerUi.queuedMessages.find((m) => m.id === queueId);
      if (!item) return;
      studio.actions.steerQueuedMessage({
        queueId,
        projectId: item.projectId,
        entityId: item.entityId,
        pinId: item.pinId,
        text: item.text,
        attachments: item.attachments,
      });
    },
    onCancelTurn: () => studio.actions.cancelTurn(),
    activeSwarm: st.session.activeSwarm,
    onCancelSwarmWorker: (runId, workerId) =>
      studio.contexts.designer.in.swarmWorkerCancelled({ runId, workerId }),
    runSettings: designerUi.runSettings,
    availableModels: [...designerUi.availableModels],
    onUpdateRunSettings: (patch) => studio.contexts.designer.in.runSettingsPatched({ patch }),
    responderMode,
    responderStatusLabel,
    onSelectResponderMode: (m) =>
      studio.contexts.designer.in.responderModeChanged({ mode: m }),
    pinResolveAction:
      scope.kind === 'pin'
        ? {
            resolved: Boolean(scope.pin.resolved),
            claimedBy: scope.pin.activeClaim?.holder ?? null,
            onToggle: () => studio.actions.resolvePin(scope.pin.id, !scope.pin.resolved),
          }
        : null,
    onSendMessage: (text) =>
      studio.actions.submitMessage({
        projectId: project.id,
        text,
        isRule: false,
        entityId: targetEntityId,
        pinId,
        attachments: st.notes.attachments,
      }),
    onRemoveAttachment: (attachmentId) =>
      studio.contexts.notes.in.attachmentRemoved({ attachmentId }),
    onAddAttachment: (file) =>
      studio.contexts.notes.in.attachmentAdded({
        id: `att-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
        name: file.name,
        url: file.url,
        kind: file.kind ?? null,
      }),
    onPickChoice: (choiceId) => {
      for (const note of notes) {
        for (const reply of note.replies) {
          const choice = reply.choices?.find((c) => c.id === choiceId);
          if (choice) {
            studio.actions.pickVariation({
              noteId: note.id,
              replyId: reply.id,
              choiceId,
              choiceLabel: choice.label,
              choiceUrl: choice.url,
            });
            return;
          }
        }
      }
    },
  };
}
