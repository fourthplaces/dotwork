// Pure snapshot, inspector-section, board-canvas, and book-compile-sanitization helpers
// extracted from `mainHost.ts`. Zero closure state, zero side effects, zero back-imports.

import {
  type AuthoringSnapshot,
  type BoardCanvasItem,
  type BookBackplate,
  type BookDocument,
  type InspectorSection,
  type LayerNode,
  type PlaybackSnapshot,
  type PlaytestCandidateItem,
  type RollMode,
  type SurfaceId,
  type VariantComboItem,
  type VariantItem,
} from './protocol.ts';
import {
  buildParticleTransitionSection,
  inspectSceneSections,
  sanitizeEntitiesForCompile,
  sanitizeHoldsForCompile,
  type ParticleTransitionConfig,
} from './inspector.ts';
import { describeBookInterface, type DriverBindingMap } from './affordances.ts';
import {
  countStyleDeltaKeys,
  type ParticleEphemeralCandidate,
  type ParticleSavedVariant,
  type ParticleSurfaceSlot,
} from './hostHelpers.ts';
import { sceneKeyForBook } from './mainHostLookAndTransitions.ts';

export interface PreparedBookCompile {
  multiScene: boolean;
  clampedScene: number;
  compileBook: Record<string, unknown>;
  rawBackplates: BookBackplate[];
  compileSig: string;
}

/**
 * Sanitizes a `BookDocument` into the pure payload consumed by `bookOf()` and computes a
 * deterministic compile signature covering every field that affects JS or Rust rendering.
 */
export function prepareBookForCompile(
  nextBook: BookDocument,
  nextScene: number,
): PreparedBookCompile | null {
  const clampedScene = Math.max(0, Math.min(nextScene, Math.max(0, (nextBook.scenes?.length || 1) - 1)));
  const sc = nextBook.scenes?.[clampedScene];
  if (!sc) return null;

  const multiScene = (nextBook.scenes?.length ?? 0) > 1;
  const sanitizeScene = (s: BookDocument['scenes'][number] | undefined, fallbackName: string) => {
    const raw = (s ?? {}) as Record<string, unknown>;
    const out: Record<string, unknown> = {
      name: (typeof s?.name === 'string' && s.name) || fallbackName,
      holds: sanitizeHoldsForCompile(s?.holds),
    };
    if (raw.wide !== undefined) out.wide = raw.wide;
    if (raw.brush !== undefined) out.brush = raw.brush;
    if (raw.after !== undefined) out.after = raw.after;
    return out;
  };

  const { change: _bookChange, name: bookName, ...bookRest } = nextBook as Record<string, unknown>;
  const compileBook: Record<string, unknown> = {
    ...bookRest,
    ...(typeof bookRest.title === 'string' && bookRest.title
      ? {}
      : typeof bookName === 'string' && bookName
        ? { title: bookName }
        : {}),
    entities: sanitizeEntitiesForCompile(nextBook.entities),
    evenDots: true,
    scenes: multiScene
      ? nextBook.scenes.map((s, i) => sanitizeScene(s, `scene-${i}`))
      : [sanitizeScene(sc, 'scene')],
  };
  delete compileBook.paintings;
  delete compileBook.backplates;
  delete compileBook.layeredManifest;
  delete compileBook.look;
  delete compileBook.cues;
  delete compileBook.drivers;
  delete compileBook.interface;
  delete compileBook.palette;
  delete compileBook.roleDefaults;
  delete compileBook.tokenBindings;
  delete compileBook.transparent;
  delete compileBook.assetBlobs;
  delete compileBook.width;
  delete compileBook.height;

  const rawBackplates = Array.isArray(nextBook.backplates) ? nextBook.backplates : [];
  const rawNext = nextBook as Record<string, unknown>;
  const compileSig = JSON.stringify({
    compileBook,
    look: rawNext.look ?? null,
    paintings: rawNext.paintings ?? null,
    palette: rawNext.palette ?? null,
    roleDefaults: rawNext.roleDefaults ?? null,
    transparent: rawNext.transparent ?? null,
    backplates: rawBackplates.map(({ pixels: _p, ...rest }) => rest),
  });

  return {
    multiScene,
    clampedScene,
    compileBook,
    rawBackplates,
    compileSig,
  };
}

/** Builds the board canvas descriptors emitted in `boardSynced`. */
export function buildBoardCanvasItems(
  surfaces: Iterable<ParticleSurfaceSlot>,
  book: BookDocument | null,
  buildLayers: (slot: ParticleSurfaceSlot) => LayerNode[],
): BoardCanvasItem[] {
  const out: BoardCanvasItem[] = [];
  for (const s of surfaces) {
    const sceneLabel = book?.scenes?.[s.sceneIndex]?.name;
    out.push({
      id: s.id,
      title: s.title,
      presetLabel: sceneLabel || s.style.look,
      variantId: s.activeVariantId ?? String(s.sceneIndex),
      x: Math.round(s.x),
      y: Math.round(s.y),
      width: Math.round(s.width),
      height: Math.round(s.height),
      layers: buildLayers(s),
    });
  }
  return out;
}

export interface ActiveStateSnapshotInput {
  book: BookDocument | null;
  slot: ParticleSurfaceSlot;
  compiledCount: number | null;
  lockedControls: ReadonlySet<string>;
  defaultTransition: ParticleTransitionConfig;
  transitionBySceneKey: ReadonlyMap<string, ParticleTransitionConfig>;
  savedVariants: readonly ParticleSavedVariant[];
  candidates: readonly ParticleEphemeralCandidate[];
  previewCandidateId: string | null;
  variantCombos: VariantComboItem[];
  driverValues: Record<string, number>;
  runtimeDrivers: DriverBindingMap;
  calm: boolean;
  rollMode: RollMode;
  canUndo: boolean;
  layers: LayerNode[];
}

export interface ActiveStateSnapshotBundle {
  sections: InspectorSection[];
  playback: PlaybackSnapshot;
  authoring: AuthoringSnapshot;
  layers: LayerNode[];
  playtest: {
    scenes: Array<{ id: string; label: string; custom: boolean }>;
    activeSceneIndex: number;
    cues: Array<{ id: string; label: string }>;
    drivers: Array<{ id: string; label: string; value: number }>;
    calm: boolean;
    supportsCutout: boolean;
    supportsExportBundle: boolean;
    supportsRoll: boolean;
    supportsSweep: boolean;
    supportsSaveVariant: boolean;
    supportsMultiSurface: boolean;
    rollMode: RollMode;
    variants: VariantItem[];
    variantCombos: VariantComboItem[];
    candidates: PlaytestCandidateItem[];
    previewCandidateId: string | null;
  };
  canUndo: boolean;
  canRedo: boolean;
}

/** Builds all inspector, playback, authoring, layers, and playtest snapshots for the active slot. */
export function buildActiveStateSnapshots(input: ActiveStateSnapshotInput): ActiveStateSnapshotBundle {
  const {
    book,
    slot,
    compiledCount,
    lockedControls,
    defaultTransition,
    transitionBySceneKey,
    savedVariants,
    candidates,
    previewCandidateId,
    variantCombos,
    driverValues,
    runtimeDrivers,
    calm,
    rollMode,
    canUndo,
    layers,
  } = input;

  const sections = inspectSceneSections(
    slot.style,
    lockedControls,
    (book as { look?: unknown } | null)?.look,
  );
  const totalScenes = compiledCount ?? book?.scenes?.length ?? 0;
  if (totalScenes > 1) {
    const key = sceneKeyForBook(slot.sceneIndex, book);
    const hasOverride = transitionBySceneKey.has(key);
    const activeConfig = hasOverride ? transitionBySceneKey.get(key)! : defaultTransition;
    const activeLabel = book?.scenes?.[slot.sceneIndex]?.name || `Scene ${slot.sceneIndex + 1}`;
    sections.push(
      buildParticleTransitionSection(activeConfig, {
        scopeMode: hasOverride ? 'state' : 'all',
        activeStateLabel: activeLabel,
        includePreviewAction: true,
      }),
    );
  }

  const bookScenes = (book?.scenes ?? []).map((sc, idx) => {
    const raw = sc as { id?: string; name?: string; custom?: boolean } | undefined;
    return {
      id: typeof raw?.id === 'string' && raw.id ? raw.id : String(idx),
      label: raw?.name || `Scene ${idx + 1}`,
      custom: Boolean(raw?.custom),
      sceneIndex: idx,
    };
  });
  const savedSceneItems = savedVariants.map((v) => ({
    id: v.id,
    label: v.label,
    custom: true,
  }));
  const allScenes = [
    ...bookScenes.map(({ id, label, custom }) => ({ id, label, custom })),
    ...savedSceneItems,
  ];

  const activeVariantId = slot.activeVariantId ?? sceneKeyForBook(slot.sceneIndex, book);
  const activeSceneIndex = Math.max(
    0,
    allScenes.findIndex((s) => s.id === activeVariantId),
  );

  const candidateItems: PlaytestCandidateItem[] = candidates.map((c) => ({
    id: c.id,
    label: c.exploredOutsideSweet ? `${c.label} ✦` : c.label,
    active: previewCandidateId === c.id,
    exploredOutsideSweet: c.exploredOutsideSweet,
    patches: c.patches,
  }));

  const variants: VariantItem[] = [
    ...bookScenes.map((sc): VariantItem => ({
      id: sc.id,
      label: sc.label,
      lifecycle: sc.custom ? 'saved' : 'builtIn',
      active: !previewCandidateId && slot.sceneIndex === sc.sceneIndex,
    })),
    ...savedVariants.map((sv): VariantItem => ({
      id: sv.id,
      label: sv.label,
      lifecycle: 'saved',
      kind: 'flag',
      active: !previewCandidateId && slot.activeVariantIds.includes(sv.id),
      modified: countStyleDeltaKeys(sv.delta) > 0,
    })),
    ...candidateItems.map((cand): VariantItem => ({
      id: cand.id,
      label: cand.label,
      lifecycle: 'ephemeral',
      active: Boolean(cand.active),
      exploredOutsideSweet: cand.exploredOutsideSweet,
      patches: cand.patches,
    })),
  ];

  const iface = describeBookInterface(book, driverValues, runtimeDrivers, null);
  const cues = iface.cues.map((c) => ({ id: c.id, label: c.label }));
  const drivers = iface.drivers.map((d) => ({ id: d.id, label: d.label, value: d.value }));
  const playback: PlaybackSnapshot = {
    calm,
    drivers,
    cues,
    supportsResetSim: true,
  };
  const authoring: AuthoringSnapshot = {
    surfaceId: slot.id,
    capabilities: {
      roll: true,
      sweep: true,
      cutout: false,
      exportBundle: false,
      saveVariant: true,
      multiSurface: true,
    },
    rollMode,
    variants,
    variantCombos,
    previewVariantId: previewCandidateId,
    layers,
    canUndo,
    canRedo: false,
  };

  return {
    sections,
    playback,
    authoring,
    layers,
    playtest: {
      scenes: allScenes,
      activeSceneIndex,
      cues,
      drivers,
      calm,
      supportsCutout: false,
      supportsExportBundle: false,
      supportsRoll: true,
      supportsSweep: true,
      supportsSaveVariant: true,
      supportsMultiSurface: true,
      rollMode,
      variants,
      variantCombos,
      candidates: candidateItems,
      previewCandidateId,
    },
    canUndo,
    canRedo: false,
  };
}
