import type { Recipe } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';

export const sourcesReducer: Recipe<DotworkState, DotworkEvent> = (draft, event) => {
  const ss = draft.sources;
  switch (event.type) {
    case 'store/sourcesLoaded': {
      ss.items = event.items;
      return;
    }
    case 'store/sourceSaved': {
      const idx = ss.items.findIndex((s) => s.id === event.source.id);
      if (idx >= 0) ss.items[idx] = event.source;
      else ss.items.unshift(event.source);
      return;
    }
  }
};
