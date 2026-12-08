// Single-source-of-truth isolated `Surface::Web` runtime for `dotwork-server`.
// Compiled into `libs/rust/dotwork-server/assets/surface-runtime.js` and served via
// `/api/dotwork/surface-runtime.js` — zero inline JS duplication in Rust!

import {
  createCanvasBridgeEnvelope,
  isCanvasBridgeEnvelope,
  isStudioToSurfaceMessage,
  RenderEngineRegistry,
  type Box,
  type CanvasLogLevel,
  type CanvasSurfaceDiagnostic,
  type HitCandidate,
  type HitIntent,
  type RenderEnginePlugin,
  type StageHost,
  type StudioToSurfaceMessage,
  type SurfaceToStudioMessage,
} from '@dotwork/stage-protocol';
import {
  captureEngineSnapshot,
  guardEnginePlugin,
  installGlobalEngineKit,
  restoreEngineSnapshot,
} from './engineLoader.ts';

export interface SurfaceScriptMeta {
  component: string;
  src: string;
  name?: string | null;
}

export interface MountedArtifactBootstrap {
  targetId?: string;
  payload?: unknown;
  artifactKey?: {
    sourceFile?: string;
    componentName?: string;
  };
}

export interface DotworkSurfaceBootConfig {
  sessionId: string;
  entryPath: string;
  targetId: string;
  initialMode?: 'design' | 'preview';
  engineEntryPath?: string | null;
  engineEntries?: Record<string, string> | null;
  mountedArtifacts?: Record<string, MountedArtifactBootstrap> | null;
  initialPayload?: unknown;
  scripts?: SurfaceScriptMeta[];
  parentOrigin?: string | null;
  bridgeToken?: string | null;
}

interface MountedHtmlController {
  update?: (
    nextProps: Record<string, unknown>,
    nextVariants: Record<string, boolean>,
    mode: 'canvas' | 'preview',
  ) => void;
  unmount?: () => void;
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!target || typeof target !== 'object') return false;
  const el = target as { tagName?: string; isContentEditable?: boolean };
  const tag = typeof el.tagName === 'string' ? el.tagName.toUpperCase() : '';
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el.isContentEditable === true;
}

function resolveValidOrigin(raw: string | null | undefined): string | null {
  if (!raw || raw === '*') return null;
  try {
    const parsed = new URL(raw);
    return parsed.origin && parsed.origin !== 'null' ? parsed.origin : null;
  } catch {
    return null;
  }
}

function encodePathSegments(raw: string): string {
  return raw
    .replace(/^\/+/, '')
    .split('/')
    .filter((seg) => seg.length > 0 && seg !== '.' && seg !== '..')
    .map((seg) => encodeURIComponent(seg))
    .join('/');
}

export function bootDotworkSurface(boot: DotworkSurfaceBootConfig): { dispose: () => void } {
  installGlobalEngineKit();

  const embedded = typeof window !== 'undefined' && Boolean(window.parent && window.parent !== window);
  const searchParams =
    typeof window !== 'undefined' && window.location
      ? new URLSearchParams(window.location.search)
      : new URLSearchParams();

  const pinnedParentOrigin = resolveValidOrigin(
    boot.parentOrigin ?? searchParams.get('parentOrigin'),
  );
  const bridgeToken = boot.bridgeToken ?? searchParams.get('token') ?? undefined;
  const queryMode = searchParams.get('mode');
  const resolvedInitialMode: 'design' | 'preview' =
    queryMode === 'design' || queryMode === 'preview'
      ? queryMode
      : boot.initialMode === 'design' || boot.initialMode === 'preview'
        ? boot.initialMode
        : embedded
          ? 'design'
          : 'preview';

  let mode: 'design' | 'preview' = resolvedInitialMode;
  let paused = mode !== 'preview';
  let revision = 0;
  let disposed = false;
  let activeHost: StageHost | null = null;
  let lastPayload: unknown = boot.initialPayload ?? null;
  let currentVariants: Record<string, boolean> = {};
  let controllerGen = 0;
  let engineBootGen = 0;
  let mountHydrateGen = 0;
  const localRegistry = new RenderEngineRegistry();
  const mountedHtmlControllers: MountedHtmlController[] = [];
  const mountedChildHosts: Array<{
    el: HTMLElement;
    targetId: string;
    componentName: string;
    host: StageHost;
  }> = [];
  let mountedArtifactsMap: Record<string, MountedArtifactBootstrap> = {
    ...(boot.mountedArtifacts ?? {}),
  };

  const rootEl = typeof document !== 'undefined' ? document.getElementById('dw-surface-root') : null;
  const initialHtmlMarkup = boot.targetId === 'html' && rootEl ? rootEl.innerHTML : '';
  const errorBoxEl = typeof document !== 'undefined' ? document.getElementById('dw-surface-error') : null;
  const hudEl = typeof document !== 'undefined' ? document.getElementById('dw-standalone-hud') : null;
  const hudBadgeEl = typeof document !== 'undefined' ? document.getElementById('dw-hud-badge') : null;
  const hudModeBtn = typeof document !== 'undefined' ? document.getElementById('dw-hud-mode') : null;
  const hudResetBtn = typeof document !== 'undefined' ? document.getElementById('dw-hud-reset') : null;

  const postToParent = (message: SurfaceToStudioMessage) => {
    if (disposed || !embedded || !pinnedParentOrigin) return;
    try {
      window.parent.postMessage(
        createCanvasBridgeEnvelope(boot.sessionId, revision, message, bridgeToken),
        pinnedParentOrigin,
      );
    } catch {
      // Ignore transient detached-parent postMessage failures
    }
  };

  const showError = (diagnostic: CanvasSurfaceDiagnostic, fatal = false) => {
    if (errorBoxEl) {
      errorBoxEl.style.display = 'block';
      const loc = diagnostic.file
        ? `${diagnostic.file}${diagnostic.line ? `:${diagnostic.line}` : ''}`
        : boot.targetId;
      errorBoxEl.textContent = `Surface error (${loc}):\n${diagnostic.message}`;
    }
    postToParent({ type: 'error', diagnostic, fatal });
  };

  const clearError = () => {
    if (errorBoxEl) {
      errorBoxEl.style.display = 'none';
      errorBoxEl.textContent = '';
    }
  };

  const syncStandaloneHud = () => {
    if (embedded || !hudEl) return;
    hudEl.style.display = 'flex';
    if (hudBadgeEl) {
      hudBadgeEl.textContent = `${boot.targetId} · ${mode}`;
    }
    if (hudModeBtn) {
      hudModeBtn.textContent = mode === 'preview' ? 'Design' : 'Play';
    }
  };

  // --- HTML Target Helpers ---
  const emitHtmlRects = () => {
    if (disposed || boot.targetId !== 'html' || !rootEl) return;
    const rects: Record<string, Box> = {};
    rootEl.querySelectorAll('[data-pc-virt-id], [data-pc-id]').forEach((el) => {
      const id = el.getAttribute('data-pc-virt-id') || el.getAttribute('data-pc-id');
      if (!id) return;
      const r = el.getBoundingClientRect();
      if (r.width > 0 || r.height > 0) {
        rects[id] = { x: r.left, y: r.top, width: r.width, height: r.height };
      }
    });
    postToParent({ type: 'rectsUpdated', revision, rects });
  };

  const unmountHtmlControllers = (restoreMarkup: boolean) => {
    controllerGen += 1;
    while (mountedHtmlControllers.length > 0) {
      const inst = mountedHtmlControllers.pop();
      try {
        inst?.unmount?.();
      } catch {
        // Isolate teardown errors
      }
    }
    if (restoreMarkup && rootEl && boot.targetId === 'html') {
      rootEl.innerHTML = initialHtmlMarkup;
    }
  };

  const syncHtmlControllers = async () => {
    if (disposed || boot.targetId !== 'html' || !rootEl) return;
    if (mode !== 'preview') {
      const hadControllers = mountedHtmlControllers.length > 0;
      unmountHtmlControllers(hadControllers);
      if (hadControllers) {
        await hydrateMountedTargets(false);
      }
      emitHtmlRects();
      return;
    }
    const scripts = boot.scripts ?? [];
    if (scripts.length === 0) return;
    if (mountedHtmlControllers.length > 0) {
      for (const inst of mountedHtmlControllers) {
        try {
          inst.update?.({}, currentVariants, 'preview');
        } catch {
          // Ignore update faults
        }
      }
      return;
    }

    const gen = ++controllerGen;
    for (const s of scripts) {
      const cleanRel = encodePathSegments(
        String(s.src || '')
          .replace(/^\.\//, '')
          .replace(/^code\//, ''),
      );
      if (!cleanRel) continue;
      try {
        const url = `/api/dotwork/sessions/${encodeURIComponent(boot.sessionId)}/code-esm/${cleanRel}?v=${Date.now()}`;
        const mod = (await import(/* @vite-ignore */ url)) as {
          mount?: (
            ctx: Record<string, unknown>,
            props: Record<string, unknown>,
          ) => MountedHtmlController | Promise<MountedHtmlController>;
        };
        if (gen !== controllerGen || mode !== 'preview' || disposed) return;
        if (typeof mod.mount !== 'function') continue;

        const outlet =
          rootEl.querySelector(`[data-pc-component="${s.component}"]`) ??
          rootEl.querySelector('[data-pc-slot]')?.parentElement ??
          rootEl;
        const slotNodes = new Map<string, Element>();
        outlet.querySelectorAll('[data-pc-slot]').forEach((el) => {
          const slotName = el.getAttribute('data-pc-slot');
          if (slotName && !slotNodes.has(slotName)) slotNodes.set(slotName, el);
        });
        const ctx = {
          el: outlet,
          renderMode: 'preview' as const,
          variants: { ...currentVariants },
          emit(ev: string, detail: unknown) {
            postToParent({
              type: 'log',
              level: 'log',
              text: `[event:${ev}] ${JSON.stringify(detail ?? {})}`,
            });
          },
          mountSlot(name: string, target: HTMLElement) {
            const node = slotNodes.get(name);
            if (!node || !target) return () => {};
            const origParent = node.parentNode;
            const origNext = node.nextSibling;
            target.appendChild(node);
            return () => {
              if (origParent) {
                origParent.insertBefore(node, origNext);
              }
            };
          },
        };
        const inst = await mod.mount(ctx, {});
        if (gen !== controllerGen || mode !== 'preview' || disposed) {
          try {
            inst?.unmount?.();
          } catch {
            // Ignore
          }
          return;
        }
        if (inst) mountedHtmlControllers.push(inst);
      } catch (err) {
        showError(
          {
            message: err instanceof Error ? err.message : String(err),
            file: s.src,
          },
          false,
        );
      }
    }
    emitHtmlRects();
  };

  const hitTestHtml = (
    requestId: number,
    surfaceId: string,
    x: number,
    y: number,
    intent: HitIntent,
  ) => {
    if (typeof document === 'undefined') return;
    const els = document.elementsFromPoint(x, y);
    const seen = new Set<string>();
    const path: HitCandidate[] = [];
    for (const el of els) {
      const pcEl = el.closest?.('[data-pc-virt-id], [data-pc-id]');
      if (!pcEl) continue;
      const virtId = pcEl.getAttribute('data-pc-virt-id') || pcEl.getAttribute('data-pc-id');
      const sourceId = pcEl.getAttribute('data-pc-source-id') || virtId;
      if (!virtId || !sourceId || seen.has(virtId)) continue;
      seen.add(virtId);
      const r = pcEl.getBoundingClientRect();
      const label = pcEl.tagName.toLowerCase();
      path.push({
        ref: {
          targetId: 'html',
          surfaceId,
          mountPath: [],
          runtimeId: virtId,
          virtId,
          sourceId,
        },
        label,
        role: 'object',
        selectable: true,
        drillable: false,
        overlays: [
          {
            id: `hit:${virtId}`,
            shape: { kind: 'rect', box: { x: r.left, y: r.top, width: r.width, height: r.height } },
            tone: intent === 'hover' ? 'hover' : 'selection',
            label,
          },
        ],
      });
    }
    path.reverse();
    postToParent({
      type: 'hitTestResult',
      requestId,
      revision,
      target: path.length > 0 ? path[path.length - 1]! : null,
      path,
    });
  };

  // --- Custom Engine Boot / Hot Reload (generation-guarded, swap-after-mount) ---
  const bootCustomEngine = async (payload: unknown, preserveState = false) => {
    if (disposed || !rootEl) return;
    const entry = boot.engineEntryPath;
    if (!entry) {
      showError(
        { message: `No custom engine module found for target "${boot.targetId}"`, file: boot.entryPath },
        true,
      );
      return;
    }
    const gen = ++engineBootGen;
    clearError();
    const savedSnap = preserveState ? captureEngineSnapshot(activeHost) : undefined;
    try {
      const encodedEntry = encodePathSegments(entry);
      const url = `/api/dotwork/sessions/${encodeURIComponent(boot.sessionId)}/engines-esm/${encodedEntry}?v=${Date.now()}`;
      const mod = (await import(/* @vite-ignore */ url)) as {
        default?: RenderEnginePlugin;
        engine?: RenderEnginePlugin;
        plugin?: RenderEnginePlugin;
      };
      if (disposed || gen !== engineBootGen) return;
      const rawPlugin = mod.default ?? mod.engine ?? mod.plugin;
      if (!rawPlugin || typeof rawPlugin.createHost !== 'function') {
        throw new Error(`Engine module ${entry} did not export a RenderEnginePlugin`);
      }
      const guarded = guardEnginePlugin(rawPlugin, {
        sourceFile: `engines/${entry}`,
        onError: (e) =>
          showError(
            { message: e.message, file: e.file, line: e.line, column: e.column, stack: e.stack },
            false,
          ),
      });
      const nextHost = guarded.createHost({
        registry: localRegistry,
        initialPayload: payload,
      });
      if (disposed || gen !== engineBootGen) {
        nextHost.dispose();
        return;
      }
      const prevHost = activeHost;
      activeHost = nextHost;
      prevHost?.dispose();
      nextHost.subscribe((fact) => {
        if (fact.kind === 'rectsUpdated') {
          postToParent({ type: 'rectsUpdated', revision, rects: fact.rects });
        }
      });
      nextHost.authoring?.attachSurfaceElement?.('main', rootEl);
      if (savedSnap !== undefined) {
        restoreEngineSnapshot(nextHost, savedSnap);
      }
      nextHost.send({ kind: 'setMode', mode });
      nextHost.send({ kind: 'setPlaying', playing: !paused });
    } catch (err) {
      if (gen !== engineBootGen) return;
      showError(
        {
          message: err instanceof Error ? err.message : String(err),
          file: entry,
          stack: err instanceof Error ? err.stack : undefined,
        },
        !activeHost,
      );
    }
  };

  const disposeMountedChildHosts = () => {
    mountHydrateGen += 1;
    while (mountedChildHosts.length > 0) {
      const entry = mountedChildHosts.pop();
      try {
        entry?.host.dispose();
      } catch {
        // Ignore teardown faults
      }
    }
  };

  const findArtifactPayload = (targetId: string, componentName: string, sourceFile?: string | null): unknown => {
    for (const art of Object.values(mountedArtifactsMap)) {
      if (!art) continue;
      if (art.targetId === targetId) {
        const nameMatch = !componentName || art.artifactKey?.componentName === componentName;
        const fileMatch = !sourceFile || !art.artifactKey?.sourceFile || art.artifactKey.sourceFile === sourceFile;
        if (nameMatch && fileMatch) return art.payload ?? null;
      }
    }
    for (const art of Object.values(mountedArtifactsMap)) {
      if (art?.targetId === targetId) return art.payload ?? null;
    }
    return null;
  };

  const hydrateMountedTargets = async (preserveState = false) => {
    if (disposed || boot.targetId !== 'html' || !rootEl) return;
    const mountEls = Array.from(rootEl.querySelectorAll<HTMLElement>('[data-pc-mount][data-pc-target]'));
    if (mountEls.length === 0) return;

    const savedByKey = new Map<string, unknown>();
    if (preserveState) {
      for (const m of mountedChildHosts) {
        const snap = captureEngineSnapshot(m.host);
        if (snap !== undefined) savedByKey.set(`${m.targetId}:${m.componentName}`, snap);
      }
    }
    disposeMountedChildHosts();
    const gen = ++mountHydrateGen;
    const entries = boot.engineEntries ?? {};

    for (const el of mountEls) {
      const targetId = el.getAttribute('data-pc-target') ?? '';
      const componentName = el.getAttribute('data-pc-mount') ?? '';
      const sourceFile = el.getAttribute('data-pc-source-file');
      const entryPath = entries[targetId];
      if (!entryPath) continue;
      try {
        const encodedEntry = encodePathSegments(entryPath);
        const url = `/api/dotwork/sessions/${encodeURIComponent(boot.sessionId)}/engines-esm/${encodedEntry}?v=${Date.now()}`;
        const mod = (await import(/* @vite-ignore */ url)) as {
          default?: RenderEnginePlugin;
          engine?: RenderEnginePlugin;
          plugin?: RenderEnginePlugin;
        };
        if (disposed || gen !== mountHydrateGen) return;
        const rawPlugin = mod.default ?? mod.engine ?? mod.plugin;
        if (!rawPlugin || typeof rawPlugin.createHost !== 'function') continue;
        const guarded = guardEnginePlugin(rawPlugin, {
          sourceFile: `engines/${entryPath}`,
          onError: (e) =>
            showError(
              { message: e.message, file: e.file, line: e.line, column: e.column, stack: e.stack },
              false,
            ),
        });
        const childPayload = findArtifactPayload(targetId, componentName, sourceFile);
        const childHost = guarded.createHost({
          registry: localRegistry,
          initialPayload: childPayload,
        });
        if (disposed || gen !== mountHydrateGen) {
          childHost.dispose();
          return;
        }
        childHost.authoring?.attachSurfaceElement?.(`mount:${componentName}`, el);
        const prevSnap = savedByKey.get(`${targetId}:${componentName}`);
        if (prevSnap !== undefined) {
          restoreEngineSnapshot(childHost, prevSnap);
        }
        childHost.send({ kind: 'setMode', mode });
        childHost.send({ kind: 'setPlaying', playing: !paused });
        mountedChildHosts.push({ el, targetId, componentName, host: childHost });
      } catch (err) {
        showError(
          { message: err instanceof Error ? err.message : String(err), file: entryPath },
          false,
        );
      }
    }
    emitHtmlRects();
  };

  // --- Exhaustive CanvasBridge Studio -> Surface Dispatcher ---
  const applyMode = (nextMode: 'design' | 'preview', nextPaused?: boolean) => {
    mode = nextMode;
    paused = nextPaused !== undefined ? nextPaused : mode !== 'preview';
    syncStandaloneHud();
    if (boot.targetId === 'html') {
      for (const child of mountedChildHosts) {
        child.host.send({ kind: 'setMode', mode });
        child.host.send({ kind: 'setPlaying', playing: !paused });
      }
      void syncHtmlControllers();
    } else if (activeHost) {
      activeHost.send({ kind: 'setMode', mode });
      activeHost.send({ kind: 'setPlaying', playing: !paused });
    }
  };

  const handleStudioMessage = async (msg: StudioToSurfaceMessage): Promise<void> => {
    switch (msg.type) {
      case 'handshake': {
        applyMode(msg.mode, msg.paused);
        return;
      }
      case 'setMode': {
        applyMode(msg.mode);
        return;
      }
      case 'setPaused': {
        paused = msg.paused;
        if (activeHost) {
          activeHost.send({ kind: 'setPlaying', playing: !paused });
        }
        for (const child of mountedChildHosts) {
          child.host.send({ kind: 'setPlaying', playing: !paused });
        }
        return;
      }
      case 'patchVars': {
        if (typeof document !== 'undefined') {
          for (const [k, v] of Object.entries(msg.vars)) {
            document.documentElement.style.setProperty(k.startsWith('--') ? k : `--${k}`, String(v));
          }
          emitHtmlRects();
        }
        return;
      }
      case 'applyPayload': {
        revision = msg.revision;
        lastPayload = msg.payload;
        try {
          if (boot.targetId === 'html') {
            const p = msg.payload as { css?: string } | null;
            if (p && typeof p.css === 'string') {
              const styleTag = document.getElementById('dw-surface-pc-css');
              if (styleTag) styleTag.textContent = p.css;
            }
            emitHtmlRects();
          } else if (activeHost) {
            activeHost.send({ kind: 'applyPayload', payload: msg.payload });
          }
          postToParent({ type: 'updated', revision, outcome: 'hot' });
        } catch (err) {
          showError({ message: err instanceof Error ? err.message : String(err) }, false);
          postToParent({ type: 'updated', revision, outcome: 'failed' });
        }
        return;
      }
      case 'setVariants': {
        currentVariants = { ...msg.variants };
        if (rootEl) {
          for (const [k, v] of Object.entries(msg.variants)) {
            if (v) rootEl.setAttribute(`data-pc-variant-${k}`, 'true');
            else rootEl.removeAttribute(`data-pc-variant-${k}`);
          }
        }
        for (const inst of mountedHtmlControllers) {
          try {
            inst.update?.({}, currentVariants, mode === 'preview' ? 'preview' : 'canvas');
          } catch {
            // Ignore
          }
        }
        emitHtmlRects();
        return;
      }
      case 'reset': {
        if (boot.targetId === 'html') {
          unmountHtmlControllers(true);
          void hydrateMountedTargets(false).then(() => {
            if (mode === 'preview') void syncHtmlControllers();
          });
          emitHtmlRects();
        } else if (activeHost) {
          activeHost.send({ kind: 'resetSim' });
        }
        return;
      }
      case 'hitTest': {
        if (boot.targetId === 'html') {
          hitTestHtml(msg.requestId, msg.surfaceId, msg.x, msg.y, msg.intent);
        } else if (activeHost?.interaction) {
          const res = await activeHost.interaction.hitTest({
            requestId: msg.requestId,
            surfaceId: msg.surfaceId,
            point: { x: msg.x, y: msg.y },
            intent: msg.intent,
          });
          postToParent({
            type: 'hitTestResult',
            requestId: res.requestId,
            revision: res.revision,
            target: res.target,
            path: res.path,
          });
        } else {
          postToParent({
            type: 'hitTestResult',
            requestId: msg.requestId,
            revision,
            target: null,
            path: [],
          });
        }
        return;
      }
      default: {
        const _exhaustive: never = msg;
        return _exhaustive;
      }
    }
  };

  // --- Console, Error, Keyboard, Resize & Bridge Wiring ---
  const origConsole: Partial<Record<CanvasLogLevel, (...args: unknown[]) => void>> = {};
  if (embedded) {
    for (const level of ['log', 'warn', 'error'] as const) {
      origConsole[level] = console[level].bind(console);
      console[level] = (...args: unknown[]) => {
        origConsole[level]?.(...args);
        postToParent({ type: 'log', level, text: args.map(String).join(' ') });
      };
    }
  }

  const onWindowError = (e: ErrorEvent) => {
    showError(
      {
        message: e.message || 'Unhandled surface error',
        file: e.filename || undefined,
        line: e.lineno || undefined,
        column: e.colno || undefined,
      },
      false,
    );
  };
  const onUnhandledRejection = (e: PromiseRejectionEvent) => {
    const reason = e.reason;
    showError(
      {
        message: reason instanceof Error ? reason.message : String(reason ?? 'Unhandled rejection'),
        stack: reason instanceof Error ? reason.stack : undefined,
      },
      false,
    );
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape' && embedded && mode === 'preview' && !e.defaultPrevented && !isEditableTarget(e.target)) {
      postToParent({ type: 'requestExit' });
    }
  };
  const onResize = () => {
    if (boot.targetId === 'html') {
      for (const child of mountedChildHosts) {
        const r = child.el.getBoundingClientRect();
        if (r.width > 0 && r.height > 0) {
          child.host.send({
            kind: 'resize',
            width: Math.round(r.width),
            height: Math.round(r.height),
            dpr: window.devicePixelRatio || 1,
          });
        }
      }
      emitHtmlRects();
    } else if (activeHost && typeof window !== 'undefined') {
      activeHost.send({
        kind: 'resize',
        width: window.innerWidth,
        height: window.innerHeight,
        dpr: window.devicePixelRatio || 1,
      });
    }
  };
  const onMessage = (ev: MessageEvent) => {
    if (disposed || !embedded || !pinnedParentOrigin) return;
    if (ev.source !== window.parent) return;
    if (ev.origin !== pinnedParentOrigin) return;
    if (!isCanvasBridgeEnvelope(ev.data, boot.sessionId, bridgeToken)) return;
    if (!isStudioToSurfaceMessage(ev.data.message)) return;
    void handleStudioMessage(ev.data.message);
  };

  if (typeof window !== 'undefined') {
    window.addEventListener('error', onWindowError);
    window.addEventListener('unhandledrejection', onUnhandledRejection);
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('resize', onResize);
    window.addEventListener('message', onMessage);
  }

  let ro: ResizeObserver | null = null;
  let mo: MutationObserver | null = null;
  if (boot.targetId === 'html' && rootEl && typeof ResizeObserver !== 'undefined') {
    ro = new ResizeObserver(() => emitHtmlRects());
    ro.observe(rootEl);
  }
  if (boot.targetId === 'html' && rootEl && typeof MutationObserver !== 'undefined') {
    mo = new MutationObserver(() => emitHtmlRects());
    mo.observe(rootEl, { childList: true, subtree: true, attributes: true });
  }
  if (boot.targetId === 'html' && typeof document !== 'undefined' && document.fonts?.ready) {
    void document.fonts.ready.then(() => emitHtmlRects());
  }

  // Standalone HUD controls & real SessionEvent SSE live reload
  const onHudModeClick = () => {
    applyMode(mode === 'preview' ? 'design' : 'preview');
  };
  const onHudResetClick = () => {
    void handleStudioMessage({ type: 'reset' });
  };
  if (!embedded) {
    syncStandaloneHud();
    hudModeBtn?.addEventListener('click', onHudModeClick);
    hudResetBtn?.addEventListener('click', onHudResetClick);
  }

  let eventSource: EventSource | null = null;
  if (!embedded && typeof EventSource !== 'undefined') {
    try {
      const es = new EventSource(
        `/api/dotwork/sessions/${encodeURIComponent(boot.sessionId)}/events`,
      );
      es.onmessage = (ev) => {
        try {
          const parsed = JSON.parse(ev.data) as { eventType?: string; rev?: number };
          const kind = parsed.eventType;
          if (kind === 'pc_updated') {
            const encodedPc = encodePathSegments(boot.entryPath);
            void fetch(
              `/api/dotwork/sessions/${encodeURIComponent(boot.sessionId)}/pc-compile/${encodedPc}`,
            )
              .then((r) => r.json())
              .then((json: { ok?: boolean; compiled?: { payload?: unknown } }) => {
                if (json?.ok && json.compiled) {
                  void handleStudioMessage({
                    type: 'applyPayload',
                    payload: json.compiled.payload,
                    revision: parsed.rev ?? revision + 1,
                  });
                }
              })
              .catch(() => {});
          } else if (kind === 'engine_updated') {
            if (boot.targetId !== 'html') {
              void bootCustomEngine(lastPayload, true);
            } else {
              void hydrateMountedTargets(true);
            }
          } else if (kind === 'code_updated' && boot.targetId === 'html' && mode === 'preview') {
            unmountHtmlControllers(true);
            void hydrateMountedTargets(true).then(() => void syncHtmlControllers());
          }
        } catch {
          // Ignore malformed SSE frames
        }
      };
      eventSource = es;
    } catch {
      // EventSource unavailable
    }
  }

  // Initial boot: announce bridge ready immediately so Studio can recover even a failed first boot
  postToParent({ type: 'ready', capabilities: { supportsHotPatch: true } });
  if (boot.targetId === 'html') {
    void hydrateMountedTargets(false).then(() => {
      void syncHtmlControllers();
      emitHtmlRects();
    });
  } else {
    void bootCustomEngine(lastPayload, false);
  }

  return {
    dispose() {
      if (disposed) return;
      disposed = true;
      ro?.disconnect();
      mo?.disconnect();
      eventSource?.close();
      hudModeBtn?.removeEventListener('click', onHudModeClick);
      hudResetBtn?.removeEventListener('click', onHudResetClick);
      if (typeof window !== 'undefined') {
        window.removeEventListener('error', onWindowError);
        window.removeEventListener('unhandledrejection', onUnhandledRejection);
        window.removeEventListener('keydown', onKeyDown);
        window.removeEventListener('resize', onResize);
        window.removeEventListener('message', onMessage);
      }
      for (const level of ['log', 'warn', 'error'] as const) {
        if (origConsole[level]) console[level] = origConsole[level]!;
      }
      unmountHtmlControllers(false);
      disposeMountedChildHosts();
      activeHost?.dispose();
      activeHost = null;
    },
  };
}

// Auto-boot when loaded as `<script type="module" src="/api/dotwork/surface-runtime.js">`
if (typeof document !== 'undefined') {
  const bootEl = document.getElementById('dw-surface-boot');
  if (bootEl && bootEl.textContent) {
    try {
      const cfg = JSON.parse(bootEl.textContent) as DotworkSurfaceBootConfig;
      if (cfg && typeof cfg.sessionId === 'string') {
        bootDotworkSurface(cfg);
      }
    } catch {
      // Invalid bootstrap JSON
    }
  }
}
