import type { PersistedBoardSnapshot } from '@dotwork/stage-protocol';
import type { DotworkState } from '../../app/state.ts';

export type StoreEvent =
  | {
      type: 'store/hydrated';
      overridesByProject: DotworkState['stage']['overridesByProject'];
      customProjects: DotworkState['workspace']['projects'];
      renderBoardsByProject?: Record<string, PersistedBoardSnapshot>;
    }
  | { type: 'store/callFailed'; callId: string; said: string }
  | { type: 'ui/noticeDismissed' };
