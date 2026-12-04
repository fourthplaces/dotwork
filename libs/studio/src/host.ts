// Composition seam for first-party full-app hosts (e.g. `designers/dotwork-web/app`) that wire
// the full Studio machine with browser persistence, URL routing, and local workspace boards.
// External embedders should import from `@dotwork/studio` instead.

export { initialState, type DotworkState } from './app/state.ts';
export type { DotworkEvent } from './app/events.ts';
export { rootReducer } from './app/reducer.ts';
export { selectActiveProject } from './app/selectors.ts';
export type { ProjectSummary } from './domains/workspace/state.ts';
export { loadStudioCatalog, FALLBACK_BOOK } from './domains/catalog/loader.ts';
export { catalogEngine, type CatalogEngineDeps } from './domains/catalog/engine.ts';
export { stageEngine, type StageEngineDeps } from './domains/stage/engine.ts';
export { storeEngine, type StoreEngineDeps } from './domains/store/engine.ts';
export { designerEngine, type DesignerEngineDeps } from './domains/designer/engine.ts';
export {
  createBrowserWindowDeps,
  windowEngine,
  type WindowEngineDeps,
} from './domains/window/engine.ts';
export { logEngine, type LogEngineDeps } from './domains/log/engine.ts';
export { pipelineEngine, type PipelineEngineDeps } from './domains/pipeline/engine.ts';
export { boardEngine, type BoardEngineDeps, type BoardEventSource } from './domains/board/engine.ts';
export { artworkEngine, type ArtworkEngineDeps, type ArtworkModule } from './domains/artwork/engine.ts';
export type { BoardPrefs } from './domains/board/state.ts';
export { App } from './containers/App.tsx';
