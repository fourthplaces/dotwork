// Starter Render Module catalog & self-contained asset loader (zero React/UI/app imports).

import type { CompiledShaderBundle, ModuleManifest, RenderDocument } from './runtime/types.js';

export type StarterRenderModuleId =
  | 'currents-wgsl'
  | 'tide-wgsl'
  | 'screen-wgsl'
  | 'layerthing-poster'
  | 'omono-icon-wgsl'
  | 'specks-wgsl'
  | 'riso-print'
  | 'layerthing-pop';

export interface StarterRenderProjectSpec {
  id: string;
  moduleId: StarterRenderModuleId;
  title: string;
  collectionTitle: string;
  badge: string;
  supportsCutout: boolean;
  manifestPath: string;
  thumbnailUrl: string;
  compiledDir?: string;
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
    thumbnailUrl: new URL('../assets/thumbnails/currents-wgsl.jpg', import.meta.url).href,
    compiledDir: '../assets/compiled/currents-wgsl',
  },
  {
    id: 'render:tide-wgsl',
    moduleId: 'tide-wgsl',
    title: 'Tide (OKLab Bands)',
    collectionTitle: 'Render Modules',
    badge: 'WGSL Style',
    supportsCutout: false,
    manifestPath: '../assets/modules/tide-wgsl/module.json',
    thumbnailUrl: new URL('../assets/thumbnails/tide-wgsl.jpg', import.meta.url).href,
    compiledDir: '../assets/compiled/tide-wgsl',
  },
  {
    id: 'render:screen-wgsl',
    moduleId: 'screen-wgsl',
    title: 'Screen (Halftone Print)',
    collectionTitle: 'Render Modules',
    badge: 'WGSL Style',
    supportsCutout: false,
    manifestPath: '../assets/modules/screen-wgsl/module.json',
    thumbnailUrl: new URL('../assets/thumbnails/screen-wgsl.jpg', import.meta.url).href,
    compiledDir: '../assets/compiled/screen-wgsl',
  },
  {
    id: 'render:layerthing-poster',
    moduleId: 'layerthing-poster',
    title: 'Poster (Type Grid)',
    collectionTitle: 'Render Modules',
    badge: 'Canvas 2D',
    supportsCutout: false,
    manifestPath: '../assets/modules/poster/module.json',
    thumbnailUrl: new URL('../assets/thumbnails/layerthing-poster.jpg', import.meta.url).href,
  },
  {
    id: 'render:omono-icon-wgsl',
    moduleId: 'omono-icon-wgsl',
    title: 'Omono Icon Style Filter',
    collectionTitle: 'Render Modules',
    badge: 'Static Filter',
    supportsCutout: true,
    manifestPath: '../assets/modules/omono-icon-wgsl/module.json',
    thumbnailUrl: new URL('../assets/thumbnails/omono-icon-wgsl.jpg', import.meta.url).href,
    compiledDir: '../assets/compiled/omono-icon-wgsl',
  },
  {
    id: 'render:specks-wgsl',
    moduleId: 'specks-wgsl',
    title: 'Specks (Write-Once WGSL)',
    collectionTitle: 'Render Modules',
    badge: 'WGSL Style',
    supportsCutout: false,
    manifestPath: '../assets/modules/specks-wgsl/module.json',
    thumbnailUrl: new URL('../assets/thumbnails/specks-wgsl.jpg', import.meta.url).href,
    compiledDir: '../assets/compiled/specks-wgsl',
  },
  {
    id: 'render:riso-print',
    moduleId: 'riso-print',
    title: 'Riso Print',
    collectionTitle: 'Render Modules',
    badge: 'Riso Print',
    supportsCutout: true,
    manifestPath: '../assets/modules/riso-print/module.json',
    thumbnailUrl: new URL('../assets/thumbnails/riso-print.jpg', import.meta.url).href,
  },
  {
    id: 'render:layerthing-pop',
    moduleId: 'layerthing-pop',
    title: 'LayerThing Pop',
    collectionTitle: 'Render Modules',
    badge: 'State Machine',
    supportsCutout: false,
    manifestPath: '../assets/modules/pop/module.json',
    thumbnailUrl: new URL('../assets/thumbnails/layerthing-pop.jpg', import.meta.url).href,
  },
];

export interface LoadedRenderModule {
  spec: StarterRenderProjectSpec;
  manifest: ModuleManifest;
  rawManifestJson: Record<string, unknown>;
  compiledShader: CompiledShaderBundle | null;
}

const moduleCache = new Map<string, Promise<LoadedRenderModule>>();

function assetUrl(rel: string): string {
  return new URL(rel, import.meta.url).href;
}

export async function loadStarterRenderModule(
  moduleId: string,
  upgradeLegacyModuleJson: (raw: string) => string,
): Promise<LoadedRenderModule> {
  const existing = moduleCache.get(moduleId);
  if (existing) return existing;

  const spec =
    STARTER_RENDER_PROJECTS.find((p) => p.moduleId === moduleId) ?? STARTER_RENDER_PROJECTS[0];

  const promise = (async (): Promise<LoadedRenderModule> => {
    const rawResp = await fetch(assetUrl(spec.manifestPath));
    if (!rawResp.ok) {
      throw new Error(`Failed to load render module manifest '${spec.moduleId}' (${rawResp.status})`);
    }
    const rawText = await rawResp.text();
    const rawManifestJson = JSON.parse(rawText) as Record<string, unknown>;
    const manifest = JSON.parse(upgradeLegacyModuleJson(rawText)) as ModuleManifest;

    let compiledShader: CompiledShaderBundle | null = null;
    if (spec.compiledDir) {
      const fetchOpt = async (file: string) => {
        const r = await fetch(assetUrl(`${spec.compiledDir}/${file}`));
        return r.ok ? r.text() : '';
      };
      const [glsl, wgsl, metal] = await Promise.all([
        fetchOpt('shader.glsl'),
        fetchOpt('shader.wgsl'),
        fetchOpt('shader.metal'),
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
