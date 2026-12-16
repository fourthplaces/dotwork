// Typed Studio hooks backed 100% by `.machine` contexts + React 19 `useSyncExternalStore`.
// Zero `DotworkEvent`, zero `useSend`, zero `dispatch`.
// Only Studio containers import `useDotwork`/`useStudio`/`useMachineView` (enforced by scripts/check-walls.mjs).

import React, { createContext, useCallback, useContext, useRef, useSyncExternalStore } from 'react';
import { createMachineReactHooks } from '../machines/react.ts';
import type { StudioRuntime } from '../studio/studioRuntime.ts';
import type { DotworkState } from './state.ts';
import {
  getStageTelemetrySnapshot,
  subscribeStageTelemetry,
  type StageTelemetrySnapshot,
} from './telemetryBus.ts';

export const studioMachineHooks = createMachineReactHooks(useSyncExternalStore, { useRef });
export const { useMachineView, useMachineSnapshot, useMachineInspector } = studioMachineHooks;

const StudioRuntimeContext = createContext<StudioRuntime | null>(null);

export function StudioMachineProvider(props: {
  machine: StudioRuntime;
  children: React.ReactNode;
}): React.ReactElement {
  return React.createElement(
    StudioRuntimeContext.Provider,
    { value: props.machine },
    props.children,
  );
}

export function useStudio(): StudioRuntime {
  const studio = useContext(StudioRuntimeContext);
  if (!studio) {
    throw new Error('StudioMachineProvider missing in component tree');
  }
  return studio;
}

function isPlainObject(v: object): boolean {
  const proto = Object.getPrototypeOf(v);
  return proto === Object.prototype || proto === null;
}

export function shallowEqual(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== 'object' || a === null || typeof b !== 'object' || b === null) return false;
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i += 1) {
      if (!Object.is(a[i], b[i])) return false;
    }
    return true;
  }
  if (!isPlainObject(a) || !isPlainObject(b) || Object.getPrototypeOf(a) !== Object.getPrototypeOf(b)) {
    return false;
  }
  const ka = Object.keys(a as Record<string, unknown>);
  const kb = Object.keys(b as Record<string, unknown>);
  if (ka.length !== kb.length) return false;
  for (const k of ka) {
    if (
      !Object.prototype.hasOwnProperty.call(b, k) ||
      !Object.is((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k])
    ) {
      return false;
    }
  }
  return true;
}

export function useDotwork<T>(
  select: (state: DotworkState) => T,
  same: (a: T, b: T) => boolean = shallowEqual,
): T {
  const studio = useStudio();
  const selectRef = useRef(select);
  selectRef.current = select;
  const sameRef = useRef(same);
  sameRef.current = same;
  const cachedRef = useRef<{ hasValue: boolean; value: T }>({
    hasValue: false,
    value: undefined as T,
  });

  const subscribe = useCallback(
    (onStoreChange: () => void) => studio.subscribe(() => onStoreChange()),
    [studio],
  );
  const getSnapshot = useCallback(() => {
    const next = selectRef.current(studio.getState());
    if (cachedRef.current.hasValue && sameRef.current(cachedRef.current.value, next)) {
      return cachedRef.current.value;
    }
    cachedRef.current = { hasValue: true, value: next };
    return next;
  }, [studio]);

  return useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
}

export function useStageTelemetry(): StageTelemetrySnapshot {
  return useSyncExternalStore(
    subscribeStageTelemetry,
    getStageTelemetrySnapshot,
    getStageTelemetrySnapshot,
  );
}
