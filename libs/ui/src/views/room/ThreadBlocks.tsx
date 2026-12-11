// Shared, participant-neutral interactive Room MessageBlock renderers
// (`Prompt`, `Gallery`, `Attachment`, `Filmstrip`, and `Reactions`) built directly on
// Paperclip-authored primitives from `chat-room.pc` (zero `useEffect`, zero `Date.now()`).

import { useState } from 'react';
import { StudioSlider } from '../../primitives/StudioSlider.tsx';
import {
  RoomActionBtn,
  RoomAttachmentChip,
  RoomDoodleCard,
  RoomGalleryCard,
  RoomPromptAnsweredBanner,
  RoomPromptCard,
  RoomPromptOptionBtn,
  RoomReactionPill,
} from '../../studio-ui.dotproj/pc/chat-room.pc.tsx';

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

export type ThreadViewDoodleStroke = {
  id: string;
  kind: 'stroke' | 'arrow' | 'callout';
  authorId: string;
  authorName: string;
  color: string;
  width: number;
  points: Array<[number, number]>;
  label?: string | null;
  document?: string | null;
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
    }
  | {
      type: 'doodle';
      doodleId: string;
      title?: string | null;
      strokes: ThreadViewDoodleStroke[];
      blob?: ThreadViewBlobRef | null;
      document?: string | null;
    };

export type ThreadBlockActionCallbacks = {
  resolveBlobUrl?: (sha256: string) => string;
  onAnswerPrompt?: (
    entryId: string,
    promptId: string,
    answer: { selectedIds?: string[]; value?: number | null; note?: string | null },
  ) => void;
  onSelectGallery?: (entryId: string, galleryId: string, itemId: string) => void;
  onReact?: (entryId: string, emoji: string) => void;
};

function formatByteSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function AttachmentBlockChip({
  blob,
  intent,
  resolveBlobUrl,
}: {
  blob: ThreadViewBlobRef;
  intent?: string | null;
  resolveBlobUrl?: (sha256: string) => string;
}) {
  const isImage = blob.mediaType.startsWith('image/');
  const url = resolveBlobUrl ? resolveBlobUrl(blob.sha256) : '';
  return (
    <RoomAttachmentChip
      root={{ 'data-testid': `thread-attachment-${blob.sha256.slice(0, 8)}` }}
      preview={
        isImage && url ? (
          <img
            src={url}
            alt={blob.name}
            style={{
              width: 28,
              height: 28,
              borderRadius: 5,
              objectFit: 'cover',
              flexShrink: 0,
            }}
          />
        ) : (
          <span style={{ fontSize: 'var(--dw-textSmall, 12px)', color: 'var(--dw-muted, #94a3b8)' }}>📎</span>
        )
      }
      name={blob.name}
      detail={`${intent ? `${intent} · ` : ''}${formatByteSize(blob.size)}`}
    />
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
  onAnswerPrompt?: ThreadBlockActionCallbacks['onAnswerPrompt'];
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
    if (ans.value != null) parts.push(String(ans.value));
    if (ans.note) parts.push(ans.note);
    return parts.join(' · ') || 'Submitted';
  })();

  return (
    <RoomPromptCard
      answered={answered}
      superseded={Boolean(block.superseded) && !answered}
      style={{ marginTop: 6 }}
      root={{ 'data-testid': `thread-prompt-${block.promptId}` }}
      question={block.question}
      meta={block.superseded && !answered ? 'Superseded' : null}
      subtitle={block.subtitle || null}
    >
      {answered && block.answer ? (
        <RoomPromptAnsweredBanner
          root={{ 'data-testid': `thread-prompt-answered-${block.promptId}` }}
        >
          ✓ {block.answer.actorName}: {answeredSummary}
        </RoomPromptAnsweredBanner>
      ) : null}

      {!locked && options.length > 0 ? (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
          {options.map((opt) => {
            const isSelected = selectedIds.includes(opt.id);
            const imgUrl = opt.blob && resolveBlobUrl ? resolveBlobUrl(opt.blob.sha256) : '';
            const hasMedia = Boolean(opt.swatch || (opt.palette && opt.palette.length > 0) || imgUrl);
            return (
              <RoomPromptOptionBtn
                key={opt.id}
                selected={isSelected}
                root={{
                  'data-testid': `thread-prompt-opt-${block.promptId}-${opt.id}`,
                  disabled: !onAnswerPrompt,
                  onClick: () => toggleOption(opt.id),
                }}
                media={
                  hasMedia ? (
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 3, flexShrink: 0 }}>
                      {opt.swatch ? (
                        <span
                          aria-hidden="true"
                          style={{
                            width: 14,
                            height: 14,
                            borderRadius: 4,
                            background: opt.swatch,
                            border: '1px solid rgba(255,255,255,0.28)',
                          }}
                        />
                      ) : null}
                      {opt.palette && opt.palette.length > 0
                        ? opt.palette.slice(0, 5).map((hex, i) => (
                            <span
                              key={`${opt.id}-pal-${i}`}
                              aria-hidden="true"
                              style={{
                                width: 10,
                                height: 14,
                                borderRadius: 3,
                                background: hex,
                                border: '1px solid rgba(255,255,255,0.2)',
                              }}
                            />
                          ))
                        : null}
                      {imgUrl ? (
                        <img
                          src={imgUrl}
                          alt={opt.label}
                          style={{ width: 24, height: 24, borderRadius: 4, objectFit: 'cover' }}
                        />
                      ) : null}
                    </span>
                  ) : null
                }
                label={opt.label}
                detail={opt.detail || null}
                trailing={
                  isMulti ? (
                    <span style={{ fontSize: 'var(--dw-textSmall, 12px)', color: isSelected ? '#6ee7b7' : '#64748b' }}>
                      {isSelected ? '☑' : '☐'}
                    </span>
                  ) : null
                }
              />
            );
          })}
        </div>
      ) : null}

      {!locked && isSlider && block.slider ? (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <StudioSlider
              min={block.slider.min}
              max={block.slider.max}
              step={block.slider.step ?? 1}
              value={sliderValue}
              onChange={(next) => setSliderValue(next)}
              readout={
                <span style={{ fontSize: 'var(--dw-textSmall, 12px)', fontWeight: 600, minWidth: 34, textAlign: 'right' }}>
                  {sliderValue}
                </span>
              }
            />
          </div>
          {block.slider.minLabel || block.slider.maxLabel ? (
            <div
              style={{
                display: 'flex',
                justifyContent: 'space-between',
                fontSize: 'var(--dw-textMicro, 11px)',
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
              border: '1px solid var(--dw-border-strong, rgba(255,255,255,0.14))',
              background: 'rgba(0,0,0,0.24)',
              color: 'var(--dw-ink, #f8fafc)',
              fontSize: 'var(--dw-textSmall, 12px)',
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
              fontSize: 'var(--dw-textMicro, 11px)',
              cursor: 'pointer',
              padding: '1px 2px',
              textDecoration: 'underline',
            }}
          >
            Use defaults
          </button>
        </div>
      ) : null}
    </RoomPromptCard>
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
  onSelectGallery?: ThreadBlockActionCallbacks['onSelectGallery'];
}) {
  const selectable = block.selectable !== false && Boolean(onSelectGallery);
  return (
    <div
      data-testid={`thread-gallery-${block.galleryId}`}
      style={{ marginTop: 6, display: 'flex', flexDirection: 'column', gap: 5 }}
    >
      {block.title ? (
        <div style={{ fontSize: 'var(--dw-textSmall, 12px)', fontWeight: 600, color: 'var(--dw-muted, #94a3b8)' }}>
          {block.title}
        </div>
      ) : null}
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 6 }}>
        {block.items.map((item) => {
          const selected = block.selectedId === item.id;
          const imgUrl =
            item.url ?? (item.blob && resolveBlobUrl ? resolveBlobUrl(item.blob.sha256) : '');
          return (
            <RoomGalleryCard
              key={item.id}
              selected={selected}
              root={{
                'data-testid': `thread-gallery-item-${block.galleryId}-${item.id}`,
                disabled: !selectable,
                onClick: () => onSelectGallery?.(entryId, block.galleryId, item.id),
              }}
              preview={
                imgUrl ? (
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
                ) : null
              }
              label={item.label}
              badge={selected ? <span style={{ fontSize: 'var(--dw-textMicro, 11px)', color: '#6ee7b7' }}>✓</span> : null}
              detail={item.detail || null}
            />
          );
        })}
      </div>
    </div>
  );
}

export function EntryRichBody({
  entryId,
  attachments,
  blocks,
  reactions,
  resolveBlobUrl,
  onAnswerPrompt,
  onSelectGallery,
  onReact,
}: {
  entryId: string;
  attachments?: ThreadViewBlobRef[];
  blocks?: ThreadViewBlock[];
  reactions?: Record<string, string[]>;
} & ThreadBlockActionCallbacks) {
  const reactionEntries = reactions
    ? Object.entries(reactions).filter(([, list]) => list.length > 0)
    : [];
  const hasAttachments = Boolean(attachments && attachments.length > 0);
  const hasBlocks = Boolean(blocks && blocks.length > 0);
  const quickEmojis = ['👍', '🔥', '👀'];

  if (!hasAttachments && !hasBlocks && reactionEntries.length === 0 && !onReact) return null;

  return (
    <>
      {hasAttachments ? (
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, marginTop: 5 }}>
          {attachments!.map((blob) => (
            <AttachmentBlockChip
              key={`att-${entryId}-${blob.sha256}`}
              blob={blob}
              resolveBlobUrl={resolveBlobUrl}
            />
          ))}
        </div>
      ) : null}

      {hasBlocks
        ? blocks!.map((block, idx) => {
            if (block.type === 'attachment') {
              return (
                <div key={`blk-${entryId}-${idx}`} style={{ marginTop: 5 }}>
                  <AttachmentBlockChip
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
                  key={`blk-${entryId}-${block.promptId}`}
                  entryId={entryId}
                  block={block}
                  resolveBlobUrl={resolveBlobUrl}
                  onAnswerPrompt={onAnswerPrompt}
                />
              );
            }
            if (block.type === 'gallery') {
              return (
                <GalleryBlockCard
                  key={`blk-${entryId}-${block.galleryId}`}
                  entryId={entryId}
                  block={block}
                  resolveBlobUrl={resolveBlobUrl}
                  onSelectGallery={onSelectGallery}
                />
              );
            }
            if (block.type === 'filmstrip') {
              return (
                <div
                  key={`blk-${entryId}-${idx}`}
                  data-testid={`thread-filmstrip-${entryId}-${idx}`}
                  style={{ marginTop: 6, display: 'flex', flexDirection: 'column', gap: 4 }}
                >
                  {block.title ? (
                    <span style={{ fontSize: 'var(--dw-textMicro, 11px)', color: 'var(--dw-muted, #94a3b8)' }}>
                      {block.title}
                    </span>
                  ) : null}
                  <div style={{ display: 'flex', gap: 4, overflowX: 'auto' }}>
                    {block.frames.map((frame, fIdx) => {
                      const url = resolveBlobUrl ? resolveBlobUrl(frame.sha256) : '';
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
                        <AttachmentBlockChip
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
            if (block.type === 'doodle') {
              const allPts = block.strokes.flatMap((s) => s.points);
              let minX = Infinity;
              let minY = Infinity;
              let maxX = -Infinity;
              let maxY = -Infinity;
              for (const [px, py] of allPts) {
                if (px < minX) minX = px;
                if (py < minY) minY = py;
                if (px > maxX) maxX = px;
                if (py > maxY) maxY = py;
              }
              const pad = 16;
              const vbX = Number.isFinite(minX) ? minX - pad : 0;
              const vbY = Number.isFinite(minY) ? minY - pad : 0;
              const vbW = Number.isFinite(maxX) ? Math.max(80, maxX - minX + pad * 2) : 200;
              const vbH = Number.isFinite(maxY) ? Math.max(54, maxY - minY + pad * 2) : 100;
              const arrowCount = block.strokes.filter((s) => s.kind === 'arrow').length;
              const strokeCount = block.strokes.length - arrowCount;
              const blobUrl = block.blob && resolveBlobUrl ? resolveBlobUrl(block.blob.sha256) : '';
              const metaText = [
                strokeCount > 0 ? `${strokeCount} sketch` : '',
                arrowCount > 0 ? `${arrowCount} motion` : '',
              ]
                .filter(Boolean)
                .join(' · ');
              return (
                <RoomDoodleCard
                  key={`blk-${entryId}-${block.doodleId}`}
                  style={{ marginTop: 6 }}
                  root={{ 'data-testid': `thread-doodle-${block.doodleId}` }}
                  title={block.title || 'Canvas Doodle'}
                  meta={metaText || null}
                >
                  {blobUrl ? (
                    <img
                      src={blobUrl}
                      alt={block.title || 'Canvas doodle'}
                      style={{ width: '100%', maxHeight: 120, display: 'block', objectFit: 'contain' }}
                    />
                  ) : block.strokes.length > 0 ? (
                    <svg
                      viewBox={`${vbX} ${vbY} ${vbW} ${vbH}`}
                      style={{ width: '100%', height: 92, display: 'block' }}
                    >
                      {block.strokes.map((st) => {
                        if (st.points.length === 0) return null;
                        const ptsAttr = st.points.map(([x, y]) => `${x},${y}`).join(' ');
                        const last = st.points[st.points.length - 1]!;
                        const prev = st.points[Math.max(0, st.points.length - 2)]!;
                        const angle = Math.atan2(last[1] - prev[1], last[0] - prev[0]);
                        const head = Math.max(8, st.width * 3.2);
                        const ax1 = last[0] - head * Math.cos(angle - Math.PI / 6);
                        const ay1 = last[1] - head * Math.sin(angle - Math.PI / 6);
                        const ax2 = last[0] - head * Math.cos(angle + Math.PI / 6);
                        const ay2 = last[1] - head * Math.sin(angle + Math.PI / 6);
                        return (
                          <g key={st.id}>
                            <polyline
                              points={ptsAttr}
                              fill="none"
                              stroke={st.color}
                              strokeWidth={Math.max(2, st.width)}
                              strokeLinecap="round"
                              strokeLinejoin="round"
                              strokeDasharray={st.kind === 'arrow' ? '8 5' : undefined}
                            />
                            {st.kind === 'arrow' && st.points.length >= 2 ? (
                              <polygon
                                points={`${last[0]},${last[1]} ${ax1},${ay1} ${ax2},${ay2}`}
                                fill={st.color}
                              />
                            ) : null}
                          </g>
                        );
                      })}
                    </svg>
                  ) : null}
                </RoomDoodleCard>
              );
            }
            return null;
          })
        : null}

      {reactionEntries.length > 0 || onReact ? (
        <div
          data-testid={`thread-reactions-${entryId}`}
          style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: 4, marginTop: 5 }}
        >
          {reactionEntries.map(([emoji, principals]) => (
            <RoomReactionPill
              key={`rx-${entryId}-${emoji}`}
              root={{
                disabled: !onReact,
                onClick: () => onReact?.(entryId, emoji),
              }}
              emoji={emoji}
              count={String(principals.length)}
            />
          ))}
          {onReact
            ? quickEmojis
                .filter((e) => !reactionEntries.some(([existing]) => existing === e))
                .map((emoji) => (
                  <button
                    key={`qrx-${entryId}-${emoji}`}
                    type="button"
                    data-testid={`thread-quick-react-${entryId}-${emoji}`}
                    title={`React with ${emoji}`}
                    onClick={() => onReact(entryId, emoji)}
                    style={{
                      border: '1px solid transparent',
                      background: 'transparent',
                      padding: '0 4px',
                      borderRadius: 999,
                      fontSize: 'var(--dw-textMicro, 11px)',
                      opacity: 0.45,
                      cursor: 'pointer',
                    }}
                  >
                    {emoji}
                  </button>
                ))
            : null}
        </div>
      ) : null}
    </>
  );
}
