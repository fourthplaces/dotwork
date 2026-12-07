// Typed machine hooks & Paperclip-style local machine primitives.
// Only Studio containers import `useDotwork`/`useSend` (enforced by scripts/check-walls.mjs).
// `useRecipe`, `useInlineMachine`, and `createMachineHooks` mirror the planned `@fourthplaces/machine/react`
// upstream API so local interactive widgets run pure reducers + scoped engines with zero `useEffect`s.

import { useCallback, useEffect, useRef, useSyncExternalStore } from 'react';
import {
  createMachine,
  reducers,
  type BaseEvent,
  type Dispatch,
  type EngineCreator,
  type Machine,
  type MachineDeps,
  type Recipe,
  type Reducer,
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
> = {
  /** Pure reducer or Immer recipe `(draft, event) => void`. */
  reducer: Reducer<S, E> | Recipe<S, E>;
  /** Set `true` when `reducer` is an Immer `Recipe` (default: `false`, treats as `Reducer`). */
  isRecipe?: boolean;
  engines?: EngineCreator<S, E, D>[];
  initialState: S | (() => S);
  deps?: D & Partial<MachineDeps>;
};

/**
 * Paperclip Designer-style scoped local state machine (`useInlineMachine`).
 *
 * Instantiates a lightweight `@fourthplaces/machine` instance scoped to a single interactive widget,
 * subscribes via React 19's `useSyncExternalStore`, and disposes its engines cleanly on unmount.
 */
export function useInlineMachine<
  S,
  E extends BaseEvent,
  D extends object = object,
>(options: InlineMachineOptions<S, E, D>): readonly [S, Dispatch<E>, Machine<S, E>] {
  const machineRef = useRef<Machine<S, E> | null>(null);
  if (!machineRef.current) {
    const initialState =
      typeof options.initialState === 'function'
        ? (options.initialState as () => S)()
        : options.initialState;
    const resolvedReducer: Reducer<S, E> = options.isRecipe
      ? reducers<S, E>(options.reducer as Recipe<S, E>)
      : (options.reducer as Reducer<S, E>);
    machineRef.current = createMachine<S, E, D>({
      reducer: resolvedReducer,
      engines: options.engines,
      initialState,
      deps: options.deps,
    });
  }
  const machine = machineRef.current;

  useEffect(() => {
    return () => {
      machine.dispose();
    };
  }, [machine]);

  const subscribe = useCallback(
    (onStoreChange: () => void) => machine.subscribe(() => onStoreChange()),
    [machine],
  );
  const getSnapshot = useCallback(() => machine.getState(), [machine]);
  const state = useSyncExternalStore(subscribe, getSnapshot, getSnapshot);

  return [state, machine.dispatch, machine] as const;
}

/**
 * Pure Immer-backed local `useReducer` (`useRecipe`) with zero effects or engines.
 * Replaces scattered `useState` + prop-sync `useEffect` hooks in stateful UI widgets.
 */
export function useRecipe<S, E extends BaseEvent>(
  recipe: Recipe<S, E>,
  initialState: S | (() => S),
): readonly [S, Dispatch<E>] {
  const [state, dispatch] = useInlineMachine<S, E>({
    reducer: recipe,
    isRecipe: true,
    initialState,
  });
  return [state, dispatch] as const;
}
