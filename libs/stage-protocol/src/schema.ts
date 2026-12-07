// Framer-inspired declarative PropertyControls schema & TransitionRegistry.
// Lets any engine (Particle Books, Rust Render Modules) or future plugin (Navier-Stokes fluid,
// 3D camera rigs, custom shaders) declare typed controls with conditional visibility (`hidden(values)`),
// sweetRange bounds for Explore Roll/Sweep, and polymorphic Transition families — compiled generically
// into InspectorControlSpec[] / InspectorSection[] with zero UI adapter hardcoding.

import type {
  InspectorControlSpec,
  InspectorControlValue,
  InspectorQuadValue,
  InspectorSection,
  InspectorSectionRole,
} from './protocol.ts';

export type PropertyValues = Record<string, InspectorControlValue>;

export type PropertyControlOption = {
  value: string;
  label: string;
  description?: string;
};

type BasePropertyControl = {
  title: string;
  description?: string;
  group?: string;
  rowGroup?: string;
  /** Framer-style conditional visibility predicate evaluated against the current sibling values. */
  hidden?: (values: PropertyValues) => boolean;
  lockable?: boolean;
  livePreview?: boolean;
};

export type NumberPropertyControl = BasePropertyControl & {
  type: 'number';
  defaultValue: number;
  min: number;
  max: number;
  step: number;
  unit?: string;
  prefix?: string;
  display?: 'slider' | 'box';
  sweetRange?: [number, number];
};

export type EnumPropertyControl = BasePropertyControl & {
  type: 'enum';
  defaultValue: string;
  options: PropertyControlOption[];
  display?: 'select' | 'pills' | 'segmented';
};

export type Vec2PropertyControl = BasePropertyControl & {
  type: 'vec2';
  defaultValue: [number, number];
  labels?: [string, string];
  min?: number;
  max?: number;
  step?: number;
  unit?: string;
  linkable?: boolean;
};

export type QuadPropertyControl = BasePropertyControl & {
  type: 'quad';
  defaultValue: InspectorQuadValue;
  min?: number;
  max?: number;
  step?: number;
  unit?: string;
};

export type AnglePropertyControl = BasePropertyControl & {
  type: 'angle';
  defaultValue: number;
  step?: number;
};

export type BooleanPropertyControl = BasePropertyControl & {
  type: 'boolean';
  defaultValue: boolean;
};

export type ColorPropertyControl = BasePropertyControl & {
  type: 'color';
  defaultValue: string;
  swatches?: string[];
};

export type StringPropertyControl = BasePropertyControl & {
  type: 'string';
  defaultValue: string;
  placeholder?: string;
};

export type ActionPropertyControl = BasePropertyControl & {
  type: 'action';
  buttonLabel?: string;
  accent?: boolean;
};

export type PropertyControlDef =
  | NumberPropertyControl
  | EnumPropertyControl
  | Vec2PropertyControl
  | QuadPropertyControl
  | AnglePropertyControl
  | BooleanPropertyControl
  | ColorPropertyControl
  | StringPropertyControl
  | ActionPropertyControl;

export type PropertySchema = Record<string, PropertyControlDef>;

/** Named Framer-style control type constants for ergonomic plugin & engine declarations. */
export const ControlType = {
  Number: 'number',
  Enum: 'enum',
  Vec2: 'vec2',
  Quad: 'quad',
  Angle: 'angle',
  Boolean: 'boolean',
  Color: 'color',
  String: 'string',
  Action: 'action',
} as const;

function clamp(v: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, v));
}

function roundToStep(v: number, step: number): number {
  const digits = step < 0.01 ? 3 : step < 0.1 ? 2 : step < 1 ? 1 : 0;
  const f = Math.pow(10, digits);
  return Math.round(v * f) / f;
}

/** Extract default value map from any PropertySchema. */
export function getSchemaDefaults(schema: PropertySchema): PropertyValues {
  const out: PropertyValues = {};
  for (const [key, def] of Object.entries(schema)) {
    if (def.type !== 'action') {
      out[key] = def.defaultValue;
    }
  }
  return out;
}

/** Coerce and validate an incoming value against a single schema field; returns undefined if invalid. */
export function coerceSchemaValue(
  schema: PropertySchema,
  key: string,
  value: InspectorControlValue,
): InspectorControlValue | undefined {
  const def = schema[key];
  if (!def) return undefined;
  switch (def.type) {
    case 'number': {
      const n = Number(value);
      if (!Number.isFinite(n)) return undefined;
      return roundToStep(clamp(n, def.min, def.max), def.step);
    }
    case 'enum': {
      const s = String(value);
      return def.options.some((o) => o.value === s) ? s : undefined;
    }
    case 'vec2': {
      if (!Array.isArray(value) || value.length !== 2) return undefined;
      const x = Number(value[0]);
      const y = Number(value[1]);
      if (!Number.isFinite(x) || !Number.isFinite(y)) return undefined;
      const step = def.step ?? 1;
      const lo = def.min ?? -Infinity;
      const hi = def.max ?? Infinity;
      return [roundToStep(clamp(x, lo, hi), step), roundToStep(clamp(y, lo, hi), step)];
    }
    case 'quad': {
      if (typeof value !== 'object' || value === null || Array.isArray(value)) return undefined;
      const q = value as InspectorQuadValue;
      const step = def.step ?? 1;
      const lo = def.min ?? -Infinity;
      const hi = def.max ?? Infinity;
      const coerceSide = (s: number | string): number | string =>
        typeof s === 'number' && Number.isFinite(s) ? roundToStep(clamp(s, lo, hi), step) : s;
      return {
        top: coerceSide(q.top),
        right: coerceSide(q.right),
        bottom: coerceSide(q.bottom),
        left: coerceSide(q.left),
      };
    }
    case 'angle': {
      const n = Number(value);
      if (!Number.isFinite(n)) return undefined;
      return roundToStep(n, def.step ?? 1);
    }
    case 'boolean':
      return Boolean(value);
    case 'color':
    case 'string':
      return String(value);
    case 'action':
      return Boolean(value);
  }
}

export type CompileSchemaOptions = {
  idPrefix?: string;
  lockedIds?: ReadonlySet<string>;
};

/** Compile a declarative PropertySchema + current values into InspectorControlSpec[], honoring `hidden(values)`. */
export function compileSchemaToControls(
  schema: PropertySchema,
  rawValues: PropertyValues,
  options: CompileSchemaOptions = {},
): InspectorControlSpec[] {
  const prefix = options.idPrefix ?? '';
  const locked = options.lockedIds ?? new Set<string>();
  const resolved: PropertyValues = { ...getSchemaDefaults(schema), ...rawValues };
  const controls: InspectorControlSpec[] = [];

  for (const [key, def] of Object.entries(schema)) {
    if (def.hidden && def.hidden(resolved)) continue;
    const id = prefix ? `${prefix}${key}` : key;
    const isLocked = locked.has(id);

    switch (def.type) {
      case 'number': {
        const rawNum = typeof resolved[key] === 'number' ? Number(resolved[key]) : def.defaultValue;
        const val = roundToStep(clamp(Number.isFinite(rawNum) ? rawNum : def.defaultValue, def.min, def.max), def.step);
        if (def.display === 'box') {
          controls.push({
            kind: 'number',
            id,
            label: def.title,
            prefix: def.prefix,
            value: val,
            defaultValue: def.defaultValue,
            min: def.min,
            max: def.max,
            step: def.step,
            unit: def.unit,
            rowGroup: def.rowGroup,
            lockable: def.lockable,
            locked: isLocked,
            livePreview: def.livePreview ?? true,
          });
        } else {
          controls.push({
            kind: 'slider',
            id,
            label: def.title,
            value: val,
            defaultValue: def.defaultValue,
            min: def.min,
            max: def.max,
            step: def.step,
            unit: def.unit,
            sweetRange: def.sweetRange,
            rowGroup: def.rowGroup,
            lockable: def.lockable,
            locked: isLocked,
            livePreview: def.livePreview ?? true,
          });
        }
        break;
      }
      case 'enum': {
        const rawStr = typeof resolved[key] === 'string' ? String(resolved[key]) : def.defaultValue;
        const val = def.options.some((o) => o.value === rawStr) ? rawStr : def.defaultValue;
        if (def.display === 'segmented') {
          controls.push({
            kind: 'segmented',
            id,
            label: def.title,
            value: val,
            options: def.options.map((o) => ({ value: o.value, label: o.label })),
            rowGroup: def.rowGroup,
            lockable: def.lockable,
            locked: isLocked,
          });
        } else if (def.display === 'pills') {
          controls.push({
            kind: 'pills',
            id,
            label: def.title,
            value: val,
            options: def.options.map((o) => ({ value: o.value, label: o.label })),
            rowGroup: def.rowGroup,
          });
        } else {
          controls.push({
            kind: 'select',
            id,
            label: def.title,
            value: val,
            options: def.options.map((o) => ({ value: o.value, label: o.label })),
            rowGroup: def.rowGroup,
            lockable: def.lockable,
            locked: isLocked,
          });
        }
        break;
      }
      case 'vec2': {
        const coerced = coerceSchemaValue(schema, key, resolved[key]);
        const val: [number, number] =
          Array.isArray(coerced) && coerced.length === 2 ? coerced : def.defaultValue;
        controls.push({
          kind: 'vec2',
          id,
          label: def.title,
          value: val,
          labels: def.labels,
          min: def.min,
          max: def.max,
          step: def.step,
          unit: def.unit,
          linkable: def.linkable,
          rowGroup: def.rowGroup,
          lockable: def.lockable,
          locked: isLocked,
          livePreview: def.livePreview ?? true,
        });
        break;
      }
      case 'quad': {
        const coerced = coerceSchemaValue(schema, key, resolved[key]);
        const val: InspectorQuadValue =
          typeof coerced === 'object' && coerced !== null && !Array.isArray(coerced) && 'top' in coerced
            ? coerced
            : def.defaultValue;
        controls.push({
          kind: 'quad',
          id,
          label: def.title,
          value: val,
          min: def.min,
          max: def.max,
          step: def.step,
          unit: def.unit,
          rowGroup: def.rowGroup,
          lockable: def.lockable,
          locked: isLocked,
          livePreview: def.livePreview ?? true,
        });
        break;
      }
      case 'angle': {
        const coerced = coerceSchemaValue(schema, key, resolved[key]);
        const val = typeof coerced === 'number' ? coerced : def.defaultValue;
        controls.push({
          kind: 'angle',
          id,
          label: def.title,
          value: val,
          step: def.step,
          rowGroup: def.rowGroup,
          lockable: def.lockable,
          locked: isLocked,
          livePreview: def.livePreview ?? true,
        });
        break;
      }
      case 'boolean': {
        const val = typeof resolved[key] === 'boolean' ? Boolean(resolved[key]) : def.defaultValue;
        controls.push({
          kind: 'toggle',
          id,
          label: def.title,
          value: val,
          lockable: def.lockable,
          locked: isLocked,
        });
        break;
      }
      case 'color': {
        const val = typeof resolved[key] === 'string' ? String(resolved[key]) : def.defaultValue;
        controls.push({
          kind: 'color',
          id,
          label: def.title,
          value: val,
          swatches: def.swatches,
          lockable: def.lockable,
          locked: isLocked,
        });
        break;
      }
      case 'string': {
        const val = typeof resolved[key] === 'string' ? String(resolved[key]) : def.defaultValue;
        controls.push({
          kind: 'text',
          id,
          label: def.title,
          value: val,
          placeholder: def.placeholder,
        });
        break;
      }
      case 'action': {
        controls.push({
          kind: 'action',
          id,
          label: def.buttonLabel ?? def.title,
          accent: def.accent,
        });
        break;
      }
    }
  }

  return controls;
}

export type PhaseTransitionKind = 'inherit' | 'fade' | 'cut' | 'wind';

export type PhaseTransitionOverride = {
  kind: PhaseTransitionKind;
  windMode?: string;
  /** Optional custom duration in seconds; undefined = inherit from parent/Canvas. */
  duration?: number;
  /** Optional start delay in seconds; default 0. */
  delay?: number;
};

/** Serializable per-node Enter / Change / Exit transition overrides (stored on entities, holds, or layers). */
export type NodeTransitionConfig = {
  enter?: PhaseTransitionOverride;
  exit?: PhaseTransitionOverride;
  /** Remember whether the author expanded Enter / Exit into independent controls in the UI. */
  split?: boolean;
  change?: { kind: string; values: PropertyValues };
};

/** A pluggable Transition family (e.g. Fluid Wind, River, Whirl, Burst, Morph, Shader Curve, Navier-Stokes). */
export type TransitionDefinition = {
  id: string;
  label: string;
  description?: string;
  schema: PropertySchema;
  summarize: (values: PropertyValues) => string;
};

export type BuildTransitionSectionOptions = {
  sectionId: string;
  idPrefix: string;
  title?: string;
  role?: InspectorSectionRole;
  /** Optional scope toggle ('all' | 'state') when the host supports per-State transition overrides. */
  scopeMode?: 'all' | 'state';
  activeStateLabel?: string;
  /** Include a live Preview Transition button at the bottom of the popover. */
  includePreviewAction?: boolean;
};

export type TransitionRegistry = {
  register: (def: TransitionDefinition) => void;
  list: () => TransitionDefinition[];
  get: (id: string) => TransitionDefinition | undefined;
  getDefaults: (id: string) => PropertyValues;
  summarize: (id: string, values: PropertyValues) => string;
  buildInspectorSection: (
    activeId: string,
    values: PropertyValues,
    options: BuildTransitionSectionOptions,
  ) => InspectorSection;
};

/** Create a Framer-style pluggable TransitionRegistry that compiles registered transitions into InspectorSections. */
export function createTransitionRegistry(initial: TransitionDefinition[] = []): TransitionRegistry {
  const defs = new Map<string, TransitionDefinition>();
  for (const d of initial) defs.set(d.id, d);

  const list = () => [...defs.values()];
  const get = (id: string) => defs.get(id) ?? list()[0];

  const getDefaults = (id: string): PropertyValues => {
    const def = get(id);
    return def ? getSchemaDefaults(def.schema) : {};
  };

  const summarize = (id: string, values: PropertyValues): string => {
    const def = get(id);
    if (!def) return 'Edit';
    const merged = { ...getSchemaDefaults(def.schema), ...values };
    return def.summarize(merged);
  };

  const buildInspectorSection = (
    activeId: string,
    values: PropertyValues,
    options: BuildTransitionSectionOptions,
  ): InspectorSection => {
    const all = list();
    const active = get(activeId);
    const controls: InspectorControlSpec[] = [];
    const prefix = options.idPrefix;

    if (options.scopeMode) {
      const stateTitle = options.activeStateLabel
        ? `Only ${options.activeStateLabel}`
        : 'This State';
      controls.push({
        kind: 'pills',
        id: `${prefix}scope`,
        label: 'Apply to',
        value: options.scopeMode,
        options: [
          { value: 'all', label: 'All States' },
          { value: 'state', label: stateTitle },
        ],
      });
    }

    if (all.length > 1 && active) {
      controls.push({
        kind: 'pills',
        id: `${prefix}kind`,
        label: 'Style',
        value: active.id,
        options: all.map((d) => ({ value: d.id, label: d.label })),
      });
    }

    if (active) {
      controls.push(
        ...compileSchemaToControls(active.schema, values, { idPrefix: prefix }),
      );
    }

    if (options.includePreviewAction) {
      controls.push({
        kind: 'action',
        id: `${prefix}preview`,
        label: '▶ Preview Transition',
        accent: true,
      });
    }

    return {
      id: options.sectionId,
      title: options.title ?? 'Transition',
      scope: 'scene',
      role: options.role ?? 'transition',
      summary: active ? summarize(active.id, values) : undefined,
      controls,
    };
  };

  return {
    register(def) {
      defs.set(def.id, def);
    },
    list,
    get,
    getDefaults,
    summarize,
    buildInspectorSection,
  };
}
