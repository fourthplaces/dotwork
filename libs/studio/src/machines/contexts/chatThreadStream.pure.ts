// Pure state transitions and UI projection for `chatThreadStream.machine`.

import type { ThreadViewBlobRef, ThreadViewBlock } from '@dotwork/ui/metal';
import {
  defineChatThreadStreamPure,
  type ChatThreadStreamFlowData,
  type CtsRichAttachmentChipView,
  type CtsRichBlockRowView,
  type CtsRichReactionPillView,
  type CtsStreamRowView,
  type CtsUiView,
  type RichPromptDraftEntry,
} from './chatThreadStream.gen.ts';

const QUICK_EMOJIS = ['👍', '🔥', '👀'] as const;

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

type MutableBlockRow = { -readonly [K in keyof CtsRichBlockRowView]: CtsRichBlockRowView[K] };

function makeAttachmentChip(
  id: string,
  blob: ThreadViewBlobRef,
  intent: string | null | undefined,
  blobUrlTemplate: string,
): CtsRichAttachmentChipView {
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
  kind: CtsRichBlockRowView['blockKind']['kind'],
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
): CtsRichBlockRowView[] {
  const out: CtsRichBlockRowView[] = [];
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
    const pills: CtsRichReactionPillView[] = [];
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
  d: ChatThreadStreamFlowData,
  entryId: string,
  promptId: string,
): Extract<ThreadViewBlock, { type: 'prompt' }> | null {
  for (const msg of d.messages) {
    if (!entryId || msg.id === entryId) {
      for (const b of msg.blocks ?? []) {
        if (b.type === 'prompt' && b.promptId === promptId) return b;
      }
    }
    for (const rep of msg.replies) {
      if (!entryId || rep.id === entryId) {
        for (const b of rep.blocks ?? []) {
          if (b.type === 'prompt' && b.promptId === promptId) return b;
        }
      }
    }
  }
  return null;
}

function clearPromptEmits(d: ChatThreadStreamFlowData): void {
  d.emitEntryId = '';
  d.emitPromptId = '';
  d.emitSelectedIds = [];
  d.emitPromptValue = null;
  d.emitPromptNote = null;
}

export const chatThreadStreamPure = defineChatThreadStreamPure({
  flow: {
    ready: {
      synced(_st, ev, d) {
        d.messages = ev.messages;
        d.projectSources = ev.projectSources;
        d.liveProposalItems = ev.liveProposalItems;
        d.liveProposalActiveId = ev.liveProposalActiveId;
        d.canUndoEdit = ev.canUndoEdit;
        d.doodleStrokeCount = ev.doodleStrokeCount;
        d.hasPinResolve = ev.hasPinResolve;
        d.pinResolved = ev.pinResolved;
        d.pinClaimedBy = ev.pinClaimedBy;
        d.blobUrlTemplate = ev.blobUrlTemplate;
        d.canAnswerPrompt = ev.canAnswerPrompt;
        d.canSelectGallery = ev.canSelectGallery;
        d.canReact = ev.canReact;
        d.canOpenLightbox = ev.canOpenLightbox;
        d.canClearDoodles = ev.canClearDoodles;
        d.canUndoAction = ev.canUndoAction;
      },

      pinResolveToggled(_st, _ev, next) {
        return next.stay();
      },
      proposalsDismissed(_st, _ev, next) {
        return next.stay();
      },
      proposalPreviewClicked(_st, ev, next, d) {
        d.emitProposalId = ev.active ? null : ev.id;
        return next.stay();
      },
      proposalKeepClicked(_st, ev, next, d) {
        d.emitKeepProposalId = ev.id;
        return next.stay();
      },
      sourceClicked(_st, ev, next, d) {
        d.emitUrl = ev.url;
        d.emitLabel = ev.label;
        d.emitLightboxChoiceId = null;
        d.emitLightboxPicked = false;
        return next.stay();
      },
      choicePickClicked(_st, ev, next, d) {
        d.emitChoiceId = ev.choiceId;
        return next.stay();
      },
      choiceExpandClicked(_st, ev, next, d) {
        d.emitUrl = ev.url;
        d.emitLabel = ev.label;
        d.emitLightboxChoiceId = ev.choiceId || null;
        d.emitLightboxPicked = Boolean(ev.selected);
        return next.stay();
      },
      quickReplyClicked(_st, ev, next, d) {
        d.emitPrompt = ev.prompt;
        return next.stay();
      },
      clearSketchClicked(_st, _ev, next) {
        return next.stay();
      },
      undoEditClicked(_st, _ev, next) {
        return next.stay();
      },

      promptOptionClicked(_st, ev, next, d) {
        clearPromptEmits(d);
        const blk = findPromptBlock(d, ev.entryId, ev.promptId);
        if (!blk || blk.answer || blk.superseded || !d.canAnswerPrompt) return next.stay();
        if (!ev.isMulti) {
          d.emitEntryId = ev.entryId;
          d.emitPromptId = ev.promptId;
          d.emitSelectedIds = [ev.optionId];
          return next.stay();
        }
        const cur = getOrInitPromptDraft(d.promptDrafts, blk);
        const nextIds = cur.selectedIds.includes(ev.optionId)
          ? cur.selectedIds.filter((id) => id !== ev.optionId)
          : [...cur.selectedIds, ev.optionId];
        d.promptDrafts = upsertPromptDraft(d.promptDrafts, {
          ...cur,
          selectedIds: nextIds,
        });
        return next.stay();
      },

      promptSliderChanged(_st, ev, d) {
        const blk = findPromptBlock(d, '', ev.promptId);
        if (!blk) return;
        const n = Number(ev.value);
        if (!Number.isFinite(n)) return;
        const cur = getOrInitPromptDraft(d.promptDrafts, blk);
        d.promptDrafts = upsertPromptDraft(d.promptDrafts, { ...cur, sliderValue: n });
      },

      promptSliderApplied(_st, ev, next, d) {
        clearPromptEmits(d);
        const blk = findPromptBlock(d, ev.entryId, ev.promptId);
        if (!blk || blk.answer || blk.superseded || !d.canAnswerPrompt) return next.stay();
        const cur = getOrInitPromptDraft(d.promptDrafts, blk);
        d.emitEntryId = ev.entryId;
        d.emitPromptId = ev.promptId;
        d.emitPromptValue = cur.sliderValue ?? blk.slider?.defaultValue ?? blk.slider?.min ?? 0;
        return next.stay();
      },

      promptMultiSubmitted(_st, ev, next, d) {
        clearPromptEmits(d);
        const blk = findPromptBlock(d, ev.entryId, ev.promptId);
        if (!blk || blk.answer || blk.superseded || !d.canAnswerPrompt) return next.stay();
        const cur = getOrInitPromptDraft(d.promptDrafts, blk);
        if (cur.selectedIds.length === 0) return next.stay();
        d.emitEntryId = ev.entryId;
        d.emitPromptId = ev.promptId;
        d.emitSelectedIds = [...cur.selectedIds];
        return next.stay();
      },

      promptCustomInput(_st, ev, d) {
        const blk = findPromptBlock(d, '', ev.promptId);
        if (!blk) return;
        const cur = getOrInitPromptDraft(d.promptDrafts, blk);
        d.promptDrafts = upsertPromptDraft(d.promptDrafts, { ...cur, customNote: ev.value });
      },

      promptCustomSubmitted(_st, ev, next, d) {
        clearPromptEmits(d);
        const blk = findPromptBlock(d, ev.entryId, ev.promptId);
        if (!blk || blk.answer || blk.superseded || !d.canAnswerPrompt) return next.stay();
        const cur = getOrInitPromptDraft(d.promptDrafts, blk);
        const clean = cur.customNote.trim();
        if (!clean) return next.stay();
        d.promptDrafts = upsertPromptDraft(d.promptDrafts, { ...cur, customNote: '' });
        d.emitEntryId = ev.entryId;
        d.emitPromptId = ev.promptId;
        d.emitPromptNote = clean;
        return next.stay();
      },

      promptDefaultsClicked(_st, ev, next, d) {
        clearPromptEmits(d);
        const blk = findPromptBlock(d, ev.entryId, ev.promptId);
        if (!blk || blk.answer || blk.superseded || !d.canAnswerPrompt || !blk.defaultIds?.length) {
          return next.stay();
        }
        d.emitEntryId = ev.entryId;
        d.emitPromptId = ev.promptId;
        d.emitSelectedIds = [...blk.defaultIds];
        return next.stay();
      },

      galleryItemClicked(_st, ev, next, d) {
        d.emitEntryId = ev.entryId;
        d.emitGalleryId = ev.galleryId;
        d.emitGalleryItemId = ev.itemId;
        return next.stay();
      },

      reactionClicked(_st, ev, next, d) {
        d.emitEntryId = ev.entryId;
        d.emitEmoji = ev.emoji;
        return next.stay();
      },
    },
  },

  views: {
    ui(_st, d): CtsUiView {
      const caps = {
        canAnswerPrompt: d.canAnswerPrompt,
        canSelectGallery: d.canSelectGallery,
        canReact: d.canReact,
      };
      const streamRows: CtsStreamRowView[] = [];

      const PROPOSAL_LETTERS = ['A', 'B', 'C', 'D', 'E', 'F'];
      for (const msg of d.messages) {
        const msgRichBlocks = projectRichBlocks(
          msg.id,
          msg.blobAttachments,
          msg.blocks,
          msg.reactions,
          d.promptDrafts,
          d.blobUrlTemplate,
          caps,
        );
        if (msg.attachments && msg.attachments.length > 0) {
          const attRow = makeEmptyBlock(`${msg.id}:userAtts`, 'attachments', msg.id, '');
          attRow.chips = msg.attachments.map((a, idx) => {
            const isImg = Boolean(
              a.url &&
                (a.kind === 'image' ||
                  a.url.startsWith('data:image/') ||
                  /\.(png|jpe?g|webp|gif|svg)(\?|$)/i.test(a.name)),
            );
            return {
              id: `${msg.id}:uatt:${idx}:${a.id}`,
              testId: `chat-user-attachment-${a.id}`,
              name: a.name,
              detailText: a.kind ?? 'attachment',
              imageUrl: isImg ? a.url : '',
              hasImage: isImg,
            };
          });
          msgRichBlocks.unshift(attRow);
        }
        streamRows.push({
          id: `msg:${msg.id}`,
          rowKind: { kind: 'userMsg' },
          bodyText: msg.text,
          stepsSummary: '',
          isUser: true,
          hasSteps: false,
          hasBodyText: true,
          hasChoices: false,
          hasQuickReplies: false,
          steps: [],
          choices: [],
          richBlocks: msgRichBlocks,
          quickReplies: [],
        });

        for (const rep of msg.replies) {
          const steps = (rep.agentSteps ?? []).map((st, idx) => ({
            id: `${rep.id}:st:${idx}`,
            label: `${st.label}${st.detail ? ` — ${st.detail}` : ''}`,
            ok: Boolean(st.ok),
          }));
          const choices = (rep.choices ?? []).map((ch) => ({
            id: `${rep.id}:ch:${ch.id}`,
            choiceId: ch.id,
            label: ch.label,
            url: ch.url ?? '',
            pickTestId: `choice-${ch.id}`,
            expandTestId: `expand-choice-${ch.id}`,
            selected: rep.selectedChoiceId === ch.id,
            hasUrl: Boolean(ch.url),
            canExpand: Boolean(ch.url && d.canOpenLightbox),
          }));
          const quickReplies = (rep.quickReplies ?? []).map((qr, idx) => ({
            id: `${rep.id}:qr:${idx}`,
            label: qr.label,
            prompt: qr.prompt,
          }));
          const repRichBlocks = projectRichBlocks(
            rep.id,
            rep.attachments,
            rep.blocks,
            rep.reactions,
            d.promptDrafts,
            d.blobUrlTemplate,
            caps,
          );
          if (rep.images && rep.images.length > 0) {
            const imgRow = makeEmptyBlock(
              `${rep.id}:repImgs`,
              'filmstrip',
              rep.id,
              `chat-reply-images-${rep.id}`,
            );
            imgRow.title = rep.images.length === 1 ? 'Preview' : `Previews (${rep.images.length})`;
            imgRow.hasTitle = true;
            imgRow.frames = rep.images.map((im, idx) => ({
              id: `${rep.id}:img:${idx}`,
              name: im.label,
              imageUrl: im.url,
              detailText: '',
              hasImage: Boolean(im.url),
            }));
            repRichBlocks.unshift(imgRow);
          }
          streamRows.push({
            id: `rep:${msg.id}:${rep.id}`,
            rowKind: { kind: 'replyMsg' },
            bodyText: rep.text ?? '',
            stepsSummary:
              steps.length > 0 ? `${steps.length} step${steps.length === 1 ? '' : 's'}` : '',
            isUser: rep.author === 'user',
            hasSteps: steps.length > 0,
            hasBodyText: Boolean(rep.text),
            hasChoices: choices.length > 0,
            hasQuickReplies: quickReplies.length > 0,
            steps,
            choices,
            richBlocks: repRichBlocks,
            quickReplies,
          });
        }
      }

      const showClearSketch = d.doodleStrokeCount > 0 && d.canClearDoodles;
      const showUndoEdit = d.canUndoEdit && d.canUndoAction;

      return {
        pinStatusText: d.pinClaimedBy
          ? `Claimed by ${d.pinClaimedBy}`
          : d.pinResolved
            ? 'Pin resolved'
            : 'Open pin',
        pinToggleLabel: d.pinResolved ? 'Reopen' : 'Resolve',
        proposalsHeading: `Proposals (${d.liveProposalItems.length})`,
        hasPinResolve: d.hasPinResolve,
        hasSources: d.projectSources.length > 0,
        hasProposals: d.liveProposalItems.length > 0,
        showUtilityRow: showClearSketch || showUndoEdit,
        showClearSketch,
        showUndoEdit,
        sources: d.projectSources.map((s) => ({
          id: s.id,
          filename: s.filename,
          thumbUrl: s.thumbUrl ?? '',
          hasThumb: Boolean(s.thumbUrl),
        })),
        proposals: d.liveProposalItems.map((p, idx) => {
          const badge = PROPOSAL_LETTERS[idx] ?? String(idx + 1);
          const diffSummary = (p.badges ?? []).join(' · ');
          return {
            id: p.id,
            badge,
            label: p.label,
            rationale: p.rationale ?? '',
            diffSummary,
            active: d.liveProposalActiveId === p.id,
            hasBadge: true,
            hasRationale: Boolean(p.rationale),
            hasDiff: Boolean(diffSummary),
          };
        }),
        streamRows,
      };
    },
  },
});
