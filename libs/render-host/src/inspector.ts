// Pure InspectorSection mapper turning any ModuleManifest + live param/layer/slot values
// into Dotwork's engine-agnostic InspectorSection[] contract.

import {
  ControlType,
  createTransitionRegistry,
  type InspectorControlSpec,
  type InspectorControlValue,
  type InspectorSection,
} from '@dotwork/stage-protocol';
import type { ModuleManifest, ParamSpec } from './runtime/types.js';
import { DEMO_SAMPLES } from './runtime/utils.js';

const CURVE_OPTIONS = [
  { value: 'spring(0)', label: 'Smooth' },
  { value: 'spring(0.18)', label: 'Snappy' },
  { value: 'spring(0.4)', label: 'Bouncy' },
  { value: 'easeOut', label: 'Ease Out' },
  { value: 'linear', label: 'Linear' },
];

export const DEFAULT_RENDER_CURVE = 'spring(0)';

export const RENDER_TRANSITION_REGISTRY = createTransitionRegistry([
  {
    id: 'curve',
    label: 'Physics',
    description: 'Perceptual spring and natural deceleration curves between States',
    schema: {
      curve: {
        type: ControlType.Enum,
        title: 'Motion',
        defaultValue: DEFAULT_RENDER_CURVE,
        display: 'pills',
        options: CURVE_OPTIONS,
      },
      duration: {
        type: ControlType.Number,
        title: 'Duration',
        defaultValue: 0.55,
        min: 0.1,
        max: 3,
        step: 0.05,
        unit: 's',
      },
    },
    summarize: (v) => {
      const dur = Number(v.duration ?? 0.55);
      const curveVal = String(v.curve ?? DEFAULT_RENDER_CURVE);
      const curveLabel =
        CURVE_OPTIONS.find((o) => o.value === curveVal)?.label ??
        (curveVal === 'easeInOut' ? 'Ease In Out' : curveVal);
      return `${curveLabel} · ${Number(dur.toFixed(2))}s`;
    },
  },
]);

function round(v: number, digits = 2): number {
  const f = Math.pow(10, digits);
  return Math.round(v * f) / f;
}

function titleCase(id: string): string {
  return id
    .replace(/[-_]+/g, ' ')
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

export interface RenderInspectorContext {
  lockedParams?: ReadonlySet<string>;
  layerStates?: Record<string, string | null>;
  slotTexts?: Record<string, string>;
  activeSample?: string;
  transitionDurationSecs?: number;
  transitionCurve?: string;
  transitionScopeMode?: 'all' | 'state';
  activeStateLabel?: string;
}

export function buildRenderInspectorSections(
  manifest: ModuleManifest,
  liveValues: Record<string, unknown>,
  activePreset: string | null,
  ctx: RenderInspectorContext = {},
): InspectorSection[] {
  const sections: InspectorSection[] = [];
  const locked = ctx.lockedParams ?? new Set<string>();

  const presetEntries = Object.entries(manifest.presets ?? {});
  if (presetEntries.length > 0) {
    sections.push({
      id: 'render-preset',
      title: 'Style Preset',
      scope: 'scene',
      role: 'scenes',
      controls: [
        {
          kind: 'select',
          id: 'render.preset',
          label: 'Preset',
          value: activePreset ?? presetEntries[0][0],
          options: presetEntries.map(([id, spec]) => ({
            value: id,
            label: spec.label ?? id,
          })),
        },
      ],
    });
  }

  // Layer & State Machine controls (e.g. Currents `water: calm | stirred`, Tide `motion: calm | raised`, Pop `motion: shut | open`, Poster `words: first | second`)
  // Skip pure continuous internal loops (e.g. Tide's `drift` 12s cycle) and scroll-driven blend layers (controlled by PlaytestBar's Scroll slider).
  const layerMeta = new Map((manifest.layers ?? []).map((l) => [l.id, l]));
  const statesByLayer = new Map<string, Array<{ value: string; label: string }>>();
  for (const st of manifest.states ?? []) {
    const layerId = st.layer ?? 'default';
    const meta = layerMeta.get(layerId);
    if (meta?.blend) continue;
    const layerTransitions = (manifest.transitions ?? []).filter((t) => (t.layer ?? 'default') === layerId);
    const isPureLoop =
      layerTransitions.length >= 2 && layerTransitions.every((t) => !t.when);
    if (isPureLoop) continue;
    const list = statesByLayer.get(layerId) ?? [];
    if (!list.some((o) => o.value === st.id)) {
      list.push({ value: st.id, label: titleCase(st.id) });
    }
    statesByLayer.set(layerId, list);
  }
  if (statesByLayer.size > 0) {
    const stateControls: InspectorControlSpec[] = [];
    for (const [layerId, options] of statesByLayer.entries()) {
      const current = ctx.layerStates?.[layerId] ?? options[0]?.value ?? '';
      stateControls.push({
        kind: 'pills',
        id: `render.state.${layerId}`,
        label: titleCase(layerId),
        value: current,
        options,
      });
    }
    sections.push({
      id: 'render-states',
      title: 'States',
      scope: 'scene',
      role: 'state',
      controls: stateControls,
    });
  }

  sections.push(
    RENDER_TRANSITION_REGISTRY.buildInspectorSection(
      'curve',
      {
        duration: round(ctx.transitionDurationSecs ?? 0.55, 2),
        curve: ctx.transitionCurve ?? DEFAULT_RENDER_CURVE,
      },
      {
        sectionId: 'render-transition',
        idPrefix: 'render.transition.',
        title: 'Transition',
        role: 'transition',
        scopeMode: ctx.transitionScopeMode,
        activeStateLabel: ctx.activeStateLabel,
        includePreviewAction: true,
      },
    ),
  );

  // Declared Image Source & Text/Headline slots (e.g. Omono Icon source, Riso Print source + headline)
  const slotControls: InspectorControlSpec[] = [];
  for (const inp of manifest.inputs ?? []) {
    const kind = inp.kind ?? '';
    if (kind === 'image' || inp.id === 'source') {
      slotControls.push({
        kind: 'image',
        id: `render.slot.image.${inp.id}`,
        label: inp.label ?? 'Source Image',
        value: ctx.activeSample ?? 'portrait',
        samples: DEMO_SAMPLES.map((s) => ({ id: s.id, label: s.label })),
      });
    } else if (kind === 'text' || inp.id === 'headline' || inp.id === 'text') {
      slotControls.push({
        kind: 'text',
        id: `render.slot.text.${inp.id}`,
        label: inp.label ?? titleCase(inp.id),
        value: ctx.slotTexts?.[inp.id] ?? '',
        placeholder: `Enter ${(inp.label ?? inp.id).toLowerCase()}…`,
      });
    }
  }
  if (slotControls.length > 0) {
    sections.push({
      id: 'render-slots',
      title: 'Inputs & Source',
      scope: 'scene',
      role: 'inputs',
      controls: slotControls,
    });
  }

  const groups = new Map<string, ParamSpec[]>();
  for (const spec of manifest.params) {
    if (spec.hidden) continue;
    const g = spec.group ?? 'Parameters';
    const list = groups.get(g) ?? [];
    list.push(spec);
    groups.set(g, list);
  }

  for (const [groupName, specs] of groups.entries()) {
    const controls: InspectorControlSpec[] = [];
    for (const spec of specs) {
      const raw = liveValues[spec.id] ?? spec.default;
      const isLocked = locked.has(spec.id);
      const isLockable = spec.press?.policy !== 'fixed';

      if (spec.type === 'number') {
        const min = spec.min ?? 0;
        const max = spec.max ?? 1;
        const step = spec.step ?? 0.01;
        const sweetRange: [number, number] | undefined =
          spec.press && spec.press.policy === 'sweet_range'
            ? [spec.press.min, spec.press.max]
            : undefined;
        controls.push({
          kind: 'slider',
          id: `render.param.${spec.id}`,
          label: spec.label ?? spec.id,
          value: round(typeof raw === 'number' && Number.isFinite(raw) ? raw : spec.default, 2),
          min,
          max,
          step,
          unit: spec.unit,
          sweetRange,
          locked: isLocked,
          lockable: isLockable,
          livePreview: true,
        });
      } else if (spec.type === 'color') {
        const swatches =
          spec.press && spec.press.policy === 'sweet_palette' ? spec.press.colors : undefined;
        controls.push({
          kind: 'color',
          id: `render.param.${spec.id}`,
          label: spec.label ?? spec.id,
          value: typeof raw === 'string' && /^#[0-9a-fA-F]{6}$/.test(raw) ? raw : spec.default,
          swatches,
          locked: isLocked,
          lockable: isLockable,
        });
      } else if (spec.type === 'bool') {
        controls.push({
          kind: 'toggle',
          id: `render.param.${spec.id}`,
          label: spec.label ?? spec.id,
          value: Boolean(raw),
          locked: isLocked,
          lockable: isLockable,
        });
      } else if (spec.type === 'choice') {
        controls.push({
          kind: 'select',
          id: `render.param.${spec.id}`,
          label: spec.label ?? spec.id,
          value: typeof raw === 'string' ? raw : spec.default,
          options: spec.options.map((o) => ({ value: o, label: o })),
          locked: isLocked,
          lockable: isLockable,
        });
      } else if (spec.type === 'seed') {
        controls.push({
          kind: 'seed',
          id: `render.param.${spec.id}`,
          label: spec.label ?? 'Seed',
          value: typeof raw === 'string' ? raw : String(spec.default ?? 'a1'),
          locked: isLocked,
          lockable: isLockable,
        });
      }
    }
    if (controls.length > 0) {
      sections.push({
        id: `render-group-${groupName.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`,
        title: groupName,
        scope: 'scene',
        role: 'dials',
        controls,
      });
    }
  }

  return sections;
}

export type RenderControlAction =
  | { kind: 'preset'; presetId: string }
  | { kind: 'param'; paramId: string; value: InspectorControlValue }
  | { kind: 'state'; layerId: string; stateId: string }
  | { kind: 'slotText'; slot: string; text: string }
  | { kind: 'demoSample'; sampleId: string }
  | { kind: 'slotImage'; slot: string; dataUrl: string }
  | { kind: 'transition'; field: 'duration' | 'curve' | 'scope'; value: number | string }
  | { kind: 'transitionPreview' };

export function translateRenderControlChange(
  controlId: string,
  value: InspectorControlValue,
): RenderControlAction | null {
  if (controlId === 'render.transition.preview') {
    return { kind: 'transitionPreview' };
  }
  if (controlId === 'render.transition.scope' && (value === 'all' || value === 'state')) {
    return { kind: 'transition', field: 'scope', value };
  }
  if (controlId === 'render.transition.duration' && typeof value === 'number') {
    return { kind: 'transition', field: 'duration', value };
  }
  if (controlId === 'render.transition.curve' && typeof value === 'string') {
    return { kind: 'transition', field: 'curve', value };
  }
  if (controlId === 'render.preset' && typeof value === 'string') {
    return { kind: 'preset', presetId: value };
  }
  if (controlId.startsWith('render.state.') && typeof value === 'string') {
    const layerId = controlId.slice('render.state.'.length);
    if (layerId) return { kind: 'state', layerId, stateId: value };
  }
  if (controlId.startsWith('render.slot.text.') && typeof value === 'string') {
    const slot = controlId.slice('render.slot.text.'.length);
    if (slot) return { kind: 'slotText', slot, text: value };
  }
  if (controlId.startsWith('render.slot.image.') && typeof value === 'string') {
    const slot = controlId.slice('render.slot.image.'.length);
    if (!slot) return null;
    if (value.startsWith('sample:')) {
      return { kind: 'demoSample', sampleId: value.slice('sample:'.length) };
    }
    if (value.startsWith('data:')) {
      return { kind: 'slotImage', slot, dataUrl: value };
    }
    return null;
  }
  if (controlId.startsWith('render.param.')) {
    const paramId = controlId.slice('render.param.'.length);
    if (paramId) return { kind: 'param', paramId, value };
  }
  return null;
}

export function extractRenderParamId(controlId: string): string | null {
  if (!controlId.startsWith('render.param.')) return null;
  const paramId = controlId.slice('render.param.'.length);
  return paramId || null;
}
