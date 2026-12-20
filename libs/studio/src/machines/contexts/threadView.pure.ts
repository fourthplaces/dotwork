import type { ThreadViewBlobRef, ThreadViewBlock } from '@dotwork/ui/metal';
import {
  defineThreadViewPure,
  type RichPromptDraftEntry,
  type ThreadViewFlowData,
  type TvMessageView,
  type TvRichAttachmentChipView,
  type TvRichBlockRowView,
  type TvRichReactionPillView,
  type TvStepView,
} from './threadView.gen.ts';

const QUICK_EMOJIS = ['👍', '🔥', '👀'] as const;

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

function resolveBlobTemplate(template: string, sha256: string): string {
  if (!template || !sha256) return '';
  return template.replace('__SHA__', sha256);
}

function getOrInitPromptDraft(
  drafts: readonly RichPromptDraftEntry[],
  block: Extract<ThreadViewBlock, { type: 'prompt' }>,
): RichPromptDraftEntry {
  const hit = drafts.find((x) => x.promptId === block.promptId);
  if (hit) return hit;
  return {
    promptId: block.promptId,
    selectedIds: [...(block.defaultIds ?? [])],
    sliderValue: block.slider ? (block.slider.defaultValue ?? block.slider.min) : null,
    customNote: '',
  };
}

function upsertPromptDraft(
  drafts: readonly RichPromptDraftEntry[],
  next: RichPromptDraftEntry,
): RichPromptDraftEntry[] {
  const idx = drafts.findIndex((x) => x.promptId === next.promptId);
  if (idx === -1) return [...drafts, next];
  const copy = [...drafts];
  copy[idx] = next;
  return copy;
}

type MutableBlockRow = { -readonly [K in keyof TvRichBlockRowView]: TvRichBlockRowView[K] };

function makeAttachmentChip(
  id: string,
  blob: ThreadViewBlobRef,
  intent: string | null | undefined,
  blobUrlTemplate: string,
): TvRichAttachmentChipView {
  const url = resolveBlobTemplate(blobUrlTemplate, blob.sha256);
  const hasImage = Boolean(blob.mediaType.startsWith('image/') && url);
  return {
    id,
    testId: `thread-attachment-${blob.sha256.slice(0, 8)}`,
    name: blob.name,
    detailText: `${intent ? `${intent} · ` : ''}${formatByteSize(blob.size)}`,
    imageUrl: hasImage ? url : '',
    hasImage,
  };
}

function makeEmptyBlock(
  id: string,
  kind: TvRichBlockRowView['blockKind']['kind'],
  entryId: string,
  testId: string,
): MutableBlockRow {
  return {
    id,
    blockKind: { kind },
    entryId,
    testId,
    chips: [],
    promptId: '',
    question: '',
    subtitle: '',
    answeredTestId: '',
    answerText: '',
    sliderMin: '0',
    sliderMax: '100',
    sliderStep: '1',
    sliderValueStr: '0',
    sliderReadout: '0',
    sliderMinLabel: '',
    sliderMaxLabel: '',
    applyLabel: 'Apply (0)',
    submitLabel: 'Submit (0)',
    customNote: '',
    isSuperseded: false,
    hasSubtitle: false,
    isAnswered: false,
    showOptions: false,
    showSlider: false,
    hasSliderEnds: false,
    canApplySlider: false,
    showMultiSubmit: false,
    canSubmitMulti: false,
    multiSubmitDisabled: true,
    showCustomInput: false,
    canSendCustom: false,
    sendCustomDisabled: true,
    showUseDefaults: false,
    options: [],
    galleryId: '',
    title: '',
    hasTitle: false,
    galleryItems: [],
    frames: [],
    metaText: '',
    hasMeta: false,
    blobUrl: '',
    hasBlobUrl: false,
    hasSvg: false,
    svgData: null,
    pills: [],
  };
}

function projectRichBlocks(
  entryId: string,
  attachments: readonly ThreadViewBlobRef[] | undefined,
  blocks: readonly ThreadViewBlock[] | undefined,
  reactions: Record<string, string[]> | undefined,
  drafts: readonly RichPromptDraftEntry[],
  blobUrlTemplate: string,
  caps: { canAnswerPrompt: boolean; canSelectGallery: boolean; canReact: boolean },
): TvRichBlockRowView[] {
  const out: TvRichBlockRowView[] = [];
  if (attachments && attachments.length > 0) {
    const row = makeEmptyBlock(`${entryId}:atts`, 'attachments', entryId, '');
    row.chips = attachments.map((b, i) =>
      makeAttachmentChip(`${entryId}:att:${i}:${b.sha256}`, b, null, blobUrlTemplate),
    );
    out.push(row);
  }
  if (blocks && blocks.length > 0) {
    blocks.forEach((block, idx) => {
      if (block.type === 'attachment') {
        const row = makeEmptyBlock(`${entryId}:blk:att:${idx}`, 'attachments', entryId, '');
        row.chips = [
          makeAttachmentChip(
            `${entryId}:blk:att:${idx}:${block.blob.sha256}`,
            block.blob,
            block.intent,
            blobUrlTemplate,
          ),
        ];
        out.push(row);
      } else if (block.type === 'prompt') {
        const isMulti = Boolean(block.multiSelect || block.kind === 'multiSelect');
        const isSlider = Boolean(block.kind === 'slider' || block.slider);
        const answered = Boolean(block.answer);
        const locked = answered || Boolean(block.superseded);
        const options = block.options ?? [];
        const local = getOrInitPromptDraft(drafts, block);
        const sliderVal = local.sliderValue ?? block.slider?.defaultValue ?? block.slider?.min ?? 0;
        const row = makeEmptyBlock(
          `${entryId}:blk:prompt:${block.promptId}`,
          'prompt',
          entryId,
          `thread-prompt-${block.promptId}`,
        );
        row.promptId = block.promptId;
        row.question = block.question;
        row.subtitle = block.subtitle ?? '';
        row.hasSubtitle = Boolean(block.subtitle);
        row.isSuperseded = Boolean(block.superseded && !answered);
        row.isAnswered = answered;
        row.answeredTestId = `thread-prompt-answered-${block.promptId}`;
        if (answered && block.answer) {
          const parts: string[] = [];
          if (block.answer.selectedIds?.length) {
            parts.push(
              block.answer.selectedIds
                .map((id) => options.find((o) => o.id === id)?.label ?? id)
                .join(', '),
            );
          }
          if (block.answer.value != null) parts.push(String(block.answer.value));
          if (block.answer.note) parts.push(block.answer.note);
          row.answerText = `✓ ${block.answer.actorName}: ${parts.join(' · ') || 'Submitted'}`;
        }
        row.showOptions = !locked && options.length > 0;
        row.options = row.showOptions
          ? options.map((opt) => {
              const isSelected = local.selectedIds.includes(opt.id);
              const imgUrl = opt.blob ? resolveBlobTemplate(blobUrlTemplate, opt.blob.sha256) : '';
              const pal = opt.palette ?? [];
              const sw1 = opt.swatch ?? pal[0] ?? 'transparent';
              const sw2 = opt.swatch ? (pal[0] ?? 'transparent') : (pal[1] ?? 'transparent');
              const sw3 = opt.swatch ? (pal[1] ?? 'transparent') : (pal[2] ?? 'transparent');
              const sw4 = opt.swatch ? (pal[2] ?? 'transparent') : (pal[3] ?? 'transparent');
              const sw5 = opt.swatch ? (pal[3] ?? 'transparent') : (pal[4] ?? 'transparent');
              return {
                id: `${entryId}:opt:${block.promptId}:${opt.id}`,
                entryId,
                promptId: block.promptId,
                optionId: opt.id,
                testId: `thread-prompt-opt-${block.promptId}-${opt.id}`,
                label: opt.label,
                detail: opt.detail ?? '',
                swatchColor: sw1,
                swatchColor2: sw2,
                swatchColor3: sw3,
                swatchColor4: sw4,
                swatchColor5: sw5,
                imageUrl: imgUrl,
                isSelected,
                isMulti,
                hasSwatch: sw1 !== 'transparent',
                hasSwatch2: sw2 !== 'transparent',
                hasSwatch3: sw3 !== 'transparent',
                hasSwatch4: sw4 !== 'transparent',
                hasSwatch5: sw5 !== 'transparent',
                hasImage: Boolean(imgUrl),
                hasDetail: Boolean(opt.detail),
                disabled: !caps.canAnswerPrompt,
              };
            })
          : [];
        row.showSlider = Boolean(!locked && isSlider && block.slider);
        if (block.slider) {
          row.sliderMin = String(block.slider.min);
          row.sliderMax = String(block.slider.max);
          row.sliderStep = String(block.slider.step ?? 1);
          row.sliderValueStr = String(sliderVal);
          row.sliderReadout = String(sliderVal);
          row.sliderMinLabel = block.slider.minLabel ?? '';
          row.sliderMaxLabel = block.slider.maxLabel ?? '';
          row.hasSliderEnds = Boolean(block.slider.minLabel || block.slider.maxLabel);
          row.applyLabel = `Apply (${sliderVal})`;
          row.canApplySlider = caps.canAnswerPrompt;
        }
        row.showMultiSubmit = Boolean(!locked && isMulti && options.length > 0 && caps.canAnswerPrompt);
        row.canSubmitMulti = local.selectedIds.length > 0;
        row.multiSubmitDisabled = !row.canSubmitMulti;
        row.submitLabel = `Submit (${local.selectedIds.length})`;
        row.showCustomInput = Boolean(!locked && block.allowCustom && caps.canAnswerPrompt);
        row.customNote = local.customNote;
        row.canSendCustom = Boolean(local.customNote.trim());
        row.sendCustomDisabled = !row.canSendCustom;
        row.showUseDefaults = Boolean(!locked && block.defaultIds?.length && caps.canAnswerPrompt);
        out.push(row);
      } else if (block.type === 'gallery') {
        const selectable = block.selectable !== false && caps.canSelectGallery;
        const row = makeEmptyBlock(
          `${entryId}:blk:gal:${block.galleryId}`,
          'gallery',
          entryId,
          `thread-gallery-${block.galleryId}`,
        );
        row.galleryId = block.galleryId;
        row.title = block.title ?? '';
        row.hasTitle = Boolean(block.title);
        row.galleryItems = block.items.map((item) => {
          const imgUrl =
            item.url ?? (item.blob ? resolveBlobTemplate(blobUrlTemplate, item.blob.sha256) : '');
          return {
            id: `${entryId}:gal:${block.galleryId}:${item.id}`,
            entryId,
            galleryId: block.galleryId,
            itemId: item.id,
            testId: `thread-gallery-item-${block.galleryId}-${item.id}`,
            label: item.label,
            detail: item.detail ?? '',
            imageUrl: imgUrl,
            selected: block.selectedId === item.id,
            hasImage: Boolean(imgUrl),
            hasDetail: Boolean(item.detail),
            disabled: !selectable,
          };
        });
        out.push(row);
      } else if (block.type === 'filmstrip') {
        const row = makeEmptyBlock(
          `${entryId}:blk:film:${idx}`,
          'filmstrip',
          entryId,
          `thread-filmstrip-${entryId}-${idx}`,
        );
        row.title = block.title ?? '';
        row.hasTitle = Boolean(block.title);
        row.frames = block.frames.map((f, fi) => {
          const url = resolveBlobTemplate(blobUrlTemplate, f.sha256);
          return {
            id: `${entryId}:film:${idx}:${fi}:${f.sha256}`,
            name: f.name,
            imageUrl: url,
            detailText: formatByteSize(f.size),
            hasImage: Boolean(url),
          };
        });
        out.push(row);
      } else if (block.type === 'doodle') {
        const arrowCount = block.strokes.filter((s) => s.kind === 'arrow').length;
        const strokeCount = block.strokes.length - arrowCount;
        const blobUrl = block.blob ? resolveBlobTemplate(blobUrlTemplate, block.blob.sha256) : '';
        const metaText = [
          strokeCount > 0 ? `${strokeCount} sketch` : '',
          arrowCount > 0 ? `${arrowCount} motion` : '',
        ]
          .filter(Boolean)
          .join(' · ');
        const row = makeEmptyBlock(
          `${entryId}:blk:doodle:${block.doodleId}`,
          'doodle',
          entryId,
          `thread-doodle-${block.doodleId}`,
        );
        row.title = block.title || 'Canvas Doodle';
        row.metaText = metaText;
        row.hasMeta = Boolean(metaText);
        row.blobUrl = blobUrl;
        row.hasBlobUrl = Boolean(blobUrl);
        row.hasSvg = !blobUrl && block.strokes.length > 0;
        row.svgData = row.hasSvg ? { strokes: block.strokes } : null;
        out.push(row);
      }
    });
  }
  const reactionEntries = reactions
    ? Object.entries(reactions).filter(([, list]) => list.length > 0)
    : [];
  if (reactionEntries.length > 0 || caps.canReact) {
    const row = makeEmptyBlock(`${entryId}:rx`, 'reactions', entryId, `thread-reactions-${entryId}`);
    const pills: TvRichReactionPillView[] = [];
    for (const [emoji, principals] of reactionEntries) {
      pills.push({
        id: `${entryId}:rx:${emoji}`,
        entryId,
        emoji,
        label: `${emoji} ${principals.length}`,
        testId: '',
        title: `React with ${emoji}`,
        isQuick: false,
        disabled: !caps.canReact,
      });
    }
    if (caps.canReact) {
      for (const emoji of QUICK_EMOJIS) {
        if (reactionEntries.some(([existing]) => existing === emoji)) continue;
        pills.push({
          id: `${entryId}:qrx:${emoji}`,
          entryId,
          emoji,
          label: emoji,
          testId: `thread-quick-react-${entryId}-${emoji}`,
          title: `React with ${emoji}`,
          isQuick: true,
          disabled: false,
        });
      }
    }
    row.pills = pills;
    out.push(row);
  }
  return out;
}

function findPromptBlock(
  d: ThreadViewFlowData,
  entryId: string,
  promptId: string,
): Extract<ThreadViewBlock, { type: 'prompt' }> | null {
  for (const e of d.entries) {
    if (entryId && e.id !== entryId) continue;
    for (const b of e.blocks ?? []) {
      if (b.type === 'prompt' && b.promptId === promptId) return b;
    }
  }
  for (const e of d.entries) {
    for (const b of e.blocks ?? []) {
      if (b.type === 'prompt' && b.promptId === promptId) return b;
    }
  }
  return null;
}

function clearPromptEmits(d: ThreadViewFlowData): void {
  d.emitEntryId = '';
  d.emitPromptId = '';
  d.emitSelectedIds = [];
  d.emitPromptValue = null;
  d.emitPromptNote = null;
}

export const threadViewPure = defineThreadViewPure({
  flow: {
    ready: {
      synced(_st, ev, data) {
        if (ev.threadId !== data.threadId) {
          data.draft = '';
          data.stepsExpanded = false;
          data.promptDrafts = [];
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
        data.blobUrlTemplate = ev.blobUrlTemplate;
        data.canAnswerPrompt = ev.canAnswerPrompt;
        data.canSelectGallery = ev.canSelectGallery;
        data.canReact = ev.canReact;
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

      promptOptionClicked(_st, ev, next, data) {
        clearPromptEmits(data);
        const blk = findPromptBlock(data, ev.entryId, ev.promptId);
        if (!blk || blk.answer || blk.superseded || !data.canAnswerPrompt) {
          return next.stay();
        }
        if (!ev.isMulti) {
          data.emitEntryId = ev.entryId;
          data.emitPromptId = ev.promptId;
          data.emitSelectedIds = [ev.optionId];
          return next.stay();
        }
        const cur = getOrInitPromptDraft(data.promptDrafts, blk);
        const nextIds = cur.selectedIds.includes(ev.optionId)
          ? cur.selectedIds.filter((id) => id !== ev.optionId)
          : [...cur.selectedIds, ev.optionId];
        data.promptDrafts = upsertPromptDraft(data.promptDrafts, {
          ...cur,
          selectedIds: nextIds,
        });
        return next.stay();
      },

      promptSliderChanged(_st, ev, data) {
        const blk = findPromptBlock(data, '', ev.promptId);
        if (!blk) return;
        const n = Number(ev.value);
        if (!Number.isFinite(n)) return;
        const cur = getOrInitPromptDraft(data.promptDrafts, blk);
        data.promptDrafts = upsertPromptDraft(data.promptDrafts, { ...cur, sliderValue: n });
      },

      promptSliderApplied(_st, ev, next, data) {
        clearPromptEmits(data);
        const blk = findPromptBlock(data, ev.entryId, ev.promptId);
        if (!blk || blk.answer || blk.superseded || !data.canAnswerPrompt) return next.stay();
        const cur = getOrInitPromptDraft(data.promptDrafts, blk);
        data.emitEntryId = ev.entryId;
        data.emitPromptId = ev.promptId;
        data.emitPromptValue = cur.sliderValue ?? blk.slider?.defaultValue ?? blk.slider?.min ?? 0;
        return next.stay();
      },

      promptMultiSubmitted(_st, ev, next, data) {
        clearPromptEmits(data);
        const blk = findPromptBlock(data, ev.entryId, ev.promptId);
        if (!blk || blk.answer || blk.superseded || !data.canAnswerPrompt) return next.stay();
        const cur = getOrInitPromptDraft(data.promptDrafts, blk);
        if (cur.selectedIds.length === 0) return next.stay();
        data.emitEntryId = ev.entryId;
        data.emitPromptId = ev.promptId;
        data.emitSelectedIds = [...cur.selectedIds];
        return next.stay();
      },

      promptCustomInput(_st, ev, data) {
        const blk = findPromptBlock(data, '', ev.promptId);
        if (!blk) return;
        const cur = getOrInitPromptDraft(data.promptDrafts, blk);
        data.promptDrafts = upsertPromptDraft(data.promptDrafts, { ...cur, customNote: ev.value });
      },

      promptCustomSubmitted(_st, ev, next, data) {
        clearPromptEmits(data);
        const blk = findPromptBlock(data, ev.entryId, ev.promptId);
        if (!blk || blk.answer || blk.superseded || !data.canAnswerPrompt) return next.stay();
        const cur = getOrInitPromptDraft(data.promptDrafts, blk);
        const clean = cur.customNote.trim();
        if (!clean) return next.stay();
        data.promptDrafts = upsertPromptDraft(data.promptDrafts, { ...cur, customNote: '' });
        data.emitEntryId = ev.entryId;
        data.emitPromptId = ev.promptId;
        data.emitPromptNote = clean;
        return next.stay();
      },

      promptDefaultsClicked(_st, ev, next, data) {
        clearPromptEmits(data);
        const blk = findPromptBlock(data, ev.entryId, ev.promptId);
        if (!blk || blk.answer || blk.superseded || !data.canAnswerPrompt || !blk.defaultIds?.length) {
          return next.stay();
        }
        data.emitEntryId = ev.entryId;
        data.emitPromptId = ev.promptId;
        data.emitSelectedIds = [...blk.defaultIds];
        return next.stay();
      },

      galleryItemClicked(_st, ev, next, data) {
        data.emitEntryId = ev.entryId;
        data.emitGalleryId = ev.galleryId;
        data.emitGalleryItemId = ev.itemId;
        return next.stay();
      },

      reactionClicked(_st, ev, next, data) {
        data.emitEntryId = ev.entryId;
        data.emitEmoji = ev.emoji;
        return next.stay();
      },
    },
  },
  views: {
    ui(_st, data) {
      const steps: TvStepView[] = [];
      const messages: TvMessageView[] = [];
      const caps = {
        canAnswerPrompt: data.canAnswerPrompt,
        canSelectGallery: data.canSelectGallery,
        canReact: data.canReact,
      };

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
            richBlocks: [],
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
            richBlocks: projectRichBlocks(
              e.id,
              e.attachments,
              e.blocks,
              e.reactions,
              data.promptDrafts,
              data.blobUrlTemplate,
              caps,
            ),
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
            richBlocks: projectRichBlocks(
              e.id,
              e.attachments,
              e.blocks,
              e.reactions,
              data.promptDrafts,
              data.blobUrlTemplate,
              caps,
            ),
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
        sendDisabled: data.draft.trim().length === 0,
        hasSeenBy: data.seenBy.length > 0,
        canToggleResolve: data.canToggleResolve,
        resolved: data.resolved,
        steps,
        messages,
      };
    },
  },
});
