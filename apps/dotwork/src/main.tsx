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
import type { StageHost } from '@dotwork/stage-protocol';
import { createRenderBoardHost } from '@dotwork/render-host';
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
import { App } from './containers/App.tsx';

type AllEngineDeps = CatalogEngineDeps &
  StageEngineDeps &
  StoreEngineDeps &
  DesignerEngineDeps &
  WindowEngineDeps &
  LogEngineDeps &
  PipelineEngineDeps;

async function start() {
  const params = new URLSearchParams(window.location.search);
  const useWorker = params.has('worker');
  const { projects, loader, getPaintingResolver, requestThumbnails, pauseThumbnails } =
    await loadStudioCatalog();

  let currentHost: StageHost | null = null;
  let currentCanvas: HTMLCanvasElement | null = null;
  let resizeObserver: ResizeObserver | null = null;
  const hostWaiters = new Set<(host: StageHost) => void>();

  const kept: Stamped<DotworkEvent>[] = [];
  const machine = createMachine<DotworkState, DotworkEvent, AllEngineDeps>({
    reducer: rootReducer,
    engines: [catalogEngine, stageEngine, storeEngine, designerEngine, pipelineEngine, windowEngine, logEngine],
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
    },
  });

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
  machine.dispatch({ type: 'ui/appOpened', projectId: initialProjectId, projects });

  createRoot(document.getElementById('root')!).render(
    <MachineProvider machine={machine}>
      <App onCanvasMount={onCanvasMount} onBoardCanvasElement={onBoardCanvasElement} />
    </MachineProvider>,
  );
}

void start();
