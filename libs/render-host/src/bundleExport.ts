// Self-contained PublishedBundle (".rlbundle") export helper for WasmRenderStudio.
// Surfaces typed failures cleanly — zero silent catch blocks.

import type { WasmRenderStudio } from '../wasm/pkg-studio/runtime_wasm.js';

export function hashAssetSnippet(str: string): string {
  let h = 2166136261;
  for (let i = 0; i < str.length; i++) {
    h ^= str.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return `a${(h >>> 0).toString(16).padStart(8, '0')}`;
}

export type BundleExportResult =
  | { ok: true; bundleJson: string }
  | { ok: false; message: string };

export function exportStudioBundle(
  studio: WasmRenderStudio,
  assets: { sourceDataUrl?: string | null; maskDataUrl?: string | null },
): BundleExportResult {
  try {
    if (assets.sourceDataUrl) {
      const b64 = assets.sourceDataUrl.includes(',')
        ? assets.sourceDataUrl.split(',')[1]
        : assets.sourceDataUrl;
      studio.registerBundledAssetJson(
        hashAssetSnippet(b64.slice(0, 256)),
        JSON.stringify({ mime_type: 'image/png', data_base64: b64 }),
        'source',
      );
    }
    if (assets.maskDataUrl) {
      const b64 = assets.maskDataUrl.includes(',')
        ? assets.maskDataUrl.split(',')[1]
        : assets.maskDataUrl;
      studio.registerBundledAssetJson(
        hashAssetSnippet(b64.slice(0, 256)),
        JSON.stringify({ mime_type: 'image/png', data_base64: b64 }),
        'mask',
      );
    }
    const rawBundleJson = studio.exportBundleJson();
    if (!rawBundleJson) {
      return { ok: false, message: 'Rust studio returned an empty bundle payload.' };
    }
    // Canonicalize via JSON round-trip to deduplicate any flattened InputPortSpec keys
    // before handing the bundle to strict serde_json in WasmRenderPlayer.
    const bundleJson = JSON.stringify(JSON.parse(rawBundleJson));
    return { ok: true, bundleJson };
  } catch (err) {
    return {
      ok: false,
      message: err instanceof Error ? err.message : String(err),
    };
  }
}
