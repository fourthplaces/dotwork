// Room domain engine — single responsibility: synchronize outbound Room thread/comment/reply
// actions (pin creation, pin replies, pin resolve/reopen) with the session server.
// Inbound updates arrive exclusively through cursor-resumable Room LiveViews (`notes/roomSynced`).

import type { EngineCreator } from '@fourthplaces/machine';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import type { ThreadAnchor } from '../../session/types.ts';

export type RoomEngineDeps = {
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
};

export const roomEngine: EngineCreator<DotworkState, DotworkEvent, RoomEngineDeps> = (
  { getState },
  deps,
) => {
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
          .catch(() => {
            /* LiveView remains authoritative; surfaced via session error boundary if unreachable */
          });
        return;
      }

      if (event.type === 'ui/pinResolved' && deps.onRoomResolveThread) {
        void deps
          .onRoomResolveThread({
            threadId: event.threadId,
            resolved: event.resolved,
          })
          .catch(() => {});
        return;
      }

      if (
        (event.type === 'ui/messageSubmitted' || event.type === 'designer/queueDrained') &&
        deps.onRoomPostMessage
      ) {
        const hasLiveAgent = getState().session.collaborators.some((c) => c.kind === 'agent');
        const targetThreadId = event.pinId ?? (hasLiveAgent ? 'main' : null);
        if (targetThreadId) {
          void deps
            .onRoomPostMessage({
              threadId: targetThreadId,
              text: event.text,
              messageId: `msg-${event.id}`,
            })
            .catch(() => {});
        }
      }
    },
  };
};
