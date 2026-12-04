// Single composition root for Dotwork Studio.
// Creates the ONE machine, attaches all single-responsibility domain engines and the encapsulated StageHost
// (MainStageHost by default, or OffscreenCanvas WorkerStageHost with ?worker=1).

import { createRoot } from 'react-dom/client';
import '@dotwork/ui/styles.css';
import { createMachine, type Stamped } from '@dotwork/machine';
import { MachineProvider } from '@dotwork/machine/react';
import {
  createMainStageHost,
  createWorkerStageHost,
} from '@dotwork/particle-host';
import type { PersistedBoardSnapshot, StageHost } from '@dotwork/stage-protocol';
import {
  createRenderBoardHost,
  ensureStudioWasmReady,
  loadStarterRenderModule,
  buildDefaultRenderDocument,
  STARTER_RENDER_PROJECTS,
} from '@dotwork/render-host';
import {
  upgradeProjectJson,
  upgradeLegacyModuleJson,
} from '../../../../libs/render-host/wasm/pkg-studio/runtime_wasm.js';
import { initialState, type DotworkState } from './app/state.ts';
import type { DotworkEvent } from './app/events.ts';
import { rootReducer } from './app/reducer.ts';
import { selectActiveProject } from './app/selectors.ts';
import { loadStudioCatalog } from './domains/catalog/loader.ts';
import { catalogEngine, type CatalogEngineDeps } from './domains/catalog/engine.ts';
import { stageEngine, type StageEngineDeps } from './domains/stage/engine.ts';
import { storeEngine, type StoreEngineDeps } from './domains/store/engine.ts';
import { designerEngine, type DesignerEngineDeps } from './domains/designer/engine.ts';
import {
  createBrowserWindowDeps,
  windowEngine,
  type WindowEngineDeps,
} from './domains/window/engine.ts';
import { logEngine, type LogEngineDeps } from './domains/log/engine.ts';
import { pipelineEngine, type PipelineEngineDeps } from './domains/pipeline/engine.ts';
import { boardEngine, type BoardEngineDeps, type BoardEventSource } from './domains/board/engine.ts';
import { artworkEngine, type ArtworkEngineDeps, type ArtworkModule } from './domains/artwork/engine.ts';
import type { BoardPrefs } from './domains/board/state.ts';
import { App } from './containers/App.tsx';

type AllEngineDeps = CatalogEngineDeps &
  StageEngineDeps &
  StoreEngineDeps &
  DesignerEngineDeps &
  WindowEngineDeps &
  LogEngineDeps &
  PipelineEngineDeps &
  BoardEngineDeps &
  ArtworkEngineDeps;

async function start() {
  const params = new URLSearchParams(window.location.search);
  const useWorker = params.has('worker');
  const { projects, loader, getPaintingResolver, requestThumbnails, pauseThumbnails } =
    await loadStudioCatalog();

  // Initialize the Rust WASM so upgradeProjectJson and module loading are ready before the first
  // board opens. Silently falls back: boards still work but legacy format upgrades are skipped.
  let wasmReady = false;
  try {
    await ensureStudioWasmReady();
    wasmReady = true;
  } catch {
    /* WASM unavailable – boards with legacy formats degrade gracefully. */
  }

  let currentHost: StageHost | null = null;
  let currentCanvas: HTMLCanvasElement | null = null;
  let resizeObserver: ResizeObserver | null = null;
  const hostWaiters = new Set<(host: StageHost) => void>();

  // ── Board stage element (resize observer for board fit) ──

  let boardStageObserver: ResizeObserver | null = null;
  // Assigned lazily after the machine is created (see below).
  let dispatchBoardResize: ((size: { width: number; height: number }) => void) | null = null;

  const onBoardStageElement = (el: HTMLDivElement | null) => {
    boardStageObserver?.disconnect();
    boardStageObserver = null;
    if (!el) return;
    const measure = () => {
      const r = el.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) dispatchBoardResize?.({ width: r.width, height: r.height });
    };
    boardStageObserver = new ResizeObserver(measure);
    boardStageObserver.observe(el);
    measure();
  };

  // ── Artwork element registry ──

  const artworkElements = new Map<string, HTMLCanvasElement>();
  const artworkWatchers = new Set<(canvasId: string, el: HTMLCanvasElement | null) => void>();

  const onArtworkElement = (canvasId: string, el: HTMLCanvasElement | null) => {
    if (el) artworkElements.set(canvasId, el);
    else artworkElements.delete(canvasId);
    for (const cb of artworkWatchers) cb(canvasId, el);
  };

  // ── Board prefs (localStorage) ──

  const readBoardPrefs = (path: string): BoardPrefs | null => {
    try {
      const raw = localStorage.getItem(`dotwork:board:${path}`);
      return raw ? (JSON.parse(raw) as BoardPrefs) : null;
    } catch {
      return null;
    }
  };
  const writeBoardPrefs = (path: string, prefs: BoardPrefs): void => {
    try {
      localStorage.setItem(`dotwork:board:${path}`, JSON.stringify(prefs));
    } catch {
      /* storage quota exceeded – silently ignore */
    }
  };

  // ── Artwork module loader ──

  const loadArtworkModule = async (moduleId: string): Promise<ArtworkModule> => {
    if (!wasmReady) await ensureStudioWasmReady();
    const loaded = await loadStarterRenderModule(moduleId, upgradeLegacyModuleJson);
    const manifest = loaded.manifest;
    const spec = STARTER_RENDER_PROJECTS.find((s) => s.moduleId === moduleId);
    return {
      moduleId,
      params: manifest.params.map((p) => ({ id: p.id, type: p.type })),
      supportsCutout: spec?.supportsCutout ?? false,
      slotTexts: {},
      studioDocJson: (values, locked) => {
        const doc = buildDefaultRenderDocument(manifest);
        const mainNode = doc.nodes.find((n) => n.id === 'main');
        if (mainNode) (mainNode as { params: Record<string, unknown> }).params = values;
        return JSON.stringify({
          revision: 0,
          published: doc,
          locked_params: locked.map((id) => ({ node: 'main', param: id })),
        });
      },
    };
  };

  // ── Machine ──

  const kept: Stamped<DotworkEvent>[] = [];
  const machine = createMachine<DotworkState, DotworkEvent, AllEngineDeps>({
    reducer: rootReducer,
    engines: [
      catalogEngine,
      stageEngine,
      storeEngine,
      designerEngine,
      pipelineEngine,
      windowEngine,
      logEngine,
      boardEngine,
      artworkEngine,
    ],
    initialState,
    deps: {
      loadBook: loader,
      requestThumbnails,
      pauseThumbnails,
      getStageHost: () => currentHost,
      onStageHostReady: (cb) => {
        hostWaiters.add(cb);
        return () => hostWaiters.delete(cb);
      },
      getDpr: () => window.devicePixelRatio || 1,
      ...createBrowserWindowDeps(),
      log: { kept, limit: 2000, print: params.has('log') ? (l) => console.debug(l) : undefined },
      ids: () => crypto.randomUUID(),
      // Board engine deps
      upgradeProjectJson: wasmReady ? upgradeProjectJson : undefined,
      readBoardPrefs,
      writeBoardPrefs,
      openBoardEvents: (url: string) => {
        try {
          const native = new EventSource(url);
          const adapter: BoardEventSource = {
            onmessage: null,
            onerror: null,
            close() { native.close(); },
          };
          native.onmessage = (ev) => adapter.onmessage?.({ data: ev.data });
          native.onerror = (ev) => adapter.onerror?.(ev);
          return adapter;
        } catch {
          return null;
        }
      },
      // Artwork engine deps
      loadArtworkModule,
      createArtworkHost: (moduleId: string, snapshot: PersistedBoardSnapshot) =>
        createRenderBoardHost({ moduleId, initialSnapshot: snapshot }),
      watchArtworkElements: (cb) => {
        artworkWatchers.add(cb);
        return () => artworkWatchers.delete(cb);
      },
      getArtworkElement: (canvasId: string) => artworkElements.get(canvasId) ?? null,
      captureThumbnail: (canvasId: string) => {
        const el = artworkElements.get(canvasId);
        if (!el || el.width === 0) return null;
        try {
          return el.toDataURL('image/png');
        } catch {
          return null;
        }
      },
    },
  });

  // Wire up the board stage resize dispatch now that the machine exists.
  dispatchBoardResize = (size) => {
    machine.dispatch({ type: 'ui/canvasResized', size });
  };

  (window as unknown as { dotwork: unknown }).dotwork = { machine, log: kept, workerMode: useWorker };

  const onCanvasMount = (canvas: HTMLCanvasElement | null) => {
    if (canvas === currentCanvas) return;
    resizeObserver?.disconnect();
    resizeObserver = null;
    if (currentHost) {
      currentHost.dispose();
      currentHost = null;
    }
    currentCanvas = canvas;
    if (!canvas) return;

    const state = machine.getState();
    const activeProject = selectActiveProject(state);
    if (activeProject?.engine === 'render-module' && activeProject.renderModuleId) {
      currentHost = createRenderBoardHost({
        moduleId: activeProject.renderModuleId,
        initialSnapshot: state.stage.renderBoardsByProject[activeProject.id] ?? null,
      });
    } else {
      currentHost = useWorker
        ? createWorkerStageHost(canvas)
        : createMainStageHost(canvas, {
            resolvePainting: (name) => getPaintingResolver()(name),
          });
    }

    for (const cb of [...hostWaiters]) cb(currentHost);

    const measureTarget = canvas.closest('.dw-stage-shell') ?? canvas;
    const measure = () => {
      const r = measureTarget.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        machine.dispatch({ type: 'ui/canvasResized', size: { width: r.width, height: r.height } });
      }
    };
    resizeObserver = new ResizeObserver(measure);
    resizeObserver.observe(measureTarget);
    measure();
  };

  const onBoardCanvasElement = (canvasId: string, el: HTMLCanvasElement | null) => {
    currentHost?.authoring?.attachCanvasElement(canvasId, el);
  };

  const initialProjectId = params.get('project');
  const initialBoardPath = params.get('board');
  machine.dispatch({
    type: 'ui/appOpened',
    projectId: initialProjectId,
    projects,
    boardPath: initialBoardPath,
  });

  createRoot(document.getElementById('root')!).render(
    <MachineProvider machine={machine}>
      <App
        onCanvasMount={onCanvasMount}
        onBoardCanvasElement={onBoardCanvasElement}
        onBoardStageElement={onBoardStageElement}
        onArtworkElement={onArtworkElement}
      />
    </MachineProvider>,
  );
}

void start();
