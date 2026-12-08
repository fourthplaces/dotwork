// Typed machine hooks & Paperclip-style local machine primitives.
// Only Studio containers import `useDotwork`/`useSend` (enforced by scripts/check-walls.mjs).
// `useRecipe`, `useInlineMachine`, and `createMachineHooks` mirror the planned `@fourthplaces/machine/react`
// upstream API so local interactive widgets run pure reducers + scoped engines with zero `useEffect`s.

import {
  useCallback,
  useEffect,
  useReducer,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react';
import {
  createMachine,
  defaultDeps,
  reducers,
  type BaseEvent,
  type Dispatch,
  type EngineCreator,
  type Machine,
  type MachineDeps,
  type Recipe,
  type Reducer,
  type Stamped,
} from '@fourthplaces/machine';
import { shallowEqual, useDispatch, useSelector } from '@fourthplaces/machine/react';
import type { DotworkState } from './state.ts';
import type { DotworkEvent } from './events.ts';

export function useDotwork<T>(
  select: (state: DotworkState) => T,
  same?: (a: T, b: T) => boolean,
): T {
  return useSelector<DotworkState, T>(select, same);
}

export function useSend() {
  return useDispatch<DotworkEvent>();
}

/**
 * Create typed `useSelector` + `useDispatch` hooks bound to an application's `(State, Event)` types.
 */
export function createMachineHooks<S, E extends BaseEvent>() {
  return {
    useSelector<T>(select: (state: S) => T, same: (a: T, b: T) => boolean = shallowEqual): T {
      return useSelector<S, T>(select, same);
    },
    useDispatch(): Dispatch<E> {
      return useDispatch<E>();
    },
  };
}

export type InlineMachineOptions<
  S,
  E extends BaseEvent,
  D extends object = object,
> = (
  | {
      /** Pure reducer `(state, stampedEvent) => nextState`. */
      reducer: Reducer<S, E>;
      recipe?: never;
    }
  | {
      /** Pure Immer recipe `(draft, stampedEvent) => void`. */
      recipe: Recipe<S, E>;
      reducer?: never;
    }
) & {
  engines?: EngineCreator<S, E, D>[];
  initialState: S | (() => S);
  deps?: D & Partial<MachineDeps>;
};

/**
 * Paperclip-style scoped local state machine (`useInlineMachine`).
 *
 * Instantiates a lightweight `@fourthplaces/machine` instance scoped to a single interactive widget,
 * subscribes via React 19's `useSyncExternalStore`, and disposes its engines cleanly on unmount
 * (including transparent recovery across React 19 `<StrictMode>` simulated unmount/remount).
 *
 * Mirrors `@fourthplaces/machine/react` (PR #4 on `fourthplaces/shared`).
 */
export function useInlineMachine<
  S,
  E extends BaseEvent,
  D extends object = object,
>(options: InlineMachineOptions<S, E, D>): readonly [S, Dispatch<E>, Machine<S, E>] {
  const optionsRef = useRef(options);
  optionsRef.current = options;

  const makeMachine = (seedState?: S): Machine<S, E> => {
    const opts = optionsRef.current;
    const initialState =
      seedState !== undefined
        ? seedState
        : typeof opts.initialState === 'function'
          ? (opts.initialState as () => S)()
          : opts.initialState;
    const resolvedReducer: Reducer<S, E> =
      'recipe' in opts && opts.recipe
        ? reducers<S, E>(opts.recipe)
        : (opts.reducer as Reducer<S, E>);
    return createMachine<S, E, D>({
      reducer: resolvedReducer,
      engines: opts.engines,
      initialState,
      deps: opts.deps,
    });
  };

  const machineRef = useRef<Machine<S, E> | null>(null);
  if (!machineRef.current) {
    machineRef.current = makeMachine();
  }
  const disposedRef = useRef(false);
  const [, bumpInstanceVersion] = useState(0);

  useEffect(() => {
    if (disposedRef.current) {
      disposedRef.current = false;
      machineRef.current = makeMachine(machineRef.current!.getState());
      bumpInstanceVersion((v) => v + 1);
    }
    const active = machineRef.current!;
    return () => {
      disposedRef.current = true;
      active.dispose();
    };
  }, []);

  const machine = machineRef.current;
  const subscribe = useCallback(
    (onStoreChange: () => void) => machine.subscribe(() => onStoreChange()),
    [machine],
  );
  const getSnapshot = useCallback(() => machine.getState(), [machine]);
  const state = useSyncExternalStore(subscribe, getSnapshot, getSnapshot);

  const dispatch: Dispatch<E> = useCallback((event) => {
    machineRef.current?.dispatch(event);
  }, []);

  return [state, dispatch, machine] as const;
}

import {
  getStageTelemetrySnapshot,
  subscribeStageTelemetry,
  type StageTelemetrySnapshot,
} from './telemetryBus.ts';

export function useStageTelemetry(): StageTelemetrySnapshot {
  return useSyncExternalStore(
    subscribeStageTelemetry,
    getStageTelemetrySnapshot,
    getStageTelemetrySnapshot,
  );
}

/**
 * Pure Immer-backed local `useReducer` (`useRecipe`) with stamped `{ id, at }` events,
 * deep-frozen state, and zero `useEffect`s.
 */
export function useRecipe<S, E extends BaseEvent>(
  recipe: Recipe<S, E>,
  initialState: S | (() => S),
  deps?: Partial<MachineDeps>,
): readonly [S, Dispatch<E>] {
  const depsRef = useRef<MachineDeps | null>(null);
  if (!depsRef.current) {
    const fallback = defaultDeps();
    depsRef.current = {
      ids: deps?.ids ?? fallback.ids,
      clock: deps?.clock ?? fallback.clock,
    };
  }

  const [state, rawDispatch] = useReducer(
    (prev: S, stamped: Stamped<E>) => reducers<S, E>(recipe)(prev, stamped),
    initialState,
    (init) => (typeof init === 'function' ? (init as () => S)() : init),
  );

  const dispatch: Dispatch<E> = useCallback((event) => {
    const d = depsRef.current!;
    rawDispatch({ ...event, id: d.ids(), at: d.clock() } as Stamped<E>);
  }, []);

  return [state, dispatch] as const;
}
