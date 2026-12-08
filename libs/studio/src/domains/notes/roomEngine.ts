// Room domain engine — single responsibility: synchronize outbound Room thread/comment/reply
// actions (pin creation, pin replies, pin resolve/reopen) AND inbound cursor-resumable Room
// Thread / Message LiveViews (`notes/roomSynced`) with the session server.

import { watchLiveView } from '../../session/liveViews.ts';
import type { EngineCreator } from '@fourthplaces/machine';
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
  let disposed = false;
  let unsubThreads: (() => void) | null = null;
  let unsubMessages: (() => void) | null = null;

  const client = deps.sessionClient ?? null;
  if (client) {
    let latestThreads: RoomThread[] = [];
    let latestMessages: RoomMessage[] = [];
    const dispatchRoomSync = () => {
      if (disposed) return;
      const projectId = deps.getProjectId?.() ?? getState().workspace.openProjectId ?? '';
      if (!projectId) return;
      dispatch({
        type: 'notes/roomSynced',
        projectId,
        threads: latestThreads,
        messages: latestMessages,
      });
    };

    const signalStream =
      typeof client.onLiveSignal === 'function'
        ? (notify: () => void) => client.onLiveSignal(notify)
        : undefined;

    unsubThreads = watchLiveView(client.roomThreadsLiveView(), {}, {
      signalStream,
      onSnapshot: (snap) => {
        latestThreads = Array.isArray(snap.value) ? snap.value : [];
        dispatchRoomSync();
      },
    });
    unsubMessages = watchLiveView(client.roomMessagesLiveView(), {}, {
      signalStream,
      onSnapshot: (snap) => {
        latestMessages = Array.isArray(snap.value) ? snap.value : [];
        dispatchRoomSync();
      },
    });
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
        void deps
          .onRoomCreateThread({
            id: threadId,
            anchor,
            text: event.text,
            messageId,
          })
          .catch((err) => {
            if (typeof console !== 'undefined' && console.warn) {
              console.warn('[roomEngine] createThread failed', err);
            }
          });
        return;
      }

      if (event.type === 'ui/pinResolved' && deps.onRoomResolveThread) {
        void deps
          .onRoomResolveThread({
            threadId: event.threadId,
            resolved: event.resolved,
          })
          .catch((err) => {
            if (typeof console !== 'undefined' && console.warn) {
              console.warn('[roomEngine] resolveThread failed', err);
            }
          });
        return;
      }

      if (event.type === 'ui/pinCancelRequested' && deps.onRoomCancelThread) {
        void deps.onRoomCancelThread(event.threadId).catch((err) => {
          if (typeof console !== 'undefined' && console.warn) {
            console.warn('[roomEngine] cancelThread failed', err);
          }
        });
        return;
      }

      if (event.type === 'ui/pinRevertRequested' && deps.onRoomRevertTx) {
        void deps
          .onRoomRevertTx({ txId: event.txId, txGroupId: event.txGroupId })
          .catch((err) => {
            if (typeof console !== 'undefined' && console.warn) {
              console.warn('[roomEngine] revertTx failed', err);
            }
          });
        return;
      }

      if (event.type === 'ui/typingChanged' && deps.onRoomTyping) {
        void deps
          .onRoomTyping({ threadId: event.threadId, typing: event.typing })
          .catch((err) => {
            if (typeof console !== 'undefined' && console.warn) {
              console.warn('[roomEngine] typing failed', err);
            }
          });
        return;
      }

      if (event.type === 'ui/promptAnswered' && deps.onRoomAnswerPrompt) {
        void deps
          .onRoomAnswerPrompt({
            entryId: event.entryId,
            promptId: event.promptId,
            selectedIds: event.selectedIds,
            value: event.value,
            note: event.note,
          })
          .catch((err) => {
            if (typeof console !== 'undefined' && console.warn) {
              console.warn('[roomEngine] answerPrompt failed', err);
            }
          });
        return;
      }

      if (event.type === 'ui/galleryItemSelected' && deps.onRoomSelectGallery) {
        void deps
          .onRoomSelectGallery({
            entryId: event.entryId,
            galleryId: event.galleryId,
            itemId: event.itemId,
          })
          .catch((err) => {
            if (typeof console !== 'undefined' && console.warn) {
              console.warn('[roomEngine] selectGallery failed', err);
            }
          });
        return;
      }

      if (event.type === 'ui/entryReacted' && deps.onRoomReact) {
        void deps
          .onRoomReact({ entryId: event.entryId, emoji: event.emoji })
          .catch((err) => {
            if (typeof console !== 'undefined' && console.warn) {
              console.warn('[roomEngine] react failed', err);
            }
          });
        return;
      }

      if (event.type === 'ui/threadReadMarked' && deps.onRoomMarkRead) {
        void deps
          .onRoomMarkRead({ threadId: event.threadId, lastEntryId: event.lastEntryId })
          .catch((err) => {
            if (typeof console !== 'undefined' && console.warn) {
              console.warn('[roomEngine] markRead failed', err);
            }
          });
        return;
      }

      if (event.type === 'ui/threadFileUploadRequested' && deps.onThreadUploadFile) {
        void deps
          .onThreadUploadFile({ threadId: event.threadId, file: event.file })
          .catch((err) => {
            if (typeof console !== 'undefined' && console.warn) {
              console.warn('[roomEngine] uploadFile failed', err);
            }
          });
        return;
      }

      if (event.type === 'ui/doodleLiveStrokeUpdated' && deps.onDoodleLiveStroke) {
        deps.onDoodleLiveStroke(event.stroke);
        return;
      }

      if (event.type === 'ui/doodleStrokeCommitted' && deps.onDoodleStrokeCommit) {
        void deps
          .onDoodleStrokeCommit({
            kind: event.kind,
            points: event.points,
            pointTimesMs: event.pointTimesMs,
            durationMs: event.durationMs,
            targetId: event.targetId,
            targetLabel: event.targetLabel,
            color: event.color,
            width: event.width,
            document: event.docPath,
          })
          .catch((err) => {
            if (typeof console !== 'undefined' && console.warn) {
              console.warn('[roomEngine] doodleStrokeCommit failed', err);
            }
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
          void deps.onDoodleEraseStroke(last.id).catch((err) => {
            if (typeof console !== 'undefined' && console.warn) {
              console.warn('[roomEngine] doodleEraseStroke failed', err);
            }
          });
        }
        return;
      }

      if (event.type === 'ui/doodleClearRequested' && deps.onDoodleClear) {
        const activeDoc = getState().session.activePcPath ?? undefined;
        void deps.onDoodleClear(activeDoc).catch((err) => {
          if (typeof console !== 'undefined' && console.warn) {
            console.warn('[roomEngine] doodleClear failed', err);
          }
        });
        return;
      }

      if (
        (event.type === 'ui/messageSubmitted' || event.type === 'designer/queueDrained') &&
        deps.onRoomPostMessage
      ) {
        // Participant-neutral: route "main" Chat into the shared Room whenever ANY live peer
        // (human, agent, or tool) is connected; solo local turns stay on the local designer path.
        const hasLivePeer = getState().session.collaborators.length > 0;
        const targetThreadId = event.pinId ?? (hasLivePeer ? 'main' : null);
        if (targetThreadId) {
          void deps
            .onRoomPostMessage({
              threadId: targetThreadId,
              text: event.text,
              messageId: `msg-${event.id}`,
            })
            .catch((err) => {
              if (typeof console !== 'undefined' && console.warn) {
                console.warn('[roomEngine] postMessage failed', err);
              }
            });
        }
      }
    },
    dispose() {
      disposed = true;
      unsubThreads?.();
      unsubMessages?.();
      unsubThreads = null;
      unsubMessages = null;
    },
  };
};
