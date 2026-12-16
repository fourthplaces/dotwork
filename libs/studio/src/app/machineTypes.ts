// Pure `.machine`-backed Studio store primitives & zero-dependency Copy-on-Write reducers.
// Replaces `@fourthplaces/machine` completely so Dotwork has ONE canonical state-machine system.

import {
  createStudioContext,
  type StudioContextHandle,
} from '../machines/contexts/studio.gen.ts';
import { studioIo, type StudioHostPort } from '../machines/contexts/studio.io.ts';
import { studioPure } from '../machines/contexts/studio.pure.ts';
import {
  createMachineGroup,
  realClock,
  type ClockPort,
  type MachineGroup,
} from '../machines/runtime.ts';
import { produceCow } from './cow.ts';
import type { DotworkState } from './state.ts';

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
  /** Underlying `.machine` MachineGroup (present for Studio root machines). */
  readonly group?: MachineGroup;
  /** Underlying `.machine` StudioContextHandle (present when state is `DotworkState`). */
  readonly studioContext?: StudioContextHandle;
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

function isDotworkState(v: unknown): v is DotworkState {
  if (typeof v !== 'object' || v === null) return false;
  const r = v as Record<string, unknown>;
  return (
    'workspace' in r &&
    'stage' in r &&
    'canvas' in r &&
    'selection' in r &&
    'notes' in r &&
    'sources' in r &&
    'designer' in r &&
    'store' in r &&
    'modals' in r &&
    'pipeline' in r &&
    'session' in r
  );
}

function syncChangedDotworkSlices(
  ctx: StudioContextHandle,
  prev: DotworkState,
  next: DotworkState,
): void {
  if (next.workspace !== prev.workspace) ctx.in.workspaceUpdated({ slice: next.workspace });
  if (next.stage !== prev.stage) ctx.in.stageUpdated({ slice: next.stage });
  if (next.canvas !== prev.canvas) ctx.in.canvasUpdated({ slice: next.canvas });
  if (next.selection !== prev.selection) ctx.in.selectionUpdated({ slice: next.selection });
  if (next.notes !== prev.notes) ctx.in.notesUpdated({ slice: next.notes });
  if (next.sources !== prev.sources) ctx.in.sourcesUpdated({ slice: next.sources });
  if (next.designer !== prev.designer) ctx.in.designerUpdated({ slice: next.designer });
  if (next.store !== prev.store) ctx.in.storeUpdated({ slice: next.store });
  if (next.modals !== prev.modals) ctx.in.modalsUpdated({ slice: next.modals });
  if (next.pipeline !== prev.pipeline) ctx.in.pipelineUpdated({ slice: next.pipeline });
  if (next.session !== prev.session) ctx.in.sessionUpdated({ slice: next.session });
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
  readonly group?: MachineGroup;
  readonly clock?: ClockPort;
}

/**
 * Create a Studio state machine backed by Tinkertank `.machine` (`StudioContextHandle` + `MachineGroup`)
 * with orthogonal per-slice dirty tracking, structural sharing, and FIFO re-entrant dispatch safety.
 */
export function createMachine<
  S,
  E extends BaseEvent,
  D extends object = object,
>(opts: CreateMachineOptions<S, E, D>): Machine<S, E> {
  const effectiveClock = opts.clock ?? opts.group?.clock ?? realClock;
  const baseDeps = defaultDeps(effectiveClock);
  const mergedDeps = {
    ...baseDeps,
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

  const ownsGroup = !opts.group;
  const group = opts.group ?? createMachineGroup({ clock: opts.clock });
  let studioContext: StudioContextHandle | undefined;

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

        if (studioContext && isDotworkState(prevState) && isDotworkState(nextState)) {
          syncChangedDotworkSlices(studioContext, prevState, nextState);
        }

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

  const mountEngines = () => {
    for (const creator of opts.engines ?? []) {
      activeEngines.push(creator({ dispatch, getState }, mergedDeps));
    }
    return () => {
      for (let i = activeEngines.length - 1; i >= 0; i -= 1) {
        activeEngines[i]?.dispose?.();
      }
      activeEngines.length = 0;
    };
  };

  let unmountEngines: (() => void) | null = null;

  if (isDotworkState(opts.initialState)) {
    const init = opts.initialState;
    const studioHost: StudioHostPort = {
      mount(onReady) {
        const cleanup = mountEngines();
        onReady();
        return cleanup;
      },
    };
    studioContext = createStudioContext({
      pure: studioPure,
      io: studioIo,
      ports: { studioHost },
      initialData: {
        workspace: { slice: init.workspace },
        stage: { slice: init.stage },
        canvas: { slice: init.canvas },
        selection: { slice: init.selection },
        notes: { slice: init.notes },
        sources: { slice: init.sources },
        designer: { slice: init.designer },
        store: { slice: init.store },
        modals: { slice: init.modals },
        pipeline: { slice: init.pipeline },
        session: { slice: init.session },
      },
      group,
      clock: opts.clock,
      enforceProperties: false,
    });
  } else {
    unmountEngines = mountEngines();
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
      unmountEngines?.();
      unmountEngines = null;
      if (studioContext) {
        studioContext.dispose();
      }
      if (ownsGroup) {
        group.dispose();
      }
    },
    group,
    studioContext,
  };
}
