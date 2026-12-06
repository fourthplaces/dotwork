// Thin browser host for Dotwork Studio.
// Mounts the shared @dotwork/studio core and @dotwork/ui views with browser persistence,
// URL routing, localStorage board preferences, and local /api/* server discovery.

import { createRoot } from 'react-dom/client';
import '@dotwork/ui/styles.css';
import { createMachine, type Stamped } from '@fourthplaces/machine';
import { MachineProvider } from '@fourthplaces/machine/react';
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
  upgradeProjectJson,
  upgradeLegacyModuleJson,
} from '@dotwork/render-host';
import {
  App,
  artworkEngine,
  boardEngine,
  catalogEngine,
  createBrowserWindowDeps,
  designerEngine,
  initialState,
  loadStudioCatalog,
  logEngine,
  pipelineEngine,
  rootReducer,
  selectActiveProject,
  stageEngine,
  storeEngine,
  windowEngine,
  type ArtworkEngineDeps,
  type ArtworkModule,
  type BoardEngineDeps,
  type BoardEventSource,
  type BoardPrefs,
  type CatalogEngineDeps,
  type DesignerEngineDeps,
  type DotworkEvent,
  type DotworkState,
  type LogEngineDeps,
  type PipelineEngineDeps,
  type StageEngineDeps,
  type StoreEngineDeps,
  type WindowEngineDeps,
} from '@dotwork/studio/host';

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

  let boardStageObserver: ResizeObserver | null = null;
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

  const artworkElements = new Map<string, HTMLCanvasElement>();
  const artworkWatchers = new Set<(canvasId: string, el: HTMLCanvasElement | null) => void>();

  const onArtworkElement = (canvasId: string, el: HTMLCanvasElement | null) => {
    if (el) artworkElements.set(canvasId, el);
    else artworkElements.delete(canvasId);
    for (const cb of artworkWatchers) cb(canvasId, el);
  };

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
      /* storage quota exceeded */
    }
  };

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
    const viewportTarget =
      canvas.closest('.dw-studio-viewport') ?? document.documentElement ?? measureTarget;
    const measure = () => {
      const r = measureTarget.getBoundingClientRect();
      const vpWidth =
        viewportTarget === document.documentElement
          ? window.innerWidth
          : viewportTarget.getBoundingClientRect().width;
      if (r.width > 0 && r.height > 0) {
        machine.dispatch({
          type: 'ui/canvasResized',
          size: { width: r.width, height: r.height },
          viewportWidth: vpWidth > 0 ? vpWidth : r.width,
        });
      }
    };
    resizeObserver = new ResizeObserver(measure);
    resizeObserver.observe(measureTarget);
    if (viewportTarget !== measureTarget && viewportTarget !== document.documentElement) {
      resizeObserver.observe(viewportTarget);
    }
    measure();
  };

  const onBoardCanvasElement = (canvasId: string, el: HTMLCanvasElement | null) => {
    currentHost?.authoring?.attachCanvasElement?.(canvasId, el);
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
