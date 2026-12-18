import { useEffect, useRef } from 'react';

export interface MetalMountedHandle {
  destroy(): void;
}

export interface MetalRuntimeHandle<TCtx> {
  ctx: TCtx;
  dispose?: () => void;
}

export interface MetalMountProps<TCtx> {
  /** Compiled `dotwork rail-mounts --target dom` mount function (`mountApp` / `mount<Comp>`). */
  mount: (rootEl: Element, ctx: TCtx, opts?: Record<string, unknown>) => MetalMountedHandle;
  /** Pre-owned Tinkertank `.machine` context (or context map) driving the Metal view. */
  ctx?: TCtx;
  /** Factory creating a panel-scoped context/group whose `dispose()` runs cleanly on unmount (StrictMode-safe). */
  createRuntime?: () => MetalRuntimeHandle<TCtx>;
  /** Optional mount options (`injectCss`, `virtual`, etc.). */
  opts?: Record<string, unknown>;
  /** Optional callback invoked on mount and whenever `onSync` changes to push host state into `ctx`. */
  onSync?: (ctx: TCtx) => void;
  /** Optional subscription setup tied to the mount lifetime (returns cleanup). */
  onConnect?: (ctx: TCtx, runtime: MetalRuntimeHandle<TCtx>) => (() => void) | void;
  className?: string;
}

/**
 * Minimal Strangler-Fig boundary mounting a compiled Paperclip Metal (`.pc` + `.machine` + `.rail`)
 * panel inside a React host tree with zero imperative DOM, zero manual teardown, and deterministic
 * Tinkertank context disposal on unmount.
 */
export function MetalMount<TCtx>(props: MetalMountProps<TCtx>) {
  const { mount, ctx, createRuntime, opts, onSync, onConnect, className } = props;
  const hostRef = useRef<HTMLDivElement | null>(null);
  const activeCtxRef = useRef<TCtx | null>(null);
  const onSyncRef = useRef(onSync);
  onSyncRef.current = onSync;
  const onConnectRef = useRef(onConnect);
  onConnectRef.current = onConnect;

  // Mount & tear down the compiled Metal panel + optional panel-scoped Tinkertank runtime
  useEffect(() => {
    const el = hostRef.current;
    if (!el) return;
    const runtime: MetalRuntimeHandle<TCtx> | null = createRuntime
      ? createRuntime()
      : ctx !== undefined
        ? { ctx }
        : null;
    if (!runtime) return;

    activeCtxRef.current = runtime.ctx;
    onSyncRef.current?.(runtime.ctx);
    const cleanupConnect = onConnectRef.current?.(runtime.ctx, runtime);
    const handle = mount(el, runtime.ctx, opts);

    return () => {
      activeCtxRef.current = null;
      handle.destroy();
      if (typeof cleanupConnect === 'function') cleanupConnect();
      runtime.dispose?.();
    };
  }, [mount, ctx, createRuntime, opts]);

  // Sync latest host props into the live Tinkertank `.machine` context
  useEffect(() => {
    if (activeCtxRef.current !== null) {
      onSync?.(activeCtxRef.current);
    }
  }, [onSync]);

  return <div ref={hostRef} className={className} style={{ display: 'contents' }} />;
}
