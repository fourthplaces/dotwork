// Log domain engine: keeps a bounded event log for debugging & Rule 16 deterministic replay.

import type { EngineCreator, Stamped } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';

export type LogEngineDeps = {
  log?: {
    kept: Stamped<DotworkEvent>[];
    limit?: number;
    print?: (line: string) => void;
  };
};

export const logEngine: EngineCreator<DotworkState, DotworkEvent, LogEngineDeps> = (
  _machine,
  deps,
) => {
  const cfg = deps.log;
  const limit = cfg?.limit ?? 2000;
  const trimThreshold = limit + 128;
  return {
    handleEvent(event) {
      if (!cfg) return;
      cfg.kept.push(event);
      if (cfg.kept.length >= trimThreshold) {
        cfg.kept.splice(0, cfg.kept.length - limit);
      }
      cfg.print?.(`[${event.id}] ${event.type}`);
    },
  };
};
