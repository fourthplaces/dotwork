// Facts from the artwork engine: the web render host drawing board canvases with the starter
// render modules (portable WGSL / WebGL2 / poster plugin), and the thumbnails it captures.

export type ArtworkEvent =
  | { type: 'artwork/canvasDrawn'; canvasIds: string[] }
  | { type: 'artwork/canvasFailed'; canvasIds: string[]; said: string }
  | { type: 'artwork/thumbnailCaptured'; canvasId: string; url: string };
