// Shared Rollup manualChunks policy for Dotwork Web Studio, Tauri Desktop, and /studio/ Embed.
// Splits stable engine/WASM/UI layers into independently cached chunks for parallel HTTP/2
// loading and zero cache busting across UI vs engine edits.

/** @param {string} id */
export function studioManualChunks(id) {
  const norm = id.replace(/\\/g, '/');
  if (norm.includes('/libs/studio/wasm/pkg-designer-core/')) return 'designer-core-wasm';
  if (norm.includes('/libs/particle-host/') || norm.includes('/libs/particle-shapes/')) {
    return 'engine-brushwork';
  }
  if (norm.includes('/libs/render-host/')) return 'engine-skin';
  if (norm.includes('/libs/code-runtime/')) return 'engine-code-runtime';
  if (norm.includes('/libs/html-host/')) return 'engine-html';
  if (norm.includes('/libs/ui/src/studio-ui.dotproj/')) return 'ui-pc-dom';
  if (norm.includes('/libs/ui/src/mounts/')) return 'ui-mounts';
  if (norm.includes('/libs/ui/')) return 'ui-widgets';
  if (norm.includes('/libs/studio/')) return 'studio-core';
  if (norm.includes('/node_modules/')) return 'vendor';
  return undefined;
}
