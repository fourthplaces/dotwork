import React, { createContext, useContext, useRef, useSyncExternalStore } from 'react';
import type { DesktopEvent } from './events.ts';
import type { DesktopMachineHandle } from './desktopRuntime.ts';
import type { DesktopState } from './state.ts';

const DesktopMachineContext = createContext<DesktopMachineHandle | null>(null);

export function DesktopMachineProvider(props: {
  machine: DesktopMachineHandle;
  children: React.ReactNode;
}): React.ReactElement {
  return React.createElement(
    DesktopMachineContext.Provider,
    { value: props.machine },
    props.children,
  );
}

function useDesktopMachine(): DesktopMachineHandle {
  const machine = useContext(DesktopMachineContext);
  if (!machine) {
    throw new Error('DesktopMachineProvider missing in component tree');
  }
  return machine;
}

function shallowEqual(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== 'object' || a === null || typeof b !== 'object' || b === null) return false;
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i += 1) {
      if (!Object.is(a[i], b[i])) return false;
    }
    return true;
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

export const useDesktop = <T>(
  selector: (state: DesktopState) => T,
  same: (a: T, b: T) => boolean = shallowEqual,
): T => {
  const machine = useDesktopMachine();
  const cachedRef = useRef<{ hasValue: boolean; value: T }>({ hasValue: false, value: undefined as T });
  const getSnapshot = () => {
    const next = selector(machine.getState());
    if (cachedRef.current.hasValue && same(cachedRef.current.value, next)) {
      return cachedRef.current.value;
    }
    cachedRef.current = { hasValue: true, value: next };
    return next;
  };
  return useSyncExternalStore(machine.subscribe, getSnapshot, getSnapshot);
};

export const useDesktopSend = (): ((event: DesktopEvent) => void) => useDesktopMachine().dispatch;
