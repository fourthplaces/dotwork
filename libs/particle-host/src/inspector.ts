// Particle-shapes implementation of the engine-agnostic InspectorAdapter contract.
// All knowledge of @dotwork/particle-shapes (STYLES, said.js holds, dots, brush,
// arrows, flows, spin, thread) lives strictly here — dotwork-ui and designers/dotwork-web/app never
// hardcode particle controls.

import { STYLES, styleOf } from '@dotwork/particle-shapes';
import type {
  BookBackplate,
  BookDocument,
  BookHold,
  InspectorAdapter,
  InspectorControlPatch,
  InspectorControlSpec,
  InspectorControlValue,
  InspectorInspectContext,
  InspectorSection,
  RenderStyle,
} from './protocol.ts';
import { DEFAULT_PALETTE, makeShadedPalette } from './palette.ts';
import { resolveRenderStyle } from './style.ts';
import {
  buildEntityTransitionSection,
  translateEntityTransitionChange,
} from './transitions.ts';

const LOOK_LABELS: Record<string, string> = {
  brushed: 'Brushed',
  'flat brush': 'Flat Brush',
  painted: 'Painted',
  'fine gouache': 'Fine Gouache',
  'fluid dust': 'Fluid Dust',
  luminous: 'Luminous',
  neon: 'Neon',
  glow: 'Glow',
  'long exposure': 'Long Exposure',
  stardust: 'Stardust',
  bokeh: 'Bokeh',
  bubbles: 'Bubbles',
  pointillist: 'Pointillist',
  watercolour: 'Watercolour',
  ink: 'Ink',
  'sumi-e': 'Sumi-e',
  impasto: 'Impasto',
  'oil on linen': 'Oil on Linen',
  'oil painting': 'Oil Painting',
  'oil framed': 'Oil Framed',
  'gallery oil': 'Gallery Oil',
  'natural layered': 'Natural Layered',
  'gouache studio': 'Gouache Studio',
  'matted blend': 'Matted Blend',
  chalk: 'Chalk',
  blueprint: 'Blueprint',
  ember: 'Ember',
  moonlight: 'Moonlight',
  phosphor: 'Phosphor',
  mosaic: 'Mosaic',
  prism: 'Prism',
  deep: 'Deep',
};

const MARK_OPTIONS = [
  { value: 'brush', label: 'Brush' },
  { value: 'stroke', label: 'Stroke' },
  { value: 'grain', label: 'Grain' },
  { value: 'soft', label: 'Soft' },
  { value: 'chalk', label: 'Chalk' },
  { value: 'star', label: 'Star' },
  { value: 'ring', label: 'Ring' },
  { value: 'tile', label: 'Tile' },
];

const BLEND_OPTIONS = [
  { value: 'paint', label: 'Paint' },
  { value: 'light', label: 'Light' },
  { value: 'ink', label: 'Ink' },
];

const GROUND_SWATCHES = [
  '#0b0c0f',
  '#08090d',
  '#14161f',
  '#1b2925',
  '#123a7a',
  '#ece5d6',
  '#f7f4ec',
];

const ENTITY_SWATCHES = DEFAULT_PALETTE.map((c) => c.hex);

export {
  DEFAULT_PARTICLE_TRANSITION,
  PARTICLE_TRANSITION_REGISTRY,
  RIVER_OPTIONS,
  WIND_MODE_OPTIONS,
  applyParticleTransitionControlValue,
  buildEntityTransitionSection,
  buildParticleTransitionManner,
  buildParticleTransitionSection,
  cloneParticleTransition,
  compileBookEntityTransitions,
  createParticleTransitionConfig,
  getParticleTransitionStroke,
  resolveNodeTransition,
  sanitizeEntitiesForCompile,
  sanitizeHoldsForCompile,
  translateEntityTransitionChange,
  type ParticleTransitionConfig,
  type ParticleTransitionKind,
  type ParticleWindMode,
  type ResolvedNodeTransition,
  type ResolvedPhaseTransition,
} from './transitions.ts';

function cloneJson<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function clamp(v: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, v));
}

function round(v: number, digits = 2): number {
  const f = Math.pow(10, digits);
  return Math.round(v * f) / f;
}

function rgbToHex(rgb: unknown): string {
  if (!Array.isArray(rgb) || rgb.length < 3) return '#0b0c0f';
  const ch = (n: unknown) =>
    clamp(Math.round(Number(n) || 0), 0, 255)
      .toString(16)
      .padStart(2, '0');
  return `#${ch(rgb[0])}${ch(rgb[1])}${ch(rgb[2])}`;
}

function hexToRgb(hex: string): [number, number, number] {
  const clean = String(hex || '#0b0c0f').replace('#', '');
  const full = clean.length === 3 ? clean.split('').map((c) => c + c).join('') : clean.padStart(6, '0');
  const n = parseInt(full, 16);
  if (!Number.isFinite(n)) return [11, 12, 15];
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function isValidHex6(v: string): boolean {
  return /^#[0-9a-fA-F]{6}$/.test(v);
}

function prettyName(id: string): string {
  return String(id || '')
    .replace(/^sk_/, '')
    .replace(/_/g, ' ')
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

function capitalize(word: string): string {
  return word ? word[0].toUpperCase() + word.slice(1) : word;
}

type ParentWorldFrame = { x: number; y: number; size: number };

function findHoldWithParent(
  holds: Record<string, BookHold> | undefined,
  targetId: string,
  parentWorld: ParentWorldFrame = { x: 0, y: 0, size: 1 },
): { hold: BookHold; parentWorld: ParentWorldFrame } | null {
  if (!holds) return null;
  if (Object.prototype.hasOwnProperty.call(holds, targetId) && holds[targetId]) {
    return { hold: holds[targetId]!, parentWorld };
  }
  for (const h of Object.values(holds)) {
    if (h?.children && typeof h.children === 'object' && !Array.isArray(h.children)) {
      const localAt = Array.isArray(h.at) && h.at.length >= 2
        ? [Number(h.at[0]) || 0, Number(h.at[1]) || 0]
        : [0, 0];
      const localSize = typeof h.size === 'number' && Number.isFinite(h.size) ? h.size : 1;
      const nextWorld: ParentWorldFrame = {
        x: parentWorld.x + localAt[0] * parentWorld.size,
        y: parentWorld.y + localAt[1] * parentWorld.size,
        size: parentWorld.size * localSize,
      };
      const found = findHoldWithParent(h.children, targetId, nextWorld);
      if (found) return found;
    }
  }
  return null;
}

type ResolvedTarget = {
  entityId: string;
  entityKey: string;
  hold: BookHold;
  parentWorld: ParentWorldFrame;
  mergedHold: Record<string, unknown>;
  entity: Record<string, unknown>;
  formName: string;
  form: Record<string, unknown>;
};

function resolveTarget(
  book: BookDocument,
  sceneIndex: number,
  targetId: string,
): ResolvedTarget | null {
  const scenes = Array.isArray(book.scenes) ? book.scenes : [];
  if (scenes.length === 0) return null;
  const idx = clamp(sceneIndex, 0, scenes.length - 1);
  const scene = scenes[idx];
  const located = findHoldWithParent(scene?.holds, targetId);
  if (!located) return null;
  const { hold, parentWorld } = located;

  const castMap = (book.cast ?? {}) as Record<string, Record<string, unknown>>;
  const castEntry = castMap[targetId] ?? {};
  const mergedHold: Record<string, unknown> = { ...castEntry, ...hold };
  const entityKey =
    typeof mergedHold.of === 'string' && mergedHold.of.length > 0 ? mergedHold.of : targetId;
  const entity = (book.entities?.[entityKey] ?? {}) as Record<string, unknown>;
  const forms = (entity.forms ?? {}) as Record<string, Record<string, unknown>>;
  const formNames = Object.keys(forms);
  const formName =
    typeof mergedHold.as === 'string' && forms[mergedHold.as]
      ? mergedHold.as
      : forms.main
        ? 'main'
        : formNames[0] ?? 'main';
  const form = forms[formName] ?? {};

  return { entityId: targetId, entityKey, hold, parentWorld, mergedHold, entity, formName, form };
}

function primaryHexOfTarget(book: BookDocument, target: ResolvedTarget): string {
  const pick = (arr: unknown): string | null => {
    if (!Array.isArray(arr) || arr.length === 0) return null;
    const raw = String(arr[Math.floor(arr.length * 0.65)] ?? '');
    return isValidHex6(raw) ? raw : null;
  };
  const thread = target.form.thread as { palette?: unknown } | undefined;
  const direct =
    pick(target.mergedHold.palette) ??
    pick(target.entity.palette) ??
    pick(target.form.palette) ??
    pick(thread?.palette);
  if (direct) return direct;

  const pObj = target.form.painting as { colours?: unknown; palette?: unknown } | string | undefined;
  if (typeof pObj === 'string') {
    const paintings = (book as { paintings?: Record<string, { palette?: unknown }> }).paintings;
    const fromPainting = pick(paintings?.[pObj]?.palette);
    if (fromPainting) return fromPainting;
  } else if (pObj && typeof pObj === 'object') {
    const fromObj = pick(pObj.colours) ?? pick(pObj.palette);
    if (fromObj) return fromObj;
  }
  return '#e8c47a';
}

function listOf<T>(v: T | T[] | undefined | null): T[] {
  if (v === undefined || v === null) return [];
  return Array.isArray(v) ? v : [v];
}

export function inspectSceneSections(
  style: RenderStyle,
  lockedControls?: ReadonlySet<string>,
  bookLook?: unknown,
): InspectorSection[] {
  const locked = lockedControls ?? new Set<string>();
  let resolved: Record<string, unknown>;
  try {
    resolved = styleOf(resolveRenderStyle(style, bookLook)) as Record<string, unknown>;
  } catch {
    resolved = styleOf(STYLES.brushed ?? {}) as Record<string, unknown>;
  }

  const lookNames = Object.keys(STYLES);
  const lookOptions = lookNames.map((key) => ({
    value: key,
    label: LOOK_LABELS[key] ?? capitalize(key),
  }));
  const currentLook = lookNames.includes(style.look) ? style.look : 'brushed';
  const currentMark = String(resolved.mark ?? 'brush');
  const currentBlend = String(resolved.blend ?? 'paint');

  const brushControls: InspectorControlSpec[] = [
    {
      kind: 'slider',
      id: 'style.wideBy',
      label: 'Dot size',
      value: round(Number(resolved.wideBy ?? 1), 2),
      min: 0.2,
      max: 4.0,
      step: 0.05,
      unit: '×',
      sweetRange: [0.65, 1.8],
      lockable: true,
      locked: locked.has('style.wideBy'),
      livePreview: true,
    },
    {
      kind: 'slider',
      id: 'style.fat',
      label: 'Stroke width',
      value: round(Number(resolved.fat ?? 1), 2),
      min: 0.4,
      max: 5.0,
      step: 0.1,
      unit: '×',
      sweetRange: [0.8, 2.4],
      lockable: true,
      locked: locked.has('style.fat'),
      livePreview: true,
    },
  ];

  if (currentMark === 'brush') {
    brushControls.push(
      {
        kind: 'slider',
        id: 'style.bristles',
        label: 'Bristles',
        value: Math.round(Number(resolved.bristles ?? 6)),
        min: 1,
        max: 14,
        step: 1,
        sweetRange: [3, 10],
        lockable: true,
        locked: locked.has('style.bristles'),
        livePreview: true,
      },
      {
        kind: 'slider',
        id: 'style.dry',
        label: 'Dryness',
        value: round(Number(resolved.dry ?? 0.5), 2),
        min: 0,
        max: 1,
        step: 0.05,
        sweetRange: [0.15, 0.75],
        lockable: true,
        locked: locked.has('style.dry'),
        livePreview: true,
      },
      {
        kind: 'slider',
        id: 'style.grain',
        label: 'Texture',
        value: round(Number(resolved.grain ?? 1), 2),
        min: 0,
        max: 1,
        step: 0.05,
        sweetRange: [0.3, 0.95],
        lockable: true,
        locked: locked.has('style.grain'),
        livePreview: true,
      },
    );
  }

  brushControls.push(
    {
      kind: 'slider',
      id: 'style.vary',
      label: 'Size variation',
      value: round(Number(resolved.vary ?? 0), 2),
      min: 0,
      max: 1.5,
      step: 0.05,
      sweetRange: [0, 0.7],
      lockable: true,
      locked: locked.has('style.vary'),
      livePreview: true,
    },
    {
      kind: 'slider',
      id: 'style.longest',
      label: 'Max stroke',
      value: round(Number(resolved.longest ?? 0), 1),
      min: 0,
      max: 16,
      step: 0.5,
      sweetRange: [0, 8],
      lockable: true,
      locked: locked.has('style.longest'),
      livePreview: true,
    },
    {
      kind: 'slider',
      id: 'style.bend',
      label: 'Stroke bend',
      value: round(Number(resolved.bend ?? 0), 2),
      min: 0,
      max: 0.65,
      step: 0.02,
      sweetRange: [0, 0.35],
      lockable: true,
      locked: locked.has('style.bend'),
      livePreview: true,
    },
  );

  return [
    {
      id: 'scene-look',
      title: 'Look',
      scope: 'scene',
      role: 'dials',
      controls: [
        {
          kind: 'select',
          id: 'style.look',
          label: 'Style',
          value: currentLook,
          options: lookOptions,
          lockable: true,
          locked: locked.has('style.look'),
        },
        {
          kind: 'select',
          id: 'style.mark',
          label: 'Mark',
          value: currentMark,
          options: MARK_OPTIONS,
          lockable: true,
          locked: locked.has('style.mark'),
        },
        {
          kind: 'select',
          id: 'style.blend',
          label: 'Blend',
          value: currentBlend,
          options: BLEND_OPTIONS,
          lockable: true,
          locked: locked.has('style.blend'),
        },
        {
          kind: 'color',
          id: 'style.ground',
          label: 'Background',
          value: rgbToHex(resolved.ground),
          swatches: GROUND_SWATCHES,
          lockable: true,
          locked: locked.has('style.ground'),
        },
      ],
    },
    {
      id: 'scene-oil-paint',
      title: 'Oil Paint & Impasto',
      scope: 'scene',
      role: 'dials',
      controls: [
        {
          kind: 'slider',
          id: 'style.painterly',
          label: 'Matted paint',
          value: round(Number(resolved.painterly ?? 0), 2),
          min: 0,
          max: 1.0,
          step: 0.02,
          sweetRange: [0.15, 0.85],
          lockable: true,
          locked: locked.has('style.painterly'),
          livePreview: true,
        },
        {
          kind: 'slider',
          id: 'style.brushScale',
          label: 'Brush scale',
          value: round(Number(resolved.brushScale ?? 1), 2),
          min: 0.5,
          max: 2.0,
          step: 0.05,
          unit: '×',
          sweetRange: [0.75, 1.45],
          lockable: true,
          locked: locked.has('style.brushScale'),
          livePreview: true,
        },
        {
          kind: 'slider',
          id: 'style.relief',
          label: 'Impasto relief',
          value: round(Number(resolved.relief ?? 0), 2),
          min: 0,
          max: 1.2,
          step: 0.05,
          sweetRange: [0.1, 0.75],
          lockable: true,
          locked: locked.has('style.relief'),
          livePreview: true,
        },
        {
          kind: 'slider',
          id: 'style.paper',
          label: 'Paper grain',
          value: round(Number(resolved.paper ?? 0), 2),
          min: 0,
          max: 0.8,
          step: 0.02,
          sweetRange: [0.05, 0.45],
          lockable: true,
          locked: locked.has('style.paper'),
          livePreview: true,
        },
        {
          kind: 'toggle',
          id: 'style.framed',
          label: 'Deckled frame',
          value: Number(resolved.framed ?? 0) > 0.5,
          lockable: true,
          locked: locked.has('style.framed'),
        },
        ...(Number(resolved.painterly ?? 0) > 0.001
          ? ([
              {
                kind: 'toggle',
                id: 'style.accumulate',
                label: 'Progressive layers',
                value: Number(resolved.accumulate ?? 0) > 0.5,
                lockable: true,
                locked: locked.has('style.accumulate'),
              },
              {
                kind: 'slider',
                id: 'style.depthBrush',
                label: 'Depth brush',
                value: round(Number(resolved.depthBrush ?? 0), 2),
                min: 0,
                max: 1,
                step: 0.05,
                sweetRange: [0.1, 0.75],
                lockable: true,
                locked: locked.has('style.depthBrush'),
                livePreview: true,
              },
              {
                kind: 'slider',
                id: 'style.flowOrient',
                label: 'Flow align',
                value: round(Number(resolved.flowOrient ?? 0), 2),
                min: 0,
                max: 1,
                step: 0.05,
                sweetRange: [0.1, 0.8],
                lockable: true,
                locked: locked.has('style.flowOrient'),
                livePreview: true,
              },
              {
                kind: 'slider',
                id: 'style.pigmentMix',
                label: 'Pigment mix',
                value: round(Number(resolved.pigmentMix ?? 0), 2),
                min: 0,
                max: 1,
                step: 0.05,
                sweetRange: [0.1, 0.75],
                lockable: true,
                locked: locked.has('style.pigmentMix'),
                livePreview: true,
              },
              {
                kind: 'slider',
                id: 'style.lightX',
                label: 'Light X',
                value: round(Number(resolved.lightX ?? 1.2), 2),
                min: -1.5,
                max: 2.5,
                step: 0.05,
                sweetRange: [0.3, 1.8],
                lockable: true,
                locked: locked.has('style.lightX'),
                livePreview: true,
              },
              {
                kind: 'slider',
                id: 'style.lightY',
                label: 'Light Y',
                value: round(Number(resolved.lightY ?? 1.2), 2),
                min: -1.5,
                max: 2.5,
                step: 0.05,
                sweetRange: [0.3, 1.8],
                lockable: true,
                locked: locked.has('style.lightY'),
                livePreview: true,
              },
              {
                kind: 'slider',
                id: 'style.lightHeight',
                label: 'Light height',
                value: round(Number(resolved.lightHeight ?? 0.5), 2),
                min: 0.15,
                max: 1.5,
                step: 0.05,
                sweetRange: [0.3, 1.0],
                lockable: true,
                locked: locked.has('style.lightHeight'),
                livePreview: true,
              },
              {
                kind: 'slider',
                id: 'style.outlines',
                label: 'Ink outlines',
                value: round(Number(resolved.outlines ?? 0), 2),
                min: 0,
                max: 1,
                step: 0.05,
                sweetRange: [0, 0.5],
                lockable: true,
                locked: locked.has('style.outlines'),
                livePreview: true,
              },
            ] satisfies InspectorControlSpec[])
          : []),
      ],
    },
    {
      id: 'scene-brush',
      title: 'Brush',
      scope: 'scene',
      role: 'dials',
      controls: brushControls,
    },
    {
      id: 'scene-atmosphere',
      title: 'Light & Trail',
      scope: 'scene',
      role: 'dials',
      controls: [
        {
          kind: 'slider',
          id: 'style.glow',
          label: 'Glow',
          value: round(Number(resolved.glow ?? 0), 2),
          min: 0,
          max: 2.2,
          step: 0.05,
          sweetRange: [0, 1.1],
          lockable: true,
          locked: locked.has('style.glow'),
          livePreview: true,
        },
        {
          kind: 'slider',
          id: 'style.vivid',
          label: 'Vivid',
          value: round(Number(resolved.vivid ?? 1), 2),
          min: 0,
          max: 2.2,
          step: 0.05,
          sweetRange: [0.75, 1.45],
          lockable: true,
          locked: locked.has('style.vivid'),
          livePreview: true,
        },
        {
          kind: 'slider',
          id: 'style.trail',
          label: 'Trail',
          value: round(Number(resolved.trail ?? 0), 2),
          min: 0,
          max: 0.94,
          step: 0.02,
          sweetRange: [0, 0.55],
          lockable: true,
          locked: locked.has('style.trail'),
          livePreview: true,
        },
        {
          kind: 'slider',
          id: 'style.strength',
          label: 'Strength',
          value: round(Number(resolved.strength ?? 1), 2),
          min: 0.1,
          max: 2.0,
          step: 0.05,
          sweetRange: [0.7, 1.4],
          lockable: true,
          locked: locked.has('style.strength'),
          livePreview: true,
        },
        {
          kind: 'slider',
          id: 'style.twinkle',
          label: 'Twinkle',
          value: round(Number(resolved.twinkle ?? 0), 2),
          min: 0,
          max: 1.0,
          step: 0.05,
          sweetRange: [0, 0.45],
          lockable: true,
          locked: locked.has('style.twinkle'),
          livePreview: true,
        },
      ],
    },
  ];
}

function entitySizeSlider(size: number): InspectorControlSpec {
  return {
    kind: 'slider',
    id: 'entity.size',
    label: 'Size',
    value: round(clamp(size, 0.05, 2.2), 2),
    min: 0.05,
    max: 2.2,
    step: 0.02,
  };
}

/** The single visible Book backplate with this id, or null when absent, hidden, or ambiguous. */
function findUniqueVisibleBackplate(book: BookDocument, id: string): BookBackplate | null {
  const matches = (Array.isArray(book.backplates) ? book.backplates : []).filter((bp) => bp?.id === id);
  if (matches.length !== 1 || matches[0].visible === false) return null;
  return matches[0];
}

// Backplates are Book-level planes (not scene holds), so their size is shared by every scene.
// Move/depth are intentionally omitted: only size is editable through this inspector.
function inspectBackplateSections(backplate: BookBackplate): InspectorSection[] {
  const size = typeof backplate.size === 'number' && Number.isFinite(backplate.size) ? backplate.size : 1.0;
  return [
    {
      id: 'entity-placement',
      title: 'Placement · All scenes',
      summary: 'Applies to all scenes in this book',
      scope: 'entity',
      role: 'dials',
      targetId: backplate.id,
      controls: [entitySizeSlider(size)],
    },
  ];
}

function inspectEntitySections(
  book: BookDocument,
  sceneIndex: number,
  target: ResolvedTarget,
  context?: InspectorInspectContext,
): InspectorSection[] {
  const sections: InspectorSection[] = [];
  const tid = target.entityId;

  // Dynamic: Multi-form / Pose / Angle picker (e.g. `boat` 16 angles v000..v338, `her` 5 poses)
  const formsMap = (target.entity.forms ?? {}) as Record<string, unknown>;
  const formNames = Object.keys(formsMap);
  if (formNames.length > 1) {
    sections.push({
      id: 'entity-form',
      title: 'Form / Pose',
      scope: 'entity',
      role: 'dials',
      targetId: tid,
      controls: [
        {
          kind: 'select',
          id: 'entity.form',
          label: 'Form',
          placement: 'primary',
          value: target.formName,
          options: formNames.map((name) => ({
            value: name,
            label: prettyName(name),
          })),
        },
      ],
    });
  }

  const rawDots =
    typeof target.mergedHold.dots === 'number'
      ? target.mergedHold.dots
      : typeof target.entity.dots === 'number'
        ? target.entity.dots
        : 2400;
  const dots = Math.max(100, Math.round(rawDots));
  const dotsMax = Math.max(20000, Math.ceil((dots * 2.5) / 1000) * 1000);

  const rawBrush =
    typeof target.mergedHold.brush === 'number'
      ? target.mergedHold.brush
      : typeof target.form.brush === 'number'
        ? target.form.brush
        : typeof target.entity.brush === 'number'
          ? target.entity.brush
          : 0.2;

  sections.push({
    id: 'entity-particles',
    title: 'Particles',
    scope: 'entity',
    role: 'dials',
    targetId: tid,
    controls: [
      {
        kind: 'slider',
        id: 'entity.dots',
        label: 'Dot count',
        value: dots,
        min: 100,
        max: dotsMax,
        step: 100,
      },
      {
        kind: 'slider',
        id: 'entity.brush',
        label: 'Brush smear',
        value: round(clamp(rawBrush, 0, 1), 2),
        min: 0,
        max: 0.9,
        step: 0.02,
      },
      {
        kind: 'color',
        id: 'entity.color',
        label: 'Color',
        value: primaryHexOfTarget(book, target),
        swatches: ENTITY_SWATCHES,
      },
    ],
  });

  // Dynamic: Current / Arrows (waterfalls, rivers, swirls)
  const rawArrows = target.mergedHold.arrows ?? target.form.arrows;
  const arrows = listOf(rawArrows as Record<string, unknown> | Record<string, unknown>[]);
  if (arrows.length > 0) {
    const speeds = arrows.map((a) => (typeof a?.speed === 'number' ? a.speed : 0.15));
    const avgSpeed = speeds.reduce((acc, s) => acc + s, 0) / speeds.length;
    const varies = arrows.map((a) => (typeof a?.vary === 'number' ? a.vary : 0));
    const avgVary = varies.reduce((acc, v) => acc + v, 0) / varies.length;

    const maxSpeed = Math.max(0.5, round(avgSpeed * 4, 2));
    const arrowControls: InspectorControlSpec[] = [
      {
        kind: 'slider',
        id: 'entity.arrows.speed',
        label: 'Current speed',
        value: round(clamp(avgSpeed, 0.01, maxSpeed), 2),
        min: 0.01,
        max: maxSpeed,
        step: 0.01,
      },
      {
        kind: 'slider',
        id: 'entity.arrows.vary',
        label: 'Variation',
        value: round(clamp(avgVary, 0, 1), 2),
        min: 0,
        max: 1,
        step: 0.05,
      },
    ];

    const firstSwirl = arrows.find((a) => a?.swirl && typeof a.swirl === 'object')?.swirl as
      | { turns?: number; inward?: boolean }
      | undefined;
    if (firstSwirl) {
      arrowControls.push(
        {
          kind: 'slider',
          id: 'entity.arrows.swirlTurns',
          label: 'Swirl turns',
          value: round(clamp(Number(firstSwirl.turns ?? 1.75), 0.25, 4), 2),
          min: 0.25,
          max: 4,
          step: 0.1,
        },
        {
          kind: 'toggle',
          id: 'entity.arrows.swirlInward',
          label: 'Pull inward',
          value: firstSwirl.inward !== false,
        },
      );
    }

    sections.push({
      id: 'entity-arrows',
      title: 'Current',
      scope: 'entity',
      role: 'dials',
      targetId: tid,
      controls: arrowControls,
    });
  }

  // Dynamic: Flows (curl, wave, orbit, pulse, twist, wander, torus, swell)
  const rawFlows = target.mergedHold.flows ?? target.form.flows;
  const flows = listOf(rawFlows as Record<string, unknown> | Record<string, unknown>[]);
  if (flows.length > 0) {
    const flowControls: InspectorControlSpec[] = [];
    flows.slice(0, 3).forEach((fl, i) => {
      const kind = typeof fl?.kind === 'string' ? capitalize(fl.kind) : `Flow ${i + 1}`;
      const dur = typeof fl?.duration === 'number' && fl.duration > 0 ? fl.duration : 10;
      const speedVal = round(clamp(10 / dur, 0.2, 5.0), 2);
      flowControls.push({
        kind: 'slider',
        id: `entity.flow.${i}.speed`,
        label: `${kind} speed`,
        value: speedVal,
        min: 0.2,
        max: 5.0,
        step: 0.1,
        unit: '×',
      });
      if (typeof fl?.far === 'number') {
        const maxFar = Math.max(0.15, round(fl.far * 3, 3));
        flowControls.push({
          kind: 'slider',
          id: `entity.flow.${i}.far`,
          label: `${kind} amount`,
          value: round(clamp(fl.far, 0.001, maxFar), 3),
          min: 0.001,
          max: maxFar,
          step: 0.002,
        });
      }
      if (typeof fl?.grain === 'number') {
        flowControls.push({
          kind: 'slider',
          id: `entity.flow.${i}.grain`,
          label: `${kind} grain`,
          value: round(clamp(fl.grain, 0.2, 5.0), 1),
          min: 0.2,
          max: 5.0,
          step: 0.1,
        });
      }
    });
    if (flowControls.length > 0) {
      sections.push({
        id: 'entity-flows',
        title: 'Flow',
        scope: 'entity',
        role: 'dials',
        targetId: tid,
        controls: flowControls,
      });
    }
  }

  // Dynamic: Swing / Wingbeat (for 3D articulated limbs, wings, branches)
  const rawSwing = target.mergedHold.swing ?? target.form.swing;
  const swings = listOf(rawSwing as Record<string, unknown> | Record<string, unknown>[]);
  if (swings.length > 0) {
    const primary = swings[0];
    const dur = typeof primary?.duration === 'number' && primary.duration > 0 ? primary.duration : 2.5;
    const ang = typeof primary?.angle === 'number' ? Math.abs(primary.angle) : 0.45;
    sections.push({
      id: 'entity-swing',
      title: 'Swing / Wings',
      scope: 'entity',
      role: 'dials',
      targetId: tid,
      controls: [
        {
          kind: 'slider',
          id: 'entity.swing.speed',
          label: 'Beat speed',
          value: round(clamp(2 / dur, 0.2, 3.0), 2),
          min: 0.2,
          max: 3.0,
          step: 0.05,
          unit: '×',
        },
        {
          kind: 'slider',
          id: 'entity.swing.angle',
          label: 'Sweep angle',
          value: round(clamp(ang, 0.05, 1.35), 2),
          min: 0.05,
          max: 1.35,
          step: 0.05,
        },
      ],
    });
  }

  // Dynamic: Spin
  const rawSpin = (target.mergedHold.spin ?? target.form.spin) as
    | { duration?: number; reverse?: boolean }
    | undefined;
  if (rawSpin && typeof rawSpin === 'object') {
    const dur = typeof rawSpin.duration === 'number' && rawSpin.duration > 0 ? rawSpin.duration : 20;
    sections.push({
      id: 'entity-spin',
      title: 'Spin',
      scope: 'entity',
      role: 'dials',
      targetId: tid,
      controls: [
        {
          kind: 'slider',
          id: 'entity.spin.speed',
          label: 'Spin speed',
          value: round(clamp(10 / dur, 0.1, 4.0), 2),
          min: 0.1,
          max: 4.0,
          step: 0.05,
          unit: '×',
        },
        {
          kind: 'toggle',
          id: 'entity.spin.reverse',
          label: 'Reverse',
          value: Boolean(rawSpin.reverse),
        },
      ],
    });
  }

  // Dynamic: Runs (radial/scroll ripples)
  const rawRuns = (target.mergedHold.runs ?? target.form.runs) as
    | { speed?: number }
    | undefined;
  if (rawRuns && typeof rawRuns === 'object' && typeof rawRuns.speed === 'number') {
    sections.push({
      id: 'entity-runs',
      title: 'Ripple',
      scope: 'entity',
      role: 'dials',
      targetId: tid,
      controls: [
        {
          kind: 'slider',
          id: 'entity.runs.speed',
          label: 'Ripple speed',
          value: round(clamp(rawRuns.speed, 0.002, 0.15), 3),
          min: 0.002,
          max: 0.15,
          step: 0.002,
        },
      ],
    });
  }

  // Dynamic: Live Thread & Curve
  const thread = target.form.thread as
    | { speed?: number; width?: number; shimmer?: number }
    | undefined;
  if (thread && typeof thread === 'object') {
    const curve = (target.mergedHold.curve ?? {}) as {
      kind?: string;
      loops?: number;
      loopSize?: number;
    };
    sections.push({
      id: 'entity-thread',
      title: 'Thread & Curve',
      scope: 'entity',
      role: 'dials',
      targetId: tid,
      controls: [
        {
          kind: 'slider',
          id: 'entity.thread.speed',
          label: 'Travel speed',
          value: round(clamp(Number(thread.speed ?? 0.02), 0, 0.12), 3),
          min: 0,
          max: 0.12,
          step: 0.002,
        },
        {
          kind: 'slider',
          id: 'entity.thread.width',
          label: 'Ribbon width',
          value: round(clamp(Number(thread.width ?? 0.002), 0.0005, 0.012), 4),
          min: 0.0005,
          max: 0.012,
          step: 0.0005,
        },
        {
          kind: 'slider',
          id: 'entity.thread.shimmer',
          label: 'Shimmer',
          value: round(clamp(Number(thread.shimmer ?? 0.7), 0, 1), 2),
          min: 0,
          max: 1,
          step: 0.05,
        },
        {
          kind: 'select',
          id: 'entity.curve.kind',
          label: 'Curve mode',
          value: curve.kind === 'steer' ? 'steer' : 'cubic',
          options: [
            { value: 'cubic', label: 'Cubic' },
            { value: 'steer', label: 'Steer' },
          ],
        },
        {
          kind: 'slider',
          id: 'entity.curve.loops',
          label: 'Loops',
          value: round(clamp(Number(curve.loops ?? 0), 0, 1.5), 2),
          min: 0,
          max: 1.5,
          step: 0.05,
        },
        {
          kind: 'slider',
          id: 'entity.curve.loopSize',
          label: 'Loop size',
          value: round(clamp(Number(curve.loopSize ?? 0.08), 0.02, 0.4), 2),
          min: 0.02,
          max: 0.4,
          step: 0.01,
        },
      ],
    });
  }

  // Placement (universal for every hold; nested children convert parent-local <-> world so
  // canvas dragging and sliders operate uniformly in world coordinates).
  const localAt = Array.isArray(target.hold.at) && target.hold.at.length >= 2
    ? [Number(target.hold.at[0]) || 0, Number(target.hold.at[1]) || 0]
    : [0, 0];
  const localSize = typeof target.hold.size === 'number' && Number.isFinite(target.hold.size)
    ? target.hold.size
    : 1.0;
  const pw = target.parentWorld;
  const at = [pw.x + localAt[0] * pw.size, pw.y + localAt[1] * pw.size];
  const size = localSize * pw.size;
  const depth = typeof target.hold.depth === 'number' && Number.isFinite(target.hold.depth)
    ? target.hold.depth
    : 0;

  const placementControls: InspectorControlSpec[] = [
      entitySizeSlider(size),
      {
        kind: 'slider',
        id: 'entity.depth',
        label: 'Depth',
        value: round(clamp(depth, -1, 1), 2),
        min: -1,
        max: 1,
        step: 0.02,
      },
      {
        kind: 'slider',
        id: 'entity.x',
        label: 'Position X',
        value: round(clamp(at[0], -0.8, 0.8), 2),
        min: -0.8,
        max: 0.8,
        step: 0.01,
      },
      {
        kind: 'slider',
        id: 'entity.y',
        label: 'Position Y',
        value: round(clamp(at[1], -0.8, 0.8), 2),
        min: -0.8,
        max: 0.8,
        step: 0.01,
      },
  ];

  // Dynamic 3D rotation sliders when the hold carries a 3D `turn`
  const rawTurn = listOf(target.hold.turn as Record<string, unknown> | Record<string, unknown>[]);
  if (rawTurn.length > 0) {
    const angleFor = (axisName: string) => {
      const found = rawTurn.find((t) => t?.axis === axisName);
      return typeof found?.angle === 'number' && Number.isFinite(found.angle) ? found.angle : 0;
    };
    placementControls.push(
      {
        kind: 'slider',
        id: 'entity.turn.across',
        label: '3D Pitch',
        value: round(clamp(angleFor('across'), -1.5, 1.5), 2),
        min: -1.5,
        max: 1.5,
        step: 0.04,
      },
      {
        kind: 'slider',
        id: 'entity.turn.upright',
        label: '3D Yaw',
        value: round(clamp(angleFor('upright'), -1.5, 1.5), 2),
        min: -1.5,
        max: 1.5,
        step: 0.04,
      },
      {
        kind: 'slider',
        id: 'entity.turn.depth',
        label: '3D Roll',
        value: round(clamp(angleFor('depth'), -1.5, 1.5), 2),
        min: -1.5,
        max: 1.5,
        step: 0.04,
      },
    );
  }

  sections.push({
    id: 'entity-placement',
    title: 'Placement',
    scope: 'entity',
    role: 'dials',
    targetId: tid,
    controls: placementControls,
  });

  // Entity-scoped Transition override & recursive ancestor cascade (Inherit | Custom)
  sections.push(
    buildEntityTransitionSection(book, sceneIndex, tid, context?.canvasTransitionSummary),
  );

  return sections;
}

function translateStyleChange(
  controlId: string,
  value: InspectorControlValue,
): InspectorControlPatch | null {
  if (controlId === 'style.look' && typeof value === 'string') {
    const label = LOOK_LABELS[value] ?? capitalize(value);
    return { kind: 'style', label: `Look: ${label}`, look: value, resetOverrides: true };
  }
  if (controlId === 'style.mark' && typeof value === 'string') {
    return { kind: 'style', label: `Mark: ${capitalize(value)}`, overrides: { mark: value } };
  }
  if (controlId === 'style.blend' && typeof value === 'string') {
    return { kind: 'style', label: `Blend: ${capitalize(value)}`, overrides: { blend: value } };
  }
  if (controlId === 'style.ground' && typeof value === 'string' && isValidHex6(value)) {
    return {
      kind: 'style',
      label: `Background ${value.toUpperCase()}`,
      overrides: { ground: hexToRgb(value) },
    };
  }

  if (controlId === 'style.framed' && typeof value === 'boolean') {
    return {
      kind: 'style',
      label: value ? 'Deckled frame on' : 'Deckled frame off',
      overrides: { framed: value ? 1 : 0 },
    };
  }

  if (controlId === 'style.accumulate' && typeof value === 'boolean') {
    return {
      kind: 'style',
      label: value ? 'Progressive layers on' : 'Progressive layers off',
      overrides: { accumulate: value ? 1 : 0 },
    };
  }

  const numericMap: Record<string, { key: string; label: string; min: number; max: number; int?: boolean }> = {
    'style.wideBy': { key: 'wideBy', label: 'Dot size', min: 0.1, max: 6 },
    'style.fat': { key: 'fat', label: 'Stroke width', min: 0.2, max: 6 },
    'style.bristles': { key: 'bristles', label: 'Bristles', min: 1, max: 16, int: true },
    'style.dry': { key: 'dry', label: 'Dryness', min: 0, max: 1 },
    'style.grain': { key: 'grain', label: 'Texture', min: 0, max: 1 },
    'style.vary': { key: 'vary', label: 'Size variation', min: 0, max: 2 },
    'style.longest': { key: 'longest', label: 'Max stroke', min: 0, max: 24 },
    'style.glow': { key: 'glow', label: 'Glow', min: 0, max: 3 },
    'style.vivid': { key: 'vivid', label: 'Vivid', min: 0, max: 3 },
    'style.trail': { key: 'trail', label: 'Trail', min: 0, max: 0.96 },
    'style.strength': { key: 'strength', label: 'Strength', min: 0.05, max: 2.5 },
    'style.twinkle': { key: 'twinkle', label: 'Twinkle', min: 0, max: 1 },
    'style.painterly': { key: 'painterly', label: 'Matted paint', min: 0, max: 1 },
    'style.brushScale': { key: 'brushScale', label: 'Brush scale', min: 0.4, max: 2.4 },
    'style.relief': { key: 'relief', label: 'Impasto relief', min: 0, max: 1.5 },
    'style.paper': { key: 'paper', label: 'Paper grain', min: 0, max: 1 },
    'style.bend': { key: 'bend', label: 'Stroke bend', min: 0, max: 0.8 },
    'style.depthBrush': { key: 'depthBrush', label: 'Depth brush', min: 0, max: 1 },
    'style.flowOrient': { key: 'flowOrient', label: 'Flow align', min: 0, max: 1 },
    'style.pigmentMix': { key: 'pigmentMix', label: 'Pigment mix', min: 0, max: 1 },
    'style.lightX': { key: 'lightX', label: 'Light X', min: -2, max: 3 },
    'style.lightY': { key: 'lightY', label: 'Light Y', min: -2, max: 3 },
    'style.lightHeight': { key: 'lightHeight', label: 'Light height', min: 0.1, max: 2 },
    'style.outlines': { key: 'outlines', label: 'Ink outlines', min: 0, max: 1 },
  };
  const spec = numericMap[controlId];
  if (spec && typeof value === 'number' && Number.isFinite(value)) {
    const v = spec.int ? Math.round(clamp(value, spec.min, spec.max)) : round(clamp(value, spec.min, spec.max), 2);
    return {
      kind: 'style',
      label: `${spec.label} ${v}`,
      overrides: { [spec.key]: v },
    };
  }
  return null;
}

function translateEntityChange(
  book: BookDocument,
  sceneIndex: number,
  targetId: string,
  controlId: string,
  value: InspectorControlValue,
): InspectorControlPatch | null {
  if (controlId.startsWith('entity.transition.')) {
    return translateEntityTransitionChange(book, sceneIndex, targetId, controlId, value);
  }
  const target = resolveTarget(book, sceneIndex, targetId);
  if (!target) return null;
  const labelPrefix = prettyName(targetId);

  if (controlId === 'entity.form' && typeof value === 'string') {
    const forms = (target.entity.forms ?? {}) as Record<string, unknown>;
    if (!(value in forms)) return null;
    return {
      kind: 'hold',
      entityId: targetId,
      label: `${labelPrefix}: Form ${prettyName(value)}`,
      hold: {
        as: value,
        swing: null,
        still: null,
        arrows: null,
        flows: null,
        runs: null,
        follows: null,
        curve: null,
      },
    };
  }

  if (controlId === 'entity.dots' && typeof value === 'number' && Number.isFinite(value)) {
    const dots = Math.max(50, Math.round(value));
    return {
      kind: 'hold',
      entityId: targetId,
      label: `${labelPrefix}: ${dots.toLocaleString('en-US')} dots`,
      hold: { dots },
    };
  }

  if (controlId === 'entity.brush' && typeof value === 'number' && Number.isFinite(value)) {
    const brush = round(clamp(value, 0, 1), 2);
    return {
      kind: 'hold',
      entityId: targetId,
      label: `${labelPrefix}: Brush ${brush}`,
      hold: { brush },
    };
  }

  if (controlId === 'entity.color' && typeof value === 'string' && isValidHex6(value)) {
    const palette = makeShadedPalette(value);
    if (target.form.thread && typeof target.form.thread === 'object') {
      const nextForms = cloneJson((target.entity.forms ?? {}) as Record<string, Record<string, unknown>>);
      const nextForm = nextForms[target.formName] ?? {};
      nextForm.thread = { ...(nextForm.thread as Record<string, unknown>), palette };
      nextForms[target.formName] = nextForm;
      return {
        kind: 'entity',
        entityId: target.entityKey,
        label: `${labelPrefix}: Color ${value.toUpperCase()}`,
        entity: { forms: nextForms },
      };
    }
    return {
      kind: 'hold',
      entityId: targetId,
      label: `${labelPrefix}: Color ${value.toUpperCase()}`,
      hold: { palette },
    };
  }

  if (controlId === 'entity.size' && typeof value === 'number' && Number.isFinite(value)) {
    const worldSize = round(clamp(value, 0.05, 3), 3);
    const parentScale = Math.max(target.parentWorld.size, 1e-4);
    const localSize = round(worldSize / parentScale, 4);
    return {
      kind: 'hold',
      entityId: targetId,
      label: `${labelPrefix}: Size ${worldSize}`,
      hold: { size: localSize },
    };
  }

  if (controlId === 'entity.depth' && typeof value === 'number' && Number.isFinite(value)) {
    const depth = round(clamp(value, -1, 1), 3);
    return {
      kind: 'hold',
      entityId: targetId,
      label: `${labelPrefix}: Depth ${depth}`,
      hold: { depth },
    };
  }

  if ((controlId === 'entity.x' || controlId === 'entity.y') && typeof value === 'number' && Number.isFinite(value)) {
    const curLocalAt = Array.isArray(target.hold.at) && target.hold.at.length >= 2
      ? [Number(target.hold.at[0]) || 0, Number(target.hold.at[1]) || 0]
      : [0, 0];
    const pw = target.parentWorld;
    const parentScale = Math.max(pw.size, 1e-4);
    const nextAt: [number, number] =
      controlId === 'entity.x'
        ? [round((clamp(value, -1, 1) - pw.x) / parentScale, 4), curLocalAt[1]]
        : [curLocalAt[0], round((clamp(value, -1, 1) - pw.y) / parentScale, 4)];
    return {
      kind: 'hold',
      entityId: targetId,
      label: `${labelPrefix}: Position`,
      hold: { at: nextAt },
    };
  }

  // Arrows (Current / Swirl)
  if (controlId.startsWith('entity.arrows.')) {
    const rawArrows = target.mergedHold.arrows ?? target.form.arrows;
    const baseArrows = cloneJson(listOf(rawArrows as Record<string, unknown> | Record<string, unknown>[]));
    if (baseArrows.length === 0) return null;

    if (controlId === 'entity.arrows.speed' && typeof value === 'number' && Number.isFinite(value)) {
      const targetAvg = clamp(value, 0.01, 2.0);
      const curAvg =
        baseArrows.reduce((acc, a) => acc + (typeof a.speed === 'number' ? a.speed : 0.15), 0) /
        baseArrows.length;
      const ratio = curAvg > 0.0001 ? targetAvg / curAvg : 1;
      const nextArrows = baseArrows.map((a) => ({
        ...a,
        speed: round(clamp((typeof a.speed === 'number' ? a.speed : 0.15) * ratio, 0.005, 3.0), 4),
      }));
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: Current speed ${round(targetAvg, 2)}`,
        hold: { arrows: nextArrows },
      };
    }

    if (controlId === 'entity.arrows.vary' && typeof value === 'number' && Number.isFinite(value)) {
      const vary = round(clamp(value, 0, 1), 2);
      const nextArrows = baseArrows.map((a) => ({ ...a, vary }));
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: Current variation ${vary}`,
        hold: { arrows: nextArrows },
      };
    }

    if (controlId === 'entity.arrows.swirlTurns' && typeof value === 'number' && Number.isFinite(value)) {
      const turns = round(clamp(value, 0.1, 6), 2);
      const nextArrows = baseArrows.map((a) =>
        a.swirl && typeof a.swirl === 'object'
          ? { ...a, swirl: { ...(a.swirl as Record<string, unknown>), turns } }
          : a,
      );
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: Swirl turns ${turns}`,
        hold: { arrows: nextArrows },
      };
    }

    if (controlId === 'entity.arrows.swirlInward' && typeof value === 'boolean') {
      const nextArrows = baseArrows.map((a) =>
        a.swirl && typeof a.swirl === 'object'
          ? { ...a, swirl: { ...(a.swirl as Record<string, unknown>), inward: value } }
          : a,
      );
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: Swirl ${value ? 'inward' : 'outward'}`,
        hold: { arrows: nextArrows },
      };
    }
  }

  // Flows
  const flowMatch = controlId.match(/^entity\.flow\.(\d+)\.(speed|far|grain)$/);
  if (flowMatch && typeof value === 'number' && Number.isFinite(value)) {
    const idx = Number(flowMatch[1]);
    const prop = flowMatch[2];
    const rawFlows = target.mergedHold.flows ?? target.form.flows;
    const baseFlows = cloneJson(listOf(rawFlows as Record<string, unknown> | Record<string, unknown>[]));
    if (!baseFlows[idx]) return null;
    const flowKind = typeof baseFlows[idx].kind === 'string' ? capitalize(baseFlows[idx].kind as string) : 'Flow';
    if (prop === 'speed') {
      const spd = clamp(value, 0.1, 8);
      baseFlows[idx].duration = round(Math.max(0.4, 10 / spd), 2);
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: ${flowKind} speed ${round(spd, 2)}×`,
        hold: { flows: baseFlows },
      };
    }
    if (prop === 'far') {
      const far = round(clamp(value, 0.0005, 0.6), 4);
      baseFlows[idx].far = far;
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: ${flowKind} amount ${far}`,
        hold: { flows: baseFlows },
      };
    }
    if (prop === 'grain') {
      const grain = round(clamp(value, 0.1, 8), 2);
      baseFlows[idx].grain = grain;
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: ${flowKind} grain ${grain}`,
        hold: { flows: baseFlows },
      };
    }
  }

  // 3D Turn (Pitch / Yaw / Roll)
  if (controlId.startsWith('entity.turn.') && typeof value === 'number' && Number.isFinite(value)) {
    const axis = controlId.slice('entity.turn.'.length);
    const curTurn = cloneJson(listOf(target.hold.turn as Record<string, unknown> | Record<string, unknown>[]));
    const idx = curTurn.findIndex((t) => t?.axis === axis);
    const angle = round(clamp(value, -3.14, 3.14), 3);
    if (idx >= 0) curTurn[idx].angle = angle;
    else curTurn.push({ axis, angle });
    return {
      kind: 'hold',
      entityId: targetId,
      label: `${labelPrefix}: 3D ${capitalize(axis)} ${angle}`,
      hold: { turn: curTurn },
    };
  }

  // Swing / Wings
  if (controlId.startsWith('entity.swing.') && typeof value === 'number' && Number.isFinite(value)) {
    const rawSwing = target.mergedHold.swing ?? target.form.swing;
    const baseSwings = cloneJson(listOf(rawSwing as Record<string, unknown> | Record<string, unknown>[]));
    if (baseSwings.length === 0) return null;
    if (controlId === 'entity.swing.speed') {
      const targetDur = Math.max(0.4, 2 / clamp(value, 0.15, 4.0));
      const curDur = typeof baseSwings[0].duration === 'number' && baseSwings[0].duration > 0 ? baseSwings[0].duration : 2.0;
      const ratio = targetDur / curDur;
      const nextSwings = baseSwings.map((sw) => ({
        ...sw,
        duration: round(Math.max(0.4, (typeof sw.duration === 'number' ? sw.duration : 2.0) * ratio), 2),
      }));
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: Beat speed ${round(value, 2)}×`,
        hold: { swing: nextSwings },
      };
    }
    if (controlId === 'entity.swing.angle') {
      const targetAng = clamp(value, 0.05, 1.45);
      const curAng = typeof baseSwings[0].angle === 'number' && Math.abs(baseSwings[0].angle) > 0.01 ? Math.abs(baseSwings[0].angle) : 0.6;
      const ratio = targetAng / curAng;
      const nextSwings = baseSwings.map((sw) =>
        sw.part
          ? {
              ...sw,
              angle: round(clamp((typeof sw.angle === 'number' ? sw.angle : 0.6) * ratio, -1.5, 1.5), 2),
            }
          : sw,
      );
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: Sweep angle ${round(targetAng, 2)}`,
        hold: { swing: nextSwings },
      };
    }
  }

  // Spin
  if (controlId.startsWith('entity.spin.')) {
    const rawSpin = target.mergedHold.spin ?? target.form.spin;
    if (!rawSpin || typeof rawSpin !== 'object') return null;
    const nextSpin = cloneJson(rawSpin as Record<string, unknown>);
    if (controlId === 'entity.spin.speed' && typeof value === 'number' && Number.isFinite(value)) {
      const spd = clamp(value, 0.05, 8);
      nextSpin.duration = round(Math.max(0.5, 10 / spd), 2);
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: Spin speed ${round(spd, 2)}×`,
        hold: { spin: nextSpin },
      };
    }
    if (controlId === 'entity.spin.reverse' && typeof value === 'boolean') {
      nextSpin.reverse = value;
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: Spin ${value ? 'reverse' : 'forward'}`,
        hold: { spin: nextSpin },
      };
    }
  }

  // Runs (ripples)
  if (controlId === 'entity.runs.speed' && typeof value === 'number' && Number.isFinite(value)) {
    const rawRuns = target.mergedHold.runs ?? target.form.runs;
    if (!rawRuns || typeof rawRuns !== 'object') return null;
    const nextRuns = cloneJson(rawRuns as Record<string, unknown>);
    nextRuns.speed = round(clamp(value, 0.001, 0.3), 4);
    return {
      kind: 'hold',
      entityId: targetId,
      label: `${labelPrefix}: Ripple speed ${nextRuns.speed}`,
      hold: { runs: nextRuns },
    };
  }

  // Thread & Curve
  if (controlId.startsWith('entity.thread.') && target.form.thread && typeof target.form.thread === 'object') {
    const nextForms = cloneJson((target.entity.forms ?? {}) as Record<string, Record<string, unknown>>);
    const nextForm = nextForms[target.formName] ?? {};
    const nextThread = { ...(nextForm.thread as Record<string, unknown>) };
    if (controlId === 'entity.thread.speed' && typeof value === 'number') {
      nextThread.speed = round(clamp(value, 0, 0.3), 4);
      nextForm.thread = nextThread;
      nextForms[target.formName] = nextForm;
      return {
        kind: 'entity',
        entityId: target.entityKey,
        label: `${labelPrefix}: Thread speed ${nextThread.speed}`,
        entity: { forms: nextForms },
      };
    }
    if (controlId === 'entity.thread.width' && typeof value === 'number') {
      nextThread.width = round(clamp(value, 0.0005, 0.03), 4);
      nextForm.thread = nextThread;
      nextForms[target.formName] = nextForm;
      return {
        kind: 'entity',
        entityId: target.entityKey,
        label: `${labelPrefix}: Ribbon width ${nextThread.width}`,
        entity: { forms: nextForms },
      };
    }
    if (controlId === 'entity.thread.shimmer' && typeof value === 'number') {
      nextThread.shimmer = round(clamp(value, 0, 1), 2);
      nextForm.thread = nextThread;
      nextForms[target.formName] = nextForm;
      return {
        kind: 'entity',
        entityId: target.entityKey,
        label: `${labelPrefix}: Shimmer ${nextThread.shimmer}`,
        entity: { forms: nextForms },
      };
    }
  }

  if (controlId.startsWith('entity.curve.')) {
    const nextCurve = cloneJson((target.mergedHold.curve ?? {}) as Record<string, unknown>);
    if (controlId === 'entity.curve.kind' && (value === 'cubic' || value === 'steer')) {
      nextCurve.kind = value;
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: Curve ${value}`,
        hold: { curve: nextCurve },
      };
    }
    if (controlId === 'entity.curve.loops' && typeof value === 'number') {
      nextCurve.loops = round(clamp(value, 0, 1.5), 2);
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: Loops ${nextCurve.loops}`,
        hold: { curve: nextCurve },
      };
    }
    if (controlId === 'entity.curve.loopSize' && typeof value === 'number') {
      nextCurve.loopSize = round(clamp(value, 0.02, 0.5), 2);
      return {
        kind: 'hold',
        entityId: targetId,
        label: `${labelPrefix}: Loop size ${nextCurve.loopSize}`,
        hold: { curve: nextCurve },
      };
    }
  }

  return null;
}

export const particleInspectorAdapter: InspectorAdapter<BookDocument, RenderStyle> = {
  engineId: 'particle-shapes',

  inspect(book, sceneIndex, style, selectedEntityId, context) {
    if (selectedEntityId) {
      const target = resolveTarget(book, sceneIndex, selectedEntityId);
      if (target) {
        return inspectEntitySections(book, sceneIndex, target, context);
      }
      const backplate = findUniqueVisibleBackplate(book, selectedEntityId);
      if (backplate) {
        return inspectBackplateSections(backplate);
      }
    }
    return inspectSceneSections(style, undefined, (book as { look?: unknown } | undefined)?.look);
  },

  translateChange(book, sceneIndex, _style, targetId, controlId, value) {
    if (controlId.startsWith('style.')) {
      return translateStyleChange(controlId, value);
    }
    if (targetId) {
      return translateEntityChange(book, sceneIndex, targetId, controlId, value);
    }
    return null;
  },
};
