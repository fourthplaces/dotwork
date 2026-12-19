import {
  defineThreadViewPure,
  type TvMessageView,
  type TvStepView,
} from './threadView.gen.ts';

function initialsFor(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return 'P';
  if (parts.length === 1) return parts[0]!.slice(0, 2).toUpperCase();
  return `${parts[0]![0] ?? ''}${parts[1]![0] ?? ''}`.toUpperCase();
}

export const threadViewPure = defineThreadViewPure({
  flow: {
    ready: {
      synced(_st, ev, data) {
        if (ev.threadId !== data.threadId) {
          data.draft = '';
          data.stepsExpanded = false;
        }
        data.variant = ev.variant;
        data.threadId = ev.threadId;
        data.rootText = ev.rootText;
        data.rootAuthorName = ev.rootAuthorName;
        data.entries = ev.entries;
        data.activePeers = ev.activePeers;
        data.claimedBy = ev.claimedBy;
        data.workingLabel = ev.workingLabel;
        data.resolved = ev.resolved;
        data.seenBy = ev.seenBy;
        data.canUploadFile = ev.canUploadFile;
        data.canToggleResolve = ev.canToggleResolve;
        data.canCancelActive = ev.canCancelActive;
        data.canRevertTx = ev.canRevertTx;
        data.canQuickReply = ev.canQuickReply;
      },
      stepsToggled(_st, _ev, data) {
        data.stepsExpanded = !data.stepsExpanded;
      },
      cancelClicked(_st, _ev, next) {
        return next.stay();
      },
      draftChanged(_st, ev, next, data) {
        data.draft = ev.value;
        data.emitTyping = ev.value.trim().length > 0;
        return next.stay();
      },
      replySubmitted(_st, ev, next, data) {
        const clean = (ev.value || data.draft).trim();
        data.emitText = clean;
        if (clean) {
          data.draft = '';
          data.emitTyping = false;
        }
        return next.stay();
      },
      sendClicked(_st, _ev, next, data) {
        const clean = data.draft.trim();
        data.emitText = clean;
        if (clean) {
          data.draft = '';
          data.emitTyping = false;
        }
        return next.stay();
      },
      composerBlurred(_st, _ev, next, data) {
        data.emitTyping = false;
        return next.stay();
      },
      closeRequested(_st, _ev, next) {
        return next.stay();
      },
      undoClicked(_st, ev, next, data) {
        data.emitTxId = ev.txId;
        data.emitTxGroupId = ev.txGroupId || null;
        return next.stay();
      },
      quickReplyClicked(_st, ev, next, data) {
        data.emitPrompt = ev.prompt;
        return next.stay();
      },
      resolveToggled(_st, _ev, next) {
        return next.stay();
      },
    },
  },
  views: {
    ui(_st, data) {
      const steps: TvStepView[] = [];
      const messages: TvMessageView[] = [];

      for (const e of data.entries) {
        if (e.kind === 'step' && e.step) {
          steps.push({
            id: e.id,
            summary: e.step.summary,
            detail: e.step.detail ?? '',
            running: e.step.status === 'running',
            isError: e.step.status === 'error',
            hasDetail: Boolean(e.step.detail),
          });
        } else if (e.kind === 'revision') {
          messages.push({
            id: e.id,
            rowKind: { kind: 'revision' },
            textVal: e.text,
            canUndo: data.canRevertTx && Boolean(e.txId || e.txGroupId),
            txId: e.txId ?? e.id,
            txGroupId: e.txGroupId ?? '',
            avatar: '',
            author: '',
            status: '',
            bodyText: '',
            hasAuthor: false,
            hasQuickReplies: false,
            richBody: { entryId: e.id },
            quickReplies: [],
          });
        } else if (e.author === 'designer') {
          const name = e.authorName || 'Designer';
          const displayBody =
            e.authorName && e.text.startsWith(`${e.authorName}: `)
              ? e.text.slice(e.authorName.length + 2)
              : e.text;
          const qrs =
            data.canQuickReply && e.quickReplies?.length
              ? e.quickReplies.map((qr, idx) => ({
                  id: `${e.id}-qr-${idx}`,
                  label: qr.label,
                  prompt: qr.prompt,
                }))
              : [];
          messages.push({
            id: e.id,
            rowKind: { kind: 'designer' },
            textVal: '',
            canUndo: false,
            txId: '',
            txGroupId: '',
            avatar: initialsFor(name),
            author: name,
            status: e.streaming ? 'Streaming…' : e.rev != null ? `rev ${e.rev}` : 'Replied',
            bodyText: displayBody,
            hasAuthor: true,
            hasQuickReplies: qrs.length > 0,
            richBody: {
              entryId: e.id,
              attachments: e.attachments,
              blocks: e.blocks,
              reactions: e.reactions,
            },
            quickReplies: qrs,
          });
        } else {
          messages.push({
            id: e.id,
            rowKind: { kind: 'user' },
            textVal: '',
            canUndo: false,
            txId: '',
            txGroupId: '',
            avatar: '',
            author: e.authorName ?? '',
            status: '',
            bodyText: e.text,
            hasAuthor: Boolean(e.authorName),
            hasQuickReplies: false,
            richBody: {
              entryId: e.id,
              attachments: e.attachments,
              blocks: e.blocks,
              reactions: e.reactions,
            },
            quickReplies: [],
          });
        }
      }

      const stepsRunning = steps.some((s) => s.running);
      const errCount = steps.filter((s) => s.isError).length;
      const okCount = steps.filter((s) => !s.running && !s.isError).length;
      const latestStep = steps[steps.length - 1];
      const stepSummary = stepsRunning
        ? latestStep?.summary || 'Working…'
        : errCount > 0
          ? `${steps.length} ${steps.length === 1 ? 'step' : 'steps'} · ${errCount} error`
          : `${okCount} ${okCount === 1 ? 'step' : 'steps'} · ${latestStep?.summary ?? 'Completed'}`;

      const isWorking = Boolean(data.workingLabel || data.activePeers.length > 0);
      const activeStatusLine =
        data.workingLabel ??
        (data.activePeers.length > 0
          ? data.activePeers
              .map((p) => `${p.name} · ${p.label || (p.status === 'typing' ? 'Typing…' : p.status)}`)
              .join(', ')
          : data.claimedBy
            ? `Claimed by ${data.claimedBy}`
            : '');

      return {
        testId: `thread-view-${data.threadId}`,
        rootAuthorName: data.rootAuthorName ?? '',
        rootText: data.rootText,
        stepSummary,
        activeStatusLine,
        draft: data.draft,
        seenByText: data.seenBy.length > 0 ? `Seen by ${data.seenBy.join(', ')}` : '',
        resolveStateLabel: data.resolved ? 'Resolved' : 'Open thread',
        resolveBtnLabel: data.resolved ? 'Reopen' : 'Resolve',
        canUploadFile: data.canUploadFile,
        isPopover: data.variant !== 'panel',
        hasRootAuthor: Boolean(data.rootAuthorName),
        hasSteps: steps.length > 0,
        stepsOpen: stepsRunning || data.stepsExpanded,
        stepsRunning,
        stepsHasError: errCount > 0,
        canCancelSteps: stepsRunning && data.canCancelActive,
        hasMessages: messages.length > 0,
        hasActiveStatus: Boolean(activeStatusLine),
        canCancelActive: isWorking && data.canCancelActive,
        canSend: data.draft.trim().length > 0,
        hasSeenBy: data.seenBy.length > 0,
        canToggleResolve: data.canToggleResolve,
        resolved: data.resolved,
        steps,
        messages,
      };
    },
  },
});
