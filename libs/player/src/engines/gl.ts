// Re-export the shared multi-pass WebGL2 renderer from `@dotwork/render-host/gpu`.
export {
  buildGraph,
  buildGraphFromModule,
  GraphRenderer,
  hasWebGL2,
  passesOf,
  VERT,
  type PassGraph,
  type PassNode,
} from '@dotwork/render-host/gpu';
