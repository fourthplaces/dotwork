// Starter Render Module catalog & self-contained asset loader (zero React/UI/app imports).

import type { CompiledShaderBundle, ModuleManifest, RenderDocument } from './runtime/types.js';

export type StarterRenderModuleId =
  | 'currents-wgsl'
  | 'tide-wgsl'
  | 'screen-wgsl'
  | 'poster'
  | 'omono-icon-wgsl'
  | 'specks-wgsl'
  | 'riso-print'
  | 'pop';

export interface CompiledShaderUrls {
  glsl?: string;
  wgsl?: string;
  metal?: string;
}

export interface StarterRenderProjectSpec {
  id: string;
  moduleId: StarterRenderModuleId;
  title: string;
  collectionTitle: string;
  badge: string;
  supportsCutout: boolean;
  manifestPath: string;
  /** Statically resolvable URL so Vite/bundlers always emit module.json into dist/. */
  manifestUrl: string;
  thumbnailUrl: string;
  compiledDir?: string;
  /** Statically resolvable URLs for compiled GLSL/WGSL/Metal shaders. */
  compiledUrls?: CompiledShaderUrls;
}

export const STARTER_RENDER_PROJECTS: StarterRenderProjectSpec[] = [
  {
    id: 'render:currents-wgsl',
    moduleId: 'currents-wgsl',
    title: 'Currents (Tame Impala)',
    collectionTitle: 'Render Modules',
    badge: 'WGSL Style',
    supportsCutout: false,
    manifestPath: '../assets/modules/currents-wgsl/module.json',
    manifestUrl: new URL('../assets/modules/currents-wgsl/module.json', import.meta.url).href,
    thumbnailUrl: new URL('../assets/thumbnails/currents-wgsl.jpg', import.meta.url).href,
    compiledDir: '../assets/compiled/currents-wgsl',
    compiledUrls: {
      glsl: new URL('../assets/compiled/currents-wgsl/shader.glsl', import.meta.url).href,
      wgsl: new URL('../assets/compiled/currents-wgsl/shader.wgsl', import.meta.url).href,
      metal: new URL('../assets/compiled/currents-wgsl/shader.metal', import.meta.url).href,
    },
  },
  {
    id: 'render:tide-wgsl',
    moduleId: 'tide-wgsl',
    title: 'Tide (OKLab Bands)',
    collectionTitle: 'Render Modules',
    badge: 'WGSL Style',
    supportsCutout: false,
    manifestPath: '../assets/modules/tide-wgsl/module.json',
    manifestUrl: new URL('../assets/modules/tide-wgsl/module.json', import.meta.url).href,
    thumbnailUrl: new URL('../assets/thumbnails/tide-wgsl.jpg', import.meta.url).href,
    compiledDir: '../assets/compiled/tide-wgsl',
    compiledUrls: {
      glsl: new URL('../assets/compiled/tide-wgsl/shader.glsl', import.meta.url).href,
      wgsl: new URL('../assets/compiled/tide-wgsl/shader.wgsl', import.meta.url).href,
      metal: new URL('../assets/compiled/tide-wgsl/shader.metal', import.meta.url).href,
    },
  },
  {
    id: 'render:screen-wgsl',
    moduleId: 'screen-wgsl',
    title: 'Screen (Halftone Print)',
    collectionTitle: 'Render Modules',
    badge: 'WGSL Style',
    supportsCutout: false,
    manifestPath: '../assets/modules/screen-wgsl/module.json',
    manifestUrl: new URL('../assets/modules/screen-wgsl/module.json', import.meta.url).href,
    thumbnailUrl: new URL('../assets/thumbnails/screen-wgsl.jpg', import.meta.url).href,
    compiledDir: '../assets/compiled/screen-wgsl',
    compiledUrls: {
      glsl: new URL('../assets/compiled/screen-wgsl/shader.glsl', import.meta.url).href,
      wgsl: new URL('../assets/compiled/screen-wgsl/shader.wgsl', import.meta.url).href,
      metal: new URL('../assets/compiled/screen-wgsl/shader.metal', import.meta.url).href,
    },
  },
  {
    id: 'render:poster',
    moduleId: 'poster',
    title: 'Poster (Type Grid)',
    collectionTitle: 'Render Modules',
    badge: 'Canvas 2D',
    supportsCutout: false,
    manifestPath: '../assets/modules/poster/module.json',
    manifestUrl: new URL('../assets/modules/poster/module.json', import.meta.url).href,
    thumbnailUrl: new URL('../assets/thumbnails/poster.jpg', import.meta.url).href,
  },
  {
    id: 'render:omono-icon-wgsl',
    moduleId: 'omono-icon-wgsl',
    title: 'Omono Icon Style Filter',
    collectionTitle: 'Render Modules',
    badge: 'Static Filter',
    supportsCutout: true,
    manifestPath: '../assets/modules/omono-icon-wgsl/module.json',
    manifestUrl: new URL('../assets/modules/omono-icon-wgsl/module.json', import.meta.url).href,
    thumbnailUrl: new URL('../assets/thumbnails/omono-icon-wgsl.jpg', import.meta.url).href,
    compiledDir: '../assets/compiled/omono-icon-wgsl',
    compiledUrls: {
      glsl: new URL('../assets/compiled/omono-icon-wgsl/shader.glsl', import.meta.url).href,
      wgsl: new URL('../assets/compiled/omono-icon-wgsl/shader.wgsl', import.meta.url).href,
      metal: new URL('../assets/compiled/omono-icon-wgsl/shader.metal', import.meta.url).href,
    },
  },
  {
    id: 'render:specks-wgsl',
    moduleId: 'specks-wgsl',
    title: 'Specks (Write-Once WGSL)',
    collectionTitle: 'Render Modules',
    badge: 'WGSL Style',
    supportsCutout: false,
    manifestPath: '../assets/modules/specks-wgsl/module.json',
    manifestUrl: new URL('../assets/modules/specks-wgsl/module.json', import.meta.url).href,
    thumbnailUrl: new URL('../assets/thumbnails/specks-wgsl.jpg', import.meta.url).href,
    compiledDir: '../assets/compiled/specks-wgsl',
    compiledUrls: {
      glsl: new URL('../assets/compiled/specks-wgsl/shader.glsl', import.meta.url).href,
      wgsl: new URL('../assets/compiled/specks-wgsl/shader.wgsl', import.meta.url).href,
      metal: new URL('../assets/compiled/specks-wgsl/shader.metal', import.meta.url).href,
    },
  },
  {
    id: 'render:riso-print',
    moduleId: 'riso-print',
    title: 'Riso Print',
    collectionTitle: 'Render Modules',
    badge: 'WGSL Style',
    supportsCutout: true,
    manifestPath: '../assets/modules/riso-print/module.json',
    manifestUrl: new URL('../assets/modules/riso-print/module.json', import.meta.url).href,
    thumbnailUrl: new URL('../assets/thumbnails/riso-print.jpg', import.meta.url).href,
    compiledDir: '../assets/compiled/riso-print',
    compiledUrls: {
      glsl: new URL('../assets/compiled/riso-print/shader.glsl', import.meta.url).href,
      wgsl: new URL('../assets/compiled/riso-print/shader.wgsl', import.meta.url).href,
      metal: new URL('../assets/compiled/riso-print/shader.metal', import.meta.url).href,
    },
  },
  {
    id: 'render:pop',
    moduleId: 'pop',
    title: 'Dotwork Pop',
    collectionTitle: 'Render Modules',
    badge: 'WGSL Style',
    supportsCutout: false,
    manifestPath: '../assets/modules/pop/module.json',
    manifestUrl: new URL('../assets/modules/pop/module.json', import.meta.url).href,
    thumbnailUrl: new URL('../assets/thumbnails/pop.jpg', import.meta.url).href,
    compiledDir: '../assets/compiled/pop',
    compiledUrls: {
      glsl: new URL('../assets/compiled/pop/shader.glsl', import.meta.url).href,
      wgsl: new URL('../assets/compiled/pop/shader.wgsl', import.meta.url).href,
      metal: new URL('../assets/compiled/pop/shader.metal', import.meta.url).href,
    },
  },
];

export interface LoadedRenderModule {
  spec: StarterRenderProjectSpec;
  manifest: ModuleManifest;
  rawManifestJson: Record<string, unknown>;
  compiledShader: CompiledShaderBundle | null;
}

const moduleCache = new Map<string, Promise<LoadedRenderModule>>();

function normalizeStarterManifest(raw: Record<string, unknown>): ModuleManifest {
  const inputs = Array.isArray(raw.inputs)
    ? raw.inputs.map((inp) => {
        const obj = inp as Record<string, unknown>;
        return {
          ...obj,
          kind: (obj.kind ?? obj.type ?? 'unknown') as string,
        };
      })
    : [];
  const params = Array.isArray(raw.params)
    ? raw.params.map((p) => {
        const obj = p as Record<string, unknown>;
        if (!obj.press && Array.isArray(obj.validRange)) {
          if (obj.type === 'color') {
            return { ...obj, press: { policy: 'sweet_palette', colors: obj.validRange } };
          }
          if (obj.type === 'number' && obj.validRange.length >= 2) {
            return { ...obj, press: { policy: 'sweet_range', min: obj.validRange[0], max: obj.validRange[1] } };
          }
        }
        return obj;
      })
    : [];
  return {
    ...raw,
    schema: 'render-module/v2',
    inputs,
    params,
  } as unknown as ModuleManifest;
}

export async function loadStarterRenderModule(
  moduleId: string,
  upgradeLegacyModuleJson?: (raw: string) => string,
): Promise<LoadedRenderModule> {
  const existing = moduleCache.get(moduleId);
  if (existing) return existing;

  const spec =
    STARTER_RENDER_PROJECTS.find(
      (p) => p.moduleId === moduleId || p.moduleId === `${moduleId}-wgsl`,
    ) ?? STARTER_RENDER_PROJECTS[0];

  const promise = (async (): Promise<LoadedRenderModule> => {
    const rawResp = await fetch(spec.manifestUrl);
    if (!rawResp.ok) {
      throw new Error(`Failed to load render module manifest '${spec.moduleId}' (${rawResp.status})`);
    }
    const rawText = await rawResp.text();
    const rawManifestJson = JSON.parse(rawText) as Record<string, unknown>;
    const manifest = upgradeLegacyModuleJson
      ? (JSON.parse(upgradeLegacyModuleJson(rawText)) as ModuleManifest)
      : normalizeStarterManifest(rawManifestJson);

    let compiledShader: CompiledShaderBundle | null = null;
    if (spec.compiledUrls) {
      const fetchOpt = async (url?: string) => {
        if (!url) return '';
        const r = await fetch(url);
        return r.ok ? r.text() : '';
      };
      const [glsl, wgsl, metal] = await Promise.all([
        fetchOpt(spec.compiledUrls.glsl),
        fetchOpt(spec.compiledUrls.wgsl),
        fetchOpt(spec.compiledUrls.metal),
      ]);
      const targets: CompiledShaderBundle['targets'] = {};
      if (glsl) targets.glsl_es300 = glsl;
      if (wgsl) targets.wgsl = wgsl;
      if (metal) targets.metal_msl = metal;
      if (Object.keys(targets).length > 0) {
        compiledShader = { targets, entry_points: ['vs_main', 'fs_main'] };
      }
    }

    return { spec, manifest, rawManifestJson, compiledShader };
  })();

  moduleCache.set(moduleId, promise);
  return promise;
}

/**
 * Build a RenderDocument/v2 from a loaded ModuleManifest, automatically deriving
 * playable preset scenes, cues, and a continuous scroll driver so every style module
 * works seamlessly in the PlaytestBar (mid-flight transitions + driver crossings).
 */
export function buildDefaultRenderDocument(
  manifest: ModuleManifest,
  preferredPresetId?: string | null,
): RenderDocument {
  const presetEntries = Object.entries(manifest.presets ?? {});
  const firstPresetId =
    preferredPresetId && preferredPresetId in (manifest.presets ?? {})
      ? preferredPresetId
      : (presetEntries[0]?.[0] ?? null);

  // Pick a primary numeric dial to bind to the continuous `scroll` driver
  const scrollTargetParam = manifest.params.find(
    (p) => p.type === 'number' && !p.hidden && p.id !== 'seed',
  );

  // Order scenes so the author's first preset is scene 0
  const orderedPresetEntries =
    firstPresetId && presetEntries.some(([pid]) => pid === firstPresetId)
      ? [
          ...presetEntries.filter(([pid]) => pid === firstPresetId),
          ...presetEntries.filter(([pid]) => pid !== firstPresetId),
        ]
      : presetEntries;

  // Build preset-backed scenes so tapping scene pills smoothly interpolates via Rust `from_snapshot`.
  // Scene 0 has empty overrides so `nodes[0].preset` + `nodes[0].params` remain live and editable
  // without being shadowed by static scene overrides.
  const scenes: Array<{
    id: string;
    label: string;
    body: {
      kind: 'overrides';
      params: Record<string, Record<string, unknown>>;
      states?: Record<string, Record<string, string>>;
    };
  }> = orderedPresetEntries.map(([pid, spec], idx) => ({
    id: pid,
    label: spec.label ?? pid,
    body: {
      kind: 'overrides',
      params: (idx === 0 ? {} : { main: spec.values ?? {} }) as Record<
        string,
        Record<string, unknown>
      >,
    },
  }));

  // Register dedicated layer-state scenes (e.g. `state-motion-shut`, `state-motion-open`) for stateful modules
  for (const st of manifest.states ?? []) {
    const layerId = st.layer ?? 'default';
    scenes.push({
      id: `state-${layerId}-${st.id}`,
      label: `${layerId}: ${st.id}`,
      body: {
        kind: 'overrides',
        params: {},
        states: {
          main: { [layerId]: st.id },
        },
      },
    });
  }

  const cues: Array<{
    id: string;
    label?: string;
    at_progress?: number;
    crossing?: 'forward' | 'backward' | 'both';
    action: Record<string, unknown>;
  }> = [
    {
      id: 'pulse',
      label: 'Pulse',
      at_progress: 0.5,
      crossing: 'both',
      action: { action: 'trigger_input', node: 'main', input: 'tap' },
    },
  ];
  if (manifest.states && manifest.states.length > 0) {
    cues.unshift({
      id: 'tap',
      label: 'Tap',
      action: { action: 'trigger_input', node: 'main', input: 'tap' },
    });
  }

  const nativeScrollInput = (manifest.inputs ?? []).find((inp) => inp.id === 'scroll');
  const drivers: unknown[] = [];
  if (!nativeScrollInput && scrollTargetParam && scrollTargetParam.type === 'number') {
    const min = scrollTargetParam.min ?? 0;
    const max = scrollTargetParam.max ?? 1;
    drivers.push({
      id: 'scroll-binding',
      driver: 'scroll',
      kind: 'scalar',
      target: { node: 'main', param: scrollTargetParam.id },
      input_range: [0, 1],
      output_range: [min, max],
      curve: 'linear',
      filter: { filter: 'lag', attack_secs: 0.12, release_secs: 0.12 },
    });
  }

  const publicParams = manifest.params
    .filter((p) => !p.hidden)
    .map((p) => ({
      id: p.id,
      label: p.label ?? p.id,
      target: { node: 'main', param: p.id },
    }));

  const publicSlots = (manifest.inputs ?? []).map((inp) => ({
    id: inp.id,
    label: inp.label ?? inp.id,
    kind: (inp.kind ?? 'unknown') as 'text' | 'image' | 'mask' | 'mesh' | 'unknown',
    target: { node: 'main', port: inp.id },
  }));

  const interfaceDrivers = nativeScrollInput
    ? [{ id: 'scroll', label: nativeScrollInput.label ?? 'Scroll', kind: 'scalar' }]
    : scrollTargetParam
      ? [{ id: 'scroll', label: 'Scroll', kind: 'scalar' }]
      : [];

  return {
    schema: 'render-document/v2',
    id: `doc-${manifest.id}`,
    nodes: [
      {
        id: 'main',
        module: manifest.id,
        label: manifest.name,
        params: {},
        preset: firstPresetId,
      },
    ],
    edges: [],
    output: { node: 'main', port: 'out' },
    interface: {
      params: publicParams,
      roles: [],
      slots: publicSlots,
      cues: cues.map((c) => ({ id: c.id, label: c.label })),
      drivers: interfaceDrivers,
    },
    scenes,
    cues,
    drivers,
  };
}
