import type { Stamped } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { assignReconciledKeyed } from '../../app/reconcile.ts';
import type { NoteItem, VariationChoice } from './state.ts';

function buildSeedNote(draft: DotworkState, projectId: string, at: string): NoteItem | null {
  const proj = draft.workspace.projects.find((p) => p.id === projectId);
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
    id: `seed-${projectId}`,
    projectId,
    entityId: null,
    isSeed: true,
    resolved: false,
    text: sketch ? 'Sketch' : proj.title,
    at,
    attachments: sketch
      ? [{ id: `sketch-${projectId}`, name: `${proj.title} sketch`, url: sketch, kind: 'image' }]
      : undefined,
    replies:
      choices.length > 0
        ? [
            {
              id: `seed-reply-${projectId}`,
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

function ensureProjectSeed(draft: DotworkState, projectId: string | null, at: string) {
  if (!projectId) return;
  const seedId = `seed-${projectId}`;
  if (draft.notes.items.some((n) => n.id === seedId)) return;
  const seed = buildSeedNote(draft, projectId, at);
  if (seed) draft.notes.items.unshift(seed);
}

export const notesReducer = (
  draft: DotworkState,
  event: Stamped<DotworkEvent>,
  prev: DotworkState = draft,
): void => {
  const ns = draft.notes;
  const prevNs = prev.notes;
  switch (event.type) {
    case 'ui/appOpened': {
      ensureProjectSeed(draft, draft.workspace.openProjectId, event.at);
      return;
    }
    case 'ui/projectOpened': {
      ensureProjectSeed(draft, event.projectId, event.at);
      return;
    }
    case 'store/notesLoaded': {
      const incoming = event.items.filter((n) => !n.isSeed);
      const incomingIds = new Set(incoming.map((n) => n.id));
      const preserved = ns.items.filter((n) => n.isSeed || !incomingIds.has(n.id));
      const existingSeeds = preserved.filter((n) => n.isSeed);
      const inFlightOptimistic = preserved.filter((n) => !n.isSeed);
      ns.items = [...existingSeeds, ...incoming, ...inFlightOptimistic];
      ensureProjectSeed(draft, draft.workspace.openProjectId, event.at);
      return;
    }
    case 'ui/attachmentAdded': {
      ns.attachments.push({
        id: `att-${event.id}`,
        name: event.name,
        url: event.url,
        kind: event.kind,
      });
      return;
    }
    case 'ui/doodleSaved': {
      ns.attachments.push({
        id: `att-${event.id}`,
        name: event.title,
        url: event.dataUrl,
        kind: 'image',
      });
      return;
    }
    case 'ui/attachmentRemoved': {
      ns.attachments = ns.attachments.filter((a) => a.id !== event.attachmentId);
      return;
    }
    case 'ui/variationPicked': {
      const note = ns.items.find((n) => n.id === event.noteId);
      const reply = note?.replies.find((r) => r.id === event.replyId);
      if (reply && reply.choices?.some((c) => c.id === event.choiceId)) {
        const pid = draft.workspace.openProjectId;
        const proj = pid ? draft.workspace.projects.find((p) => p.id === pid) : null;
        reply.selectedChoiceId =
          proj?.pipeline?.canvas && event.choiceId !== 'crafted' && reply.selectedChoiceId === event.choiceId
            ? null
            : event.choiceId;
      }
      return;
    }
    case 'notes/roomSynced': {
      const existingSeeds = ns.items.filter((n) => n.isSeed);
      const msgsByThread = new Map<string, typeof event.messages>();
      for (const m of event.messages) {
        const list = msgsByThread.get(m.threadId) ?? [];
        list.push(m);
        msgsByThread.set(m.threadId, list);
      }

      const projected: NoteItem[] = [];
      for (const thread of event.threads) {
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
            projectId: event.projectId,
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
            at: (first?.atMs ?? thread.createdAtMs) ? new Date(first?.atMs ?? thread.createdAtMs).toISOString() : event.at,
            replies: rest.map((m) => ({
              id: m.id,
              author: m.actor.kind === 'human' ? 'user' : 'designer',
              authorName: m.actor.name || undefined,
              kind: m.kind ?? 'message',
              text:
                (m.kind ?? 'message') === 'message' && m.actor.kind !== 'human' && m.actor.name
                  ? `${m.actor.name}: ${m.text}`
                  : m.text,
              at: m.atMs ? new Date(m.atMs).toISOString() : event.at,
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
          // Unanchored room thread (e.g. "main" Chat) — preserves humans, Chat agent, and external MCP agents
          // along with all Wave 3A content-addressed attachments, interactive blocks, and reactions.
          for (const m of tMsgs) {
            const msgAt = m.atMs ? new Date(m.atMs).toISOString() : event.at;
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
                projectId: event.projectId,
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
              const replyObj = {
                id: m.id,
                author: 'designer' as const,
                authorName: m.actor.name || undefined,
                text: m.actor.name && m.actor.name !== 'Chat Designer' ? `${m.actor.name}: ${m.text}` : m.text,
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
                  projectId: event.projectId,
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
      for (const item of ns.items) {
        existingById.set(item.id, item);
      }

      const mergeReplyMeta = (target: NoteItem['replies'][number], src: NoteItem['replies'][number]) => {
        if (!target.agentSteps?.length && src.agentSteps?.length) target.agentSteps = src.agentSteps;
        if (!target.choices?.length && src.choices?.length) {
          target.choices = src.choices;
          if (target.selectedChoiceId == null && src.selectedChoiceId != null) {
            target.selectedChoiceId = src.selectedChoiceId;
          }
        }
        if (!target.quickReplies?.length && src.quickReplies?.length) {
          target.quickReplies = src.quickReplies;
        }
        if (!target.patchSummary && src.patchSummary) target.patchSummary = src.patchSummary;
        if (!target.images?.length && src.images?.length) target.images = src.images;
      };

      // 1. Preserve local-only enrichment (`clientNoteId`, `agentSteps`, `choices`, `attachments`)
      //    across repeated `notes/roomSynced` snapshots for already-reconciled Room items.
      for (const item of projected) {
        const prev = existingById.get(item.id);
        if (!prev) continue;
        if (prev.clientNoteId && !item.clientNoteId) item.clientNoteId = prev.clientNoteId;
        if (!item.attachments?.length && prev.attachments?.length) {
          item.attachments = prev.attachments;
        }
        if (item.replies.length === 0 && prev.replies.length > 0) {
          // Preserve a locally-completed designer reply (carrying `agentSteps`/`choices`)
          // if a `roomThreads` sync ticks before `roomMessages` catches up with the agent entry.
          item.replies = prev.replies.filter((r) => r.id.startsWith('reply-'));
        } else {
          for (let i = 0; i < item.replies.length; i += 1) {
            const prevReply =
              prev.replies.find((r) => r.id === item.replies[i]!.id) ?? prev.replies[i];
            if (prevReply) mergeReplyMeta(item.replies[i]!, prevReply);
          }
        }
      }

      // 2. Reconcile in-flight optimistic local Chat items (`note-*`) against server-minted
      //    Room-backed `main` thread entries (`msg-*`) by normalized prompt text so submitting
      //    a Chat turn never renders a duplicate prompt/reply pair.
      const matchedRoomIndices = new Set<number>();
      const pendingLocal: NoteItem[] = [];
      for (const local of ns.items) {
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
              mergeReplyMeta(roomDesignerReply, localDesignerReply);
            } else if (localDesignerReply && roomItem.replies.length === 0) {
              roomItem.replies.push(localDesignerReply);
            }
            continue;
          }
        }
        pendingLocal.push(local);
      }

      assignReconciledKeyed(
        ns,
        prevNs,
        'items',
        [...existingSeeds, ...projected, ...pendingLocal],
        (n) => n.id,
      );
      ensureProjectSeed(draft, draft.workspace.openProjectId, event.at);
      return;
    }
    case 'notes/roomEntryUpdated': {
      const m = event.message;
      const patchReply = (r: NoteItem['replies'][number]) => {
        r.text =
          (m.kind ?? 'message') === 'message' &&
          m.actor.kind !== 'human' &&
          m.actor.name &&
          m.actor.name !== 'Chat Designer'
            ? `${m.actor.name}: ${m.text}`
            : m.text;
        r.streaming = Boolean(m.streaming);
        r.step = m.step ?? null;
        r.attachments = m.attachments && m.attachments.length > 0 ? m.attachments : undefined;
        r.blocks = m.blocks && m.blocks.length > 0 ? m.blocks : undefined;
        r.reactions = m.reactions && Object.keys(m.reactions).length > 0 ? m.reactions : undefined;
      };
      for (const item of ns.items) {
        if (item.id === m.id) {
          item.text = m.text;
          item.blobAttachments = m.attachments && m.attachments.length > 0 ? m.attachments : undefined;
          item.blocks = m.blocks && m.blocks.length > 0 ? m.blocks : undefined;
          item.reactions = m.reactions && Object.keys(m.reactions).length > 0 ? m.reactions : undefined;
          return;
        }
        const reply = item.replies.find((r) => r.id === m.id);
        if (reply) {
          patchReply(reply);
          return;
        }
      }
      return;
    }
    case 'ui/pinSubmitted': {
      ns.items.push({
        id: `pin-${event.id}`,
        projectId: event.projectId,
        entityId: event.entityId,
        pin: { x: event.x, y: event.y },
        anchor: event.anchor ?? null,
        isRule: event.isRule,
        resolved: false,
        text: event.text,
        at: event.at,
        replies: [],
      });
      return;
    }
    case 'ui/pinResolved': {
      const note = ns.items.find((n) => n.id === event.threadId);
      if (note) {
        note.resolved = event.resolved;
      }
      return;
    }
    case 'ui/messageQueued': {
      ns.attachments = [];
      return;
    }
    case 'ui/queuedMessageSteered':
    case 'designer/queueDrained': {
      if (event.pinId) {
        const pin = ns.items.find((n) => n.id === event.pinId);
        if (pin) {
          pin.replies.push({
            id: `msg-${event.id}`,
            author: 'user',
            text: event.text,
            at: event.at,
          });
        }
      } else {
        ns.items.push({
          id: `note-${event.id}`,
          projectId: event.projectId,
          entityId: event.entityId,
          isRule: false,
          resolved: false,
          text: event.text,
          at: event.at,
          attachments: event.attachments,
          replies: [],
        });
      }
      return;
    }
    case 'ui/messageSubmitted': {
      if (event.pinId) {
        const pin = ns.items.find((n) => n.id === event.pinId);
        if (pin) {
          pin.replies.push({
            id: `msg-${event.id}`,
            author: 'user',
            text: event.text,
            at: event.at,
          });
        }
      } else {
        ns.items.push({
          id: `note-${event.id}`,
          projectId: event.projectId,
          entityId: event.entityId,
          isRule: event.isRule,
          resolved: false,
          text: event.text,
          at: event.at,
          attachments: event.attachments,
          replies: [],
        });
      }
      ns.attachments = [];
      return;
    }
    case 'notes/chatDeltaReceived': {
      const pid = draft.workspace.openProjectId;
      if (!pid || !event.text.trim()) return;
      // Route streaming tokens to the matching pin thread when `threadId` is provided
      // (and not `'main'`), falling back to the latest non-seed main chat message.
      let targetNote: NoteItem | null = null;
      if (event.threadId && event.threadId !== 'main') {
        targetNote =
          ns.items.find(
            (n) =>
              n.projectId === pid &&
              (n.id === event.threadId || n.clientNoteId === event.threadId),
          ) ?? null;
      }
      if (!targetNote) {
        for (let i = ns.items.length - 1; i >= 0; i -= 1) {
          const candidate = ns.items[i];
          if (candidate && candidate.projectId === pid && !candidate.isSeed && !candidate.pin) {
            targetNote = candidate;
            break;
          }
        }
      }
      if (!targetNote) return;
      const streamReplyId = `stream-${event.turnId}`;
      const existing = targetNote.replies.find((r) => r.id === streamReplyId);
      if (existing) {
        existing.text = event.text;
        existing.streaming = event.streaming;
      } else {
        targetNote.replies.push({
          id: streamReplyId,
          author: 'designer',
          text: event.text,
          at: event.at,
          streaming: event.streaming,
        });
      }
      return;
    }
    case 'designer/turnFinished': {
      const note = ns.items.find(
        (n) => n.id === event.noteId || n.clientNoteId === event.noteId,
      );
      if (note) {
        const incomingText = event.reply.text.trim();
        const existingReply = note.replies.find(
          (r) =>
            r.author === 'designer' &&
            (r.id === event.reply.id ||
              r.id.startsWith('stream-') ||
              (incomingText.length > 0 && r.text.trim() === incomingText) ||
              (note.isRoomBacked && note.replies.length === 1)),
        );
        if (existingReply) {
          if (existingReply.id.startsWith('stream-')) {
            existingReply.id = event.reply.id;
            existingReply.text = event.reply.text;
            existingReply.streaming = false;
          }
          if (!existingReply.agentSteps?.length && event.reply.agentSteps?.length) {
            existingReply.agentSteps = event.reply.agentSteps;
          }
          if (!existingReply.quickReplies?.length && event.reply.quickReplies?.length) {
            existingReply.quickReplies = event.reply.quickReplies;
          }
          if (!existingReply.choices?.length && event.reply.choices?.length) {
            existingReply.choices = event.reply.choices;
            if (existingReply.selectedChoiceId == null && event.reply.selectedChoiceId != null) {
              existingReply.selectedChoiceId = event.reply.selectedChoiceId;
            }
          }
          if (!existingReply.patchSummary && event.reply.patchSummary) {
            existingReply.patchSummary = event.reply.patchSummary;
          }
          if (!existingReply.images?.length && event.reply.images?.length) {
            existingReply.images = event.reply.images;
          }
        } else {
          note.replies.push(event.reply);
        }
      }
      return;
    }
  }
};
