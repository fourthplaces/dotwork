// Shared, participant-neutral ThreadView rendered across BOTH anchored stage comment pin popovers
// and the Right Panel Chat tab. Uses Paperclip primitives from `chat-room.pc` (zero raw HTML,
// zero `useEffect`, zero agent special-casing).

import { useState } from 'react';
import {
  CanvasPinReply,
  QuickReplyChip,
  RoomActionBtn,
} from '../../studio-ui.dotproj/pc/chat-room.pc.tsx';

export type ThreadViewStep = {
  id: string;
  action: string;
  summary: string;
  detail?: string | null;
  status: 'running' | 'ok' | 'error';
  durationMs?: number | null;
};

export type ThreadViewBlobRef = {
  sha256: string;
  mediaType: string;
  name: string;
  size: number;
};

export type ThreadViewPromptKind =
  | 'singleSelect'
  | 'multiSelect'
  | 'confirm'
  | 'slider'
  | 'palette';

export type ThreadViewPromptOption = {
  id: string;
  label: string;
  detail?: string | null;
  swatch?: string | null;
  palette?: string[];
  blob?: ThreadViewBlobRef | null;
};

export type ThreadViewPromptSliderSpec = {
  min: number;
  max: number;
  step?: number;
  defaultValue: number;
  minLabel?: string | null;
  maxLabel?: string | null;
};

export type ThreadViewPromptAnswer = {
  answeredBy: string;
  actorName: string;
  selectedIds?: string[];
  value?: number | null;
  note?: string | null;
  atMs: number;
};

export type ThreadViewGalleryItem = {
  id: string;
  label: string;
  detail?: string | null;
  blob?: ThreadViewBlobRef | null;
  url?: string | null;
  previewRef?: string | null;
};

export type ThreadViewBlock =
  | { type: 'attachment'; blob: ThreadViewBlobRef; intent?: string | null }
  | {
      type: 'prompt';
      promptId: string;
      kind?: ThreadViewPromptKind;
      question: string;
      subtitle?: string | null;
      multiSelect?: boolean;
      options?: ThreadViewPromptOption[];
      slider?: ThreadViewPromptSliderSpec | null;
      allowCustom?: boolean;
      defaultIds?: string[];
      answer?: ThreadViewPromptAnswer | null;
      superseded?: boolean;
    }
  | {
      type: 'gallery';
      galleryId: string;
      title?: string | null;
      items: ThreadViewGalleryItem[];
      selectable?: boolean;
      selectedId?: string | null;
    }
  | {
      type: 'filmstrip';
      title?: string | null;
      frames: ThreadViewBlobRef[];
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
  resolveBlobUrl?: (sha256: string) => string;
  onReply: (text: string) => void;
  onTypingChange?: (typing: boolean) => void;
  onToggleResolve?: () => void;
  onCancelActive?: () => void;
  onRevertTx?: (txId: string, txGroupId?: string | null) => void;
  onQuickReply?: (prompt: string) => void;
  onAnswerPrompt?: (
    entryId: string,
    promptId: string,
    answer: { selectedIds?: string[]; value?: number | null; note?: string | null },
  ) => void;
  onSelectGallery?: (entryId: string, galleryId: string, itemId: string) => void;
  onReact?: (entryId: string, emoji: string) => void;
  onClose?: () => void;
};

function initialsFor(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return 'P';
  if (parts.length === 1) return parts[0]!.slice(0, 2).toUpperCase();
  return `${parts[0]![0] ?? ''}${parts[1]![0] ?? ''}`.toUpperCase();
}

function formatByteSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function AttachmentChip({
  blob,
  intent,
  resolveBlobUrl,
}: {
  blob: ThreadViewBlobRef;
  intent?: string | null;
  resolveBlobUrl?: (sha256: string) => string;
}) {
  const isImage = blob.mediaType.startsWith('image/');
  const url = resolveBlobUrl ? resolveBlobUrl(blob.sha256) : null;
  return (
    <div
      data-testid={`thread-attachment-${blob.sha256.slice(0, 8)}`}
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        gap: 6,
        padding: isImage && url ? '3px 7px 3px 3px' : '4px 8px',
        borderRadius: 8,
        border: '1px solid rgba(255,255,255,0.12)',
        background: 'rgba(255,255,255,0.04)',
        maxWidth: '100%',
      }}
    >
      {isImage && url ? (
        <img
          src={url}
          alt={blob.name}
          style={{
            width: 28,
            height: 28,
            borderRadius: 5,
            objectFit: 'cover',
            flexShrink: 0,
            border: '1px solid rgba(255,255,255,0.12)',
          }}
        />
      ) : (
        <span style={{ fontSize: 11, color: 'var(--dw-muted, #94a3b8)' }}>📎</span>
      )}
      <div style={{ minWidth: 0, display: 'flex', flexDirection: 'column', gap: 1 }}>
        <span
          style={{
            fontSize: 11,
            fontWeight: 550,
            color: 'var(--dw-ink, #f8fafc)',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
          }}
        >
          {blob.name}
        </span>
        <span style={{ fontSize: 9.5, color: 'var(--dw-muted, #94a3b8)' }}>
          {intent ? `${intent} · ` : ''}
          {formatByteSize(blob.size)}
        </span>
      </div>
    </div>
  );
}

function PromptBlockCard({
  entryId,
  block,
  resolveBlobUrl,
  onAnswerPrompt,
}: {
  entryId: string;
  block: Extract<ThreadViewBlock, { type: 'prompt' }>;
  resolveBlobUrl?: (sha256: string) => string;
  onAnswerPrompt?: ThreadViewProps['onAnswerPrompt'];
}) {
  const isMulti = Boolean(block.multiSelect || block.kind === 'multiSelect');
  const isSlider = Boolean(block.kind === 'slider' || block.slider);
  const [selectedIds, setSelectedIds] = useState<string[]>(block.defaultIds ?? []);
  const [sliderValue, setSliderValue] = useState<number>(
    block.slider?.defaultValue ?? block.slider?.min ?? 0,
  );
  const [customNote, setCustomNote] = useState('');

  const answered = Boolean(block.answer);
  const locked = answered || Boolean(block.superseded);
  const options = block.options ?? [];

  const submitAnswer = (payload: {
    selectedIds?: string[];
    value?: number | null;
    note?: string | null;
  }) => {
    if (locked || !onAnswerPrompt) return;
    onAnswerPrompt(entryId, block.promptId, payload);
  };

  const toggleOption = (optId: string) => {
    if (locked) return;
    if (!isMulti) {
      submitAnswer({ selectedIds: [optId] });
      return;
    }
    setSelectedIds((prev) =>
      prev.includes(optId) ? prev.filter((id) => id !== optId) : [...prev, optId],
    );
  };

  const answeredSummary = (() => {
    const ans = block.answer;
    if (!ans) return null;
    const parts: string[] = [];
    if (ans.selectedIds && ans.selectedIds.length > 0) {
      const labels = ans.selectedIds.map(
        (id) => options.find((o) => o.id === id)?.label ?? id,
      );
      parts.push(labels.join(', '));
    }
    if (ans.value != null) {
      parts.push(String(ans.value));
    }
    if (ans.note) {
      parts.push(ans.note);
    }
    return parts.join(' · ') || 'Submitted';
  })();

  return (
    <div
      data-testid={`thread-prompt-${block.promptId}`}
      style={{
        marginTop: 6,
        padding: '8px 9px',
        borderRadius: 9,
        border: answered
          ? '1px solid rgba(110, 231, 183, 0.34)'
          : '1px solid rgba(125, 211, 252, 0.28)',
        background: answered ? 'rgba(110, 231, 183, 0.06)' : 'rgba(15, 23, 42, 0.42)',
        display: 'flex',
        flexDirection: 'column',
        gap: 6,
      }}
    >
      <div style={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between', gap: 6 }}>
        <div style={{ fontSize: 11.5, fontWeight: 600, color: 'var(--dw-ink, #f8fafc)' }}>
          {block.question}
        </div>
        {block.superseded && !answered ? (
          <span style={{ fontSize: 9.5, color: 'var(--dw-muted, #94a3b8)' }}>Superseded</span>
        ) : null}
      </div>

      {block.subtitle ? (
        <div style={{ fontSize: 10.5, color: 'var(--dw-muted, #94a3b8)', lineHeight: 1.35 }}>
          {block.subtitle}
        </div>
      ) : null}

      {answered && block.answer ? (
        <div
          data-testid={`thread-prompt-answered-${block.promptId}`}
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 6,
            padding: '4px 7px',
            borderRadius: 7,
            background: 'rgba(110, 231, 183, 0.12)',
            color: 'var(--dw-canvas-green, #6ee7b7)',
            fontSize: 11,
            fontWeight: 550,
          }}
        >
          <span>✓</span>
          <span>
            {block.answer.actorName}: {answeredSummary}
          </span>
        </div>
      ) : null}

      {!locked && options.length > 0 ? (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
          {options.map((opt) => {
            const isSelected = selectedIds.includes(opt.id);
            const imgUrl = opt.blob && resolveBlobUrl ? resolveBlobUrl(opt.blob.sha256) : null;
            return (
              <button
                key={opt.id}
                type="button"
                data-testid={`thread-prompt-opt-${block.promptId}-${opt.id}`}
                disabled={!onAnswerPrompt}
                onClick={() => toggleOption(opt.id)}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 7,
                  width: '100%',
                  textAlign: 'left',
                  padding: '6px 8px',
                  borderRadius: 7,
                  border: isSelected
                    ? '1px solid rgba(110, 231, 183, 0.55)'
                    : '1px solid rgba(255,255,255,0.12)',
                  background: isSelected
                    ? 'rgba(110, 231, 183, 0.14)'
                    : 'rgba(255,255,255,0.03)',
                  color: 'var(--dw-ink, #f8fafc)',
                  fontSize: 11.5,
                  cursor: onAnswerPrompt ? 'pointer' : 'default',
                }}
              >
                {opt.swatch ? (
                  <span
                    aria-hidden="true"
                    style={{
                      width: 14,
                      height: 14,
                      borderRadius: 4,
                      background: opt.swatch,
                      border: '1px solid rgba(255,255,255,0.28)',
                      flexShrink: 0,
                    }}
                  />
                ) : null}
                {opt.palette && opt.palette.length > 0 ? (
                  <span
                    aria-hidden="true"
                    style={{ display: 'inline-flex', gap: 2, flexShrink: 0 }}
                  >
                    {opt.palette.slice(0, 5).map((hex, i) => (
                      <span
                        key={`${opt.id}-pal-${i}`}
                        style={{
                          width: 10,
                          height: 14,
                          borderRadius: 3,
                          background: hex,
                          border: '1px solid rgba(255,255,255,0.2)',
                        }}
                      />
                    ))}
                  </span>
                ) : null}
                {imgUrl ? (
                  <img
                    src={imgUrl}
                    alt={opt.label}
                    style={{
                      width: 24,
                      height: 24,
                      borderRadius: 4,
                      objectFit: 'cover',
                      flexShrink: 0,
                    }}
                  />
                ) : null}
                <span style={{ display: 'flex', flexDirection: 'column', gap: 1, minWidth: 0, flex: 1 }}>
                  <span style={{ fontWeight: 550 }}>{opt.label}</span>
                  {opt.detail ? (
                    <span style={{ fontSize: 10, color: 'var(--dw-muted, #94a3b8)' }}>
                      {opt.detail}
                    </span>
                  ) : null}
                </span>
                {isMulti ? (
                  <span style={{ fontSize: 11, color: isSelected ? '#6ee7b7' : '#64748b' }}>
                    {isSelected ? '☑' : '☐'}
                  </span>
                ) : null}
              </button>
            );
          })}
        </div>
      ) : null}

      {!locked && isSlider && block.slider ? (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <input
              type="range"
              min={block.slider.min}
              max={block.slider.max}
              step={block.slider.step ?? 1}
              value={sliderValue}
              onChange={(e) => setSliderValue(Number(e.target.value))}
              style={{ flex: 1 }}
            />
            <span style={{ fontSize: 11, fontWeight: 600, minWidth: 34, textAlign: 'right' }}>
              {sliderValue}
            </span>
          </div>
          {block.slider.minLabel || block.slider.maxLabel ? (
            <div
              style={{
                display: 'flex',
                justifyContent: 'space-between',
                fontSize: 9.5,
                color: 'var(--dw-muted, #94a3b8)',
              }}
            >
              <span>{block.slider.minLabel ?? ''}</span>
              <span>{block.slider.maxLabel ?? ''}</span>
            </div>
          ) : null}
          {onAnswerPrompt ? (
            <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
              <RoomActionBtn
                accent
                root={{ onClick: () => submitAnswer({ value: sliderValue }) }}
              >
                Apply ({sliderValue})
              </RoomActionBtn>
            </div>
          ) : null}
        </div>
      ) : null}

      {!locked && isMulti && options.length > 0 && onAnswerPrompt ? (
        <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 6 }}>
          <RoomActionBtn
            accent={selectedIds.length > 0}
            root={{
              disabled: selectedIds.length === 0,
              onClick: () => submitAnswer({ selectedIds }),
            }}
          >
            Submit ({selectedIds.length})
          </RoomActionBtn>
        </div>
      ) : null}

      {!locked && block.allowCustom && onAnswerPrompt ? (
        <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
          <input
            type="text"
            value={customNote}
            placeholder="Or describe your own…"
            onChange={(e) => setCustomNote(e.target.value)}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === 'Enter' && customNote.trim()) {
                e.preventDefault();
                submitAnswer({ note: customNote.trim() });
                setCustomNote('');
              }
            }}
            style={{
              flex: 1,
              minWidth: 0,
              height: 24,
              padding: '0 7px',
              borderRadius: 6,
              border: '1px solid rgba(255,255,255,0.14)',
              background: 'rgba(0,0,0,0.24)',
              color: 'var(--dw-ink, #f8fafc)',
              fontSize: 11,
              outline: 'none',
            }}
          />
          <RoomActionBtn
            root={{
              disabled: !customNote.trim(),
              onClick: () => {
                if (!customNote.trim()) return;
                submitAnswer({ note: customNote.trim() });
                setCustomNote('');
              },
            }}
          >
            Send
          </RoomActionBtn>
        </div>
      ) : null}

      {!locked && block.defaultIds && block.defaultIds.length > 0 && onAnswerPrompt ? (
        <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
          <button
            type="button"
            onClick={() => submitAnswer({ selectedIds: block.defaultIds })}
            style={{
              border: 'none',
              background: 'transparent',
              color: 'var(--dw-muted, #94a3b8)',
              fontSize: 10,
              cursor: 'pointer',
              padding: '1px 2px',
              textDecoration: 'underline',
            }}
          >
            Use defaults
          </button>
        </div>
      ) : null}
    </div>
  );
}

function GalleryBlockCard({
  entryId,
  block,
  resolveBlobUrl,
  onSelectGallery,
}: {
  entryId: string;
  block: Extract<ThreadViewBlock, { type: 'gallery' }>;
  resolveBlobUrl?: (sha256: string) => string;
  onSelectGallery?: ThreadViewProps['onSelectGallery'];
}) {
  const selectable = block.selectable !== false && Boolean(onSelectGallery);
  return (
    <div
      data-testid={`thread-gallery-${block.galleryId}`}
      style={{
        marginTop: 6,
        display: 'flex',
        flexDirection: 'column',
        gap: 5,
      }}
    >
      {block.title ? (
        <div style={{ fontSize: 11, fontWeight: 600, color: 'var(--dw-muted, #94a3b8)' }}>
          {block.title}
        </div>
      ) : null}
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(2, minmax(0, 1fr))',
          gap: 6,
        }}
      >
        {block.items.map((item) => {
          const selected = block.selectedId === item.id;
          const imgUrl =
            item.url ?? (item.blob && resolveBlobUrl ? resolveBlobUrl(item.blob.sha256) : null);
          return (
            <button
              key={item.id}
              type="button"
              data-testid={`thread-gallery-item-${block.galleryId}-${item.id}`}
              disabled={!selectable}
              onClick={() => onSelectGallery?.(entryId, block.galleryId, item.id)}
              style={{
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'stretch',
                gap: 4,
                padding: 5,
                borderRadius: 8,
                border: selected
                  ? '1.5px solid rgba(110, 231, 183, 0.75)'
                  : '1px solid rgba(255,255,255,0.12)',
                background: selected
                  ? 'rgba(110, 231, 183, 0.1)'
                  : 'rgba(255,255,255,0.03)',
                color: 'var(--dw-ink, #f8fafc)',
                textAlign: 'left',
                cursor: selectable ? 'pointer' : 'default',
              }}
            >
              {imgUrl ? (
                <img
                  src={imgUrl}
                  alt={item.label}
                  style={{
                    width: '100%',
                    height: 64,
                    borderRadius: 5,
                    objectFit: 'cover',
                    background: 'rgba(0,0,0,0.2)',
                  }}
                />
              ) : null}
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 4 }}>
                <span style={{ fontSize: 11, fontWeight: 600, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                  {item.label}
                </span>
                {selected ? (
                  <span style={{ fontSize: 10, color: '#6ee7b7', flexShrink: 0 }}>✓</span>
                ) : null}
              </div>
              {item.detail ? (
                <span style={{ fontSize: 9.5, color: 'var(--dw-muted, #94a3b8)', lineHeight: 1.3 }}>
                  {item.detail}
                </span>
              ) : null}
            </button>
          );
        })}
      </div>
    </div>
  );
}

function EntryRichBody({
  entry,
  resolveBlobUrl,
  onAnswerPrompt,
  onSelectGallery,
  onReact,
}: {
  entry: ThreadViewEntry;
  resolveBlobUrl?: (sha256: string) => string;
  onAnswerPrompt?: ThreadViewProps['onAnswerPrompt'];
  onSelectGallery?: ThreadViewProps['onSelectGallery'];
  onReact?: ThreadViewProps['onReact'];
}) {
  const reactions = entry.reactions ? Object.entries(entry.reactions).filter(([, list]) => list.length > 0) : [];
  const hasAttachments = Boolean(entry.attachments && entry.attachments.length > 0);
  const hasBlocks = Boolean(entry.blocks && entry.blocks.length > 0);

  return (
    <>
      {hasAttachments ? (
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, marginTop: 5 }}>
          {entry.attachments!.map((blob) => (
            <AttachmentChip
              key={`att-${entry.id}-${blob.sha256}`}
              blob={blob}
              resolveBlobUrl={resolveBlobUrl}
            />
          ))}
        </div>
      ) : null}
      {hasBlocks
        ? entry.blocks!.map((block, idx) => {
            if (block.type === 'attachment') {
              return (
                <div key={`blk-${entry.id}-${idx}`} style={{ marginTop: 5 }}>
                  <AttachmentChip
                    blob={block.blob}
                    intent={block.intent}
                    resolveBlobUrl={resolveBlobUrl}
                  />
                </div>
              );
            }
            if (block.type === 'prompt') {
              return (
                <PromptBlockCard
                  key={`blk-${entry.id}-${block.promptId}`}
                  entryId={entry.id}
                  block={block}
                  resolveBlobUrl={resolveBlobUrl}
                  onAnswerPrompt={onAnswerPrompt}
                />
              );
            }
            if (block.type === 'gallery') {
              return (
                <GalleryBlockCard
                  key={`blk-${entry.id}-${block.galleryId}`}
                  entryId={entry.id}
                  block={block}
                  resolveBlobUrl={resolveBlobUrl}
                  onSelectGallery={onSelectGallery}
                />
              );
            }
            if (block.type === 'filmstrip') {
              return (
                <div
                  key={`blk-${entry.id}-${idx}`}
                  data-testid={`thread-filmstrip-${entry.id}-${idx}`}
                  style={{ marginTop: 6, display: 'flex', flexDirection: 'column', gap: 4 }}
                >
                  {block.title ? (
                    <span style={{ fontSize: 10.5, color: 'var(--dw-muted, #94a3b8)' }}>
                      {block.title}
                    </span>
                  ) : null}
                  <div style={{ display: 'flex', gap: 4, overflowX: 'auto' }}>
                    {block.frames.map((frame, fIdx) => {
                      const url = resolveBlobUrl ? resolveBlobUrl(frame.sha256) : null;
                      return url ? (
                        <img
                          key={`fs-${frame.sha256}-${fIdx}`}
                          src={url}
                          alt={frame.name}
                          style={{
                            width: 56,
                            height: 40,
                            borderRadius: 5,
                            objectFit: 'cover',
                            flexShrink: 0,
                            border: '1px solid rgba(255,255,255,0.12)',
                          }}
                        />
                      ) : (
                        <AttachmentChip
                          key={`fs-${frame.sha256}-${fIdx}`}
                          blob={frame}
                          resolveBlobUrl={resolveBlobUrl}
                        />
                      );
                    })}
                  </div>
                </div>
              );
            }
            return null;
          })
        : null}
      {reactions.length > 0 ? (
        <div
          data-testid={`thread-reactions-${entry.id}`}
          style={{ display: 'flex', flexWrap: 'wrap', gap: 4, marginTop: 5 }}
        >
          {reactions.map(([emoji, principals]) => (
            <button
              key={`rx-${entry.id}-${emoji}`}
              type="button"
              disabled={!onReact}
              onClick={() => onReact?.(entry.id, emoji)}
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 4,
                padding: '1px 6px',
                borderRadius: 999,
                border: '1px solid rgba(255,255,255,0.14)',
                background: 'rgba(255,255,255,0.05)',
                color: 'var(--dw-ink, #f8fafc)',
                fontSize: 10.5,
                cursor: onReact ? 'pointer' : 'default',
              }}
            >
              <span>{emoji}</span>
              <span style={{ color: 'var(--dw-muted, #94a3b8)' }}>{principals.length}</span>
            </button>
          ))}
        </div>
      ) : null}
    </>
  );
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
            maxHeight: isPopover ? 210 : undefined,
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
                    entry={entry}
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
                  entry={entry}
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

      {/* Inline reply composer */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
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

      {/* Footer Resolve / Reopen */}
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
