// Pure Layer 1 Notes & Room ledger projection helpers for `notes.machine` (`kernels: [notesKernel]`).
// Zero Proxy / CoW, zero I/O, zero cross-domain imports (Walls 6 & 7).

import { reconcileKeyedValue } from '../../app/reconcile.ts';
import type { RoomMessage, RoomThread, ThreadAnchor } from '../../session/types.ts';
import type { AttachmentRef, NoteItem, NoteReply, VariationChoice } from './state.ts';

export interface SeedProjectInfo {
  readonly id: string;
  readonly title: string;
  readonly pipeline?: {
    readonly sketch?: string | null;
    readonly illustration?: string | null;
    readonly illustrations?: ReadonlyArray<{ readonly label: string; readonly url: string }>;
    readonly canvas?: boolean;
  } | null;
}

export function buildSeedNoteForProject(
  proj: SeedProjectInfo | null,
  at: string,
): NoteItem | null {
  if (!proj?.pipeline) return null;
  const { sketch, illustration, illustrations } = proj.pipeline;
  const rawChoices =
    illustrations && illustrations.length > 0
      ? illustrations
      : illustration
        ? [{ label: proj.title, url: illustration }]
        : [];
  if (!sketch && rawChoices.length === 0) return null;

  const choices: VariationChoice[] = rawChoices.map((v, i) => ({
    id: `v${i + 1}`,
    label: v.label.replace(/^v\d+\s*·\s*/i, ''),
    url: v.url,
  }));
  const defaultChoice = !proj.pipeline.canvas
    ? (choices.find((c) => c.url === illustration)?.id ?? choices[0]?.id ?? null)
    : null;

  return {
    id: `seed-${proj.id}`,
    projectId: proj.id,
    entityId: null,
    isSeed: true,
    resolved: false,
    text: sketch ? 'Sketch' : proj.title,
    at,
    attachments: sketch
      ? [{ id: `sketch-${proj.id}`, name: `${proj.title} sketch`, url: sketch, kind: 'image' }]
      : undefined,
    replies:
      choices.length > 0
        ? [
            {
              id: `seed-reply-${proj.id}`,
              author: 'designer',
              text: choices.length > 1 ? 'Pick a direction:' : 'Study:',
              at,
              choices,
              selectedChoiceId: defaultChoice,
            },
          ]
        : [],
  };
}

export function ensureSeedNote(
  items: ReadonlyArray<NoteItem>,
  proj: SeedProjectInfo | null,
  at: string,
): NoteItem[] {
  if (!proj) return items as NoteItem[];
  const seedId = `seed-${proj.id}`;
  if (items.some((n) => n.id === seedId)) return items as NoteItem[];
  const seed = buildSeedNoteForProject(proj, at);
  return seed ? [seed, ...items] : (items as NoteItem[]);
}

export function mergeLoadedNotes(
  prevItems: ReadonlyArray<NoteItem>,
  incomingRaw: ReadonlyArray<NoteItem>,
  activeProject: SeedProjectInfo | null,
  at: string,
): NoteItem[] {
  const incoming = incomingRaw.filter((n) => !n.isSeed);
  const incomingIds = new Set(incoming.map((n) => n.id));
  const preserved = prevItems.filter((n) => n.isSeed || !incomingIds.has(n.id));
  const existingSeeds = preserved.filter((n) => n.isSeed);
  const inFlightOptimistic = preserved.filter((n) => !n.isSeed);
  const merged = [...existingSeeds, ...incoming, ...inFlightOptimistic];
  return ensureSeedNote(merged, activeProject, at);
}

export function pickVariationInNotes(
  items: ReadonlyArray<NoteItem>,
  noteId: string,
  replyId: string,
  choiceId: string,
  isCraftedCanvas: boolean,
): NoteItem[] {
  let changed = false;
  const next = items.map((note) => {
    if (note.id !== noteId) return note;
    let replyChanged = false;
    const replies = note.replies.map((reply) => {
      if (reply.id !== replyId) return reply;
      if (!reply.choices?.some((c) => c.id === choiceId)) return reply;
      const nextChoice =
        isCraftedCanvas && choiceId !== 'crafted' && reply.selectedChoiceId === choiceId
          ? null
          : choiceId;
      if (reply.selectedChoiceId === nextChoice) return reply;
      replyChanged = true;
      return { ...reply, selectedChoiceId: nextChoice };
    });
    if (!replyChanged) return note;
    changed = true;
    return { ...note, replies };
  });
  return changed ? next : [...items];
}

function mergeReplyMeta(target: NoteReply, src: NoteReply): NoteReply {
  let out = target;
  const ensure = () => {
    if (out === target) out = { ...target };
    return out;
  };
  if (!out.agentSteps?.length && src.agentSteps?.length) ensure().agentSteps = src.agentSteps;
  if (!out.choices?.length && src.choices?.length) {
    const o = ensure();
    o.choices = src.choices;
    if (o.selectedChoiceId == null && src.selectedChoiceId != null) {
      o.selectedChoiceId = src.selectedChoiceId;
    }
  }
  if (!out.quickReplies?.length && src.quickReplies?.length) {
    ensure().quickReplies = src.quickReplies;
  }
  if (!out.patchSummary && src.patchSummary) ensure().patchSummary = src.patchSummary;
  if (!out.images?.length && src.images?.length) ensure().images = src.images;
  return out;
}

export function reconcileRoomNotes(
  prevItems: ReadonlyArray<NoteItem>,
  projectId: string,
  threads: ReadonlyArray<RoomThread>,
  messages: ReadonlyArray<RoomMessage>,
  activeProject: SeedProjectInfo | null,
  at: string,
): NoteItem[] {
  const existingSeeds = prevItems.filter((n) => n.isSeed);
  const msgsByThread = new Map<string, RoomMessage[]>();
  for (const m of messages) {
    const list = msgsByThread.get(m.threadId) ?? [];
    list.push(m);
    msgsByThread.set(m.threadId, list);
  }

  const projected: NoteItem[] = [];
  for (const thread of threads) {
    const tMsgs = msgsByThread.get(thread.id) ?? [];
    if (thread.anchor) {
      const first = tMsgs[0];
      const rest = tMsgs.slice(1);
      const anchor = thread.anchor;
      const pinCoords = { x: anchor.localUv[0], y: anchor.localUv[1] };
      const isComponentAnchor = 'component' in anchor;
      const entityId = isComponentAnchor
        ? anchor.instancePath || anchor.component || null
        : anchor.entityId ?? null;
      projected.push({
        id: thread.id,
        projectId,
        entityId,
        pin: pinCoords,
        anchor,
        threadVersion: thread.version,
        activeClaim: thread.activeClaim ?? null,
        activeParticipants: thread.activeParticipants ?? [],
        entryCount: thread.entryCount ?? tMsgs.length,
        isRoomBacked: true,
        resolved: thread.status === 'resolved',
        text:
          first?.text ??
          (isComponentAnchor && anchor.component
            ? `Comment on ${anchor.component}`
            : 'Canvas comment'),
        at:
          (first?.atMs ?? thread.createdAtMs)
            ? new Date(first?.atMs ?? thread.createdAtMs).toISOString()
            : at,
        replies: rest.map((m) => ({
          id: m.id,
          author: m.actor.kind === 'human' ? 'user' : 'designer',
          authorName: m.actor.name || undefined,
          kind: m.kind ?? 'message',
          text:
            (m.kind ?? 'message') === 'message' && m.actor.kind !== 'human' && m.actor.name
              ? `${m.actor.name}: ${m.text}`
              : m.text,
          at: m.atMs ? new Date(m.atMs).toISOString() : at,
          txId: m.txId ?? null,
          txGroupId: m.txGroupId ?? null,
          rev: m.rev ?? null,
          step: m.step ?? null,
          streaming: Boolean(m.streaming),
          pcFilesTouched: m.pcFilesTouched,
          ...(m.quickReplies && m.quickReplies.length > 0 ? { quickReplies: m.quickReplies } : {}),
          ...(m.attachments && m.attachments.length > 0 ? { attachments: m.attachments } : {}),
          ...(m.blocks && m.blocks.length > 0 ? { blocks: m.blocks } : {}),
          ...(m.reactions && Object.keys(m.reactions).length > 0 ? { reactions: m.reactions } : {}),
        })),
      });
    } else {
      for (const m of tMsgs) {
        const msgAt = m.atMs ? new Date(m.atMs).toISOString() : at;
        if (m.actor.kind === 'human') {
          const prevProjected = projected[projected.length - 1];
          const prevAtMs = prevProjected ? Date.parse(prevProjected.at) : 0;
          const curAtMs = m.atMs ?? Date.parse(msgAt);
          const isRapidEcho =
            prevProjected &&
            !prevProjected.pin &&
            prevProjected.isRoomBacked &&
            prevProjected.replies.length === 0 &&
            prevProjected.text.trim() === m.text.trim() &&
            Math.abs(curAtMs - prevAtMs) < 5000;
          if (isRapidEcho) continue;
          projected.push({
            id: m.id,
            projectId,
            entityId: null,
            isRoomBacked: true,
            resolved: false,
            text: m.text,
            at: msgAt,
            ...(m.attachments && m.attachments.length > 0 ? { blobAttachments: m.attachments } : {}),
            ...(m.blocks && m.blocks.length > 0 ? { blocks: m.blocks } : {}),
            ...(m.reactions && Object.keys(m.reactions).length > 0 ? { reactions: m.reactions } : {}),
            replies: [],
          });
        } else {
          const last = projected[projected.length - 1];
          const isReplyToLastHuman =
            last && !last.pin && last.isRoomBacked && last.replies.length === 0;
          const replyObj: NoteReply = {
            id: m.id,
            author: 'designer',
            authorName: m.actor.name || undefined,
            text:
              m.actor.name && m.actor.name !== 'Chat Designer'
                ? `${m.actor.name}: ${m.text}`
                : m.text,
            at: msgAt,
            ...(m.quickReplies && m.quickReplies.length > 0 ? { quickReplies: m.quickReplies } : {}),
            ...(m.attachments && m.attachments.length > 0 ? { attachments: m.attachments } : {}),
            ...(m.blocks && m.blocks.length > 0 ? { blocks: m.blocks } : {}),
            ...(m.reactions && Object.keys(m.reactions).length > 0 ? { reactions: m.reactions } : {}),
          };
          if (isReplyToLastHuman) {
            last.replies.push(replyObj);
          } else {
            projected.push({
              id: m.id,
              projectId,
              entityId: null,
              isRoomBacked: true,
              txId: m.txId ?? null,
              resolved: false,
              text: m.actor.name || 'Room update',
              at: msgAt,
              replies: [replyObj],
            });
          }
        }
      }
    }
  }

  const projectedIds = new Set(projected.map((n) => n.id));
  const existingById = new Map<string, NoteItem>();
  for (const item of prevItems) {
    existingById.set(item.id, item);
  }

  for (const item of projected) {
    const prev = existingById.get(item.id);
    if (!prev) continue;
    if (prev.clientNoteId && !item.clientNoteId) item.clientNoteId = prev.clientNoteId;
    if (!item.attachments?.length && prev.attachments?.length) {
      item.attachments = prev.attachments;
    }
    if (item.replies.length === 0 && prev.replies.length > 0) {
      item.replies = prev.replies.filter((r) => r.id.startsWith('reply-'));
    } else {
      for (let i = 0; i < item.replies.length; i += 1) {
        const prevReply =
          prev.replies.find((r) => r.id === item.replies[i]!.id) ?? prev.replies[i];
        if (prevReply) item.replies[i] = mergeReplyMeta(item.replies[i]!, prevReply);
      }
    }
  }

  const matchedRoomIndices = new Set<number>();
  const pendingLocal: NoteItem[] = [];
  for (const local of prevItems) {
    if (local.isSeed || local.isRoomBacked || projectedIds.has(local.id)) continue;
    if (!local.pin) {
      const localText = local.text.trim();
      const matchIdx = projected.findIndex(
        (p, idx) =>
          !matchedRoomIndices.has(idx) &&
          !p.pin &&
          p.isRoomBacked &&
          p.text.trim() === localText,
      );
      if (matchIdx !== -1) {
        matchedRoomIndices.add(matchIdx);
        const roomItem = projected[matchIdx]!;
        roomItem.clientNoteId = local.id;
        if (!roomItem.attachments?.length && local.attachments?.length) {
          roomItem.attachments = local.attachments;
        }
        const localDesignerReply = local.replies.find((r) => r.author === 'designer');
        const roomDesignerReply = roomItem.replies.find((r) => r.author === 'designer');
        if (localDesignerReply && roomDesignerReply) {
          const idx = roomItem.replies.indexOf(roomDesignerReply);
          roomItem.replies[idx] = mergeReplyMeta(roomDesignerReply, localDesignerReply);
        } else if (localDesignerReply && roomItem.replies.length === 0) {
          roomItem.replies.push(localDesignerReply);
        }
        continue;
      }
    }
    pendingLocal.push(local);
  }

  const combined = [...existingSeeds, ...projected, ...pendingLocal];
  const reconciled = reconcileKeyedValue(prevItems, combined, (n) => n.id);
  return ensureSeedNote(reconciled, activeProject, at);
}

export function patchRoomEntryInNotes(
  items: ReadonlyArray<NoteItem>,
  m: RoomMessage,
): NoteItem[] {
  let changed = false;
  const next = items.map((item) => {
    if (item.id === m.id) {
      changed = true;
      return {
        ...item,
        text: m.text,
        blobAttachments: m.attachments && m.attachments.length > 0 ? m.attachments : undefined,
        blocks: m.blocks && m.blocks.length > 0 ? m.blocks : undefined,
        reactions: m.reactions && Object.keys(m.reactions).length > 0 ? m.reactions : undefined,
      };
    }
    const rIdx = item.replies.findIndex((r) => r.id === m.id);
    if (rIdx >= 0) {
      changed = true;
      const nextReplies = [...item.replies];
      const existing = nextReplies[rIdx]!;
      nextReplies[rIdx] = {
        ...existing,
        text:
          (m.kind ?? 'message') === 'message' &&
          m.actor.kind !== 'human' &&
          m.actor.name &&
          m.actor.name !== 'Chat Designer'
            ? `${m.actor.name}: ${m.text}`
            : m.text,
        streaming: Boolean(m.streaming),
        step: m.step ?? null,
        attachments: m.attachments && m.attachments.length > 0 ? m.attachments : undefined,
        blocks: m.blocks && m.blocks.length > 0 ? m.blocks : undefined,
        reactions: m.reactions && Object.keys(m.reactions).length > 0 ? m.reactions : undefined,
      };
      return { ...item, replies: nextReplies };
    }
    return item;
  });
  return changed ? next : [...items];
}

export function appendPinNote(
  items: ReadonlyArray<NoteItem>,
  ev: {
    readonly id: string;
    readonly projectId: string;
    readonly entityId: string | null;
    readonly x: number;
    readonly y: number;
    readonly anchor: ThreadAnchor | null;
    readonly isRule: boolean;
    readonly text: string;
    readonly at: string;
  },
): NoteItem[] {
  return [
    ...items,
    {
      id: `pin-${ev.id}`,
      projectId: ev.projectId,
      entityId: ev.entityId,
      pin: { x: ev.x, y: ev.y },
      anchor: ev.anchor,
      isRule: ev.isRule,
      resolved: false,
      text: ev.text,
      at: ev.at,
      replies: [],
    },
  ];
}

export function setPinResolvedInNotes(
  items: ReadonlyArray<NoteItem>,
  threadId: string,
  resolved: boolean,
): NoteItem[] {
  let changed = false;
  const next = items.map((n) => {
    if (n.id !== threadId || n.resolved === resolved) return n;
    changed = true;
    return { ...n, resolved };
  });
  return changed ? next : [...items];
}

export function appendMessageToNotes(
  items: ReadonlyArray<NoteItem>,
  ev: {
    readonly id: string;
    readonly projectId: string;
    readonly entityId: string | null;
    readonly pinId: string | null;
    readonly isRule: boolean;
    readonly text: string;
    readonly attachments: ReadonlyArray<AttachmentRef>;
    readonly at: string;
  },
): NoteItem[] {
  if (ev.pinId) {
    let changed = false;
    const next = items.map((pin) => {
      if (pin.id !== ev.pinId) return pin;
      changed = true;
      return {
        ...pin,
        replies: [
          ...pin.replies,
          {
            id: `msg-${ev.id}`,
            author: 'user' as const,
            text: ev.text,
            at: ev.at,
          },
        ],
      };
    });
    return changed ? next : [...items];
  }
  return [
    ...items,
    {
      id: `note-${ev.id}`,
      projectId: ev.projectId,
      entityId: ev.entityId,
      isRule: ev.isRule,
      resolved: false,
      text: ev.text,
      at: ev.at,
      attachments: ev.attachments.length > 0 ? [...ev.attachments] : undefined,
      replies: [],
    },
  ];
}

export function applyChatDeltaToNotes(
  items: ReadonlyArray<NoteItem>,
  ev: {
    readonly projectId: string | null;
    readonly turnId: string;
    readonly threadId: string | null;
    readonly text: string;
    readonly streaming: boolean;
    readonly at: string;
  },
): NoteItem[] {
  if (!ev.projectId || !ev.text.trim()) return [...items];
  let targetIdx = -1;
  if (ev.threadId && ev.threadId !== 'main') {
    targetIdx = items.findIndex(
      (n) =>
        n.projectId === ev.projectId &&
        (n.id === ev.threadId || n.clientNoteId === ev.threadId),
    );
  }
  if (targetIdx === -1) {
    for (let i = items.length - 1; i >= 0; i -= 1) {
      const candidate = items[i];
      if (candidate && candidate.projectId === ev.projectId && !candidate.isSeed && !candidate.pin) {
        targetIdx = i;
        break;
      }
    }
  }
  if (targetIdx === -1) return [...items];

  const target = items[targetIdx]!;
  const streamReplyId = `stream-${ev.turnId}`;
  const existingIdx = target.replies.findIndex((r) => r.id === streamReplyId);
  const nextReplies =
    existingIdx >= 0
      ? target.replies.map((r, i) =>
          i === existingIdx ? { ...r, text: ev.text, streaming: ev.streaming } : r,
        )
      : [
          ...target.replies,
          {
            id: streamReplyId,
            author: 'designer' as const,
            text: ev.text,
            at: ev.at,
            streaming: ev.streaming,
          },
        ];
  const next = [...items];
  next[targetIdx] = { ...target, replies: nextReplies };
  return next;
}

export function mergeTurnReplyIntoNotes(
  items: ReadonlyArray<NoteItem>,
  noteId: string,
  reply: NoteReply,
): NoteItem[] {
  const noteIdx = items.findIndex((n) => n.id === noteId || n.clientNoteId === noteId);
  if (noteIdx === -1) return [...items];
  const note = items[noteIdx]!;
  const incomingText = reply.text.trim();
  const existingIdx = note.replies.findIndex(
    (r) =>
      r.author === 'designer' &&
      (r.id === reply.id ||
        r.id.startsWith('stream-') ||
        (incomingText.length > 0 && r.text.trim() === incomingText) ||
        (note.isRoomBacked && note.replies.length === 1)),
  );
  let nextReplies: NoteReply[];
  if (existingIdx >= 0) {
    const existing = note.replies[existingIdx]!;
    let patched: NoteReply = existing.id.startsWith('stream-')
      ? { ...existing, id: reply.id, text: reply.text, streaming: false }
      : { ...existing };
    patched = mergeReplyMeta(patched, reply);
    nextReplies = note.replies.map((r, i) => (i === existingIdx ? patched : r));
  } else {
    nextReplies = [...note.replies, reply];
  }
  const next = [...items];
  next[noteIdx] = { ...note, replies: nextReplies };
  return next;
}
