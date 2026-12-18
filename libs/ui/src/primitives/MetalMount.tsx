import { useEffect, useRef } from 'react';

export interface MetalMountedHandle {
  destroy(): void;
}

export interface MetalMountProps<TCtx> {
  /** Compiled `dotwork rail-mounts --target dom` mount function (`mountApp` / `mount<Comp>`). */
  mount: (rootEl: Element, ctx: TCtx, opts?: Record<string, unknown>) => MetalMountedHandle;
  /** Tinkertank `.machine` context (or context map) driving the Metal view. */
  ctx: TCtx;
  /** Optional mount options (`injectCss`, `virtual`, etc.). */
  opts?: Record<string, unknown>;
  /** Optional callback invoked on mount and whenever `syncDeps` change to push host state into `ctx`. */
  onSync?: (ctx: TCtx) => void;
  /** Optional subscription setup tied to the mount lifetime (returns cleanup). */
  onConnect?: (ctx: TCtx) => (() => void) | void;
  className?: string;
}

/**
 * Minimal Strangler-Fig boundary mounting a compiled Paperclip Metal (`.pc` + `.machine` + `.rail`)
 * panel inside a React host tree with zero imperative DOM or manual teardown in host containers.
 */
export function MetalMount<TCtx>(props: MetalMountProps<TCtx>) {
  const { mount, ctx, opts, onSync, onConnect, className } = props;
  const hostRef = useRef<HTMLDivElement | null>(null);
  const onConnectRef = useRef(onConnect);
  onConnectRef.current = onConnect;

  // Sync latest host props into the Tinkertank `.machine` context
  useEffect(() => {
    onSync?.(ctx);
  }, [ctx, onSync]);

  // Mount & tear down the compiled Metal panel cleanly on container lifecycle
  useEffect(() => {
    const el = hostRef.current;
    if (!el) return;
    const cleanupConnect = onConnectRef.current?.(ctx);
    const handle = mount(el, ctx, opts);
    return () => {
      handle.destroy();
      if (typeof cleanupConnect === 'function') cleanupConnect();
    };
  }, [mount, ctx, opts]);

  return <div ref={hostRef} className={className} style={{ display: 'contents' }} />;
}
