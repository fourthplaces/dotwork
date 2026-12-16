// Pure zero-dependency Copy-on-Write Studio store primitives.
// Owns synchronous pure `state × event → state` domain reducers (Walls 7–12);
// stateful async/timed lifecycles (editCommit, historyReel, desktop, projectDrawer)
// live in first-class `.machine` contexts sharing the same `ClockPort`.

import { realClock, type ClockPort } from '../machines/runtime.ts';
import { produceCow } from './cow.ts';

export type BaseEvent = { readonly type: string };

export type Stamped<E extends BaseEvent = BaseEvent> = E & {
  readonly id: string;
  readonly at: string;
};

export type Dispatch<E extends BaseEvent = BaseEvent> = (event: E) => void;

export type Recipe<S, E extends BaseEvent> = (draft: S, event: Stamped<E>) => void;

export type Reducer<S, E extends BaseEvent> = (state: S, event: Stamped<E>) => S;

export interface MachineDeps {
  clock: () => string;
  ids: () => string;
}

export interface Engine<S, E extends BaseEvent> {
  handleEvent?(event: Stamped<E>, state: S, prevState: S): void;
  dispose?(): void;
}

export type EngineCreator<
  S,
  E extends BaseEvent,
  D extends object = object,
> = (
  ctx: {
    readonly dispatch: Dispatch<E>;
    readonly getState: () => S;
  },
  deps: D & Partial<MachineDeps>,
) => Engine<S, E>;

export interface Machine<S, E extends BaseEvent> {
  readonly getState: () => S;
  readonly dispatch: Dispatch<E>;
  readonly subscribe: (listener: (state: S, event: Stamped<E>) => void) => () => void;
  readonly dispose: () => void;
}

let fallbackIdSeq = 0;

export function defaultDeps(clockPort: ClockPort = realClock): MachineDeps {
  return {
    clock: () => new Date(clockPort.now()).toISOString(),
    ids: () => `ev-${++fallbackIdSeq}`,
  };
}

/**
 * Compose one or more pure Copy-on-Write recipes into a single structural-sharing reducer.
 */
export function reducers<S, E extends BaseEvent>(...recipes: Recipe<S, E>[]): Reducer<S, E> {
  return (state: S, event: Stamped<E>): S =>
    produceCow(state, (draft) => {
      for (const recipe of recipes) {
        recipe(draft, event);
      }
    });
}

export interface CreateMachineOptions<
  S,
  E extends BaseEvent,
  D extends object = object,
> {
  readonly reducer: Reducer<S, E>;
  readonly engines?: EngineCreator<S, E, D>[];
  readonly initialState: S;
  readonly deps?: D & Partial<MachineDeps>;
  readonly listener?: (state: S, event: Stamped<E>) => void;
  readonly clock?: ClockPort;
}

/**
 * Create a synchronous pure Copy-on-Write store with FIFO re-entrant dispatch safety.
 */
export function createMachine<
  S,
  E extends BaseEvent,
  D extends object = object,
>(opts: CreateMachineOptions<S, E, D>): Machine<S, E> {
  const effectiveClock = opts.clock ?? realClock;
  const mergedDeps = {
    ...defaultDeps(effectiveClock),
    ...(opts.deps ?? {}),
  } as D & MachineDeps;

  let currentState: S = opts.initialState;
  let disposed = false;
  const listeners = new Set<(state: S, event: Stamped<E>) => void>();
  if (opts.listener) {
    listeners.add(opts.listener);
  }
  const queue: E[] = [];
  let draining = false;
  const activeEngines: Engine<S, E>[] = [];

  const dispatch: Dispatch<E> = (event) => {
    if (disposed) return;
    queue.push(event);
    if (draining) return;
    draining = true;
    try {
      while (!disposed && queue.length > 0) {
        const nextEv = queue.shift()!;
        const stamped: Stamped<E> = {
          ...nextEv,
          id: mergedDeps.ids(),
          at: mergedDeps.clock(),
        };
        const prevState = currentState;
        const nextState = opts.reducer(prevState, stamped);
        currentState = nextState;

        for (const listener of Array.from(listeners)) {
          listener(nextState, stamped);
        }
        for (const engine of activeEngines) {
          if (disposed) break;
          engine.handleEvent?.(stamped, nextState, prevState);
        }
      }
    } finally {
      draining = false;
    }
  };

  const getState = () => currentState;

  for (const creator of opts.engines ?? []) {
    activeEngines.push(creator({ dispatch, getState }, mergedDeps));
  }

  return {
    getState,
    dispatch,
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      queue.length = 0;
      listeners.clear();
      for (let i = activeEngines.length - 1; i >= 0; i -= 1) {
        activeEngines[i]?.dispose?.();
      }
      activeEngines.length = 0;
    },
  };
}
