// Shared, participant-neutral ThreadView rendered across BOTH anchored stage comment pin popovers
// and the Right Panel Chat tab. Uses Paperclip primitives from `chat-room.pc` (zero `useEffect`,
// zero `Date.now()`, zero agent special-casing).

import { memo, useState } from 'react';
import { useTypingPresence } from '../../primitives/useTypingPresence.ts';
import {
  CanvasPinReply,
  QuickReplyChip,
} from '../../studio-ui.dotproj/pc/chat-room.pc.tsx';
import {
  KitButton,
  KitDot,
  KitIconButton,
  KitText,
} from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import {
  IconCheck,
  IconChevronDown,
  IconChevronRight,
  IconClose,
  IconImage,
  IconSend,
  IconUndo,
} from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';
import {
  EntryRichBody,
  type ThreadBlockActionCallbacks,
  type ThreadViewBlobRef,
  type ThreadViewBlock,
  type ThreadViewGalleryItem,
  type ThreadViewPromptAnswer,
  type ThreadViewPromptKind,
  type ThreadViewPromptOption,
  type ThreadViewPromptSliderSpec,
} from './ThreadBlocks.tsx';

export type {
  ThreadBlockActionCallbacks,
  ThreadViewBlobRef,
  ThreadViewBlock,
  ThreadViewGalleryItem,
  ThreadViewPromptAnswer,
  ThreadViewPromptKind,
  ThreadViewPromptOption,
  ThreadViewPromptSliderSpec,
};

export type ThreadViewStep = {
  id: string;
  action: string;
  summary: string;
  detail?: string | null;
  status: 'running' | 'ok' | 'error';
  durationMs?: number | null;
};

export type ThreadViewEntry = {
  id: string;
  author: 'user' | 'designer';
  authorName?: string;
  authorColor?: string;
  kind?: 'message' | 'step' | 'revision' | 'system';
  text: string;
  at?: string;
  txId?: string | null;
  txGroupId?: string | null;
  rev?: number | null;
  step?: ThreadViewStep | null;
  streaming?: boolean;
  pcFilesTouched?: string[];
  quickReplies?: Array<{ label: string; prompt: string }>;
  attachments?: ThreadViewBlobRef[];
  blocks?: ThreadViewBlock[];
  reactions?: Record<string, string[]>;
};

export type ThreadViewActivePeer = {
  id: string;
  name: string;
  color?: string;
  status: string;
  label?: string | null;
};

export type ThreadViewProps = {
  variant?: 'popover' | 'panel';
  threadId: string;
  title?: string;
  rootText: string;
  rootAuthorName?: string;
  entries: ThreadViewEntry[];
  activePeers?: ThreadViewActivePeer[];
  claimedBy?: string | null;
  workingLabel?: string | null;
  resolved?: boolean;
  seenBy?: string[];
  onReply: (text: string) => void;
  onUploadFile?: (file: File) => void;
  onTypingChange?: (typing: boolean) => void;
  onToggleResolve?: () => void;
  onCancelActive?: () => void;
  onRevertTx?: (txId: string, txGroupId?: string | null) => void;
  onQuickReply?: (prompt: string) => void;
  onClose?: () => void;
} & ThreadBlockActionCallbacks;

function initialsFor(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return 'P';
  if (parts.length === 1) return parts[0]!.slice(0, 2).toUpperCase();
  return `${parts[0]![0] ?? ''}${parts[1]![0] ?? ''}`.toUpperCase();
}

/** Calm Omono/Mothership-style collapsible work-step card: expanded while running, 1-line fold when done. */
function StepGroupCard({
  steps,
  onCancel,
}: {
  steps: ThreadViewStep[];
  onCancel?: () => void;
}) {
  const isRunning = steps.some((s) => s.status === 'running');
  const [expanded, setExpanded] = useState(false);
  const open = isRunning || expanded;
  const okCount = steps.filter((s) => s.status === 'ok').length;
  const errCount = steps.filter((s) => s.status === 'error').length;
  const latest = steps[steps.length - 1];
  const summaryLabel = isRunning
    ? latest?.summary || 'Working…'
    : errCount > 0
      ? `${steps.length} ${steps.length === 1 ? 'step' : 'steps'} · ${errCount} error`
      : `${okCount} ${okCount === 1 ? 'step' : 'steps'} · ${latest?.summary ?? 'Completed'}`;

  return (
    <div
      data-testid="thread-step-group"
      style={{
        borderRadius: 8,
        border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
        background: 'var(--dw-bgPanelSubtle, rgba(255,255,255,0.03))',
        overflow: 'hidden',
      }}
    >
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 6,
          padding: '6px 9px',
        }}
      >
        <button
          type="button"
          onClick={() => setExpanded((v) => !v)}
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 6,
            flex: 1,
            minWidth: 0,
            border: 'none',
            background: 'transparent',
            color: 'var(--dw-inkPrimary, var(--dw-ink))',
            fontSize: 'var(--dw-textSmall, 12px)',
            fontWeight: 550,
            cursor: 'pointer',
            padding: 0,
            textAlign: 'left',
          }}
        >
          <KitDot tone={errCount > 0 ? 'warn' : isRunning ? 'accent' : 'live'} />
          <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {summaryLabel}
          </span>
          <span
            style={{
              color: 'var(--dw-inkMuted, var(--dw-muted))',
              marginLeft: 'auto',
              display: 'inline-flex',
            }}
          >
            {open ? <IconChevronDown size="xs" /> : <IconChevronRight size="xs" />}
          </span>
        </button>
        {isRunning && onCancel ? (
          <KitButton tone="danger" size="xs" root={{ onClick: onCancel }}>
            Stop
          </KitButton>
        ) : null}
      </div>
      {open ? (
        <div
          style={{
            display: 'flex',
            flexDirection: 'column',
            gap: 4,
            padding: '4px 9px 7px',
            borderTop: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.07))',
          }}
        >
          {steps.map((step) => (
            <div
              key={step.id}
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 6,
                fontSize: 'var(--dw-textSmall, 12px)',
                color: 'var(--dw-inkSecondary, var(--dw-prose))',
                paddingTop: 2,
              }}
            >
              <span
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 5,
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                }}
              >
                {step.status === 'running' ? (
                  <KitDot tone="accent" />
                ) : step.status === 'error' ? (
                  <IconClose size="xs" />
                ) : (
                  <IconCheck size="xs" />
                )}
                <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{step.summary}</span>
              </span>
              {step.detail ? (
                <KitText role="small" tone="muted" root={{ style: { flexShrink: 0 } }}>
                  {step.detail}
                </KitText>
              ) : null}
            </div>
          ))}
        </div>
      ) : null}
    </div>
  );
}

const ThreadReplyComposer = memo(function ThreadReplyComposer(props: {
  onReply: (text: string) => void;
  onUploadFile?: (file: File) => void;
  onTypingChange?: (typing: boolean) => void;
  onClose?: () => void;
}) {
  const [draft, setDraft] = useState('');
  const notifyTyping = useTypingPresence(props.onTypingChange);

  const submitDraft = () => {
    const clean = draft.trim();
    if (!clean) return;
    setDraft('');
    notifyTyping(false);
    props.onReply(clean);
  };

  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
      {props.onUploadFile ? (
        <label
          title="Attach image or file"
          data-testid="thread-attach-file-btn"
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            justifyContent: 'center',
            width: 26,
            height: 26,
            borderRadius: 6,
            border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
            background: 'var(--dw-bgWell, rgba(255,255,255,0.045))',
            color: 'var(--dw-inkMuted, var(--dw-muted))',
            cursor: 'pointer',
            flexShrink: 0,
          }}
        >
          <IconImage size="xs" />
          <input
            type="file"
            accept="image/png,image/jpeg,image/webp,image/gif,application/pdf,text/plain,text/markdown,application/json"
            style={{ display: 'none' }}
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) props.onUploadFile?.(f);
              e.target.value = '';
            }}
          />
        </label>
      ) : null}
      <input
        type="text"
        value={draft}
        data-testid="thread-reply-input"
        placeholder="Reply…"
        onChange={(e) => {
          const next = e.target.value;
          setDraft(next);
          notifyTyping(next.trim().length > 0);
        }}
        onBlur={() => notifyTyping(false)}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === 'Enter' && !e.shiftKey) {
            e.preventDefault();
            submitDraft();
          } else if (e.key === 'Escape') {
            e.preventDefault();
            props.onClose?.();
          }
        }}
        style={{
          flex: 1,
          minWidth: 0,
          height: 28,
          padding: '0 9px',
          borderRadius: 7,
          border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
          background: 'var(--dw-bgWell, rgba(255,255,255,0.045))',
          color: 'var(--dw-inkPrimary, var(--dw-ink))',
          fontSize: 'var(--dw-textCaption, 13px)',
          outline: 'none',
        }}
      />
      <KitIconButton
        size="sm"
        tone={draft.trim().length > 0 ? 'active' : 'ghost'}
        root={{
          'data-testid': 'thread-reply-send',
          'aria-label': 'Send reply',
          title: 'Send reply',
          disabled: draft.trim().length === 0,
          style: draft.trim().length === 0 ? { opacity: 0.35, cursor: 'default' } : undefined,
          onClick: submitDraft,
        }}
      >
        <IconSend size="xs" />
      </KitIconButton>
    </div>
  );
});

function ThreadViewInner(props: ThreadViewProps) {
  const isPopover = props.variant !== 'panel';

  const stepEntries: ThreadViewStep[] = [];
  const messageEntries: ThreadViewEntry[] = [];
  for (const e of props.entries) {
    if (e.kind === 'step' && e.step) {
      stepEntries.push({ ...e.step, id: e.id });
    } else {
      messageEntries.push(e);
    }
  }

  const activePeers = props.activePeers ?? [];
  const isWorking = Boolean(props.workingLabel || activePeers.length > 0);
  const activeStatusLine =
    props.workingLabel ??
    (activePeers.length > 0
      ? activePeers
          .map((p) => `${p.name} · ${p.label || (p.status === 'typing' ? 'Typing…' : p.status)}`)
          .join(', ')
      : props.claimedBy
        ? `Claimed by ${props.claimedBy}`
        : null);

  return (
    <div
      data-testid={`thread-view-${props.threadId}`}
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 8,
        minWidth: 0,
      }}
    >
      {/* Root comment (accent-tinted user card, distinct from neutral agent replies) */}
      <div
        style={{
          fontSize: 'var(--dw-textCaption, 13px)',
          lineHeight: 1.5,
          color: 'var(--dw-inkPrimary, var(--dw-ink))',
          whiteSpace: 'pre-wrap',
          wordBreak: 'break-word',
          padding: '7px 9px',
          borderRadius: 8,
          background: 'var(--dw-accentSoft, rgba(133, 174, 209, 0.14))',
          border: '1px solid var(--dw-accentBorder, rgba(133, 174, 209, 0.36))',
        }}
      >
        {props.rootAuthorName ? (
          <KitText role="small" tone="accent" weight="semibold" root={{ style: { display: 'block', marginBottom: 2 } }}>
            {props.rootAuthorName}
          </KitText>
        ) : null}
        {props.rootText}
      </div>

      {/* Collapsible live work-steps card */}
      {stepEntries.length > 0 ? (
        <StepGroupCard steps={stepEntries} onCancel={props.onCancelActive} />
      ) : null}

      {/* Chronological replies + server-minted revision chips */}
      {messageEntries.length > 0 ? (
        <div
          style={{
            display: 'flex',
            flexDirection: 'column',
            gap: 6,
            maxHeight: isPopover ? 260 : undefined,
            overflowY: isPopover ? 'auto' : undefined,
            paddingRight: isPopover ? 2 : 0,
          }}
        >
          {messageEntries.map((entry) => {
            if (entry.kind === 'revision') {
              return (
                <div
                  key={entry.id}
                  data-testid="thread-revision-chip"
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    padding: '5px 8px',
                    borderRadius: 8,
                    border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
                    background: 'var(--dw-bgPanelSubtle, rgba(255,255,255,0.03))',
                    fontSize: 'var(--dw-textSmall, 12px)',
                    color: 'var(--dw-inkPrimary, var(--dw-ink))',
                  }}
                >
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {entry.text}
                  </span>
                  {props.onRevertTx && (entry.txId || entry.txGroupId) ? (
                    <KitButton
                      tone="subtle"
                      size="xs"
                      icon={<IconUndo size="xs" />}
                      root={{
                        onClick: () =>
                          props.onRevertTx?.(entry.txId ?? entry.id, entry.txGroupId ?? null),
                      }}
                    >
                      Undo
                    </KitButton>
                  ) : null}
                </div>
              );
            }
            if (entry.author === 'designer') {
              const name = entry.authorName || 'Designer';
              const displayBody =
                entry.authorName && entry.text.startsWith(`${entry.authorName}: `)
                  ? entry.text.slice(entry.authorName.length + 2)
                  : entry.text;
              return (
                <CanvasPinReply
                  key={entry.id}
                  avatar={initialsFor(name)}
                  author={name}
                  status={
                    entry.streaming
                      ? 'Streaming…'
                      : entry.rev != null
                        ? `rev ${entry.rev}`
                        : 'Replied'
                  }
                >
                  <div style={{ whiteSpace: 'pre-wrap', wordBreak: 'break-word' }}>{displayBody}</div>
                  <EntryRichBody
                    entryId={entry.id}
                    attachments={entry.attachments}
                    blocks={entry.blocks}
                    reactions={entry.reactions}
                    resolveBlobUrl={props.resolveBlobUrl}
                    onAnswerPrompt={props.onAnswerPrompt}
                    onSelectGallery={props.onSelectGallery}
                    onReact={props.onReact}
                  />
                  {entry.quickReplies && entry.quickReplies.length > 0 && props.onQuickReply ? (
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, marginTop: 6 }}>
                      {entry.quickReplies.map((qr, i) => (
                        <QuickReplyChip
                          key={`${entry.id}-qr-${i}`}
                          root={{ onClick: () => props.onQuickReply?.(qr.prompt) }}
                        >
                          {qr.label}
                        </QuickReplyChip>
                      ))}
                    </div>
                  ) : null}
                </CanvasPinReply>
              );
            }
            return (
              <div
                key={entry.id}
                style={{
                  fontSize: 'var(--dw-textCaption, 13px)',
                  lineHeight: 1.45,
                  color: 'var(--dw-inkPrimary, var(--dw-ink))',
                  padding: '6px 9px',
                  borderRadius: 8,
                  background: 'var(--dw-accentSoft, rgba(133, 174, 209, 0.14))',
                  border: '1px solid var(--dw-accentBorder, rgba(133, 174, 209, 0.36))',
                  whiteSpace: 'pre-wrap',
                  wordBreak: 'break-word',
                }}
              >
                {entry.authorName ? (
                  <KitText role="small" tone="accent" weight="semibold" root={{ style: { display: 'block', marginBottom: 2 } }}>
                    {entry.authorName}
                  </KitText>
                ) : null}
                {entry.text}
                <EntryRichBody
                  entryId={entry.id}
                  attachments={entry.attachments}
                  blocks={entry.blocks}
                  reactions={entry.reactions}
                  resolveBlobUrl={props.resolveBlobUrl}
                  onAnswerPrompt={props.onAnswerPrompt}
                  onSelectGallery={props.onSelectGallery}
                  onReact={props.onReact}
                />
              </div>
            );
          })}
        </div>
      ) : null}

      {/* Live activity banner (typing / working / claimed) */}
      {activeStatusLine ? (
        <div
          data-testid="thread-live-activity"
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 6,
            padding: '5px 8px',
            borderRadius: 7,
            background: 'var(--dw-accentSoft, rgba(133, 174, 209, 0.14))',
            border: '1px solid var(--dw-accentBorder, rgba(133, 174, 209, 0.36))',
            fontSize: 'var(--dw-textSmall, 12px)',
            fontWeight: 550,
            color: 'var(--dw-accent, #85aed1)',
          }}
        >
          <span
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 6,
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            }}
          >
            <KitDot tone="accent" />
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{activeStatusLine}</span>
          </span>
          {isWorking && props.onCancelActive ? (
            <KitButton tone="danger" size="xs" root={{ onClick: props.onCancelActive }}>
              Stop
            </KitButton>
          ) : null}
        </div>
      ) : null}

      {/* Inline reply composer with optional content-addressed BlobRef file attachment */}
      <ThreadReplyComposer
        onReply={props.onReply}
        onUploadFile={props.onUploadFile}
        onTypingChange={props.onTypingChange}
        onClose={props.onClose}
      />

      {/* Footer Resolve / Reopen + Seen-by read receipts */}
      {props.seenBy && props.seenBy.length > 0 ? (
        <KitText role="small" tone="faint" root={{ 'data-testid': 'thread-seen-by' }}>
          Seen by {props.seenBy.join(', ')}
        </KitText>
      ) : null}
      {props.onToggleResolve ? (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 6,
            paddingTop: 4,
            borderTop: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.075))',
          }}
        >
          <KitText role="small" tone="faint">
            {props.resolved ? 'Resolved' : 'Open thread'}
          </KitText>
          <KitButton
            tone={props.resolved ? 'subtle' : 'accent'}
            size="xs"
            icon={<IconCheck size="xs" />}
            root={{
              'data-testid': 'stage-pin-resolve-btn',
              onClick: props.onToggleResolve,
            }}
          >
            {props.resolved ? 'Reopen' : 'Resolve'}
          </KitButton>
        </div>
      ) : null}
    </div>
  );
}

export const ThreadView = memo(ThreadViewInner);
