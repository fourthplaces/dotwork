// Shared, participant-neutral ThreadView rendered across BOTH anchored stage comment pin popovers
// and the Right Panel Chat tab. Uses Paperclip primitives from `chat-room.pc` (zero `useEffect`,
// zero `Date.now()`, zero agent special-casing).

import { useState } from 'react';
import {
  CanvasPinReply,
  QuickReplyChip,
  RoomActionBtn,
} from '../../studio-ui.dotproj/pc/chat-room.pc.tsx';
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
        borderRadius: 10,
        border: '1px solid var(--dw-border-strong, rgba(255,255,255,0.12))',
        background: 'rgba(255,255,255,0.03)',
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
            color: 'var(--dw-ink, #f8fafc)',
            fontSize: 11,
            fontWeight: 550,
            cursor: 'pointer',
            padding: 0,
            textAlign: 'left',
          }}
        >
          <span
            aria-hidden="true"
            style={{
              width: 7,
              height: 7,
              borderRadius: '999px',
              flexShrink: 0,
              background: isRunning
                ? 'var(--dw-canvas-green, #6ee7b7)'
                : errCount > 0
                  ? '#f87171'
                  : 'var(--dw-canvas-green, #6ee7b7)',
            }}
          />
          <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {summaryLabel}
          </span>
          <span style={{ color: 'var(--dw-muted, #94a3b8)', marginLeft: 'auto' }}>
            {open ? '▾' : '›'}
          </span>
        </button>
        {isRunning && onCancel ? (
          <button
            type="button"
            onClick={onCancel}
            style={{
              border: '1px solid rgba(248, 113, 113, 0.35)',
              background: 'rgba(248, 113, 113, 0.12)',
              color: '#fca5a5',
              borderRadius: 999,
              padding: '2px 8px',
              fontSize: 10,
              fontWeight: 600,
              cursor: 'pointer',
            }}
          >
            Stop
          </button>
        ) : null}
      </div>
      {open ? (
        <div
          style={{
            display: 'flex',
            flexDirection: 'column',
            gap: 4,
            padding: '0 9px 7px',
            borderTop: '1px solid rgba(255,255,255,0.06)',
          }}
        >
          {steps.map((step) => (
            <div
              key={step.id}
              style={{
                display: 'flex',
                alignItems: 'baseline',
                justifyContent: 'space-between',
                gap: 6,
                fontSize: 11,
                color: 'var(--dw-prose, #cbd5e1)',
                paddingTop: 4,
              }}
            >
              <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                {step.status === 'running' ? '● ' : step.status === 'error' ? '✕ ' : '✓ '}
                {step.summary}
              </span>
              {step.detail ? (
                <span
                  style={{
                    fontSize: 10,
                    color: 'var(--dw-muted, #94a3b8)',
                    flexShrink: 0,
                  }}
                >
                  {step.detail}
                </span>
              ) : null}
            </div>
          ))}
        </div>
      ) : null}
    </div>
  );
}

export function ThreadView(props: ThreadViewProps) {
  const [draft, setDraft] = useState('');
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

  const submitDraft = () => {
    const clean = draft.trim();
    if (!clean) return;
    setDraft('');
    props.onTypingChange?.(false);
    props.onReply(clean);
  };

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
      {/* Root comment */}
      <div
        style={{
          fontSize: 12.5,
          lineHeight: 1.5,
          color: 'var(--dw-ink, #f8fafc)',
          whiteSpace: 'pre-wrap',
          wordBreak: 'break-word',
          padding: '6px 8px',
          borderRadius: 8,
          background: 'rgba(255,255,255,0.04)',
          border: '1px solid rgba(255,255,255,0.08)',
        }}
      >
        {props.rootAuthorName ? (
          <div style={{ fontSize: 10.5, fontWeight: 600, color: 'var(--dw-muted, #94a3b8)', marginBottom: 2 }}>
            {props.rootAuthorName}
          </div>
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
                    border: '1px solid rgba(110, 231, 183, 0.28)',
                    background: 'rgba(110, 231, 183, 0.08)',
                    fontSize: 11,
                    color: 'var(--dw-ink, #f8fafc)',
                  }}
                >
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {entry.text}
                  </span>
                  {props.onRevertTx && (entry.txId || entry.txGroupId) ? (
                    <RoomActionBtn
                      root={{
                        onClick: () =>
                          props.onRevertTx?.(entry.txId ?? entry.id, entry.txGroupId ?? null),
                      }}
                    >
                      Undo
                    </RoomActionBtn>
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
                  fontSize: 12,
                  lineHeight: 1.45,
                  color: 'var(--dw-ink, #f8fafc)',
                  padding: '5px 8px',
                  borderRadius: 8,
                  background: 'rgba(125, 211, 252, 0.08)',
                  border: '1px solid rgba(125, 211, 252, 0.22)',
                  whiteSpace: 'pre-wrap',
                  wordBreak: 'break-word',
                }}
              >
                {entry.authorName ? (
                  <div style={{ fontSize: 10, fontWeight: 600, color: '#7dd3fc', marginBottom: 2 }}>
                    {entry.authorName}
                  </div>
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
            padding: '4px 8px',
            borderRadius: 8,
            background: 'rgba(110, 231, 183, 0.09)',
            border: '1px solid rgba(110, 231, 183, 0.26)',
            fontSize: 11,
            fontWeight: 550,
            color: 'var(--dw-canvas-green, #6ee7b7)',
          }}
        >
          <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            ● {activeStatusLine}
          </span>
          {isWorking && props.onCancelActive ? (
            <button
              type="button"
              onClick={props.onCancelActive}
              style={{
                border: 'none',
                background: 'rgba(248, 113, 113, 0.16)',
                color: '#fca5a5',
                borderRadius: 999,
                padding: '2px 7px',
                fontSize: 10,
                fontWeight: 600,
                cursor: 'pointer',
              }}
            >
              Stop
            </button>
          ) : null}
        </div>
      ) : null}

      {/* Inline reply composer with optional content-addressed BlobRef file attachment */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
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
              borderRadius: 7,
              border: '1px solid var(--dw-border-strong, rgba(255,255,255,0.14))',
              background: 'rgba(255,255,255,0.04)',
              color: 'var(--dw-muted, #94a3b8)',
              fontSize: 12,
              cursor: 'pointer',
              flexShrink: 0,
            }}
          >
            📎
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
            props.onTypingChange?.(next.trim().length > 0);
          }}
          onBlur={() => props.onTypingChange?.(false)}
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
            borderRadius: 8,
            border: '1px solid var(--dw-border-strong, rgba(255,255,255,0.14))',
            background: 'rgba(0,0,0,0.24)',
            color: 'var(--dw-ink, #f8fafc)',
            fontSize: 12,
            outline: 'none',
          }}
        />
        <RoomActionBtn
          accent={draft.trim().length > 0}
          root={{
            'data-testid': 'thread-reply-send',
            disabled: draft.trim().length === 0,
            onClick: submitDraft,
          }}
        >
          Send
        </RoomActionBtn>
      </div>

      {/* Footer Resolve / Reopen + Seen-by read receipts */}
      {props.seenBy && props.seenBy.length > 0 ? (
        <div
          data-testid="thread-seen-by"
          style={{ fontSize: 10, color: 'var(--dw-muted, #94a3b8)' }}
        >
          Seen by {props.seenBy.join(', ')}
        </div>
      ) : null}
      {props.onToggleResolve ? (
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
          <span style={{ fontSize: 10.5, color: 'var(--dw-muted, #94a3b8)' }}>
            {props.resolved ? 'Resolved' : 'Open thread'}
          </span>
          <RoomActionBtn
            accent={!props.resolved}
            root={{
              'data-testid': 'stage-pin-resolve-btn',
              onClick: props.onToggleResolve,
            }}
          >
            {props.resolved ? 'Reopen' : 'Resolve'}
          </RoomActionBtn>
        </div>
      ) : null}
    </div>
  );
}
