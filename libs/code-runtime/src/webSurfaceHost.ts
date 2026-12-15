// Decoupled `Surface::Web` StageHost mounting any isolated compiled target URL inside a
// sandboxed distinct-origin `<iframe>` and speaking the universal `CanvasBridge`
// (`dotwork.canvas-bridge/v1`) wire protocol over `postMessage`.
// Zero React, zero Studio imports, zero target branching.

import {
  createCanvasBridgeEnvelope,
  isCanvasBridgeEnvelope,
  isSurfaceToStudioMessage,
  type AuthoringHost,
  type Box,
  type CanvasLogLevel,
  type CanvasSurfaceDiagnostic,
  type CanvasUpdateOutcome,
  type EngineCapabilities,
  type HitTestRequest,
  type HitTestResult,
  type InspectorControlValue,
  type RenderEngineHostContext,
  type RenderEnginePlugin,
  type RendererCommand,
  type RendererFact,
  type StageHost,
  type StageInteractionHost,
  type StudioToSurfaceMessage,
  type SurfaceId,
} from '@dotwork/stage-protocol';
import {
  createSchemaPcStyleSchema,
  getSchemaTargetId,
  type EngineTargetSchema,
} from './schemaKit.ts';

export interface IsolatedSurfaceUrlOptions {
  /** Base HTTP endpoint of `dotwork-server` (e.g. `http://127.0.0.1:8659`). */
  apiBase: string;
  /** Active session ID. */
  sessionId: string;
  /** Entry `.pc` path relative to the session (e.g. `scene.pc`). */
  entryPath: string;
  /** Unique surface instance ID used to derive a distinct `<surfaceId>.localhost` origin. */
  surfaceId: string;
  /** Initial mode (`'design'` when embedded in Studio, `'preview'` when standalone). */
  mode?: 'design' | 'preview';
  /** Studio parent origin for strict `postMessage` pinning. */
  parentOrigin?: string;
  /** Unguessable per-mount bridge token validated on every envelope. */
  bridgeToken?: string;
}

/**
 * Generate a 128-bit hex nonce for authenticating CanvasBridge envelopes.
 */
export function generateBridgeToken(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.getRandomValues === 'function') {
    const bytes = new Uint8Array(16);
    crypto.getRandomValues(bytes);
    return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
  }
  return `${Date.now().toString(16)}-${Math.random().toString(16).slice(2)}-${Math.random().toString(16).slice(2)}`;
}

/**
 * Build a distinct-origin `Surface::Web` URL so embedded iframes never share an origin with Studio.
 * Maps loopback hosts (`127.0.0.1` / `localhost`) to `dw-surface-<safeId>.localhost:<port>`.
 */
export function buildIsolatedSurfaceUrl(opts: IsolatedSurfaceUrlOptions): string {
  const base = new URL(opts.apiBase);
  const safeId = opts.surfaceId.toLowerCase().replace(/[^a-z0-9-]/g, '-').replace(/^-+|-+$/g, '') || 'main';
  if (
    base.hostname === '127.0.0.1' ||
    base.hostname === 'localhost' ||
    base.hostname === '::1' ||
    base.hostname === '[::1]'
  ) {
    base.hostname = `dw-surface-${safeId}.localhost`;
  }
  const cleanEntry = opts.entryPath.replace(/^\/+/, '');
  const encodedEntry = cleanEntry
    .split('/')
    .map((seg) => encodeURIComponent(seg))
    .join('/');
  base.pathname = `/api/dotwork/sessions/${encodeURIComponent(opts.sessionId)}/surface/${encodedEntry}`;
  base.search = '';
  if (opts.mode) base.searchParams.set('mode', opts.mode);
  if (opts.parentOrigin) base.searchParams.set('parentOrigin', opts.parentOrigin);
  if (opts.bridgeToken) base.searchParams.set('token', opts.bridgeToken);
  return base.toString();
}

export interface ExternalStageUrlOptions {
  /** Host app stage endpoint (e.g. `http://localhost:5173/__dotwork/stage` from `[surface.web] stage_url`). */
  stageUrl: string;
  /** Active session ID. */
  sessionId: string;
  /** Entry `.pc` path relative to the session (e.g. `screens/SignalsWorkbench.pc`). */
  entryPath: string;
  /** Optional specific public component name inside `entryPath`. */
  componentName?: string;
  /** Initial mode (`'design'` when embedded in Studio, `'preview'` when standalone). */
  mode?: 'design' | 'preview';
  /** Studio parent origin for strict `postMessage` pinning. */
  parentOrigin?: string;
  /** Unguessable per-mount bridge token validated on every envelope. */
  bridgeToken?: string;
  /** Optional Draft Take ref or shadow take ID for isolated visual verification (`?take=`). */
  take?: string;
}

/**
 * Build a validated host-app stage URL (e.g. Vite `/__dotwork/stage`) for mounting external
 * framework component libraries (React, Vue, Svelte, Prism UI) inside Studio's `Surface::Web`.
 * Rejects non-HTTP(S) schemes and credentials in the URL.
 */
export function buildExternalStageUrl(opts: ExternalStageUrlOptions): string {
  const parsed = new URL(opts.stageUrl);
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
    throw new Error(`Unsupported stageUrl protocol "${parsed.protocol}" (expected http: or https:).`);
  }
  if (parsed.username || parsed.password) {
    throw new Error('stageUrl must not contain embedded credentials.');
  }
  parsed.searchParams.set('session', opts.sessionId);
  parsed.searchParams.set('entry', opts.entryPath.replace(/^\/+/, ''));
  if (opts.componentName) parsed.searchParams.set('component', opts.componentName);
  if (opts.mode) parsed.searchParams.set('mode', opts.mode);
  if (opts.parentOrigin) parsed.searchParams.set('parentOrigin', opts.parentOrigin);
  if (opts.bridgeToken) parsed.searchParams.set('token', opts.bridgeToken);
  if (opts.take) parsed.searchParams.set('take', opts.take);
  return parsed.toString();
}

export interface WebSurfaceHostOptions {
  /** Target ID owned by this host (e.g. `'html'`, `'custom/platformer'`). */
  targetId: string;
  /** Distinct-origin isolated URL to mount inside the sandboxed iframe. */
  surfaceUrl: string;
  /** Active session ID bound to this surface instance. */
  sessionId: string;
  /** Unguessable per-mount token pinned on every CanvasBridge envelope. */
  bridgeToken?: string;
  /** Explicit postMessage targetOrigin (defaults to `new URL(surfaceUrl).origin`; never `'*'`). */
  targetOrigin?: string;
  /** Optional iframe `sandbox` attribute override (never includes `allow-modals` by default). */
  sandbox?: string;
  /** Optional iframe `allow` permissions policy. */
  allow?: string;
  /** Called when the surface finishes booting and completes the CanvasBridge handshake. */
  onReady?: (capabilities?: { supportsHotPatch?: boolean }) => void;
  /** Optional runtime log callback from the isolated surface. */
  onLog?: (level: CanvasLogLevel, text: string) => void;
  /** Optional runtime/compiler diagnostic callback from the isolated surface. */
  onError?: (diagnostic: CanvasSurfaceDiagnostic) => void;
  /** Optional callback when the surface requests returning to Edit mode. */
  onRequestExit?: () => void;
  /** Optional callback reporting whether a revision updated hot, restarted, or failed. */
  onUpdateOutcome?: (revision: number, outcome: CanvasUpdateOutcome) => void;
}

function resolveStrictOrigin(url: string): string | null {
  try {
    const parsed =
      typeof window !== 'undefined' && window.location
        ? new URL(url, window.location.href)
        : new URL(url);
    return parsed.origin && parsed.origin !== 'null' ? parsed.origin : null;
  } catch {
    return null;
  }
}

export function createWebSurfaceHost(options: WebSurfaceHostOptions): StageHost {
  const listeners = new Set<(fact: RendererFact) => void>();
  const pendingHits = new Map<
    number,
    { resolve: (res: HitTestResult) => void; timer: ReturnType<typeof setTimeout> | null }
  >();
  const targetOrigin = options.targetOrigin ?? resolveStrictOrigin(options.surfaceUrl);
  const bridgeToken = options.bridgeToken;

  let iframe: HTMLIFrameElement | null = null;
  let containerEl: HTMLElement | null = null;
  let disposed = false;
  let ready = false;
  let mode: 'design' | 'preview' = 'design';
  let paused = true;
  let revision = 0;
  let lastRects: Record<string, Box> = {};

  // Desired state snapshot replayed on every `ready` so an iframe reload never loses Studio state.
  let desiredPayload: { payload: unknown; revision: number } | null = null;
  const desiredVars: Record<string, string | number> = {};
  let desiredVariants: Record<string, boolean> | null = null;
  let desiredSelectedNodeId: string | null = null;
  const desiredNodeOverrides: Record<string, Record<string, unknown>> = {};

  const emit = (fact: RendererFact) => {
    for (const fn of listeners) fn(fact);
  };

  const postToSurface = (message: StudioToSurfaceMessage) => {
    if (disposed || !targetOrigin || targetOrigin === '*') return;
    const win = iframe?.contentWindow;
    if (!win || (!ready && message.type !== 'handshake')) return;
    try {
      win.postMessage(
        createCanvasBridgeEnvelope(options.sessionId, revision, message, bridgeToken),
        targetOrigin,
      );
    } catch {
      // Ignore transient detached window postMessage errors during teardown
    }
  };

  const replayDesiredState = () => {
    if (!ready || disposed) return;
    if (desiredPayload) {
      postToSurface({
        type: 'applyPayload',
        payload: desiredPayload.payload,
        revision: desiredPayload.revision,
      });
    }
    if (Object.keys(desiredVars).length > 0) {
      postToSurface({ type: 'patchVars', vars: { ...desiredVars } });
    }
    if (desiredVariants) {
      postToSurface({ type: 'setVariants', variants: { ...desiredVariants } });
    }
    for (const [nodeId, overrides] of Object.entries(desiredNodeOverrides)) {
      postToSurface({ type: 'patchNodeOverrides', nodeId, overrides: { ...overrides } });
    }
    if (desiredSelectedNodeId !== null) {
      postToSurface({ type: 'selectNode', nodeId: desiredSelectedNodeId });
    }
  };

  const syncIframePointerMode = (allowFocus: boolean) => {
    if (!iframe) return;
    const isPreview = mode === 'preview';
    iframe.style.pointerEvents = isPreview ? 'auto' : 'none';
    // In Design mode, mark the stage iframe `inert` so mounted overlays (e.g. React Aria
    // FocusScope / autoFocus Dialogs opened via @reveal) cannot steal keyboard focus from
    // Studio's parent window, while postMessage hit-testing and live rendering remain active.
    iframe.inert = !isPreview;
    if (isPreview) {
      iframe.removeAttribute?.('tabindex');
    } else {
      iframe.setAttribute?.('tabindex', '-1');
    }
    if (!allowFocus) return;
    if (isPreview) {
      try {
        iframe.contentWindow?.focus?.();
      } catch {
        // Cross-origin focus may be ignored by browser policy
      }
    } else {
      try {
        iframe.blur?.();
      } catch {
        // Ignore
      }
      if (typeof window !== 'undefined') {
        try {
          window.focus?.();
        } catch {
          // Ignore
        }
      }
    }
  };

  const handleWindowMessage = (event: MessageEvent) => {
    if (disposed || !iframe || !targetOrigin) return;
    if (event.source !== iframe.contentWindow) return;
    if (event.origin !== targetOrigin) return;
    if (!isCanvasBridgeEnvelope(event.data, options.sessionId, bridgeToken)) return;
    if (!isSurfaceToStudioMessage(event.data.message)) return;

    const msg = event.data.message;
    switch (msg.type) {
      case 'ready': {
        ready = true;
        postToSurface({ type: 'handshake', mode, paused });
        replayDesiredState();
        if (mode === 'preview') syncIframePointerMode(true);
        options.onReady?.(msg.capabilities);
        break;
      }
      case 'updated': {
        options.onUpdateOutcome?.(msg.revision, msg.outcome);
        break;
      }
      case 'rectsUpdated': {
        lastRects = msg.rects;
        emit({ kind: 'rectsUpdated', rects: msg.rects });
        break;
      }
      case 'hitTestResult': {
        const entry = pendingHits.get(msg.requestId);
        if (entry) {
          pendingHits.delete(msg.requestId);
          if (entry.timer !== null) clearTimeout(entry.timer);
          entry.resolve({
            requestId: msg.requestId,
            revision: msg.revision,
            target: msg.target,
            path: msg.path,
          });
        }
        break;
      }
      case 'log': {
        options.onLog?.(msg.level, msg.text);
        break;
      }
      case 'error': {
        options.onError?.(msg.diagnostic);
        if (msg.fatal) {
          emit({ kind: 'loadFailed', message: msg.diagnostic.message });
        }
        break;
      }
      case 'requestExit': {
        options.onRequestExit?.();
        break;
      }
    }
  };

  if (typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
    window.addEventListener('message', handleWindowMessage);
  }

  const detachIframe = () => {
    ready = false;
    for (const [reqId, entry] of pendingHits.entries()) {
      if (entry.timer !== null) clearTimeout(entry.timer);
      entry.resolve({ requestId: reqId, revision, target: null, path: [] });
    }
    pendingHits.clear();
    iframe?.remove();
    iframe = null;
    if (containerEl) {
      containerEl.textContent = '';
      containerEl = null;
    }
  };

  const disposeHost = () => {
    if (disposed) return;
    disposed = true;
    if (typeof window !== 'undefined' && typeof window.removeEventListener === 'function') {
      window.removeEventListener('message', handleWindowMessage);
    }
    detachIframe();
    listeners.clear();
  };

  const authoring: AuthoringHost = {
    attachSurfaceElement(_surfaceId: SurfaceId, container: HTMLElement | null) {
      detachIframe();
      if (!container || disposed) return;
      if (!targetOrigin || targetOrigin === '*') {
        emit({ kind: 'loadFailed', message: `Invalid surface URL origin: ${options.surfaceUrl}` });
        return;
      }
      const studioOrigin =
        typeof window !== 'undefined' && window.location ? window.location.origin : null;
      if (studioOrigin && studioOrigin !== 'null' && targetOrigin === studioOrigin) {
        emit({
          kind: 'loadFailed',
          message: `Refusing to mount isolated surface on Studio origin (${targetOrigin}); use buildIsolatedSurfaceUrl().`,
        });
        return;
      }
      containerEl = container;
      container.textContent = '';
      const frame = container.ownerDocument.createElement('iframe');
      frame.setAttribute('data-dotwork-web-surface', options.targetId);
      // Distinct-origin isolation (`dw-surface-<id>.localhost:<port>`) + zero `allow-modals`
      frame.setAttribute(
        'sandbox',
        options.sandbox ?? 'allow-scripts allow-same-origin allow-forms',
      );
      if (options.allow) {
        frame.setAttribute('allow', options.allow);
      }
      frame.style.width = '100%';
      frame.style.height = '100%';
      frame.style.border = '0';
      frame.style.display = 'block';
      frame.style.background = 'transparent';
      frame.src = options.surfaceUrl;
      iframe = frame;
      syncIframePointerMode(false);
      container.appendChild(frame);
      if (mode === 'preview') {
        syncIframePointerMode(true);
      }
    },
    setControl(controlId: string, value: InspectorControlValue) {
      if (controlId === 'docVariants') {
        const raw = typeof value === 'string' ? value : '';
        const nextVariants: Record<string, boolean> = {};
        for (const token of raw.trim().split(/\s+/)) {
          if (token) nextVariants[token] = true;
        }
        desiredVariants = nextVariants;
        postToSurface({ type: 'setVariants', variants: nextVariants });
        return;
      }
      if (controlId.startsWith('var.') && (typeof value === 'string' || typeof value === 'number')) {
        const key = controlId.slice('var.'.length);
        desiredVars[key] = value;
        postToSurface({ type: 'patchVars', vars: { [key]: value } });
        return;
      }
      const sepIdx = controlId.indexOf('::');
      const targetNodeId = sepIdx > 0 ? controlId.slice(0, sepIdx) : desiredSelectedNodeId;
      const propName = sepIdx > 0 ? controlId.slice(sepIdx + 2) : controlId;
      if (targetNodeId && propName) {
        desiredNodeOverrides[targetNodeId] = {
          ...(desiredNodeOverrides[targetNodeId] ?? {}),
          [propName]: value,
        };
        postToSurface({
          type: 'patchNodeOverrides',
          nodeId: targetNodeId,
          overrides: { [propName]: value },
        });
      }
    },
  };

  const interaction: StageInteractionHost = {
    hitTest(request: HitTestRequest): Promise<HitTestResult> {
      if (disposed || !iframe || !ready) {
        const hits: Array<{ id: string; box: Box; area: number }> = [];
        for (const [id, box] of Object.entries(lastRects)) {
          if (
            box.width > 0 &&
            box.height > 0 &&
            request.point.x >= box.x &&
            request.point.x <= box.x + box.width &&
            request.point.y >= box.y &&
            request.point.y <= box.y + box.height
          ) {
            hits.push({ id, box, area: box.width * box.height });
          }
        }
        hits.sort((a, b) => b.area - a.area);
        const path = hits.map(({ id, box }) => ({
          ref: {
            targetId: options.targetId,
            surfaceId: request.surfaceId,
            mountPath: [] as readonly string[],
            runtimeId: id,
            virtId: id,
            sourceId: id,
          },
          label: id,
          role: 'object' as const,
          selectable: true,
          drillable: false,
          overlays: [
            {
              id: `hit:${id}`,
              shape: { kind: 'rect' as const, box },
              tone: request.intent === 'hover' ? ('hover' as const) : ('selection' as const),
              label: id,
            },
          ],
        }));
        return Promise.resolve({
          requestId: request.requestId,
          revision,
          target: path.length > 0 ? path[path.length - 1]! : null,
          path,
        });
      }

      return new Promise<HitTestResult>((resolve) => {
        const existing = pendingHits.get(request.requestId);
        if (existing) {
          if (existing.timer !== null) clearTimeout(existing.timer);
          existing.resolve({ requestId: request.requestId, revision, target: null, path: [] });
          pendingHits.delete(request.requestId);
        }
        const timer = setTimeout(() => {
          pendingHits.delete(request.requestId);
          resolve({ requestId: request.requestId, revision, target: null, path: [] });
        }, 120);
        pendingHits.set(request.requestId, { resolve, timer });
        postToSurface({
          type: 'hitTest',
          requestId: request.requestId,
          surfaceId: request.surfaceId,
          x: request.point.x,
          y: request.point.y,
          intent: request.intent,
          ...(request.deep ? { deep: true } : {}),
        });
      });
    },
  };

  return {
    send(command: RendererCommand) {
      if (disposed) return;
      switch (command.kind) {
        case 'setMode': {
          mode = command.mode;
          paused = mode !== 'preview';
          syncIframePointerMode(true);
          postToSurface({ type: 'setMode', mode });
          postToSurface({ type: 'setPaused', paused });
          break;
        }
        case 'setPlaying': {
          paused = !command.playing;
          postToSurface({ type: 'setPaused', paused });
          break;
        }
        case 'applyPayload': {
          revision += 1;
          desiredPayload = { payload: command.payload, revision };
          for (const k of Object.keys(desiredVars)) delete desiredVars[k];
          // When Studio switches active `.pc` files (e.g. BroadsheetEditions.pc -> KitchenSink.pc),
          // update the isolated stage iframe's `?entry=` param automatically!
          if (
            iframe &&
            command.payload &&
            typeof command.payload === 'object' &&
            !Array.isArray(command.payload)
          ) {
            const rec = command.payload as Record<string, unknown>;
            const rawEntry =
              (typeof rec.pcPath === 'string' && rec.pcPath) ||
              (typeof rec.entryPath === 'string' && rec.entryPath) ||
              (typeof rec.sourceFile === 'string' && rec.sourceFile) ||
              '';
            const cleanEntry = rawEntry.trim().replace(/^\/+/, '').replace(/^pc\//, '');
            if (cleanEntry.endsWith('.pc') && !cleanEntry.includes('..')) {
              try {
                const nextUrl = new URL(iframe.src || options.surfaceUrl);
                if (nextUrl.searchParams.get('entry') !== cleanEntry) {
                  nextUrl.searchParams.set('entry', cleanEntry);
                  ready = false;
                  desiredSelectedNodeId = null;
                  for (const k of Object.keys(desiredNodeOverrides)) delete desiredNodeOverrides[k];
                  iframe.src = nextUrl.toString();
                  break;
                }
              } catch {
                // Keep existing iframe src if URL parsing fails
              }
            }
          }
          postToSurface({ type: 'applyPayload', payload: command.payload, revision });
          break;
        }
        case 'setVariants': {
          desiredVariants = { ...command.variants };
          postToSurface({ type: 'setVariants', variants: command.variants });
          break;
        }
        case 'inspectNode': {
          desiredSelectedNodeId = command.nodeId || null;
          postToSurface({ type: 'selectNode', nodeId: desiredSelectedNodeId });
          break;
        }
        case 'inspectNodes': {
          desiredSelectedNodeId = command.nodeIds[0] ?? null;
          postToSurface({ type: 'selectNode', nodeId: desiredSelectedNodeId });
          break;
        }
        case 'setControl': {
          if (command.controlId === 'docVariants') {
            const raw = typeof command.value === 'string' ? command.value : '';
            const nextVariants: Record<string, boolean> = {};
            for (const token of raw.trim().split(/\s+/)) {
              if (token) nextVariants[token] = true;
            }
            desiredVariants = nextVariants;
            postToSurface({ type: 'setVariants', variants: nextVariants });
            break;
          }
          const sepIdx = command.controlId.indexOf('::');
          const targetNodeId =
            sepIdx > 0 ? command.controlId.slice(0, sepIdx) : desiredSelectedNodeId;
          const propName =
            sepIdx > 0 ? command.controlId.slice(sepIdx + 2) : command.controlId;
          if (targetNodeId && propName) {
            desiredNodeOverrides[targetNodeId] = {
              ...(desiredNodeOverrides[targetNodeId] ?? {}),
              [propName]: command.value,
            };
            postToSurface({
              type: 'patchNodeOverrides',
              nodeId: targetNodeId,
              overrides: { [propName]: command.value },
            });
          }
          break;
        }
        case 'resetSim': {
          desiredSelectedNodeId = null;
          for (const k of Object.keys(desiredNodeOverrides)) delete desiredNodeOverrides[k];
          postToSurface({ type: 'reset' });
          break;
        }
        case 'dispose': {
          disposeHost();
          break;
        }
      }
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    dispose: disposeHost,
    authoring,
    interaction,
  };
}

export interface WebSurfacePluginSpec {
  /** Target ID owned by this plugin (optional if `schema.id` is provided). */
  targetId?: string;
  /** Human-readable label shown in Studio (optional if `schema.label` is provided). */
  label?: string;
  /** Optional Paperclip `schema.json` — auto-wires Inspector controls & MCP schema discovery. */
  schema?: EngineTargetSchema;
  /** Resolve the distinct-origin surface URL & bridge token for each mounted host instance. */
  resolveSurface: (ctx: RenderEngineHostContext) => {
    surfaceUrl: string;
    sessionId: string;
    bridgeToken?: string;
    targetOrigin?: string;
    sandbox?: string;
    allow?: string;
  };
  /** Optional capabilities overrides (defaults to DOM surface + hitTest + nodeRects + variants). */
  capabilities?: Partial<EngineCapabilities>;
  onReady?: WebSurfaceHostOptions['onReady'];
  onLog?: WebSurfaceHostOptions['onLog'];
  onError?: WebSurfaceHostOptions['onError'];
  onRequestExit?: WebSurfaceHostOptions['onRequestExit'];
  onUpdateOutcome?: WebSurfaceHostOptions['onUpdateOutcome'];
}

/**
 * Wrap any isolated distinct-origin `Surface::Web` (Vite/React app runner, server `/surface/*`,
 * or custom web runtime) into a standard target-agnostic `RenderEnginePlugin`.
 * Studio registers it in `RenderEngineRegistry` and mounts it via `StageHost` without ever
 * importing `createWebSurfaceHost`, `CanvasBridge`, or knowing an `<iframe>` exists.
 */
export function defineWebSurfacePlugin(spec: WebSurfacePluginSpec): RenderEnginePlugin {
  const targetId = spec.targetId ?? (spec.schema ? getSchemaTargetId(spec.schema) : '');
  if (!targetId) {
    throw new Error('defineWebSurfacePlugin() requires either `targetId` or `schema.id`.');
  }
  const label = spec.label ?? spec.schema?.label ?? targetId;
  const capabilities: EngineCapabilities = {
    targetId,
    label,
    surfaceKind: 'dom',
    interaction: {
      hitTest: true,
      drillIn: false,
      geometryCadence: 'on-layout',
      measurements: [],
      dropPlacements: [],
    },
    clockModel: 'simulation',
    supportsNodeRects: true,
    supportsComputedProps: true,
    supportsVariants: true,
    supportsTimeline: false,
    supportsScenes: false,
    supportsDrivers: false,
    supportsCues: false,
    supportsRollSweep: false,
    supportsCutout: false,
    supportsMultiSurface: false,
    supportsChildMounts: false,
    supportsBundleExport: false,
    ...spec.capabilities,
  };

  return {
    targetId,
    capabilities,
    pcStyleSchema: spec.schema ? createSchemaPcStyleSchema(spec.schema) : undefined,
    createHost(ctx: RenderEngineHostContext): StageHost {
      const resolved = spec.resolveSurface(ctx);
      return createWebSurfaceHost({
        targetId,
        surfaceUrl: resolved.surfaceUrl,
        sessionId: resolved.sessionId,
        bridgeToken: resolved.bridgeToken,
        targetOrigin: resolved.targetOrigin,
        sandbox: resolved.sandbox,
        allow: resolved.allow,
        onReady: spec.onReady,
        onLog: spec.onLog,
        onError: spec.onError,
        onRequestExit: spec.onRequestExit,
        onUpdateOutcome: spec.onUpdateOutcome,
      });
    },
  };
}
