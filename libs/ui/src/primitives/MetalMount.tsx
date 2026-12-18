import { useEffect, useRef } from 'react';

export interface MetalMountedHandle {
  destroy(): void;
}

export interface MetalRuntimeHandle<TCtx> {
  ctx: TCtx;
  dispose?: () => void;
}

export interface MetalDragSourceConfig {
  /** Custom MIME type written to `DataTransfer` (alongside `text/plain`). */
  mime: string;
  /** Resolve a `data-dw-drag-id` attribute into serialized drag payload (null aborts drag metadata). */
  resolve: (dragId: string) => string | null;
  onStart?: (dragId: string) => void;
  onEnd?: () => void;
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
  /** Optional native HTML5 Drag-Source delegation for elements carrying `data-dw-drag-id`. */
  dragSource?: MetalDragSourceConfig;
  className?: string;
}

/**
 * Minimal Strangler-Fig boundary mounting a compiled Paperclip Metal (`.pc` + `.machine` + `.rail`)
 * panel inside a React host tree with zero imperative DOM, zero manual teardown, and deterministic
 * Tinkertank context disposal on unmount.
 */
export function MetalMount<TCtx>(props: MetalMountProps<TCtx>) {
  const { mount, ctx, createRuntime, opts, onSync, onConnect, dragSource, className } = props;
  const hostRef = useRef<HTMLDivElement | null>(null);
  const activeCtxRef = useRef<TCtx | null>(null);
  const lastSyncedFnRef = useRef<((c: TCtx) => void) | undefined>(undefined);
  const onSyncRef = useRef(onSync);
  onSyncRef.current = onSync;
  const onConnectRef = useRef(onConnect);
  onConnectRef.current = onConnect;
  const dragSourceRef = useRef(dragSource);
  dragSourceRef.current = dragSource;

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
    lastSyncedFnRef.current = onSyncRef.current;
    onSyncRef.current?.(runtime.ctx);
    const cleanupConnect = onConnectRef.current?.(runtime.ctx, runtime);
    const handle = mount(el, runtime.ctx, opts);

    let dragStartTimer: number | null = null;
    const cancelPendingDragStart = () => {
      if (dragStartTimer === null) return;
      if (typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(dragStartTimer);
      } else {
        clearTimeout(dragStartTimer);
      }
      dragStartTimer = null;
    };
    const onDragStart = (ev: DragEvent) => {
      const ds = dragSourceRef.current;
      if (!ds) return;
      const target = ev.target instanceof Element ? ev.target.closest('[data-dw-drag-id]') : null;
      const dragId = target?.getAttribute('data-dw-drag-id');
      if (!dragId) return;
      const serialized = ds.resolve(dragId);
      if (serialized == null) return;
      if (ev.dataTransfer) {
        ev.dataTransfer.effectAllowed = 'copy';
        ev.dataTransfer.setData(ds.mime, serialized);
        ev.dataTransfer.setData('text/plain', dragId);
      }
      // Defer visual dragging state (e.g. overlay pointer-events: none) by one animation frame
      // so the browser finishes establishing the native drag image & session before hit-testing changes.
      cancelPendingDragStart();
      if (typeof requestAnimationFrame === 'function') {
        dragStartTimer = requestAnimationFrame(() => {
          dragStartTimer = null;
          dragSourceRef.current?.onStart?.(dragId);
        });
      } else {
        dragStartTimer = window.setTimeout(() => {
          dragStartTimer = null;
          dragSourceRef.current?.onStart?.(dragId);
        }, 0);
      }
    };
    const onDragEnd = () => {
      cancelPendingDragStart();
      dragSourceRef.current?.onEnd?.();
    };
    el.addEventListener('dragstart', onDragStart);
    el.addEventListener('dragend', onDragEnd);

    return () => {
      cancelPendingDragStart();
      el.removeEventListener('dragstart', onDragStart);
      el.removeEventListener('dragend', onDragEnd);
      activeCtxRef.current = null;
      lastSyncedFnRef.current = undefined;
      handle.destroy();
      if (typeof cleanupConnect === 'function') cleanupConnect();
      runtime.dispose?.();
    };
  }, [mount, ctx, createRuntime, opts]);

  // Sync latest host props into the live Tinkertank `.machine` context (skips redundant initial double-sync)
  useEffect(() => {
    if (activeCtxRef.current !== null && onSync && onSync !== lastSyncedFnRef.current) {
      lastSyncedFnRef.current = onSync;
      onSync(activeCtxRef.current);
    }
  }, [onSync]);

  return <div ref={hostRef} className={className} style={{ display: 'contents' }} />;
}
