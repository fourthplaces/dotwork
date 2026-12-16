// Room domain engine — thin `.machine` bridge backed 100% by `notes.machine`
// (`roomLiveViews` resource, ephemeral per-thread `typing` throttle & 2.6s idle clear machine,
// and declared `queue_by`/`latest` outbound Room & Doodle effects). Zero manual typing Maps or timers.

import { watchLiveView } from '../../session/liveViews.ts';
import type { EngineCreator } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { filterDoodleStrokesForDoc } from '../../session/types.ts';
import type { DotworkSessionClient } from '../../session/client.ts';
import type {
  DoodleStrokeKind,
  LiveDoodleStroke,
  RoomMessage,
  RoomThread,
  ThreadAnchor,
} from '../../session/types.ts';
import { createNotesContext } from '../../machines/contexts/notes.gen.ts';
import { notesIo, type RoomHostPort } from '../../machines/contexts/notes.io.ts';
import { notesPure } from '../../machines/contexts/notes.pure.ts';

export type RoomEngineDeps = {
  sessionClient?: DotworkSessionClient | null;
  getProjectId?: () => string;
  onRoomCreateThread?: (req: {
    id: string;
    anchor: ThreadAnchor | null;
    text: string;
    messageId: string;
  }) => Promise<void>;
  onRoomPostMessage?: (req: {
    threadId: string;
    text: string;
    messageId: string;
  }) => Promise<void>;
  onRoomResolveThread?: (req: {
    threadId: string;
    resolved: boolean;
  }) => Promise<void>;
  onRoomCancelThread?: (threadId: string) => Promise<void>;
  onRoomRevertTx?: (req: {
    txId: string;
    txGroupId?: string | null;
  }) => Promise<void>;
  onRoomTyping?: (req: {
    threadId: string;
    typing: boolean;
  }) => Promise<void>;
  onRoomAnswerPrompt?: (req: {
    entryId: string;
    promptId: string;
    selectedIds?: string[];
    value?: number | null;
    note?: string | null;
  }) => Promise<void>;
  onRoomSelectGallery?: (req: {
    entryId: string;
    galleryId: string;
    itemId: string;
  }) => Promise<void>;
  onRoomReact?: (req: {
    entryId: string;
    emoji: string;
  }) => Promise<void>;
  onRoomMarkRead?: (req: {
    threadId: string;
    lastEntryId: string;
  }) => Promise<void>;
  onThreadUploadFile?: (req: {
    threadId: string;
    file: File;
  }) => Promise<void>;
  onDoodleLiveStroke?: (stroke: LiveDoodleStroke | null) => void;
  onDoodleStrokeCommit?: (req: {
    kind: DoodleStrokeKind;
    points: Array<[number, number]>;
    pointTimesMs?: number[];
    durationMs?: number;
    targetId?: string;
    targetLabel?: string;
    color?: string;
    width?: number;
    document?: string;
  }) => Promise<void>;
  onDoodleEraseStroke?: (strokeId: string) => Promise<void>;
  onDoodleClear?: (document?: string) => Promise<void>;
};

export const roomEngine: EngineCreator<DotworkState, DotworkEvent, RoomEngineDeps> = (
  { dispatch, getState },
  deps,
) => {
  const client = deps.sessionClient ?? null;
  const pendingFiles = new Map<string, File>();
  let uploadSeq = 0;

  const roomHost: RoomHostPort = {
    subscribeRoomLiveViews(onSynced) {
      if (!client) return () => {};
      let latestThreads: RoomThread[] = [];
      let latestMessages: RoomMessage[] = [];
      const signalStream =
        typeof client.onLiveSignal === 'function'
          ? (notify: () => void) => client.onLiveSignal(notify, ['room'])
          : undefined;
      const unsubThreads = watchLiveView(client.roomThreadsLiveView(), {}, {
        signalStream,
        onSnapshot: (snap) => {
          latestThreads = Array.isArray(snap.value) ? snap.value : [];
          onSynced(latestThreads, latestMessages);
        },
      });
      const unsubMessages = watchLiveView(client.roomMessagesLiveView(), {}, {
        signalStream,
        onSnapshot: (snap) => {
          latestMessages = Array.isArray(snap.value) ? snap.value : [];
          onSynced(latestThreads, latestMessages);
        },
      });
      return () => {
        unsubThreads();
        unsubMessages();
      };
    },
    async sendTyping(threadId, typing) {
      await deps.onRoomTyping?.({ threadId, typing });
    },
    async createThread(req) {
      await deps.onRoomCreateThread?.(req);
    },
    async postMessage(req) {
      await deps.onRoomPostMessage?.(req);
    },
    async resolveThread(req) {
      await deps.onRoomResolveThread?.(req);
    },
    async cancelThread(threadId) {
      await deps.onRoomCancelThread?.(threadId);
    },
    async revertTx(req) {
      await deps.onRoomRevertTx?.({ txId: req.txId, txGroupId: req.txGroupId });
    },
    async answerPrompt(req) {
      await deps.onRoomAnswerPrompt?.({
        entryId: req.entryId,
        promptId: req.promptId,
        selectedIds: req.selectedIds ? [...req.selectedIds] : undefined,
        value: req.value,
        note: req.note,
      });
    },
    async selectGallery(req) {
      await deps.onRoomSelectGallery?.(req);
    },
    async reactEntry(req) {
      await deps.onRoomReact?.(req);
    },
    async markRead(req) {
      await deps.onRoomMarkRead?.(req);
    },
    async uploadFile(req) {
      const file = pendingFiles.get(req.fileRef);
      pendingFiles.delete(req.fileRef);
      if (file) {
        await deps.onThreadUploadFile?.({ threadId: req.threadId, file });
      }
    },
    publishLiveStroke(stroke) {
      deps.onDoodleLiveStroke?.(stroke);
    },
    async commitDoodleStroke(req) {
      const points = JSON.parse(req.pointsJson) as Array<[number, number]>;
      await deps.onDoodleStrokeCommit?.({
        kind: req.kind,
        points,
        pointTimesMs: req.pointTimesMs ? [...req.pointTimesMs] : undefined,
        durationMs: req.durationMs ?? undefined,
        targetId: req.targetId ?? undefined,
        targetLabel: req.targetLabel ?? undefined,
        color: req.color ?? undefined,
        width: req.width ?? undefined,
        document: req.docPath ?? undefined,
      });
    },
    async eraseDoodleStroke(strokeId) {
      await deps.onDoodleEraseStroke?.(strokeId);
    },
    async clearDoodle(docPath) {
      await deps.onDoodleClear?.(docPath ?? undefined);
    },
  };

  const ctx = createNotesContext({
    pure: notesPure,
    io: notesIo,
    ports: { roomHost },
    onEvent(ev) {
      if (ev.type === 'roomLiveViews.synced') {
        const projectId = deps.getProjectId?.() ?? getState().workspace.openProjectId ?? '';
        if (projectId) {
          dispatch({
            type: 'notes/roomSynced',
            projectId,
            threads: [...ev.threads],
            messages: [...ev.messages],
          });
        }
      }
    },
  });

  if (client) {
    ctx.in.started({ hasClient: true });
  }

  return {
    handleEvent(event) {
      if (event.type === 'ui/pinSubmitted' && deps.onRoomCreateThread) {
        const threadId = `pin-${event.id}`;
        const messageId = `msg-${event.id}`;
        const anchor: ThreadAnchor = event.anchor ?? {
          surface: 'stage',
          entityId: event.entityId,
          localUv: [event.x, event.y],
        };
        ctx.in.threadCreateRequested({
          id: threadId,
          anchor,
          text: event.text,
          messageId,
        });
        return;
      }

      if (event.type === 'ui/pinResolved' && deps.onRoomResolveThread) {
        ctx.in.threadResolveRequested({
          threadId: event.threadId,
          resolved: event.resolved,
        });
        return;
      }

      if (event.type === 'ui/pinCancelRequested' && deps.onRoomCancelThread) {
        ctx.in.threadCancelRequested({ threadId: event.threadId });
        return;
      }

      if (event.type === 'ui/pinRevertRequested' && deps.onRoomRevertTx) {
        ctx.in.txRevertRequested({
          txId: event.txId,
          txGroupId: event.txGroupId ?? null,
        });
        return;
      }

      if (event.type === 'ui/typingChanged' && deps.onRoomTyping) {
        ctx.in.typingChanged({
          threadId: event.threadId,
          typing: event.typing,
        });
        return;
      }

      if (event.type === 'ui/promptAnswered' && deps.onRoomAnswerPrompt) {
        ctx.in.promptAnswerRequested({
          entryId: event.entryId,
          promptId: event.promptId,
          selectedIds: event.selectedIds ?? null,
          value: event.value ?? null,
          note: event.note ?? null,
        });
        return;
      }

      if (event.type === 'ui/galleryItemSelected' && deps.onRoomSelectGallery) {
        ctx.in.gallerySelectRequested({
          entryId: event.entryId,
          galleryId: event.galleryId,
          itemId: event.itemId,
        });
        return;
      }

      if (event.type === 'ui/entryReacted' && deps.onRoomReact) {
        ctx.in.entryReactRequested({
          entryId: event.entryId,
          emoji: event.emoji,
        });
        return;
      }

      if (event.type === 'ui/threadReadMarked' && deps.onRoomMarkRead) {
        ctx.in.threadMarkReadRequested({
          threadId: event.threadId,
          lastEntryId: event.lastEntryId,
        });
        return;
      }

      if (event.type === 'ui/threadFileUploadRequested' && deps.onThreadUploadFile) {
        const fileRef = `upload-${++uploadSeq}`;
        pendingFiles.set(fileRef, event.file);
        ctx.in.threadUploadRequested({
          threadId: event.threadId,
          fileRef,
        });
        return;
      }

      if (event.type === 'ui/doodleLiveStrokeUpdated' && deps.onDoodleLiveStroke) {
        ctx.in.doodleLiveStrokeUpdated({ stroke: event.stroke });
        return;
      }

      if (event.type === 'ui/doodleStrokeCommitted' && deps.onDoodleStrokeCommit) {
        ctx.in.doodleStrokeCommitRequested({
          kind: event.kind,
          pointsJson: JSON.stringify(event.points),
          pointTimesMs: event.pointTimesMs ?? null,
          durationMs: event.durationMs ?? null,
          targetId: event.targetId ?? null,
          targetLabel: event.targetLabel ?? null,
          color: event.color ?? null,
          width: event.width ?? null,
          docPath: event.docPath ?? null,
        });
        return;
      }

      if (event.type === 'ui/doodleUndoRequested' && deps.onDoodleEraseStroke) {
        const s = getState();
        const strokes = filterDoodleStrokesForDoc(
          s.session.doodleStrokes,
          s.session.activePcPath,
        );
        const last = strokes[strokes.length - 1];
        if (last) {
          ctx.in.doodleEraseRequested({ strokeId: last.id });
        }
        return;
      }

      if (event.type === 'ui/doodleClearRequested' && deps.onDoodleClear) {
        ctx.in.doodleClearRequested({ docPath: getState().session.activePcPath ?? null });
        return;
      }

      if (
        (event.type === 'ui/messageSubmitted' || event.type === 'designer/queueDrained') &&
        deps.onRoomPostMessage
      ) {
        ctx.in.messagePostRequested({
          threadId: event.pinId ?? 'main',
          text: event.text,
          messageId: `msg-${event.id}`,
        });
      }
    },
    dispose() {
      pendingFiles.clear();
      ctx.dispose();
    },
  };
};
