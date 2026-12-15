// Declarative Framer-style TransitionRegistry for @dotwork/particle-host.
// Restores and exposes ALL GPU fluid wind modes (Starry Wind, Vortices, Tide & Mist,
// Trade Winds, Gust & Gather, Still Wind), ALL 13 River paths + Air Eddies, Whirl,
// Burst & Gather, and Direct Morph — with per-State override support and live Preview.

import {
  ControlType,
  coerceSchemaValue,
  compileSchemaToControls,
  createTransitionRegistry,
  type BookDocument,
  type BookHold,
  type InspectorControlPatch,
  type InspectorControlValue,
  type InspectorSection,
  type NodeTransitionConfig,
  type PhaseTransitionOverride,
  type PropertySchema,
  type PropertyValues,
} from './protocol.ts';

export type ParticleTransitionKind = 'wind' | 'river' | 'whirl' | 'burst' | 'morph';

export type ParticleWindMode = 'starry' | 'vortices' | 'tide' | 'trade' | 'gather' | 'still';

export type ParticleTransitionConfig = {
  kind: ParticleTransitionKind;
  values: PropertyValues;
};

export const WIND_MODE_OPTIONS = [
  { value: 'starry', label: 'Starry Wind (Curl Breeze)' },
  { value: 'vortices', label: 'Vortices (Whirlpools)' },
  { value: 'tide', label: 'Tide & Mist (Water & Air)' },
  { value: 'trade', label: 'Trade Winds (Gust Front)' },
  { value: 'gather', label: 'Gust & Gather (Ribbons)' },
  { value: 'still', label: 'Still Wind (Slow Oil Drift)' },
];

const WIND_SHORT_LABELS: Record<string, string> = {
  starry: 'Starry Wind',
  vortices: 'Vortices',
  tide: 'Tide & Mist',
  trade: 'Trade Winds',
  gather: 'Gust & Gather',
  still: 'Still Wind',
};

export const RIVER_OPTIONS = [
  { value: 'wind', label: 'Long Winding Stream' },
  { value: 'windings', label: 'Two Winding Streams' },
  { value: 'swirl', label: 'Swirling Stream' },
  { value: 'loops', label: 'Two Looped Streams' },
  { value: 'wander', label: 'Wandering Stream' },
  { value: 'own', label: 'Three Varied Streams' },
  { value: 'owns', label: 'Five Varied Streams' },
  { value: 'many', label: 'Many Small Rivers' },
  { value: 'two', label: 'Two Streams' },
  { value: 'three', label: 'Three Wandering Streams' },
  { value: 'lying', label: 'Single Free Stream' },
  { value: 'middle', label: 'Center Stream' },
  { value: 'chance', label: 'Any River (Chance)' },
];

const RIVER_SHORT_LABELS: Record<string, string> = {
  wind: 'Winding River',
  windings: 'Twin Rivers',
  swirl: 'Swirl River',
  loops: 'Looped River',
  wander: 'Wandering River',
  own: 'Three Rivers',
  owns: 'Five Rivers',
  many: 'Many Rivers',
  two: 'Two Streams',
  three: 'Three Streams',
  lying: 'Free Stream',
  middle: 'Center Stream',
  chance: 'River (Chance)',
};

export const PARTICLE_TRANSITION_REGISTRY = createTransitionRegistry([
  {
    id: 'wind',
    label: 'Wind',
    description: 'GPU fluid-particle wind currents with curl, gusts, and wave roll',
    schema: {
      windMode: {
        type: ControlType.Enum,
        title: 'Fluid Field',
        defaultValue: 'starry',
        display: 'select',
        options: WIND_MODE_OPTIONS,
      },
      duration: {
        type: ControlType.Number,
        title: 'Duration',
        defaultValue: 4.8,
        min: 0.8,
        max: 12,
        step: 0.2,
        unit: 's',
      },
      wind: {
        type: ControlType.Number,
        title: 'Wind',
        defaultValue: 0.85,
        min: 0.2,
        max: 2.0,
        step: 0.05,
      },
      swirl: {
        type: ControlType.Number,
        title: 'Swirl',
        defaultValue: 1.0,
        min: 0,
        max: 2.0,
        step: 0.05,
      },
      gust: {
        type: ControlType.Number,
        title: 'Gust',
        defaultValue: 0.45,
        min: 0,
        max: 1.0,
        step: 0.05,
      },
      subside: {
        type: ControlType.Number,
        title: 'Wave Roll',
        defaultValue: 0.08,
        min: 0,
        max: 0.5,
        step: 0.02,
      },
      stagger: {
        type: ControlType.Number,
        title: 'Stagger',
        defaultValue: 0.22,
        min: 0,
        max: 0.7,
        step: 0.02,
      },
      stroke: {
        type: ControlType.Number,
        title: 'Flight Stroke',
        defaultValue: 0.1,
        min: 0,
        max: 0.2,
        step: 0.01,
      },
      inPlace: {
        type: ControlType.Boolean,
        title: 'Emerge In Place',
        defaultValue: true,
      },
    },
    summarize: (v) => {
      const name = WIND_SHORT_LABELS[String(v.windMode ?? 'starry')] ?? 'Fluid Wind';
      const dur = Number(v.duration ?? 4.8);
      return `${name} · ${dur.toFixed(1)}s`;
    },
  },
  {
    id: 'river',
    label: 'River',
    description: 'Brushstrokes flow along branching river channels with optional air eddies',
    schema: {
      river: {
        type: ControlType.Enum,
        title: 'River Path',
        defaultValue: 'wind',
        display: 'select',
        options: RIVER_OPTIONS,
      },
      duration: {
        type: ControlType.Number,
        title: 'Duration',
        defaultValue: 4.8,
        min: 0.8,
        max: 12,
        step: 0.2,
        unit: 's',
      },
      shows: {
        type: ControlType.Number,
        title: 'Mid-Flight Paint',
        defaultValue: 1.0,
        min: 0.05,
        max: 1.0,
        step: 0.05,
      },
      drift: {
        type: ControlType.Number,
        title: 'Drift',
        defaultValue: 0.3,
        min: 0,
        max: 0.8,
        step: 0.05,
      },
      stroke: {
        type: ControlType.Number,
        title: 'Flight Stroke',
        defaultValue: 0.1,
        min: 0,
        max: 0.2,
        step: 0.01,
      },
      eddies: {
        type: ControlType.Boolean,
        title: 'Air Eddies',
        defaultValue: true,
      },
    },
    summarize: (v) => {
      const name = RIVER_SHORT_LABELS[String(v.river ?? 'wind')] ?? 'River';
      const dur = Number(v.duration ?? 4.8);
      return `${name} · ${dur.toFixed(1)}s`;
    },
  },
  {
    id: 'whirl',
    label: 'Whirl',
    description: 'Paint swirls around a central vortex before settling into the next scene',
    schema: {
      duration: {
        type: ControlType.Number,
        title: 'Duration',
        defaultValue: 5.0,
        min: 0.8,
        max: 12,
        step: 0.2,
        unit: 's',
      },
      turns: {
        type: ControlType.Number,
        title: 'Whirl Turns',
        defaultValue: 1.0,
        min: 0.25,
        max: 3.0,
        step: 0.05,
      },
      shows: {
        type: ControlType.Number,
        title: 'Mid-Flight Paint',
        defaultValue: 1.0,
        min: 0.05,
        max: 1.0,
        step: 0.05,
      },
      drift: {
        type: ControlType.Number,
        title: 'Drift',
        defaultValue: 0.3,
        min: 0,
        max: 0.8,
        step: 0.05,
      },
      eddies: {
        type: ControlType.Boolean,
        title: 'Air Eddies',
        defaultValue: true,
      },
    },
    summarize: (v) => `Whirl · ${Number(v.duration ?? 5.0).toFixed(1)}s`,
  },
  {
    id: 'burst',
    label: 'Burst',
    description: 'Particles burst outward into a loose cloud and gather into the next scene',
    schema: {
      duration: {
        type: ControlType.Number,
        title: 'Duration',
        defaultValue: 4.0,
        min: 0.8,
        max: 12,
        step: 0.2,
        unit: 's',
      },
      shows: {
        type: ControlType.Number,
        title: 'Mid-Flight Paint',
        defaultValue: 1.0,
        min: 0.05,
        max: 1.0,
        step: 0.05,
      },
      drift: {
        type: ControlType.Number,
        title: 'Drift',
        defaultValue: 0.35,
        min: 0,
        max: 0.8,
        step: 0.05,
      },
      eddies: {
        type: ControlType.Boolean,
        title: 'Air Eddies',
        defaultValue: true,
      },
    },
    summarize: (v) => `Burst · ${Number(v.duration ?? 4.0).toFixed(1)}s`,
  },
  {
    id: 'morph',
    label: 'Morph',
    description: 'Direct brushstroke morph from each dot to its next position',
    schema: {
      duration: {
        type: ControlType.Number,
        title: 'Duration',
        defaultValue: 2.8,
        min: 0.5,
        max: 8,
        step: 0.1,
        unit: 's',
      },
      shows: {
        type: ControlType.Number,
        title: 'Mid-Flight Paint',
        defaultValue: 1.0,
        min: 0.05,
        max: 1.0,
        step: 0.05,
      },
      drift: {
        type: ControlType.Number,
        title: 'Drift',
        defaultValue: 0.1,
        min: 0,
        max: 0.5,
        step: 0.05,
      },
    },
    summarize: (v) => `Morph · ${Number(v.duration ?? 2.8).toFixed(1)}s`,
  },
]);

export function createParticleTransitionConfig(
  kind: ParticleTransitionKind = 'wind',
  overrides: PropertyValues = {},
): ParticleTransitionConfig {
  const defaults = PARTICLE_TRANSITION_REGISTRY.getDefaults(kind);
  return { kind, values: { ...defaults, ...overrides } };
}

export const DEFAULT_PARTICLE_TRANSITION: ParticleTransitionConfig = createParticleTransitionConfig('wind');

export function cloneParticleTransition(cfg: ParticleTransitionConfig): ParticleTransitionConfig {
  return { kind: cfg.kind, values: { ...cfg.values } };
}

/** Mutate a ParticleTransitionConfig cleanly using a `particle.transition.<field>` control ID. */
export function applyParticleTransitionControlValue(
  current: ParticleTransitionConfig,
  controlId: string,
  value: InspectorControlValue,
): ParticleTransitionConfig | null {
  const prefix = 'particle.transition.';
  if (!controlId.startsWith(prefix)) return null;
  const field = controlId.slice(prefix.length);

  if (field === 'kind') {
    const nextKind = String(value) as ParticleTransitionKind;
    if (!PARTICLE_TRANSITION_REGISTRY.get(nextKind)) return null;
    if (nextKind === current.kind) return current;
    // Preserve shared duration smoothly when switching between transition families
    const prevDuration = current.values.duration;
    const next = createParticleTransitionConfig(nextKind);
    if (typeof prevDuration === 'number' && 'duration' in next.values) {
      const def = PARTICLE_TRANSITION_REGISTRY.get(nextKind)!;
      const coerced = coerceSchemaValue(def.schema, 'duration', prevDuration);
      if (coerced !== undefined) next.values.duration = coerced;
    }
    return next;
  }

  const def = PARTICLE_TRANSITION_REGISTRY.get(current.kind);
  if (!def) return null;
  const coerced = coerceSchemaValue(def.schema, field, value);
  if (coerced === undefined) return null;
  return {
    kind: current.kind,
    values: { ...current.values, [field]: coerced },
  };
}

export function buildParticleTransitionSection(
  config: ParticleTransitionConfig,
  opts?: {
    scopeMode?: 'all' | 'state';
    activeStateLabel?: string;
    includePreviewAction?: boolean;
  },
): InspectorSection {
  return PARTICLE_TRANSITION_REGISTRY.buildInspectorSection(config.kind, config.values, {
    sectionId: 'particle-transition',
    idPrefix: 'particle.transition.',
    title: 'Transition',
    role: 'transition',
    scopeMode: opts?.scopeMode,
    activeStateLabel: opts?.activeStateLabel,
    includePreviewAction: opts?.includePreviewAction ?? true,
  });
}

/** Extract flight stroke length in seconds (set on Show via `show.set('stroke', ...)`, not inside tap manner). */
export function getParticleTransitionStroke(config: ParticleTransitionConfig): number {
  const raw = Number(config.values.stroke ?? 0.1);
  return Number.isFinite(raw) ? Math.max(0, Math.min(0.25, raw)) : 0.1;
}

/** Compile a declarative ParticleTransitionConfig into strictly valid `@dotwork/particle-shapes` PLAIN manner words. */
export function buildParticleTransitionManner(
  config: ParticleTransitionConfig,
  durationOverride?: number,
): Record<string, unknown> {
  const def = PARTICLE_TRANSITION_REGISTRY.get(config.kind);
  const v: PropertyValues = { ...(def ? PARTICLE_TRANSITION_REGISTRY.getDefaults(config.kind) : {}), ...config.values };
  const duration =
    typeof durationOverride === 'number' && Number.isFinite(durationOverride) && durationOverride > 0
      ? durationOverride
      : Number(v.duration ?? 4.8);
  const ease = { lifts: 0.3, settles: 0.4 };
  const airEddies = v.eddies !== false ? { stirs: 0.04, eddies: 0.3, turns: 5 } : null;

  switch (config.kind) {
    case 'wind': {
      const mode = String(v.windMode ?? 'starry');
      const wind = Number(v.wind ?? 0.85);
      const swirl = Number(v.swirl ?? 1.0);
      const gust = Number(v.gust ?? 0.45);
      const subside = Number(v.subside ?? 0.08);
      const stagger = Number(v.stagger ?? 0.22);
      const inPlace = v.inPlace !== false;
      return {
        duration,
        shows: 1,
        river: 'chance',
        drift: 0,
        air: null,
        apart: {
          mode,
          travel: +(wind * 0.56).toFixed(3),
          subside,
          curl: +(swirl * 0.45).toFixed(3),
          gust,
          stagger,
          still: inPlace ? 0.2 : 0,
          emerge: null,
        },
        ease,
      };
    }
    case 'river': {
      return {
        duration,
        apart: null,
        river: String(v.river ?? 'wind'),
        keeps: 1,
        shows: Number(v.shows ?? 1.0),
        drift: Number(v.drift ?? 0.3),
        paces: { least: 0.5, most: 0.85, far: 2.4, uneven: 0.3, gusts: 0.2 },
        air: airEddies,
        ease,
      };
    }
    case 'whirl': {
      return {
        duration,
        apart: null,
        river: 'whirl',
        whirl: { turns: Number(v.turns ?? 1.0) },
        shows: Number(v.shows ?? 1.0),
        drift: Number(v.drift ?? 0.3),
        paces: { least: 0.6, most: 0.9, far: 3, uneven: 0.25, gusts: 0.15 },
        air: airEddies,
        ease,
      };
    }
    case 'burst': {
      return {
        duration,
        apart: null,
        river: 'burst',
        keeps: 1,
        shows: Number(v.shows ?? 1.0),
        drift: Number(v.drift ?? 0.35),
        paces: { least: 0.75, most: 0.97, far: 3, uneven: 0.3, gusts: 0 },
        air: airEddies,
        ease,
      };
    }
    case 'morph': {
      return {
        duration,
        apart: null,
        river: 'straight',
        keeps: 0,
        shows: Number(v.shows ?? 1.0),
        drift: Number(v.drift ?? 0.1),
        paces: { least: 0.45, most: 0.85, far: 1.6, uneven: 0.5, gusts: 0 },
        air: null,
        ease,
      };
    }
  }
}

// ---------------------------------------------------------------------------
// Per-Entity Transition Overrides & Recursive Ancestor Cascade
// ---------------------------------------------------------------------------

type IndexedHoldEntry = {
  id: string;
  hold: BookHold;
  parentId: string | null;
};

export type ResolvedPhaseTransition = {
  override: PhaseTransitionOverride | null;
  sourceNodeId: string | null;
  sourceLabel: string;
  inherited: boolean;
  fromHold: boolean;
};

export type ResolvedNodeTransition = {
  entityId: string;
  entityKey: string;
  ancestors: string[];
  enter: ResolvedPhaseTransition;
  exit: ResolvedPhaseTransition;
  parentEnter: ResolvedPhaseTransition;
  parentExit: ResolvedPhaseTransition;
  hasOwnHold: boolean;
  hasOwnEntity: boolean;
  hasOwnOverride: boolean;
  activeScope: 'all' | 'state';
  activeOwnConfig: NodeTransitionConfig | null;
  summary: string;
};

const ENTITY_PHASE_OPTIONS_BASE = [
  { value: 'fade', label: 'Fade in Place' },
  { value: 'cut', label: 'Cut (Instant)' },
  ...WIND_MODE_OPTIONS.map((o) => ({ value: `wind:${o.value}`, label: o.label })),
];

function prettyNodeName(book: BookDocument, nodeId: string, hold?: BookHold): string {
  const entityKey = typeof hold?.of === 'string' && hold.of ? hold.of : nodeId;
  const ent = book.entities?.[entityKey] as { label?: unknown } | undefined;
  const rawLabel = typeof ent?.label === 'string' && ent.label.trim() ? ent.label.trim() : '';
  // Prefer author-capitalized labels (e.g. "Maple Trunk"); fall back to title-cased ID to match the Layers tree
  if (rawLabel && /^[A-Z]/.test(rawLabel)) return rawLabel;
  return String(nodeId || '')
    .replace(/^sk_/, '')
    .replace(/_/g, ' ')
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

function shortCanvasLabel(canvasSummary?: string): string {
  if (!canvasSummary) return 'Canvas';
  const stripped = canvasSummary.split('·')[0]?.trim();
  return stripped || 'Canvas';
}

function isExplicitPhase(phase: PhaseTransitionOverride | undefined | null): phase is PhaseTransitionOverride {
  return Boolean(phase && typeof phase === 'object' && phase.kind && phase.kind !== 'inherit');
}

function isNonEmptyNodeTransition(cfg: NodeTransitionConfig | undefined | null): cfg is NodeTransitionConfig {
  return Boolean(cfg && typeof cfg === 'object' && (cfg.split || isExplicitPhase(cfg.enter) || isExplicitPhase(cfg.exit)));
}

function normalizeNodeTransition(raw: unknown): NodeTransitionConfig | null {
  if (!raw || typeof raw !== 'object') return null;
  const obj = raw as NodeTransitionConfig;
  const out: NodeTransitionConfig = {};
  if (isExplicitPhase(obj.enter)) out.enter = { ...obj.enter };
  if (isExplicitPhase(obj.exit)) out.exit = { ...obj.exit };
  if (obj.split) out.split = true;
  if (obj.change) out.change = obj.change;
  return isNonEmptyNodeTransition(out) ? out : null;
}

function collectSceneHoldIndex(holds: Record<string, BookHold> | undefined): Map<string, IndexedHoldEntry> {
  const index = new Map<string, IndexedHoldEntry>();
  if (!holds) return index;
  const walk = (map: Record<string, BookHold>, treeParentId: string | null) => {
    for (const [id, hold] of Object.entries(map)) {
      if (!hold || typeof hold !== 'object') continue;
      const parentId = treeParentId ?? (typeof hold.on === 'string' && hold.on ? hold.on : null);
      index.set(id, { id, hold, parentId });
      if (hold.children && typeof hold.children === 'object' && !Array.isArray(hold.children)) {
        walk(hold.children, id);
      }
    }
  };
  walk(holds, null);
  return index;
}

function getAncestorChain(index: Map<string, IndexedHoldEntry>, entityId: string): string[] {
  const chain: string[] = [];
  const seen = new Set<string>();
  let cur: string | null = entityId;
  while (cur && !seen.has(cur)) {
    seen.add(cur);
    chain.push(cur);
    const entry = index.get(cur);
    cur = entry?.parentId && index.has(entry.parentId) ? entry.parentId : null;
  }
  return chain;
}

function formatPhaseShort(phase: PhaseTransitionOverride | null, fullFade = false): string {
  if (!phase || phase.kind === 'inherit') return 'Inherit';
  if (phase.kind === 'fade') return fullFade ? 'Fade in Place' : 'Fade';
  if (phase.kind === 'cut') return 'Cut';
  if (phase.kind === 'wind') return WIND_SHORT_LABELS[String(phase.windMode ?? 'starry')] ?? 'Fluid Wind';
  return 'Custom';
}

function phasesMatch(a: PhaseTransitionOverride | null, b: PhaseTransitionOverride | null): boolean {
  if (!a && !b) return true;
  if (!a || !b) return false;
  return (
    a.kind === b.kind &&
    (a.windMode ?? '') === (b.windMode ?? '') &&
    (a.delay ?? 0) === (b.delay ?? 0) &&
    (a.duration ?? 0) === (b.duration ?? 0)
  );
}

function phaseToChoice(phase: PhaseTransitionOverride | undefined | null): string {
  if (!phase || phase.kind === 'inherit') return 'inherit';
  if (phase.kind === 'fade') return 'fade';
  if (phase.kind === 'cut') return 'cut';
  if (phase.kind === 'wind') return `wind:${phase.windMode || 'starry'}`;
  return 'inherit';
}

function choiceToPhase(choice: string, existing?: PhaseTransitionOverride): PhaseTransitionOverride | undefined {
  if (!choice || choice === 'inherit') return undefined;
  const timing: Pick<PhaseTransitionOverride, 'delay' | 'duration'> = {};
  if (typeof existing?.delay === 'number' && Number.isFinite(existing.delay) && existing.delay > 0) {
    timing.delay = existing.delay;
  }
  if (typeof existing?.duration === 'number' && Number.isFinite(existing.duration) && existing.duration > 0) {
    timing.duration = existing.duration;
  }
  if (choice === 'fade') return { kind: 'fade', ...timing };
  if (choice === 'cut') return { kind: 'cut', ...timing };
  if (choice.startsWith('wind:')) {
    const mode = choice.slice('wind:'.length) || 'starry';
    return { kind: 'wind', windMode: mode, ...timing };
  }
  return undefined;
}

/**
 * Resolve an entity's effective Enter and Exit transitions by walking the recursive ancestor chain:
 *   Entity (this State) -> Entity (All States) -> Parent (this State) -> Parent (All States) -> ... -> Canvas.
 */
export function resolveNodeTransition(
  book: BookDocument,
  sceneIndex: number,
  entityId: string,
  canvasSummary?: string,
): ResolvedNodeTransition {
  const scenes = Array.isArray(book.scenes) ? book.scenes : [];
  const clampedIdx = scenes.length > 0 ? Math.max(0, Math.min(sceneIndex, scenes.length - 1)) : 0;
  const scene = scenes[clampedIdx];
  const index = collectSceneHoldIndex(scene?.holds);
  const chain = getAncestorChain(index, entityId);
  const selfHold = index.get(entityId)?.hold;
  const entityKey = typeof selfHold?.of === 'string' && selfHold.of ? selfHold.of : entityId;
  const canvasLabel = shortCanvasLabel(canvasSummary);

  const resolvePhaseFromChain = (
    nodes: string[],
    phase: 'enter' | 'exit',
    selfId: string,
  ): ResolvedPhaseTransition => {
    for (const nodeId of nodes) {
      const entry = index.get(nodeId);
      const holdCfg = normalizeNodeTransition((entry?.hold as { transition?: unknown } | undefined)?.transition);
      if (holdCfg && isExplicitPhase(holdCfg[phase])) {
        return {
          override: { ...holdCfg[phase]! },
          sourceNodeId: nodeId,
          sourceLabel: prettyNodeName(book, nodeId, entry?.hold),
          inherited: nodeId !== selfId,
          fromHold: true,
        };
      }
      const nKey = typeof entry?.hold?.of === 'string' && entry.hold.of ? entry.hold.of : nodeId;
      const entCfg = normalizeNodeTransition((book.entities?.[nKey] as { transition?: unknown } | undefined)?.transition);
      if (entCfg && isExplicitPhase(entCfg[phase])) {
        return {
          override: { ...entCfg[phase]! },
          sourceNodeId: nodeId,
          sourceLabel: prettyNodeName(book, nodeId, entry?.hold),
          inherited: nodeId !== selfId,
          fromHold: false,
        };
      }
    }
    return {
      override: null,
      sourceNodeId: null,
      sourceLabel: canvasLabel,
      inherited: true,
      fromHold: false,
    };
  };

  const enter = resolvePhaseFromChain(chain, 'enter', entityId);
  const exit = resolvePhaseFromChain(chain, 'exit', entityId);
  const ancestorOnlyChain = chain.slice(1);
  const parentEnter = resolvePhaseFromChain(ancestorOnlyChain, 'enter', entityId);
  const parentExit = resolvePhaseFromChain(ancestorOnlyChain, 'exit', entityId);

  const ownHoldCfg = normalizeNodeTransition((selfHold as { transition?: unknown } | undefined)?.transition);
  const ownEntityCfg = normalizeNodeTransition(
    (book.entities?.[entityKey] as { transition?: unknown } | undefined)?.transition,
  );
  const hasOwnHold = Boolean(ownHoldCfg);
  const hasOwnEntity = Boolean(ownEntityCfg);
  const hasOwnOverride = hasOwnHold || hasOwnEntity;
  const activeScope: 'all' | 'state' = hasOwnHold ? 'state' : 'all';
  const activeOwnConfig = ownHoldCfg ?? ownEntityCfg ?? null;

  let summary: string;
  if (!hasOwnOverride) {
    const inheritedSource =
      enter.sourceNodeId ? enter.sourceLabel : exit.sourceNodeId ? exit.sourceLabel : canvasLabel;
    summary = `Inherit · ${inheritedSource}`;
  } else {
    const ownEnter = isExplicitPhase(activeOwnConfig?.enter) ? activeOwnConfig!.enter! : null;
    const ownExit = isExplicitPhase(activeOwnConfig?.exit) ? activeOwnConfig!.exit! : null;
    const isSplit = Boolean(activeOwnConfig?.split) || !phasesMatch(ownEnter, ownExit);
    if (!isSplit && ownEnter) {
      const base = formatPhaseShort(ownEnter, true);
      if (typeof ownEnter.delay === 'number' && ownEnter.delay > 0) {
        summary = `${base} · +${ownEnter.delay.toFixed(1)}s`;
      } else if (typeof ownEnter.duration === 'number' && ownEnter.duration > 0) {
        summary = `${base} · ${ownEnter.duration.toFixed(1)}s`;
      } else {
        summary = base;
      }
    } else {
      const inLabel = ownEnter ? formatPhaseShort(ownEnter, false) : 'Inherit';
      const outLabel = ownExit ? formatPhaseShort(ownExit, false) : 'Inherit';
      summary = `${inLabel} / ${outLabel}`;
    }
  }

  return {
    entityId,
    entityKey,
    ancestors: chain,
    enter,
    exit,
    parentEnter,
    parentExit,
    hasOwnHold,
    hasOwnEntity,
    hasOwnOverride,
    activeScope,
    activeOwnConfig,
    summary,
  };
}

/**
 * Compile resolved per-entity Enter/Exit overrides for a scene transition (`fromSceneIdx -> toSceneIdx`)
 * into `@dotwork/particle-shapes` `byEntity` map keyed by numeric compiled entity ID.
 */
export function compileBookEntityTransitions(
  book: BookDocument | null,
  compiled: { entityId: (name: string) => number } | null,
  fromSceneIdx: number,
  toSceneIdx: number,
): Record<number, { enter?: PhaseTransitionOverride; exit?: PhaseTransitionOverride }> | null {
  if (!book || !compiled || !Array.isArray(book.scenes) || book.scenes.length === 0) return null;
  const fromIdx = Math.max(0, Math.min(fromSceneIdx, book.scenes.length - 1));
  const toIdx = Math.max(0, Math.min(toSceneIdx, book.scenes.length - 1));
  const fromHolds = collectSceneHoldIndex(book.scenes[fromIdx]?.holds);
  const toHolds = collectSceneHoldIndex(book.scenes[toIdx]?.holds);
  const out: Record<number, { enter?: PhaseTransitionOverride; exit?: PhaseTransitionOverride }> = {};

  const toEnginePhase = (p: PhaseTransitionOverride): PhaseTransitionOverride => ({
    kind: p.kind,
    ...(p.kind === 'wind' ? { windMode: p.windMode || 'starry' } : {}),
    ...(typeof p.delay === 'number' && p.delay > 0 ? { delay: p.delay } : {}),
    ...(typeof p.duration === 'number' && p.duration > 0 ? { duration: p.duration } : {}),
  });

  for (const id of fromHolds.keys()) {
    const resolved = resolveNodeTransition(book, fromIdx, id);
    if (!resolved.exit.override) continue;
    const numId = compiled.entityId(id);
    if (numId >= 0) {
      out[numId] = { ...(out[numId] ?? {}), exit: toEnginePhase(resolved.exit.override) };
    }
  }

  for (const id of toHolds.keys()) {
    const resolved = resolveNodeTransition(book, toIdx, id);
    if (!resolved.enter.override) continue;
    const numId = compiled.entityId(id);
    if (numId >= 0) {
      out[numId] = { ...(out[numId] ?? {}), enter: toEnginePhase(resolved.enter.override) };
    }
  }

  return Object.keys(out).length > 0 ? out : null;
}

const ALLOWED_PLACING_KEYS = new Set([
  'of',
  'is',
  'as',
  'at',
  'size',
  'depth',
  'alpha',
  'turn',
  'stretch',
  'faces',
  'on',
  'under',
  'paintFrom',
  'through',
  'effects',
  'children',
  'follows',
  'curve',
  'swing',
  'still',
  'spin',
  'stroke',
  'runs',
  'arrows',
  'body',
  'density',
  'brush',
  'dots',
  'flows',
  'solid',
  'palette',
]);

const ALLOWED_ENTITY_KEYS = new Set([
  'label',
  'density',
  'dots',
  'paint',
  'forms',
  'brush',
  'arc',
  'loose',
  'varies',
]);

/** Strip authoring-only metadata recursively from holds before passing to `bookOf()`. */
export function sanitizeHoldsForCompile(holds: Record<string, BookHold> | undefined): Record<string, BookHold> {
  if (!holds || typeof holds !== 'object') return {};
  const out: Record<string, BookHold> = {};
  for (const [id, hold] of Object.entries(holds)) {
    if (!hold || typeof hold !== 'object') continue;
    const raw = hold as Record<string, unknown>;
    if (raw.visible === false || (typeof raw.alpha === 'number' && raw.alpha <= 0)) {
      continue;
    }
    const nextHold: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(raw)) {
      if (k === 'children') continue;
      if (ALLOWED_PLACING_KEYS.has(k)) {
        nextHold[k] = v;
      }
    }
    const children = raw.children;
    if (children && typeof children === 'object' && !Array.isArray(children)) {
      nextHold.children = sanitizeHoldsForCompile(children as Record<string, BookHold>);
    }
    out[id] = nextHold as BookHold;
  }
  return out;
}

function normalizeShorthandEntity(raw: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(raw)) {
    if (ALLOWED_ENTITY_KEYS.has(k)) {
      out[k] = v;
    }
  }
  if (out.forms && typeof out.forms === 'object') {
    const entries = Object.values(out.forms as Record<string, unknown>);
    const hasDrawableForms =
      entries.length > 0 &&
      entries.every(
        (f) =>
          f &&
          typeof f === 'object' &&
          ('painting' in (f as Record<string, unknown>) ||
            'thread' in (f as Record<string, unknown>) ||
            'body' in (f as Record<string, unknown>)),
      );
    if (hasDrawableForms) {
      return out;
    }
    delete out.forms;
  }

  // Preserve painted Paperclip entities (`Entity(kind: "painting", painting: "...")`)
  // instead of falling back to a procedural galaxy shape!
  if (
    (typeof raw.painting === 'string' && raw.painting.trim().length > 0) ||
    (raw.painting && typeof raw.painting === 'object')
  ) {
    const restForm: Record<string, unknown> = {
      painting: raw.painting,
    };
    if (Array.isArray(raw.flows) && raw.flows.length > 0) restForm.flows = raw.flows;
    if (Array.isArray(raw.swing) && raw.swing.length > 0) restForm.swing = raw.swing;
    if (Array.isArray(raw.arrows) && raw.arrows.length > 0) restForm.arrows = raw.arrows;
    if (typeof raw.stroke === 'number' && Number.isFinite(raw.stroke)) restForm.stroke = raw.stroke;
    if (typeof raw.brush === 'number' && Number.isFinite(raw.brush)) restForm.brush = raw.brush;
    out.forms = { rest: restForm };
    return out;
  }

  // Lower Paperclip shorthand `Entity(kind: "ball" | "galaxy" | "ring", ...)` into a
  // canonical `particle-shapes` procedural `forms.rest.painting` descriptor.
  const rawKind = typeof raw.kind === 'string' ? raw.kind.toLowerCase() : 'galaxy';
  const shape =
    rawKind === 'ball' || rawKind === 'sphere'
      ? 'ball'
      : rawKind === 'ring' || rawKind === 'halo'
        ? 'ring'
        : 'galaxy';

  const hexes: string[] = [];
  const pushColor = (val: unknown) => {
    if (typeof val === 'string' && /^#[0-9a-fA-F]{3,8}$/.test(val.trim())) {
      hexes.push(val.trim());
    } else if (Array.isArray(val)) {
      for (const item of val) {
        if (typeof item === 'string' && /^#[0-9a-fA-F]{3,8}$/.test(item.trim())) {
          hexes.push(item.trim());
        }
      }
    }
  };
  pushColor(raw.color);
  pushColor(raw.ink);
  pushColor(raw.core);
  const solidObj = raw.solid && typeof raw.solid === 'object' ? (raw.solid as Record<string, unknown>) : null;
  if (solidObj) pushColor(solidObj.rim);
  if (hexes.length > 0 && !hexes.includes('#ffffff')) {
    hexes.push('#ffffff');
  }

  const painting: Record<string, unknown> = { shape };
  if (hexes.length > 0) painting.colours = hexes;
  if (shape === 'galaxy' && typeof raw.arms === 'number' && raw.arms > 0) {
    painting.arms = raw.arms;
  }

  const restForm: Record<string, unknown> = {
    painting,
    stroke: 0.72,
  };
  if (raw.spin && typeof raw.spin === 'object') {
    const spinObj = raw.spin as Record<string, unknown>;
    const duration =
      typeof spinObj.duration === 'number' && spinObj.duration > 0
        ? spinObj.duration
        : typeof spinObj.speed === 'number' && spinObj.speed > 0
          ? Math.max(4, Math.min(48, Number((1.6 / spinObj.speed).toFixed(2))))
          : 18;
    const spinOut: Record<string, unknown> = { duration };
    if (Array.isArray(spinObj.axis) && spinObj.axis.length === 3) {
      spinOut.axis = spinObj.axis;
    }
    restForm.spin = spinOut;
  }
  out.forms = { rest: restForm };
  return out;
}

/** Strip authoring-only metadata & normalize shorthand Paperclip entities before passing to `bookOf()`. */
export function sanitizeEntitiesForCompile(
  entities: BookDocument['entities'] | undefined,
): BookDocument['entities'] {
  if (!entities || typeof entities !== 'object') return {};
  const out: BookDocument['entities'] = {};
  for (const [id, ent] of Object.entries(entities)) {
    if (!ent || typeof ent !== 'object') continue;
    out[id] = normalizeShorthandEntity(ent as Record<string, unknown>);
  }
  return out;
}

/** Build the declarative Framer-style Transition inspector section for a selected entity. */
export function buildEntityTransitionSection(
  book: BookDocument,
  sceneIndex: number,
  entityId: string,
  canvasSummary?: string,
): InspectorSection {
  const resolved = resolveNodeTransition(book, sceneIndex, entityId, canvasSummary);
  const scenes = Array.isArray(book.scenes) ? book.scenes : [];
  const multiScene = scenes.length > 1;
  const clampedIdx = scenes.length > 0 ? Math.max(0, Math.min(sceneIndex, scenes.length - 1)) : 0;
  const activeStateName = scenes[clampedIdx]?.name || `Scene ${clampedIdx + 1}`;
  const own = resolved.activeOwnConfig;
  const mode = resolved.hasOwnOverride ? 'custom' : 'inherit';
  const ownEnter = isExplicitPhase(own?.enter) ? own!.enter! : null;
  const ownExit = isExplicitPhase(own?.exit) ? own!.exit! : null;
  const split = Boolean(own?.split) || (mode === 'custom' && !phasesMatch(ownEnter, ownExit));
  const primaryPhase = ownEnter ?? ownExit;
  const customDuration = Boolean(
    (typeof ownEnter?.duration === 'number' && ownEnter.duration > 0) ||
      (typeof ownExit?.duration === 'number' && ownExit.duration > 0),
  );
  const durationVal =
    (typeof ownEnter?.duration === 'number' && ownEnter.duration > 0
      ? ownEnter.duration
      : typeof ownExit?.duration === 'number' && ownExit.duration > 0
        ? ownExit.duration
        : 2.0);

  const parentEnterLabel = resolved.parentEnter.sourceNodeId
    ? `${resolved.parentEnter.sourceLabel}`
    : resolved.parentEnter.sourceLabel;
  const parentExitLabel = resolved.parentExit.sourceNodeId
    ? `${resolved.parentExit.sourceLabel}`
    : resolved.parentExit.sourceLabel;

  const schema: PropertySchema = {
    mode: {
      type: ControlType.Enum,
      title: 'Behavior',
      defaultValue: 'inherit',
      display: 'pills',
      options: [
        { value: 'inherit', label: 'Inherit' },
        { value: 'custom', label: 'Custom' },
      ],
    },
    ...(multiScene
      ? {
          scope: {
            type: ControlType.Enum,
            title: 'Apply to',
            defaultValue: 'all',
            display: 'pills',
            options: [
              { value: 'all', label: 'All States' },
              { value: 'state', label: `Only ${activeStateName}` },
            ],
            hidden: (v) => v.mode !== 'custom',
          } as const,
        }
      : {}),
    split: {
      type: ControlType.Boolean,
      title: 'Separate In / Out',
      defaultValue: false,
      hidden: (v) => v.mode !== 'custom',
    },
    both: {
      type: ControlType.Enum,
      title: 'Style',
      defaultValue: 'fade',
      display: 'select',
      options: ENTITY_PHASE_OPTIONS_BASE,
      hidden: (v) => v.mode !== 'custom' || Boolean(v.split),
    },
    delay: {
      type: ControlType.Number,
      title: 'Start delay',
      defaultValue: 0,
      min: 0,
      max: 3.0,
      step: 0.05,
      unit: 's',
      hidden: (v) => v.mode !== 'custom' || Boolean(v.split),
    },
    enter: {
      type: ControlType.Enum,
      title: 'Enter',
      defaultValue: 'fade',
      display: 'select',
      options: [
        { value: 'inherit', label: `Inherit (${parentEnterLabel})` },
        ...ENTITY_PHASE_OPTIONS_BASE,
      ],
      hidden: (v) => v.mode !== 'custom' || !v.split,
    },
    enterDelay: {
      type: ControlType.Number,
      title: 'Enter delay',
      defaultValue: 0,
      min: 0,
      max: 3.0,
      step: 0.05,
      unit: 's',
      hidden: (v) => v.mode !== 'custom' || !v.split || v.enter === 'inherit',
    },
    exit: {
      type: ControlType.Enum,
      title: 'Exit',
      defaultValue: 'inherit',
      display: 'select',
      options: [
        { value: 'inherit', label: `Inherit (${parentExitLabel})` },
        ...ENTITY_PHASE_OPTIONS_BASE,
      ],
      hidden: (v) => v.mode !== 'custom' || !v.split,
    },
    exitDelay: {
      type: ControlType.Number,
      title: 'Exit delay',
      defaultValue: 0,
      min: 0,
      max: 3.0,
      step: 0.05,
      unit: 's',
      hidden: (v) => v.mode !== 'custom' || !v.split || v.exit === 'inherit',
    },
    customDuration: {
      type: ControlType.Boolean,
      title: 'Custom duration',
      defaultValue: false,
      hidden: (v) =>
        v.mode !== 'custom' ||
        (Boolean(v.split) && v.enter === 'inherit' && v.exit === 'inherit'),
    },
    duration: {
      type: ControlType.Number,
      title: 'Duration',
      defaultValue: 2.0,
      min: 0.2,
      max: 10.0,
      step: 0.1,
      unit: 's',
      hidden: (v) =>
        v.mode !== 'custom' ||
        !v.customDuration ||
        (Boolean(v.split) && v.enter === 'inherit' && v.exit === 'inherit'),
    },
    ...(multiScene
      ? {
          previewIn: {
            type: ControlType.Action,
            title: 'Preview Enter',
            buttonLabel: '▶ Preview Enter',
            accent: true,
          } as const,
          previewOut: {
            type: ControlType.Action,
            title: 'Preview Exit',
            buttonLabel: '▶ Preview Exit',
          } as const,
        }
      : {}),
  };

  const values: PropertyValues = {
    mode,
    scope: resolved.activeScope,
    split,
    both: primaryPhase ? phaseToChoice(primaryPhase) : 'fade',
    delay: typeof primaryPhase?.delay === 'number' ? primaryPhase.delay : 0,
    enter: phaseToChoice(ownEnter),
    enterDelay: typeof ownEnter?.delay === 'number' ? ownEnter.delay : 0,
    exit: phaseToChoice(ownExit),
    exitDelay: typeof ownExit?.delay === 'number' ? ownExit.delay : 0,
    customDuration,
    duration: durationVal,
  };

  return {
    id: 'entity-transition',
    title: 'Transition',
    scope: 'entity',
    role: 'transition',
    targetId: entityId,
    summary: resolved.summary,
    controls: compileSchemaToControls(schema, values, { idPrefix: 'entity.transition.' }),
  };
}

/** Translate an `entity.transition.*` inspector control change into an undoable entity/hold patch. */
export function translateEntityTransitionChange(
  book: BookDocument,
  sceneIndex: number,
  entityId: string,
  controlId: string,
  value: InspectorControlValue,
): InspectorControlPatch | null {
  const prefix = 'entity.transition.';
  if (!controlId.startsWith(prefix)) return null;
  const field = controlId.slice(prefix.length);
  if (field === 'previewIn' || field === 'previewOut') return null;

  const resolved = resolveNodeTransition(book, sceneIndex, entityId);
  const labelPrefix = prettyNodeName(book, entityId);
  const entityKey = resolved.entityKey;

  const emitForScope = (
    scope: 'all' | 'state',
    nextCfg: NodeTransitionConfig | null,
    label: string,
  ): InspectorControlPatch => {
    if (scope === 'state') {
      return {
        kind: 'hold',
        entityId,
        label,
        hold: { transition: nextCfg },
      };
    }
    return {
      kind: 'entity',
      entityId: entityKey,
      label,
      entity: { transition: nextCfg },
    };
  };

  if (field === 'mode') {
    if (value === 'inherit') {
      if (resolved.hasOwnHold && resolved.hasOwnEntity) {
        return {
          kind: 'batch',
          label: `${labelPrefix}: Transition Inherit`,
          patches: [
            { kind: 'hold', entityId, label: `${labelPrefix}: Clear state transition`, hold: { transition: null } },
            { kind: 'entity', entityId: entityKey, label: `${labelPrefix}: Clear transition`, entity: { transition: null } },
          ],
        };
      }
      if (resolved.hasOwnHold) {
        return emitForScope('state', null, `${labelPrefix}: Transition Inherit`);
      }
      return emitForScope('all', null, `${labelPrefix}: Transition Inherit`);
    }
    if (value === 'custom') {
      if (resolved.hasOwnOverride) return null;
      const initial: NodeTransitionConfig = {
        enter: { kind: 'fade' },
        exit: { kind: 'fade' },
      };
      return emitForScope('all', initial, `${labelPrefix}: Transition Fade in Place`);
    }
    return null;
  }

  const currentScope = resolved.activeScope;
  const baseCfg: NodeTransitionConfig = resolved.activeOwnConfig
    ? {
        ...(resolved.activeOwnConfig.enter ? { enter: { ...resolved.activeOwnConfig.enter } } : {}),
        ...(resolved.activeOwnConfig.exit ? { exit: { ...resolved.activeOwnConfig.exit } } : {}),
        ...(resolved.activeOwnConfig.split ? { split: true } : {}),
      }
    : { enter: { kind: 'fade' }, exit: { kind: 'fade' } };

  if (field === 'scope') {
    if (value === 'state' && currentScope !== 'state') {
      return emitForScope('state', baseCfg, `${labelPrefix}: Transition (This State)`);
    }
    if (value === 'all' && currentScope === 'state') {
      return {
        kind: 'batch',
        label: `${labelPrefix}: Transition (All States)`,
        patches: [
          { kind: 'hold', entityId, label: `${labelPrefix}: Clear state override`, hold: { transition: null } },
          { kind: 'entity', entityId: entityKey, label: `${labelPrefix}: Transition (All States)`, entity: { transition: baseCfg } },
        ],
      };
    }
    return null;
  }

  if (field === 'split' && typeof value === 'boolean') {
    if (value) {
      baseCfg.split = true;
      return emitForScope(currentScope, baseCfg, `${labelPrefix}: Separate In / Out`);
    }
    const unified = baseCfg.enter ?? baseCfg.exit ?? { kind: 'fade' };
    const nextCfg: NodeTransitionConfig = {
      enter: { ...unified },
      exit: { ...unified },
    };
    return emitForScope(currentScope, nextCfg, `${labelPrefix}: Unified In & Out`);
  }

  if (field === 'both' && typeof value === 'string') {
    const nextPhase = choiceToPhase(value, baseCfg.enter ?? baseCfg.exit);
    if (!nextPhase) return null;
    const nextCfg: NodeTransitionConfig = {
      enter: { ...nextPhase },
      exit: { ...nextPhase },
    };
    return emitForScope(currentScope, nextCfg, `${labelPrefix}: Transition ${formatPhaseShort(nextPhase, true)}`);
  }

  if (field === 'enter' && typeof value === 'string') {
    const nextEnter = choiceToPhase(value, baseCfg.enter);
    const nextCfg: NodeTransitionConfig = {
      ...baseCfg,
      split: true,
    };
    if (nextEnter) nextCfg.enter = nextEnter;
    else delete nextCfg.enter;
    return emitForScope(
      currentScope,
      nextCfg,
      `${labelPrefix}: Enter ${nextEnter ? formatPhaseShort(nextEnter, true) : 'Inherit'}`,
    );
  }

  if (field === 'exit' && typeof value === 'string') {
    const nextExit = choiceToPhase(value, baseCfg.exit);
    const nextCfg: NodeTransitionConfig = {
      ...baseCfg,
      split: true,
    };
    if (nextExit) nextCfg.exit = nextExit;
    else delete nextCfg.exit;
    return emitForScope(
      currentScope,
      nextCfg,
      `${labelPrefix}: Exit ${nextExit ? formatPhaseShort(nextExit, true) : 'Inherit'}`,
    );
  }

  if (field === 'delay' && typeof value === 'number' && Number.isFinite(value)) {
    const delay = Math.round(Math.max(0, Math.min(3.0, value)) * 100) / 100;
    const p = baseCfg.enter ?? baseCfg.exit ?? { kind: 'fade' };
    const updated: PhaseTransitionOverride = { ...p };
    if (delay > 0) updated.delay = delay;
    else delete updated.delay;
    return emitForScope(
      currentScope,
      { enter: { ...updated }, exit: { ...updated } },
      `${labelPrefix}: Transition delay ${delay}s`,
    );
  }

  if (field === 'enterDelay' && typeof value === 'number' && Number.isFinite(value) && baseCfg.enter) {
    const delay = Math.round(Math.max(0, Math.min(3.0, value)) * 100) / 100;
    const updated: PhaseTransitionOverride = { ...baseCfg.enter };
    if (delay > 0) updated.delay = delay;
    else delete updated.delay;
    return emitForScope(
      currentScope,
      { ...baseCfg, split: true, enter: updated },
      `${labelPrefix}: Enter delay ${delay}s`,
    );
  }

  if (field === 'exitDelay' && typeof value === 'number' && Number.isFinite(value) && baseCfg.exit) {
    const delay = Math.round(Math.max(0, Math.min(3.0, value)) * 100) / 100;
    const updated: PhaseTransitionOverride = { ...baseCfg.exit };
    if (delay > 0) updated.delay = delay;
    else delete updated.delay;
    return emitForScope(
      currentScope,
      { ...baseCfg, split: true, exit: updated },
      `${labelPrefix}: Exit delay ${delay}s`,
    );
  }

  if (field === 'customDuration' && typeof value === 'boolean') {
    const applyDur = (p?: PhaseTransitionOverride): PhaseTransitionOverride | undefined => {
      if (!p) return undefined;
      const next = { ...p };
      if (value) next.duration = next.duration ?? 2.0;
      else delete next.duration;
      return next;
    };
    const nextCfg: NodeTransitionConfig = {
      ...(baseCfg.split ? { split: true } : {}),
      ...(baseCfg.enter ? { enter: applyDur(baseCfg.enter) } : {}),
      ...(baseCfg.exit ? { exit: applyDur(baseCfg.exit) } : {}),
    };
    return emitForScope(
      currentScope,
      nextCfg,
      `${labelPrefix}: Duration ${value ? 'Custom' : 'Inherit'}`,
    );
  }

  if (field === 'duration' && typeof value === 'number' && Number.isFinite(value)) {
    const dur = Math.round(Math.max(0.2, Math.min(10.0, value)) * 10) / 10;
    const applyDur = (p?: PhaseTransitionOverride): PhaseTransitionOverride | undefined =>
      p ? { ...p, duration: dur } : undefined;
    const nextCfg: NodeTransitionConfig = {
      ...(baseCfg.split ? { split: true } : {}),
      ...(baseCfg.enter ? { enter: applyDur(baseCfg.enter) } : {}),
      ...(baseCfg.exit ? { exit: applyDur(baseCfg.exit) } : {}),
    };
    return emitForScope(currentScope, nextCfg, `${labelPrefix}: Transition ${dur}s`);
  }

  return null;
}
