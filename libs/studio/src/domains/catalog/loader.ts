// Catalog & Book loader adapter (used by main.tsx composition root).
// Discovers local project packs dynamically from `/api/projects` (served from gitignored `projects/`),
// with a clean built-in fallback (neutral particle demo + Render Module starters) when no packs exist.

import type { BookDocument } from '@dotwork/particle-host/protocol';
import { STARTER_RENDER_PROJECTS } from '@dotwork/render-host';
import type { DotworkState } from '../../app/state.ts';
import type { BookLoader } from './engine.ts';

type ProjectSummary = DotworkState['workspace']['projects'][number];

type ProjectPackManifest = {
  id: string;
  dirName: string;
  name: string;
  description?: string;
  catalogUrl: string;
  assetBaseUrl: string;
  imageToCanvasUrl?: string | null;
};

type ProjectsApiResponse = {
  projectsDir?: string;
  packs?: ProjectPackManifest[];
};

type CatalogModule = {
  COLLECTIONS: Array<{
    id: string;
    title: string;
    defaultLook?: string;
    isDrawingsOnly?: boolean;
    scenes: Array<{
      title: string;
      pipeline?: {
        sketch?: string;
        illustration?: string;
        illustrations?: Array<{ label: string; url: string }>;
        canvas?: boolean;
        linkedCanvas?: { book: string; scene: number };
      };
    }>;
  }>;
  loadCollectionData: (
    bookId: string,
  ) => Promise<{ book: BookDocument; paintingNamed?: (name: string) => unknown }>;
  requestCollectionThumbnails?: (
    colId: string,
    onThumb: (sceneIndex: number, url: string) => void,
  ) => void;
  pauseThumbnails?: (paused: boolean) => void;
};

function normalizeAssetUrl(url: string | null | undefined, assetBaseUrl: string): string | null {
  if (!url) return null;
  if (url.startsWith('./')) return `${assetBaseUrl}${url.slice(2)}`;
  return url;
}

export const FALLBACK_BOOK: BookDocument = {
  name: 'Twin Orbs',
  entities: {
    sky: {
      forms: {
        main: {
          painting: {
            shape: 'field',
            dots: 4000,
            colours: ['#0b0d14', '#101420', '#161b2a', '#232c42', '#35415e'],
          },
        },
      },
    },
    warm_orb: {
      forms: {
        main: {
          painting: {
            shape: 'sphere',
            dots: 5000,
            colours: ['#6b4f1d', '#b88a36', '#f2ca4e', '#fae18e', '#fff7d6'],
          },
          flows: [{ kind: 'orbit', duration: 24, far: 0.12 }],
        },
      },
    },
    cool_orb: {
      forms: {
        main: {
          painting: {
            shape: 'sphere',
            dots: 5000,
            colours: ['#1c2b48', '#3c5c8e', '#6fb7ff', '#a8d3ff', '#e4f2ff'],
          },
          flows: [{ kind: 'orbit', duration: 28, far: 0.12 }],
        },
      },
    },
  },
  scenes: [
    {
      name: 'Twin Orbs',
      holds: {
        sky: { as: 'main', at: [0, 0], size: 1.0 },
        warm_orb: { as: 'main', at: [-0.18, -0.02], size: 0.42 },
        cool_orb: { as: 'main', at: [0.18, 0.04], size: 0.42 },
      },
    },
  ],
};

const RENDER_MODULE_PROJECTS: ProjectSummary[] = STARTER_RENDER_PROJECTS.map((spec) => ({
  id: spec.id,
  title: spec.title,
  collectionTitle: spec.collectionTitle,
  bookId: spec.id,
  sceneIndex: 0,
  defaultLook: 'brushed',
  engine: 'render-module',
  renderModuleId: spec.moduleId,
  engineBadge: spec.badge,
  pipeline: {
    illustration: spec.thumbnailUrl,
    canvas: true,
  },
}));

const FALLBACK_PROJECTS: ProjectSummary[] = [
  {
    id: 'fallback:0',
    title: 'Twin Orbs',
    collectionTitle: 'Dotwork Demo',
    bookId: null,
    sceneIndex: 0,
    defaultLook: 'brushed',
    engine: 'particle',
    engineBadge: 'Dotwork',
    pipeline: { canvas: true },
  },
  ...RENDER_MODULE_PROJECTS,
];

function inlinePaintings(
  book: BookDocument,
  resolver: (name: string) => unknown,
  targetSceneIndex?: number,
  preserveAllScenes = false,
): { book: BookDocument; sceneIndex: number } {
  const scenes = Array.isArray(book.scenes) ? book.scenes : [];
  const hasSlice = !preserveAllScenes && typeof targetSceneIndex === 'number' && scenes.length > 1;
  const idx = hasSlice
    ? Math.max(0, Math.min(scenes.length - 1, targetSceneIndex))
    : (targetSceneIndex ?? 0);

  let workingBook: BookDocument = book;
  let outSceneIndex = idx;

  if (hasSlice) {
    // Resolve any `scene.after` inheritance chain cleanly before slicing to a single scene
    const byName = new Map<string, (typeof scenes)[number]>();
    for (const s of scenes) {
      if (s && typeof s.name === 'string') byName.set(s.name, s);
    }
    const mergeHolds = (
      baseHolds: Record<string, unknown> | undefined,
      overHolds: Record<string, unknown> | undefined,
    ): Record<string, unknown> => {
      const out: Record<string, unknown> = { ...(baseHolds ?? {}) };
      for (const [k, v] of Object.entries(overHolds ?? {})) {
        if (v === null) {
          delete out[k];
        } else if (
          v &&
          typeof v === 'object' &&
          !Array.isArray(v) &&
          out[k] &&
          typeof out[k] === 'object' &&
          !Array.isArray(out[k])
        ) {
          const prevObj = out[k] as Record<string, unknown>;
          const nextObj = v as Record<string, unknown>;
          out[k] = {
            ...prevObj,
            ...nextObj,
            ...(prevObj.children || nextObj.children
              ? {
                  children: mergeHolds(
                    prevObj.children as Record<string, unknown> | undefined,
                    nextObj.children as Record<string, unknown> | undefined,
                  ),
                }
              : {}),
          };
        } else {
          out[k] = v;
        }
      }
      return out;
    };
    const resolveScene = (
      target: (typeof scenes)[number],
      seen: Set<string> = new Set(),
    ): (typeof scenes)[number] => {
      const afterName = typeof target?.after === 'string' ? target.after : null;
      if (!afterName || seen.has(afterName)) return target;
      const parent = byName.get(afterName);
      if (!parent) return target;
      seen.add(afterName);
      const resolvedParent = resolveScene(parent, seen);
      const { after: _a, ...restTarget } = target as Record<string, unknown>;
      return {
        ...resolvedParent,
        ...restTarget,
        holds: mergeHolds(
          resolvedParent.holds as Record<string, unknown> | undefined,
          target.holds as Record<string, unknown> | undefined,
        ),
      } as (typeof scenes)[number];
    };

    const resolvedSc = resolveScene(scenes[idx]);
    const castMap = ((book as { cast?: Record<string, { of?: string }> }).cast ?? {});
    const neededEntities = new Set<string>();
    const neededCast = new Set<string>();
    const collectHold = (holdsMap: Record<string, unknown> | undefined) => {
      if (!holdsMap || typeof holdsMap !== 'object') return;
      for (const [id, raw] of Object.entries(holdsMap)) {
        if (!raw || typeof raw !== 'object') continue;
        const hold = raw as { of?: string; children?: Record<string, unknown> };
        const castEntry = castMap[id];
        if (castEntry) {
          neededCast.add(id);
          if (typeof castEntry.of === 'string') neededEntities.add(castEntry.of);
        }
        const entKey = typeof hold.of === 'string' ? hold.of : id;
        neededEntities.add(entKey);
        if (hold.children && typeof hold.children === 'object' && !Array.isArray(hold.children)) {
          collectHold(hold.children);
        }
      }
    };
    collectHold(resolvedSc?.holds as Record<string, unknown> | undefined);

    const prunedEntities: Record<string, unknown> = {};
    for (const eid of neededEntities) {
      if (book.entities && eid in book.entities) {
        prunedEntities[eid] = book.entities[eid];
      }
    }
    const prunedCast: Record<string, unknown> = {};
    for (const cid of neededCast) {
      prunedCast[cid] = castMap[cid];
    }
    const { cast: _origCast, ...bookWithoutCast } = book as BookDocument & { cast?: unknown };
    workingBook = {
      ...bookWithoutCast,
      entities: prunedEntities as BookDocument['entities'],
      ...(Object.keys(prunedCast).length > 0 ? { cast: prunedCast } : {}),
      scenes: [resolvedSc],
    };
    outSceneIndex = 0;
  }

  const paintings: Record<string, unknown> = {};
  for (const ent of Object.values(workingBook.entities ?? {})) {
    const forms = (ent as { forms?: Record<string, { painting?: unknown }> }).forms ?? {};
    for (const form of Object.values(forms)) {
      if (typeof form?.painting === 'string' && !(form.painting in paintings)) {
        const resolved = resolver(form.painting);
        if (resolved) paintings[form.painting] = resolved;
      }
    }
  }
  return {
    book: Object.keys(paintings).length > 0 ? { ...workingBook, paintings } : workingBook,
    sceneIndex: outSceneIndex,
  };
}

export async function loadStudioCatalog(): Promise<{
  projects: ProjectSummary[];
  loader: BookLoader;
  getPaintingResolver: () => (name: string) => unknown;
  requestThumbnails: (
    bookIds: string[],
    onThumb: (projectId: string, url: string) => void,
  ) => void;
  pauseThumbnails: (paused: boolean) => void;
}> {
  let activePaintingNamed: (name: string) => unknown = () => null;
  type LoadedPack = {
    manifest: ProjectPackManifest;
    mod: CatalogModule;
  };
  const loadedPacks: LoadedPack[] = [];
  const bookToPack = new Map<string, LoadedPack>();
  let firstImageToCanvasUrl: string | null = null;

  try {
    const res = await fetch('/api/projects');
    if (res.ok) {
      const data = (await res.json()) as ProjectsApiResponse;
      for (const pack of data.packs ?? []) {
        try {
          const mod = (await import(/* @vite-ignore */ pack.catalogUrl)) as CatalogModule;
          const entry: LoadedPack = { manifest: pack, mod };
          loadedPacks.push(entry);
          if (!firstImageToCanvasUrl && pack.imageToCanvasUrl) {
            firstImageToCanvasUrl = pack.imageToCanvasUrl;
          }
          for (const col of mod.COLLECTIONS ?? []) {
            bookToPack.set(col.id, entry);
            for (const sc of col.scenes ?? []) {
              const linkedBook = sc.pipeline?.linkedCanvas?.book;
              if (linkedBook && !bookToPack.has(linkedBook)) {
                bookToPack.set(linkedBook, entry);
              }
            }
          }
        } catch (err) {
          console.warn(`Could not load local project pack "${pack.id}":`, err);
        }
      }
    }
  } catch (err) {
    console.warn('Could not query /api/projects; using built-in starter projects.', err);
  }

  if (loadedPacks.length === 0) {
    return {
      projects: FALLBACK_PROJECTS,
      loader: async (project) => {
        if (project.engine === 'render-module' && project.renderModuleId) {
          return {
            book: {
              name: project.title,
              renderModuleId: project.renderModuleId,
              entities: {},
              scenes: [{ name: project.title, holds: {} }],
            },
            sceneIndex: 0,
          };
        }
        return { book: FALLBACK_BOOK, sceneIndex: 0 };
      },
      getPaintingResolver: () => activePaintingNamed,
      requestThumbnails: () => {},
      pauseThumbnails: () => {},
    };
  }

  const projects: ProjectSummary[] = [];
  for (const { manifest, mod } of loadedPacks) {
    const assetBase = manifest.assetBaseUrl;
    for (const col of mod.COLLECTIONS) {
      if (col.id === 'story' && col.scenes.length > 1 && !col.isDrawingsOnly) {
        const firstPipe = col.scenes[0]?.pipeline;
        projects.push({
          id: `${col.id}:book`,
          title: `${col.title} — Full ${col.scenes.length}-Scene Book`,
          collectionTitle: col.title,
          bookId: col.id,
          sceneIndex: 0,
          preserveAllScenes: true,
          defaultLook: col.defaultLook || 'brushed',
          isDrawingsOnly: false,
          engine: 'particle',
          engineBadge: `${col.scenes.length} Scenes`,
          pipeline: {
            illustration: normalizeAssetUrl(firstPipe?.illustration, assetBase),
            canvas: true,
          },
        });
      }
      col.scenes.forEach((sc, sceneIndex) => {
        const rawPipe = sc.pipeline;
        const pipeline = rawPipe
          ? {
              sketch: normalizeAssetUrl(rawPipe.sketch, assetBase),
              illustration: normalizeAssetUrl(rawPipe.illustration, assetBase),
              illustrations: rawPipe.illustrations?.map((v) => ({
                label: v.label,
                url: normalizeAssetUrl(v.url, assetBase) ?? v.url,
              })),
              canvas: rawPipe.canvas ?? !col.isDrawingsOnly,
            }
          : { canvas: !col.isDrawingsOnly };
        const linked = rawPipe?.canvas && rawPipe?.linkedCanvas ? rawPipe.linkedCanvas : null;
        projects.push({
          id: `${col.id}:${sceneIndex}`,
          title: sc.title,
          collectionTitle: col.title,
          bookId: linked ? linked.book : col.id,
          sceneIndex: linked ? linked.scene : sceneIndex,
          defaultLook: col.defaultLook || 'brushed',
          isDrawingsOnly: linked ? false : Boolean(col.isDrawingsOnly),
          engine: 'particle',
          engineBadge: 'Dotwork',
          pipeline,
        });
      });
    }
  }
  projects.push(...RENDER_MODULE_PROJECTS);

  const loader: BookLoader = async (project, branch, onProgress, opts) => {
    if (project.engine === 'render-module' && project.renderModuleId) {
      onProgress?.({ detail: `Opening ${project.title}…`, value: 0.4 });
      return {
        book: {
          name: project.title,
          renderModuleId: project.renderModuleId,
          entities: {},
          scenes: [{ name: project.title, holds: {} }],
        },
        sceneIndex: 0,
      };
    }
    if (branch?.baseKind === 'auto-image' && branch.sourceImageUrl && firstImageToCanvasUrl) {
      const imgMod = (await import(/* @vite-ignore */ firstImageToCanvasUrl)) as {
        illustrationToBook: (
          url: string,
          opts?: {
            label?: string;
            layerModes?: Record<string, 'plane' | 'particles'>;
            force?: boolean;
            onProgress?: (step: { detail: string; value: number | null }) => void;
          },
        ) => Promise<{
          book: BookDocument;
          paintingNamed?: (name: string) => unknown;
          isLightPaper?: boolean;
        }>;
      };
      const converted = await imgMod.illustrationToBook(branch.sourceImageUrl, {
        label: branch.label,
        layerModes: opts?.layerModes,
        force: opts?.force,
        onProgress,
      });
      activePaintingNamed = converted.paintingNamed ?? (() => null);
      onProgress?.({ detail: 'Preparing particle book…', value: 0.66 });
      const inlined = inlinePaintings(converted.book, activePaintingNamed, 0);
      return {
        book: inlined.book,
        sceneIndex: inlined.sceneIndex,
        suggestedLook: converted.isLightPaper ? 'sumi-e' : 'brushed',
      };
    }

    if (!project.bookId || project.isDrawingsOnly) {
      const fallbackImg = project.pipeline?.illustration ?? project.pipeline?.sketch;
      if (fallbackImg && firstImageToCanvasUrl) {
        return loader(
          project,
          {
            id: branch?.id ?? 'v1',
            label: project.title,
            baseKind: 'auto-image',
            sourceImageUrl: fallbackImg,
          },
          onProgress,
          opts,
        );
      }
      return { book: FALLBACK_BOOK, sceneIndex: 0 };
    }

    const pack = bookToPack.get(project.bookId) ?? loadedPacks[0];
    onProgress?.({ detail: 'Loading scene module…', value: 0.25 });
    const data = await pack.mod.loadCollectionData(project.bookId);
    if (!data) return null;
    activePaintingNamed = data.paintingNamed ?? (() => null);
    onProgress?.({ detail: 'Preparing entities & paintings…', value: 0.56 });
    const inlined = inlinePaintings(
      data.book,
      activePaintingNamed,
      project.sceneIndex,
      Boolean(project.preserveAllScenes),
    );
    onProgress?.({ detail: 'Sending scene to GPU worker…', value: 0.68 });
    return {
      book: inlined.book,
      sceneIndex: inlined.sceneIndex,
    };
  };

  const requestThumbnails = (
    bookIds: string[],
    onThumb: (projectId: string, url: string) => void,
  ) => {
    for (const colId of bookIds) {
      const pack = bookToPack.get(colId);
      if (!pack) continue;
      pack.mod.requestCollectionThumbnails?.(colId, (sceneIndex, thumbUrl) => {
        const normalized = normalizeAssetUrl(thumbUrl, pack.manifest.assetBaseUrl) ?? thumbUrl;
        onThumb(`${colId}:${sceneIndex}`, normalized);
        if (colId === 'story' && sceneIndex === 0) {
          onThumb(`${colId}:book`, normalized);
        }
      });
    }
  };

  const pauseThumbnails = (paused: boolean) => {
    for (const { mod } of loadedPacks) {
      mod.pauseThumbnails?.(paused);
    }
  };

  return {
    projects,
    loader,
    getPaintingResolver: () => activePaintingNamed,
    requestThumbnails,
    pauseThumbnails,
  };
}
