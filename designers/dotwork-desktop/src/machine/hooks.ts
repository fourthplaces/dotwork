import React, {
  createContext,
  useContext,
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react';
import { createMachineReactHooks, shallowEqual } from '@dotwork/studio';
import type { DesktopEvent } from './events.ts';
import type { DesktopMachineHandle } from './desktopRuntime.ts';
import type { DesktopState } from './state.ts';

export const desktopMachineHooks = createMachineReactHooks(useSyncExternalStore);
export const {
  useMachineView,
  useOptionalMachineView,
  useMachineSnapshot,
  useMachineInspector,
} = desktopMachineHooks;

/**
 * React 19 StrictMode-safe lifecycle hook for `.machine` context/group handles.
 * Never allocates side effects during render (all contexts start in `idle`/`unbooted`),
 * boots inside `useEffect`, disposes cleanly on unmount, and recreates a fresh handle on
 * StrictMode's mount -> cleanup -> remount cycle so a disposed handle is never reused.
 */
export function useOwnedDisposable<T extends { readonly dispose: () => void }>(
  create: () => T,
  onMount?: (instance: T) => void,
): T {
  const ref = useRef<T | null>(null);
  const disposedRef = useRef(false);
  const [, bump] = useState(0);

  if (ref.current === null) {
    ref.current = create();
  }

  useEffect(() => {
    let instance = ref.current;
    if (!instance || disposedRef.current) {
      disposedRef.current = false;
      instance = create();
      ref.current = instance;
      bump((v) => v + 1);
    }
    onMount?.(instance);
    return () => {
      disposedRef.current = true;
      instance.dispose();
    };
  }, []);

  return ref.current;
}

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

export const useDesktop = <T>(
  selector: (state: DesktopState) => T,
  same: (a: T, b: T) => boolean = shallowEqual,
): T => {
  const machine = useDesktopMachine();
  const cachedRef = useRef<{ hasValue: boolean; value: T }>({
    hasValue: false,
    value: undefined as T,
  });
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
