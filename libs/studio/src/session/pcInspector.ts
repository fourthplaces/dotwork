// Pure, engine-agnostic Paperclip Language Layer adapter for Studio:
// Converts `paperclip::infer` (`PcGraphInterface`, including TypeScript-lite `InferredTypeSchema`
// & `docco` control hints) + `paperclip::eval` / `paperclip::inspect` (`PcEvaluatedNode` / `PcInspectedNode`)
// into declarative Lego-block `InspectorSection[]`, live token swatches/chips, provenance badges,
// Component Palette entries, and invertible `PcMutationOp[]` payloads.

import type {
  CompiledMountArtifact,
  EnginePcStyleSchema,
  InspectorControlProvenance,
  InspectorControlSpec,
  InspectorControlValue,
  InspectorQuadValue,
  InspectorSection,
  InspectorTokenSwatch,
} from '@dotwork/stage-protocol';
import { findStyleSchemaForControl } from '../app/inspector.ts';
import type {
  PcComponentInterface,
  PcEvaluatedNode,
  PcEvaluatedValue,
  PcExpr,
  PcGraphInterface,
  PcInferredProp,
  PcInferredTypeField,
  PcInferredTypeSchema,
  PcInferredUnionBranch,
  PcInspectedNode,
  PcMutationOp,
  PcPrimitiveType,
  PcPropConstraints,
} from './types.ts';

const HEX_RE = /^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i;
const VAR_RE = /^var\(\s*([a-zA-Z0-9_.-]+)\s*\)$/;
const MEAS_RE = /^(-?\d+(?:\.\d+)?)\s*(px|rem|em|%|vw|vh|deg|rad|turn|s|ms)$/i;

type PcTokenChipBuckets = {
  colors: InspectorTokenSwatch[];
  lengths: InspectorTokenSwatch[];
  radii: InspectorTokenSwatch[];
};

function extractPcTokenChips(iface: PcGraphInterface | null): PcTokenChipBuckets {
  const colors: InspectorTokenSwatch[] = [];
  const lengths: InspectorTokenSwatch[] = [];
  const radii: InspectorTokenSwatch[] = [];
  if (!iface?.tokens?.length) return { colors, lengths, radii };
  const seenColor = new Set<string>();
  const seenLen = new Set<string>();
  const seenRadius = new Set<string>();
  for (const tok of iface.tokens) {
    const raw = tok.value ?? tok.resolvedValue;
    const strVal = typeof raw === 'string' ? raw.trim() : typeof raw === 'number' ? String(raw) : '';
    const ref = `var(${tok.refPath ?? tok.name})`;
    if (tok.inferredType?.kind === 'color' || tok.typeName === 'color' || HEX_RE.test(strVal)) {
      if (HEX_RE.test(strVal) && !seenColor.has(tok.name)) {
        seenColor.add(tok.name);
        colors.push({ name: tok.name, value: strVal, ref });
      }
      continue;
    }
    const isLengthTok =
      tok.typeName === 'length' ||
      tok.inferredType?.kind === 'length' ||
      (tok.inferredType?.kind === 'number' && Boolean(tok.inferredType.unit)) ||
      (MEAS_RE.test(strVal) && /(?:px|rem|em|%)$/i.test(strVal));
    if (isLengthTok && strVal) {
      const lower = tok.name.toLowerCase();
      if (lower.includes('radius') || lower.includes('round')) {
        if (!seenRadius.has(tok.name)) {
          seenRadius.add(tok.name);
          radii.push({ name: tok.name, value: strVal, ref });
        }
      } else if (!seenLen.has(tok.name)) {
        seenLen.add(tok.name);
        lengths.push({ name: tok.name, value: strVal, ref });
      }
    }
  }
  return { colors, lengths, radii };
}

export const PC_PROP_PREFIX = 'pc.prop:';
export const PC_ARG_PREFIX = 'pc.arg:';
export const PC_OPTPROP_PREFIX = 'pc.optprop:';
export const PC_OPTARG_PREFIX = 'pc.optarg:';
export const PC_UNIONPROP_PREFIX = 'pc.unionprop:';
export const PC_UNIONARG_PREFIX = 'pc.unionarg:';

export type PcInspectableNode = PcEvaluatedNode | PcInspectedNode;

function humanizePropName(name: string): string {
  const leaf = name.includes('.') ? name.split('.').pop() ?? name : name;
  return leaf
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .replace(/[_-]+/g, ' ')
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

/** Produce crisp short prefixes for 2-up paired rowGroup number boxes (e.g. `Card Width` -> `W`, `Card Height` -> `H`). */
function compactRowPrefix(label: string): string {
  const words = label.trim().split(/\s+/).filter(Boolean);
  const last = (words[words.length - 1] ?? '').toLowerCase();
  const prev = words.length >= 2 ? words[words.length - 2]!.toLowerCase() : '';
  if (last === 'width') return prev === 'min' ? 'Min W' : prev === 'max' ? 'Max W' : 'W';
  if (last === 'height') return prev === 'min' ? 'Min H' : prev === 'max' ? 'Max H' : 'H';
  if (last === 'x' || last === 'y' || last === 'z') return last.toUpperCase();
  if (last === 'top' || last === 'right' || last === 'bottom' || last === 'left') {
    return last[0]!.toUpperCase();
  }
  return (words[words.length - 1] ?? label).slice(0, 4);
}

function isPlainRecord(val: unknown): val is Record<string, unknown> {
  return typeof val === 'object' && val !== null && !Array.isArray(val);
}

/** Overlay `prop.defaultTokenRefs` (e.g. `{"radius": "var(theme.radiusPill)"}`) onto an unoverridden default record. */
function overlayDefaultTokenRefs(
  rec: Record<string, unknown>,
  prop: PcInferredProp | undefined,
  isInheritedDefault: boolean,
): Record<string, unknown> {
  if (!isInheritedDefault || !prop?.defaultTokenRefs) return rec;
  const out: Record<string, unknown> = { ...rec };
  for (const [k, tokRef] of Object.entries(prop.defaultTokenRefs)) {
    if (!k.includes('.')) {
      out[k] = tokRef;
    }
  }
  return out;
}

function isQuadValue(val: unknown): val is InspectorQuadValue {
  return (
    isPlainRecord(val) &&
    'top' in val &&
    'right' in val &&
    'bottom' in val &&
    'left' in val
  );
}

function parseNumericWithUnit(val: unknown, fallback = 0): { num: number; unit?: string } {
  if (typeof val === 'number' && Number.isFinite(val)) return { num: val };
  if (typeof val === 'string') {
    const trimmed = val.trim();
    const m = MEAS_RE.exec(trimmed);
    if (m) {
      const n = Number(m[1]);
      if (Number.isFinite(n)) return { num: n, unit: m[2]!.toLowerCase() };
    }
    const asNum = Number(trimmed);
    if (trimmed !== '' && Number.isFinite(asNum)) return { num: asNum };
  }
  return { num: fallback };
}

function parseQuadFromValue(val: unknown): InspectorQuadValue {
  if (isQuadValue(val)) {
    const normSide = (s: unknown): number | string => {
      if (typeof s === 'number' && Number.isFinite(s)) return s;
      if (typeof s === 'string') {
        const t = s.trim();
        if (VAR_RE.test(t)) return t;
        const m = MEAS_RE.exec(t);
        if (m) return Number(m[1]);
        const n = Number(t);
        if (t !== '' && Number.isFinite(n)) return n;
        return t;
      }
      return 0;
    };
    return {
      top: normSide(val.top),
      right: normSide(val.right),
      bottom: normSide(val.bottom),
      left: normSide(val.left),
    };
  }
  if (typeof val === 'number' && Number.isFinite(val)) {
    return { top: val, right: val, bottom: val, left: val };
  }
  if (typeof val === 'string') {
    const t = val.trim();
    if (VAR_RE.test(t)) return { top: t, right: t, bottom: t, left: t };
    const m = MEAS_RE.exec(t);
    if (m) {
      const n = Number(m[1]);
      return { top: n, right: n, bottom: n, left: n };
    }
  }
  return { top: 0, right: 0, bottom: 0, left: 0 };
}

function resolveSchemaRef(
  schema: PcInferredTypeSchema,
  iface: PcGraphInterface | null,
  depth = 0,
): PcInferredTypeSchema {
  if (depth > 8 || schema.kind !== 'ref' || !iface?.types?.length) return schema;
  const found = iface.types.find(
    (t) => t.name === schema.name || t.qualifiedName === schema.name,
  );
  return found ? resolveSchemaRef(found.schema, iface, depth + 1) : schema;
}

function unwrapOptionalSchema(
  schema: PcInferredTypeSchema,
  iface: PcGraphInterface | null,
): { schema: PcInferredTypeSchema; isOptional: boolean } {
  const resolved = resolveSchemaRef(schema, iface);
  if (resolved.kind === 'optional') {
    return { schema: resolveSchemaRef(resolved.inner, iface), isOptional: true };
  }
  return { schema: resolved, isOptional: false };
}

/** Convert a Studio inspector value into a canonical Paperclip AST `Expr` JSON payload. */
export function toPcExpr(
  value: InspectorControlValue | unknown,
  hint?: { primitive?: PcPrimitiveType; unit?: string },
): PcExpr {
  if (typeof value === 'boolean') {
    return { kind: 'bool', value };
  }
  if (typeof value === 'number' && Number.isFinite(value)) {
    const unit =
      hint?.unit ??
      (hint?.primitive === 'length'
        ? 'px'
        : hint?.primitive === 'percent'
          ? '%'
          : hint?.primitive === 'angle'
            ? 'deg'
            : undefined);
    if (unit) {
      return { kind: 'measurement', value: { value, unit } };
    }
    return { kind: 'number', value };
  }
  if (Array.isArray(value)) {
    return { kind: 'list', value: value.map((item) => toPcExpr(item)) };
  }
  if (isQuadValue(value)) {
    const unit = hint?.unit ?? 'px';
    const sideExpr = (s: number | string): PcExpr => {
      if (typeof s === 'number' && Number.isFinite(s)) {
        return { kind: 'measurement', value: { value: s, unit } };
      }
      return toPcExpr(s, { primitive: 'length', unit });
    };
    return {
      kind: 'map',
      value: [
        ['top', sideExpr(value.top)],
        ['right', sideExpr(value.right)],
        ['bottom', sideExpr(value.bottom)],
        ['left', sideExpr(value.left)],
      ],
    };
  }
  if (isPlainRecord(value)) {
    return {
      kind: 'map',
      value: Object.entries(value)
        .filter(([, v]) => v !== undefined)
        .map(([k, v]) => [k, toPcExpr(v)]),
    };
  }
  if (typeof value === 'string') {
    const trimmed = value.trim();
    const varMatch = VAR_RE.exec(trimmed);
    if (varMatch) {
      return { kind: 'var', value: { segments: varMatch[1]!.split('.') } };
    }
    if (HEX_RE.test(trimmed)) {
      return { kind: 'hexColor', value: trimmed.toLowerCase() };
    }
    if (hint?.primitive === 'length' || hint?.primitive === 'percent' || hint?.primitive === 'angle') {
      const m = MEAS_RE.exec(trimmed);
      if (m) {
        return { kind: 'measurement', value: { value: Number(m[1]), unit: m[2]!.toLowerCase() } };
      }
    }
    return { kind: 'str', value };
  }
  return { kind: 'str', value: String(value ?? '') };
}

/** Synthesize a clean, schema-valid default `PcExpr` for activating optional records or union branches. */
export function synthesizeDefaultExprForSchema(
  rawSchema: PcInferredTypeSchema,
  iface: PcGraphInterface | null,
  constraints?: PcPropConstraints,
  depth = 0,
): PcExpr {
  if (depth > 6) return { kind: 'str', value: '' };
  const schema = resolveSchemaRef(rawSchema, iface);
  switch (schema.kind) {
    case 'primitive':
      switch (schema.primitive) {
        case 'bool':
          return { kind: 'bool', value: false };
        case 'int':
          return { kind: 'number', value: constraints?.min ?? 0 };
        case 'number':
          return { kind: 'number', value: constraints?.min ?? 0 };
        case 'seed':
          return { kind: 'number', value: 42 };
        case 'length':
          return {
            kind: 'measurement',
            value: { value: constraints?.min ?? 0, unit: constraints?.unit ?? 'px' },
          };
        case 'percent':
          return { kind: 'measurement', value: { value: constraints?.min ?? 0, unit: '%' } };
        case 'angle':
          return { kind: 'measurement', value: { value: 0, unit: 'deg' } };
        case 'color':
          return { kind: 'hexColor', value: '#888888' };
        case 'insets':
          return toPcExpr({ top: 0, right: 0, bottom: 0, left: 0 }, { primitive: 'insets', unit: constraints?.unit ?? 'px' });
        case 'vec2':
          return { kind: 'list', value: [{ kind: 'number', value: 0 }, { kind: 'number', value: 0 }] };
        case 'vec3':
          return {
            kind: 'list',
            value: [
              { kind: 'number', value: 0 },
              { kind: 'number', value: 0 },
              { kind: 'number', value: 0 },
            ],
          };
        case 'string':
        case 'asset':
          return { kind: 'str', value: '' };
      }
    case 'enum':
      return { kind: 'str', value: schema.options[0] ?? '' };
    case 'optional':
      return synthesizeDefaultExprForSchema(schema.inner, iface, constraints, depth + 1);
    case 'record':
      return {
        kind: 'map',
        value: schema.fields
          .filter((f) => !f.optional)
          .map((f) => [f.name, synthesizeDefaultExprForSchema(f.schema, iface, f.constraints, depth + 1)]),
      };
    case 'discriminatedUnion': {
      const first = schema.branches[0];
      if (!first) return { kind: 'map', value: [] };
      return buildUnionBranchRecordExpr(schema.discriminator, first, {}, iface, depth + 1);
    }
    case 'array':
      return { kind: 'list', value: [] };
    case 'tuple':
      return {
        kind: 'list',
        value: schema.elements.map((el) => synthesizeDefaultExprForSchema(el, iface, undefined, depth + 1)),
      };
    case 'ref':
      return { kind: 'map', value: [] };
  }
}

function buildUnionBranchRecordExpr(
  discriminator: string,
  branch: PcInferredUnionBranch,
  existingRecord: Record<string, unknown>,
  iface: PcGraphInterface | null,
  depth = 0,
): PcExpr {
  const entries: Array<[string, PcExpr]> = [[discriminator, { kind: 'str', value: branch.tag }]];
  for (const field of branch.fields) {
    if (field.name === discriminator) continue;
    const prev = existingRecord[field.name];
    const resolved = unwrapOptionalSchema(field.schema, iface).schema;
    if (prev !== undefined && prev !== null) {
      const prim = resolved.kind === 'primitive' ? resolved.primitive : undefined;
      entries.push([field.name, toPcExpr(prev, { primitive: prim, unit: field.constraints?.unit })]);
    } else if (!field.optional) {
      entries.push([
        field.name,
        synthesizeDefaultExprForSchema(field.schema, iface, field.constraints, depth + 1),
      ]);
    }
  }
  return { kind: 'map', value: entries };
}

/** Extract all visible color tokens from `PcGraphInterface` as live swatch descriptors. */
export function extractColorTokenSwatches(iface: PcGraphInterface | null): InspectorTokenSwatch[] {
  if (!iface?.tokens?.length) return [];
  const out: InspectorTokenSwatch[] = [];
  const seen = new Set<string>();
  for (const tok of iface.tokens) {
    if (tok.inferredType?.kind !== 'color' && tok.typeName !== 'color') continue;
    const raw = tok.value ?? tok.resolvedValue;
    const hex = typeof raw === 'string' ? raw.trim() : '';
    if (!HEX_RE.test(hex)) continue;
    const key = `${tok.name}:${hex.toLowerCase()}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({
      name: tok.name,
      value: hex,
      ref: `var(${tok.name})`,
    });
  }
  return out;
}

/** Map a `paperclip::eval` `EvaluatedValue` into a concise UI provenance badge descriptor. */
export function describeProvenance(
  ev: PcEvaluatedValue | undefined,
  isInstanceScope: boolean,
): InspectorControlProvenance | undefined {
  if (!ev) return undefined;
  if (ev.tokenRef) {
    const resettable =
      isInstanceScope &&
      (ev.origin.kind === 'instanceArg' ||
        ev.origin.kind === 'elementArg' ||
        ev.origin.kind === 'override');
    return { label: ev.tokenRef, kind: 'token', resettable };
  }
  switch (ev.origin.kind) {
    case 'instanceArg':
    case 'elementArg':
      return { label: 'Override', kind: 'override', resettable: isInstanceScope };
    case 'variantStyle':
      return {
        label: `Variant · ${ev.origin.combo.join(' + ')}`,
        kind: 'variant',
        resettable: false,
      };
    case 'mixin':
      return { label: `Mixin · ${ev.origin.mixinPath}`, kind: 'mixin', resettable: false };
    case 'override':
      return { label: 'Override', kind: 'override', resettable: isInstanceScope };
    case 'propDefault':
      return { label: 'Default', kind: 'default', resettable: false };
    default:
      return undefined;
  }
}

// ── Schema & Legacy Control Compilers ────────────────────────────────────────

function compilePrimitiveToControls(args: {
  id: string;
  label: string;
  primitive: PcPrimitiveType;
  rawVal: unknown;
  defaultVal?: unknown;
  constraints?: PcPropConstraints;
  provenance?: InspectorControlProvenance;
  tokenSwatches: InspectorTokenSwatch[];
  tokenChips: PcTokenChipBuckets;
}): InspectorControlSpec[] {
  const { id, label, primitive, rawVal, defaultVal, constraints, provenance, tokenSwatches, tokenChips } =
    args;
  const ctrlOverride = constraints?.control?.toLowerCase();
  const rowGroup = constraints?.row;

  if (primitive === 'color' || ctrlOverride === 'color') {
    const hex = typeof rawVal === 'string' && HEX_RE.test(rawVal) ? rawVal : '#e8c47a';
    return [
      {
        kind: 'color',
        id,
        label,
        value: hex,
        rowGroup,
        tokenSwatches: tokenSwatches.length > 0 ? tokenSwatches : undefined,
        provenance,
      },
    ];
  }

  if (primitive === 'bool' || ctrlOverride === 'toggle') {
    return [
      {
        kind: 'toggle',
        id,
        label,
        value: Boolean(rawVal),
        rowGroup,
        provenance,
      },
    ];
  }

  if (primitive === 'angle' || ctrlOverride === 'angle') {
    const parsed = parseNumericWithUnit(rawVal, 0);
    return [
      {
        kind: 'angle',
        id,
        label,
        value: parsed.num,
        step: constraints?.step ?? 1,
        rowGroup,
        livePreview: false,
        provenance,
      },
    ];
  }

  if (primitive === 'insets' || ctrlOverride === 'quad') {
    return [
      {
        kind: 'quad',
        id,
        label,
        value: parseQuadFromValue(rawVal),
        min: constraints?.min ?? 0,
        max: constraints?.max ?? 256,
        step: constraints?.step ?? 1,
        unit: constraints?.unit ?? 'px',
        rowGroup,
        livePreview: false,
        tokenChips: tokenChips.lengths.length > 0 ? tokenChips.lengths : undefined,
        provenance,
      },
    ];
  }

  if (primitive === 'vec2' || ctrlOverride === 'vec2') {
    const arr = Array.isArray(rawVal) && rawVal.length >= 2
      ? [Number(rawVal[0]) || 0, Number(rawVal[1]) || 0] as [number, number]
      : [0, 0] as [number, number];
    return [
      {
        kind: 'vec2',
        id,
        label,
        value: arr,
        labels: ['X', 'Y'],
        min: constraints?.min,
        max: constraints?.max,
        step: constraints?.step ?? 1,
        unit: constraints?.unit,
        linkable: true,
        rowGroup,
        livePreview: false,
        provenance,
      },
    ];
  }

  if (primitive === 'vec3') {
    const arr = Array.isArray(rawVal) && rawVal.length >= 3
      ? [Number(rawVal[0]) || 0, Number(rawVal[1]) || 0, Number(rawVal[2]) || 0]
      : [0, 0, 0];
    const rg = rowGroup ?? `vec3:${id}`;
    return ['X', 'Y', 'Z'].map((axis, idx) => ({
      kind: 'number',
      id: `${id}.${idx}`,
      label: `${label} ${axis}`,
      prefix: axis,
      rowGroup: rg,
      value: arr[idx] ?? 0,
      min: constraints?.min,
      max: constraints?.max,
      step: constraints?.step ?? 0.1,
      unit: constraints?.unit,
      livePreview: false,
      provenance: idx === 0 ? provenance : undefined,
    }));
  }

  if (primitive === 'length' || primitive === 'percent' || primitive === 'int' || primitive === 'number' || primitive === 'seed') {
    const isTokenStr = typeof rawVal === 'string' && VAR_RE.test(rawVal.trim());
    const parsed = parseNumericWithUnit(rawVal, 0);
    const num = parsed.num;
    const isInt = primitive === 'int' || primitive === 'seed';
    const hasBounds = typeof constraints?.min === 'number' && typeof constraints?.max === 'number';
    const min =
      typeof constraints?.min === 'number'
        ? constraints.min
        : primitive === 'percent'
          ? 0
          : primitive === 'length'
            ? 0
            : num < 0
              ? Math.floor(num * 2)
              : 0;
    const max =
      typeof constraints?.max === 'number'
        ? constraints.max
        : primitive === 'percent'
          ? 100
          : primitive === 'length'
            ? 512
            : num > 10
              ? Math.ceil(num * 2)
              : num > 1
                ? Math.ceil(num * 2)
                : 1;
    const span = Math.max(0.001, max - min);
    const step =
      typeof constraints?.step === 'number'
        ? constraints.step
        : isInt
          ? 1
          : primitive === 'length'
            ? 1
            : span >= 100
              ? 1
              : span >= 10
                ? 0.1
                : 0.01;
    const unit =
      constraints?.unit ??
      parsed.unit ??
      (primitive === 'length' ? 'px' : primitive === 'percent' ? '%' : undefined);
    const sweet =
      Array.isArray(constraints?.sweet) && constraints!.sweet.length === 2
        ? (constraints!.sweet as [number, number])
        : undefined;

    const preferBox =
      ctrlOverride === 'number' ||
      isTokenStr ||
      (ctrlOverride !== 'slider' &&
        (primitive === 'length' || (isInt && !hasBounds) || Boolean(rowGroup)));

    if (preferBox) {
      const lowerId = `${id} ${label}`.toLowerCase();
      const isRadiusField = lowerId.includes('radius') || lowerId.includes('round');
      const chipsForLength = isRadiusField
        ? tokenChips.radii.length > 0
          ? tokenChips.radii
          : tokenChips.lengths
        : tokenChips.lengths;
      const prefix = rowGroup ? compactRowPrefix(label) : undefined;
      return [
        {
          kind: 'number',
          id,
          label,
          prefix,
          value: isTokenStr ? String(rawVal).trim() : num,
          defaultValue: typeof defaultVal === 'number' ? defaultVal : undefined,
          min: constraints?.min ?? (primitive === 'length' ? 0 : undefined),
          max: constraints?.max,
          step,
          unit,
          units: primitive === 'length' ? ['px', 'rem', '%'] : undefined,
          rowGroup,
          livePreview: false,
          tokenChips:
            primitive === 'length' && chipsForLength.length > 0
              ? chipsForLength
              : undefined,
          provenance,
        },
      ];
    }

      return [
        {
          kind: 'slider',
          id,
          label,
          value: num,
          defaultValue: typeof defaultVal === 'number' ? defaultVal : undefined,
          min,
          max,
          step,
          unit,
          sweetRange: sweet,
          rowGroup,
          livePreview: true,
          provenance,
        },
      ];
  }

  return [
    {
      kind: 'text',
      id,
      label,
      value: rawVal == null ? '' : String(rawVal),
      placeholder: primitive === 'asset' ? 'asset("...")' : undefined,
      rowGroup,
      provenance,
    },
  ];
}

function compileEnumToControl(args: {
  id: string;
  label: string;
  options: string[];
  rawVal: unknown;
  constraints?: PcPropConstraints;
  provenance?: InspectorControlProvenance;
  preferSegmentedByDefault: boolean;
}): InspectorControlSpec {
  const { id, label, options, rawVal, constraints, provenance, preferSegmentedByDefault } = args;
  const current = typeof rawVal === 'string' && options.includes(rawVal) ? rawVal : (options[0] ?? '');
  const mappedOpts = options.map((opt) => ({ value: opt, label: humanizePropName(opt) }));
  const ctrlOverride = constraints?.control?.toLowerCase();
  const rowGroup = constraints?.row;

  const isShort = options.length >= 2 && options.length <= 4 && options.every((o) => o.length <= 12);

  if (ctrlOverride === 'pills') {
    return { kind: 'pills', id, label, value: current, options: mappedOpts, rowGroup };
  }
  if (ctrlOverride === 'segmented' || (ctrlOverride !== 'select' && preferSegmentedByDefault && isShort)) {
    return { kind: 'segmented', id, label, value: current, options: mappedOpts, rowGroup, provenance };
  }
  return { kind: 'select', id, label, value: current, options: mappedOpts, rowGroup, provenance };
}

function compileFieldsToControls(args: {
  fields: PcInferredTypeField[];
  idPrefix: string;
  recordVal: Record<string, unknown>;
  iface: PcGraphInterface | null;
  provenance?: InspectorControlProvenance;
  tokenSwatches: InspectorTokenSwatch[];
  tokenChips: PcTokenChipBuckets;
  depth?: number;
}): InspectorControlSpec[] {
  const { fields, idPrefix, recordVal, iface, provenance, tokenSwatches, tokenChips, depth = 0 } = args;
  if (depth > 4) return [];
  const controls: InspectorControlSpec[] = [];

  for (const field of fields) {
    if (field.constraints?.hidden) continue;
    const fieldId = `${idPrefix}.${field.name}`;
    const label = field.constraints?.label ?? humanizePropName(field.name);
    const val = recordVal[field.name];
    const { schema } = unwrapOptionalSchema(field.schema, iface);

    if (schema.kind === 'primitive') {
      controls.push(
        ...compilePrimitiveToControls({
          id: fieldId,
          label,
          primitive: schema.primitive,
          rawVal: val,
          constraints: field.constraints,
          provenance,
          tokenSwatches,
          tokenChips,
        }),
      );
    } else if (schema.kind === 'enum' && schema.options.length > 0) {
      controls.push(
        compileEnumToControl({
          id: fieldId,
          label,
          options: schema.options,
          rawVal: val,
          constraints: field.constraints,
          provenance,
          preferSegmentedByDefault: true,
        }),
      );
    } else if (schema.kind === 'record') {
      const nestedRec = isPlainRecord(val) ? val : {};
      controls.push(
        ...compileFieldsToControls({
          fields: schema.fields,
          idPrefix: fieldId,
          recordVal: nestedRec,
          iface,
          provenance,
          tokenSwatches,
          tokenChips,
          depth: depth + 1,
        }),
      );
    }
  }
  return controls;
}

function inferredPropToLegacyControl(
  prop: PcInferredProp,
  evalVal: PcEvaluatedValue | undefined,
  isInstanceScope: boolean,
  tokenSwatches: InspectorTokenSwatch[],
  tokenChips: PcTokenChipBuckets,
): InspectorControlSpec[] {
  const id = `${isInstanceScope ? PC_ARG_PREFIX : PC_PROP_PREFIX}${prop.name}`;
  const label = prop.constraints?.label ?? prop.label ?? humanizePropName(prop.name);
  const rawVal = evalVal !== undefined ? evalVal.value : prop.defaultValue;
  const provenance = describeProvenance(evalVal, isInstanceScope);
  const t = prop.inferredType;
  if (!t || typeof t.kind !== 'string') return [];

  if (t.kind === 'color') {
    return compilePrimitiveToControls({
      id,
      label,
      primitive: 'color',
      rawVal,
      defaultVal: prop.defaultValue,
      constraints: prop.constraints,
      provenance,
      tokenSwatches,
      tokenChips,
    });
  }

  if (t.kind === 'boolean' || t.kind === 'bool') {
    return compilePrimitiveToControls({
      id,
      label,
      primitive: 'bool',
      rawVal,
      defaultVal: prop.defaultValue,
      constraints: prop.constraints,
      provenance,
      tokenSwatches,
      tokenChips,
    });
  }

  if (t.kind === 'enum' && Array.isArray(t.options) && t.options.length > 0) {
    return [
      compileEnumToControl({
        id,
        label,
        options: t.options,
        rawVal,
        constraints: prop.constraints,
        provenance,
        preferSegmentedByDefault: false,
      }),
    ];
  }

  if (t.kind === 'angle') {
    return compilePrimitiveToControls({
      id,
      label,
      primitive: 'angle',
      rawVal,
      defaultVal: prop.defaultValue,
      constraints: prop.constraints,
      provenance,
      tokenSwatches,
      tokenChips,
    });
  }

  if (t.kind === 'vec2') {
    return compilePrimitiveToControls({
      id,
      label,
      primitive: 'vec2',
      rawVal,
      defaultVal: prop.defaultValue,
      constraints: prop.constraints,
      provenance,
      tokenSwatches,
      tokenChips,
    });
  }

  if (t.kind === 'vec3') {
    return compilePrimitiveToControls({
      id,
      label,
      primitive: 'vec3',
      rawVal,
      defaultVal: prop.defaultValue,
      constraints: prop.constraints,
      provenance,
      tokenSwatches,
      tokenChips,
    });
  }

  if (t.kind === 'number' || t.kind === 'length') {
    const unit = prop.constraints?.unit ?? ('unit' in t && t.unit ? t.unit : undefined);
    // Keep legacy scalar numbers as sliders unless `@control("number")` or `@row(...)` is set
    return compilePrimitiveToControls({
      id,
      label,
      primitive: t.kind === 'length' && prop.constraints?.control === 'number' ? 'length' : 'number',
      rawVal,
      defaultVal: prop.defaultValue,
      constraints: { ...prop.constraints, unit },
      provenance,
      tokenSwatches,
      tokenChips,
    });
  }

  if (t.kind === 'string' || t.kind === 'asset') {
    return compilePrimitiveToControls({
      id,
      label,
      primitive: t.kind,
      rawVal,
      defaultVal: prop.defaultValue,
      constraints: prop.constraints,
      provenance,
      tokenSwatches,
      tokenChips,
    });
  }

  return [];
}

/** Find the matching `PcComponentInterface` for a selected node or component tag. */
export function findComponentForSelection(
  iface: PcGraphInterface | null,
  evaluated: PcInspectableNode | null,
  selectedLabel?: string | null,
): { component: PcComponentInterface; isInstanceScope: boolean } | null {
  if (!iface?.components?.length) return null;
  if (evaluated) {
    const tagOrRef =
      ('componentRef' in evaluated && evaluated.componentRef) ? evaluated.componentRef : evaluated.tag;
    const byTag = iface.components.find((c) => c.name === tagOrRef || c.name === evaluated.tag);
    if (byTag) {
      const isInstance =
        ('kind' in evaluated && evaluated.kind === 'instance') ||
        (Boolean(evaluated.sourceId) && evaluated.sourceId !== byTag.rootSourceId);
      return { component: byTag, isInstanceScope: isInstance };
    }
  }
  if (selectedLabel) {
    const lower = selectedLabel.toLowerCase();
    const byName = iface.components.find(
      (c) => c.name.toLowerCase() === lower || (c.label && c.label.toLowerCase() === lower),
    );
    if (byName) return { component: byName, isInstanceScope: false };
  }
  return null;
}

/**
 * Build declarative Paperclip prop `InspectorSection[]` for the selected component or instance,
 * compiling `InferredTypeSchema` (primitives, enums, records, optional records, discriminated unions)
 * and `docco` control hints into Slice 3 Lego blocks.
 */
export function buildPcInspectorSections(
  iface: PcGraphInterface | null,
  evaluated: PcInspectableNode | null,
  options?: {
    selectedLabel?: string | null;
    existingControlIds?: Set<string>;
  },
): InspectorSection[] {
  const match = findComponentForSelection(iface, evaluated, options?.selectedLabel);
  const propsList = match?.component.props ?? [];
  if (!match || propsList.length === 0) return [];

  const tokenSwatches = extractColorTokenSwatches(iface);
  const tokenChips = extractPcTokenChips(iface);
  const scope = match.isInstanceScope ? 'entity' : 'scene';
  const targetId = evaluated?.sourceId ?? match.component.name;
  const basePrefix = match.isInstanceScope ? PC_ARG_PREFIX : PC_PROP_PREFIX;
  const optPrefix = match.isInstanceScope ? PC_OPTARG_PREFIX : PC_OPTPROP_PREFIX;
  const unionPrefix = match.isInstanceScope ? PC_UNIONARG_PREFIX : PC_UNIONPROP_PREFIX;

  const defaultSectionTitle = match.isInstanceScope
    ? `${match.component.name} Props`
    : 'Component Props';
  const groupedControls = new Map<string, InspectorControlSpec[]>();
  const structuredSections: InspectorSection[] = [];

  const pushGrouped = (groupName: string, ctrls: InspectorControlSpec[]) => {
    if (ctrls.length === 0) return;
    const list = groupedControls.get(groupName) ?? [];
    list.push(...ctrls);
    groupedControls.set(groupName, list);
  };

  for (const prop of propsList) {
    if (prop.constraints?.hidden) continue;
    if (
      options?.existingControlIds?.has(prop.name) ||
      options?.existingControlIds?.has(`param:${prop.name}`)
    ) {
      continue;
    }

    const evalVal = evaluated?.args?.[prop.name];
    const isInheritedDefault = !evalVal || evalVal.origin.kind === 'propDefault';
    const rawVal = evalVal !== undefined ? evalVal.value : prop.defaultValue;
    const provenance = describeProvenance(evalVal, match.isInstanceScope);
    const label = prop.constraints?.label ?? prop.label ?? humanizePropName(prop.name);
    const groupTitle = prop.constraints?.group ?? defaultSectionTitle;

    if (prop.typeSchema) {
      const unwrapped = unwrapOptionalSchema(prop.typeSchema, iface);
      const schema = unwrapped.schema;
      const isOptionalProp = Boolean(prop.optional) || unwrapped.isOptional;

      // Structured Record -> dedicated collapsible or Framer-style progressive optional section
      if (schema.kind === 'record') {
        const isActive = isPlainRecord(rawVal);
        const recVal = isActive ? overlayDefaultTokenRefs(rawVal, prop, isInheritedDefault) : {};
        structuredSections.push({
          id: `pc.props.${match.component.name}.${prop.name}`,
          title: label,
          scope,
          role: 'inputs',
          targetId,
          optional: isOptionalProp
            ? {
                active: isActive,
                controlId: `${optPrefix}${prop.name}`,
                addLabel: label,
              }
            : undefined,
          controls:
            !isOptionalProp || isActive
              ? compileFieldsToControls({
                  fields: schema.fields,
                  idPrefix: `${basePrefix}${prop.name}`,
                  recordVal: recVal,
                  iface,
                  provenance,
                  tokenSwatches,
                  tokenChips,
                })
              : [],
        });
        continue;
      }

      // Discriminated Union -> discriminator segmented/select + active branch fields only!
      if (schema.kind === 'discriminatedUnion' && schema.branches.length > 0) {
        const isActive = isPlainRecord(rawVal);
        const recVal = isActive ? overlayDefaultTokenRefs(rawVal, prop, isInheritedDefault) : {};
        const currentTagRaw = recVal[schema.discriminator];
        const activeBranch =
          schema.branches.find((b) => b.tag === currentTagRaw) ?? schema.branches[0]!;
        const branchOptions = schema.branches.map((b) => b.tag);

        const unionControls: InspectorControlSpec[] = [];
        if (!isOptionalProp || isActive) {
          unionControls.push(
            compileEnumToControl({
              id: `${unionPrefix}${prop.name}:${schema.discriminator}`,
              label: humanizePropName(schema.discriminator),
              options: branchOptions,
              rawVal: activeBranch.tag,
              constraints: prop.constraints,
              provenance,
              preferSegmentedByDefault: true,
            }),
          );
          const branchFields = activeBranch.fields.filter((f) => f.name !== schema.discriminator);
          unionControls.push(
            ...compileFieldsToControls({
              fields: branchFields,
              idPrefix: `${basePrefix}${prop.name}`,
              recordVal: recVal,
              iface,
              provenance,
              tokenSwatches,
              tokenChips,
            }),
          );
        }

        structuredSections.push({
          id: `pc.props.${match.component.name}.${prop.name}`,
          title: label,
          scope,
          role: 'inputs',
          targetId,
          optional: isOptionalProp
            ? {
                active: isActive,
                controlId: `${optPrefix}${prop.name}`,
                addLabel: label,
              }
            : undefined,
          controls: unionControls,
        });
        continue;
      }

      // Primitive via TypeSchema
      if (schema.kind === 'primitive') {
        const effectiveRawVal =
          schema.primitive === 'insets' && isPlainRecord(rawVal)
            ? overlayDefaultTokenRefs(rawVal, prop, isInheritedDefault)
            : isInheritedDefault && prop.defaultToken
              ? `var(${prop.defaultToken})`
              : rawVal;
        pushGrouped(
          groupTitle,
          compilePrimitiveToControls({
            id: `${basePrefix}${prop.name}`,
            label,
            primitive: schema.primitive,
            rawVal: effectiveRawVal,
            defaultVal: prop.defaultValue,
            constraints: prop.constraints,
            provenance,
            tokenSwatches,
            tokenChips,
          }),
        );
        continue;
      }

      // Enum via TypeSchema
      if (schema.kind === 'enum' && schema.options.length > 0) {
        pushGrouped(groupTitle, [
          compileEnumToControl({
            id: `${basePrefix}${prop.name}`,
            label,
            options: schema.options,
            rawVal,
            constraints: prop.constraints,
            provenance,
            preferSegmentedByDefault: true,
          }),
        ]);
        continue;
      }
    }

    // Legacy inferredType path (backward-compatible for files without explicit TypeExpr)
    pushGrouped(
      groupTitle,
      inferredPropToLegacyControl(prop, evalVal, match.isInstanceScope, tokenSwatches, tokenChips),
    );
  }

  const sections: InspectorSection[] = [];
  for (const [title, controls] of groupedControls.entries()) {
    const slug = title === defaultSectionTitle ? '' : `.${title.toLowerCase().replace(/\s+/g, '_')}`;
    sections.push({
      id: `pc.props.${match.component.name}${slug}`,
      title,
      scope,
      role: 'inputs',
      targetId,
      controls,
    });
  }
  sections.push(...structuredSections);
  return sections;
}

/** Enrich any engine-emitted color controls across existing sections with live `theme.pc` token swatches. */
export function enrichSectionsWithTokenSwatches(
  sections: InspectorSection[],
  swatches: InspectorTokenSwatch[],
): InspectorSection[] {
  if (swatches.length === 0) return sections;
  return sections.map((sec) => ({
    ...sec,
    controls: sec.controls.map((ctrl) =>
      ctrl.kind === 'color' && (!ctrl.tokenSwatches || ctrl.tokenSwatches.length === 0)
        ? { ...ctrl, tokenSwatches: swatches }
        : ctrl,
    ),
  }));
}

export type ComponentPaletteItem = {
  id: string;
  componentName: string;
  label: string;
  propCount: number;
  variantCount: number;
};

/** Extract reusable `public component` entries for Studio's generic Left Sidebar Component Palette. */
export function buildComponentPaletteItems(
  iface: PcGraphInterface | null,
): ComponentPaletteItem[] {
  if (!iface?.components?.length) return [];
  return iface.components
    .filter((c) => c.isPublic && !c.isDocumentRoot)
    .map((c) => ({
      id: `comp:${c.file}:${c.name}`,
      componentName: c.name,
      label: c.label ?? c.name,
      propCount: c.props?.length ?? 0,
      variantCount: c.variants?.length ?? 0,
    }));
}

// ── Schema Lookup for Type-Aware Mutations ───────────────────────────────────

function lookupPropAndFieldHint(
  iface: PcGraphInterface | null | undefined,
  componentName: string | null | undefined,
  propName: string,
  subPath: string[],
  currentRecord?: unknown,
): { prop?: PcInferredProp; primitive?: PcPrimitiveType; unit?: string } {
  if (!iface?.components?.length || !componentName) return {};
  const comp = iface.components.find((c) => c.name === componentName);
  const prop = comp?.props?.find((p) => p.name === propName);
  if (!prop) return {};
  if (!prop.typeSchema) {
    const prim: PcPrimitiveType | undefined =
      prop.inferredType.kind === 'length'
        ? 'length'
        : prop.inferredType.kind === 'angle'
          ? 'angle'
          : prop.inferredType.kind === 'color'
            ? 'color'
            : undefined;
    return { prop, primitive: prim, unit: prop.constraints?.unit };
  }

  let cur = unwrapOptionalSchema(prop.typeSchema, iface).schema;
  let constraints: PcPropConstraints | undefined = prop.constraints;
  let curVal: unknown = currentRecord;

  for (const seg of subPath) {
    if (cur.kind === 'record') {
      const f = cur.fields.find((x) => x.name === seg);
      if (!f) break;
      cur = unwrapOptionalSchema(f.schema, iface).schema;
      constraints = f.constraints;
      curVal = isPlainRecord(curVal) ? curVal[seg] : undefined;
    } else if (cur.kind === 'discriminatedUnion') {
      const tag = isPlainRecord(curVal) ? curVal[cur.discriminator] : undefined;
      const branch =
        cur.branches.find((b) => b.tag === tag) ??
        cur.branches.find((b) => b.fields.some((f) => f.name === seg));
      const f = branch?.fields.find((x) => x.name === seg);
      if (!f) break;
      cur = unwrapOptionalSchema(f.schema, iface).schema;
      constraints = f.constraints;
      curVal = isPlainRecord(curVal) ? curVal[seg] : undefined;
    } else {
      break;
    }
  }

  return {
    prop,
    primitive: cur.kind === 'primitive' ? cur.primitive : undefined,
    unit: constraints?.unit,
  };
}

export type PcControlMutationContext = {
  elementId?: string | null;
  componentName?: string | null;
  iface?: PcGraphInterface | null;
  node?: PcInspectableNode | null;
  variantCombo?: string[];
  styleSchema?: EnginePcStyleSchema | null;
};

/**
 * Translate any `pc.*` inspector control edit (engine-registered style schema controls,
 * `pc.prop:*`, `pc.arg:*`, `pc.optprop:*`, `pc.optarg:*`, `pc.unionprop:*`, `pc.unionarg:*`)
 * into atomic `PcMutationOp[]`.
 */
export function buildPcControlMutations(
  controlId: string,
  value: InspectorControlValue,
  context: PcControlMutationContext,
): PcMutationOp[] {
  // 1. Engine-registered structured Paperclip style schema controls
  const styleSchema =
    (context.styleSchema?.ownsControl(controlId) ? context.styleSchema : null) ??
    findStyleSchemaForControl(controlId, context.iface?.target);
  if (styleSchema && context.elementId) {
    return styleSchema.buildMutations(controlId, value, {
      elementId: context.elementId,
      node: context.node ?? null,
      variantCombo: context.variantCombo,
    });
  }

  const iface = context.iface ?? null;

  // 2. Framer-style optional record prop add / remove (`border?: Border`)
  if (controlId.startsWith(PC_OPTPROP_PREFIX) && context.componentName) {
    const propName = controlId.slice(PC_OPTPROP_PREFIX.length);
    if (!value) {
      return [{ op: 'clearPropDefault', component: context.componentName, prop: propName }];
    }
    const { prop } = lookupPropAndFieldHint(iface, context.componentName, propName, []);
    const expr = prop?.typeSchema
      ? synthesizeDefaultExprForSchema(prop.typeSchema, iface, prop.constraints)
      : ({ kind: 'map', value: [] } as PcExpr);
    return [{ op: 'setPropDefault', component: context.componentName, prop: propName, value: expr }];
  }

  if (controlId.startsWith(PC_OPTARG_PREFIX) && context.elementId) {
    const argName = controlId.slice(PC_OPTARG_PREFIX.length);
    if (!value) {
      return [{ op: 'removeElementArg', elementId: context.elementId, arg: argName }];
    }
    const { prop } = lookupPropAndFieldHint(iface, context.componentName, argName, []);
    const expr = prop?.typeSchema
      ? synthesizeDefaultExprForSchema(prop.typeSchema, iface, prop.constraints)
      : ({ kind: 'map', value: [] } as PcExpr);
    return [{ op: 'setElementArg', elementId: context.elementId, arg: argName, value: expr }];
  }

  // 3. Discriminated Union atomic branch switch (preserving shared fields like `gap`!)
  if (controlId.startsWith(PC_UNIONPROP_PREFIX) && context.componentName) {
    const rest = controlId.slice(PC_UNIONPROP_PREFIX.length);
    const [propName, discriminator] = rest.split(':');
    if (!propName || !discriminator) return [];
    const targetTag = String(value);
    const { prop } = lookupPropAndFieldHint(iface, context.componentName, propName, []);
    const unwrapped = prop?.typeSchema ? unwrapOptionalSchema(prop.typeSchema, iface).schema : null;
    if (unwrapped?.kind === 'discriminatedUnion') {
      const branch = unwrapped.branches.find((b) => b.tag === targetTag);
      if (branch) {
        const curEv = context.node?.args?.[propName];
        const isInherited = !curEv || curEv.origin.kind === 'propDefault';
        const curRaw = curEv?.value ?? prop?.defaultValue;
        const existingRec = isPlainRecord(curRaw)
          ? overlayDefaultTokenRefs(curRaw, prop, isInherited)
          : {};
        const expr = buildUnionBranchRecordExpr(discriminator, branch, existingRec, iface);
        return [{ op: 'setPropDefault', component: context.componentName, prop: propName, value: expr }];
      }
    }
    return [
      {
        op: 'setPropDefaultSubKey',
        component: context.componentName,
        prop: propName,
        path: [discriminator],
        value: { kind: 'str', value: targetTag },
      },
    ];
  }

  if (controlId.startsWith(PC_UNIONARG_PREFIX) && context.elementId) {
    const rest = controlId.slice(PC_UNIONARG_PREFIX.length);
    const [argName, discriminator] = rest.split(':');
    if (!argName || !discriminator) return [];
    const targetTag = String(value);
    const { prop } = lookupPropAndFieldHint(iface, context.componentName, argName, []);
    const unwrapped = prop?.typeSchema ? unwrapOptionalSchema(prop.typeSchema, iface).schema : null;
    if (unwrapped?.kind === 'discriminatedUnion') {
      const branch = unwrapped.branches.find((b) => b.tag === targetTag);
      if (branch) {
        const curEv = context.node?.args?.[argName];
        const isInherited = !curEv || curEv.origin.kind === 'propDefault';
        const curRaw = curEv?.value ?? prop?.defaultValue;
        const existingRec = isPlainRecord(curRaw)
          ? overlayDefaultTokenRefs(curRaw, prop, isInherited)
          : {};
        const expr = buildUnionBranchRecordExpr(discriminator, branch, existingRec, iface);
        return [{ op: 'setElementArg', elementId: context.elementId, arg: argName, value: expr }];
      }
    }
    return [
      {
        op: 'setElementArg',
        elementId: context.elementId,
        arg: argName,
        path: [discriminator],
        value: { kind: 'str', value: targetTag },
      },
    ];
  }

  // 4. Component instance arg (top-level or nested dot-path `card.padding` / `badge.tone`)
  if (controlId.startsWith(PC_ARG_PREFIX) && context.elementId) {
    const full = controlId.slice(PC_ARG_PREFIX.length);
    const segments = full.split('.');
    const arg = segments[0]!;
    const path = segments.slice(1);
    const argEv = context.node?.args?.[arg];
    const curVal = argEv?.value;
    const hint = lookupPropAndFieldHint(iface, context.componentName, arg, path, curVal);
    const expr = toPcExpr(value, hint);

    // If editing a nested sub-key on an instance that has NOT yet overridden the parent record arg
    // (i.e. currently inheriting `propDefault`), seed the full record with all sibling default fields
    // so we NEVER drop required sibling fields (e.g. `BadgeStyle.radius`)!
    const hasLocalInstanceOverride =
      argEv?.origin.kind === 'instanceArg' ||
      argEv?.origin.kind === 'elementArg' ||
      argEv?.origin.kind === 'override';
    if (path.length === 1 && !hasLocalInstanceOverride && hint.prop?.typeSchema) {
      const unwrapped = unwrapOptionalSchema(hint.prop.typeSchema, iface).schema;
      const rawBaseRec = isPlainRecord(curVal)
        ? curVal
        : isPlainRecord(hint.prop.defaultValue)
          ? hint.prop.defaultValue
          : {};
      const baseRec = overlayDefaultTokenRefs(rawBaseRec, hint.prop, true);
      if (unwrapped.kind === 'record') {
        const entries: Array<[string, PcExpr]> = [];
        for (const f of unwrapped.fields) {
          if (f.name === path[0]) {
            entries.push([f.name, expr]);
          } else {
            const prev = baseRec[f.name];
            const fSchema = unwrapOptionalSchema(f.schema, iface).schema;
            if (prev !== undefined && prev !== null) {
              const prim = fSchema.kind === 'primitive' ? fSchema.primitive : undefined;
              entries.push([f.name, toPcExpr(prev, { primitive: prim, unit: f.constraints?.unit })]);
            } else if (!f.optional) {
              entries.push([f.name, synthesizeDefaultExprForSchema(f.schema, iface, f.constraints)]);
            }
          }
        }
        return [
          {
            op: 'setElementArg',
            elementId: context.elementId,
            arg,
            value: { kind: 'map', value: entries },
          },
        ];
      }
      if (unwrapped.kind === 'discriminatedUnion') {
        const tag = baseRec[unwrapped.discriminator];
        const branch =
          unwrapped.branches.find((b) => b.tag === tag) ?? unwrapped.branches[0];
        if (branch) {
          const patched = { ...baseRec, [path[0]!]: value };
          const mapExpr = buildUnionBranchRecordExpr(
            unwrapped.discriminator,
            branch,
            patched,
            iface,
          );
          return [
            {
              op: 'setElementArg',
              elementId: context.elementId,
              arg,
              value: mapExpr,
            },
          ];
        }
      }
    }

    return [
      {
        op: 'setElementArg',
        elementId: context.elementId,
        arg,
        ...(path.length > 0 ? { path } : {}),
        value: expr,
      },
    ];
  }

  // 5. Component prop default (top-level or nested dot-path via `setPropDefaultSubKey`)
  if (controlId.startsWith(PC_PROP_PREFIX) && context.componentName) {
    const full = controlId.slice(PC_PROP_PREFIX.length);
    const segments = full.split('.');
    const prop = segments[0]!;
    const path = segments.slice(1);
    const curVal = context.node?.args?.[prop]?.value;
    const hint = lookupPropAndFieldHint(iface, context.componentName, prop, path, curVal);
    const expr = toPcExpr(value, hint);
    if (path.length > 0) {
      return [
        {
          op: 'setPropDefaultSubKey',
          component: context.componentName,
          prop,
          path,
          value: expr,
        },
      ];
    }
    return [{ op: 'setPropDefault', component: context.componentName, prop, value: expr }];
  }

  return [];
}

/** Translate a single `pc.prop:*` or `pc.arg:*` control edit into an invertible `PcMutationOp`. */
export function buildPcControlMutation(
  controlId: string,
  value: InspectorControlValue,
  context: PcControlMutationContext,
): PcMutationOp | null {
  return buildPcControlMutations(controlId, value, context)[0] ?? null;
}

/** Translate a provenance reset click on any `pc.*` control into atomic `PcMutationOp[]`. */
export function buildPcResetMutations(
  controlId: string,
  context: {
    elementId?: string | null;
    node?: PcInspectableNode | null;
    variantCombo?: string[];
    styleSchema?: EnginePcStyleSchema | null;
    targetId?: string | null;
  },
): PcMutationOp[] {
  const styleSchema =
    (context.styleSchema?.ownsControl(controlId) ? context.styleSchema : null) ??
    findStyleSchemaForControl(controlId, context.targetId);
  if (styleSchema && context.elementId) {
    return styleSchema.buildResetMutations(controlId, {
      elementId: context.elementId,
      node: context.node ?? null,
      variantCombo: context.variantCombo,
    });
  }
  if (controlId.startsWith(PC_ARG_PREFIX) && context.elementId) {
    const full = controlId.slice(PC_ARG_PREFIX.length);
    const segments = full.split('.');
    const arg = segments[0]!;
    const path = segments.slice(1);
    return [
      {
        op: 'removeElementArg',
        elementId: context.elementId,
        arg,
        ...(path.length > 0 ? { path } : {}),
      },
    ];
  }
  return [];
}

/** Translate a provenance reset click on a `pc.arg:*` control into `RemoveElementArg`. */
export function buildPcResetMutation(
  controlId: string,
  context: { elementId?: string | null; node?: PcInspectableNode | null; variantCombo?: string[] },
): PcMutationOp | null {
  return buildPcResetMutations(controlId, context)[0] ?? null;
}

/** Build an invertible `InsertChildElement` op to instantiate a reusable component from the Palette. */
export function buildInsertComponentOp(
  parentId: string,
  componentName: string,
  options?: { namespace?: string | null; alias?: string; args?: Array<[string, PcExpr]> },
): PcMutationOp {
  return {
    op: 'insertChildElement',
    parentId,
    element: {
      id: '',
      ...(options?.namespace ? { namespace: options.namespace } : {}),
      tag: componentName,
      name: options?.alias ?? null,
      args: options?.args ?? [],
      styles: [],
      overrides: [],
      children: [],
    },
  };
}

/**
 * Build target-agnostic `InspectorSection[]` for a mounted cross-target component:
 * - Outer scope (`isDrilledIn = false`): edits call-site args in the parent `.pc` (`PC_ARG_PREFIX`).
 * - Inner scope (`isDrilledIn = true`): edits component defaults in the child `.pc` (`PC_PROP_PREFIX`)
 *   and flags any prop currently overridden at the outer call site with `"Overridden at call site"`
 *   so drill-in edits never mysteriously appear to do nothing!
 */
export function buildMountedInterfaceSections(
  artifact: CompiledMountArtifact,
  callSiteArgs: Record<string, unknown>,
  isDrilledIn: boolean,
  tokenSwatches: InspectorTokenSwatch[] = [],
): InspectorSection[] {
  const params = artifact.interface.params ?? [];
  if (params.length === 0) return [];
  const controls: InspectorControlSpec[] = [];

  for (const p of params) {
    const hasCallSiteOverride = Object.prototype.hasOwnProperty.call(callSiteArgs, p.name);
    const val = hasCallSiteOverride ? callSiteArgs[p.name] : p.default;
    const label =
      typeof p.constraints?.['label'] === 'string'
        ? (p.constraints['label'] as string)
        : humanizePropName(p.name);
    const id = `${isDrilledIn ? PC_PROP_PREFIX : PC_ARG_PREFIX}${p.name}`;
    const provenance: InspectorControlProvenance | undefined = isDrilledIn
      ? hasCallSiteOverride
        ? { label: 'Overridden at call site', kind: 'override', resettable: true }
        : { label: 'Default', kind: 'default', resettable: false }
      : hasCallSiteOverride
        ? { label: 'Override', kind: 'override', resettable: true }
        : { label: 'Default', kind: 'default', resettable: false };

    const rawOptions = Array.isArray(p.constraints?.['options'])
      ? (p.constraints!['options'] as unknown[]).filter((o): o is string => typeof o === 'string')
      : p.name === 'scene' && Array.isArray(artifact.interface.scenes) && artifact.interface.scenes.length > 0
        ? artifact.interface.scenes
        : null;

    if (p.paramType === 'color' || typeof p.constraints?.['role'] === 'string') {
      controls.push({
        id,
        label,
        kind: 'color',
        value: typeof val === 'string' ? val : '#ffffff',
        tokenSwatches: tokenSwatches.length > 0 ? tokenSwatches : undefined,
        provenance,
      });
    } else if (rawOptions && rawOptions.length > 0) {
      controls.push(
        compileEnumToControl({
          id,
          label,
          options: rawOptions,
          rawVal: val,
          constraints: {
            control:
              typeof p.constraints?.['control'] === 'string'
                ? (p.constraints['control'] as string)
                : undefined,
          },
          provenance,
          preferSegmentedByDefault: true,
        }),
      );
    } else if (p.paramType === 'bool' || p.paramType === 'boolean') {
      controls.push({
        id,
        label,
        kind: 'toggle',
        value: Boolean(val),
        provenance,
      });
    } else if (p.paramType === 'number') {
      const range = Array.isArray(p.constraints?.['range'])
        ? (p.constraints!['range'] as number[])
        : null;
      const min = range && typeof range[0] === 'number' ? range[0] : 0;
      const max = range && typeof range[1] === 'number' ? range[1] : 100;
      const step = typeof p.constraints?.['step'] === 'number' ? (p.constraints['step'] as number) : 0.01;
      controls.push({
        id,
        label,
        kind: 'slider',
        value: typeof val === 'number' ? val : min,
        min,
        max,
        step,
        livePreview: true,
        provenance,
      });
    } else {
      controls.push({
        id,
        label,
        kind: 'text',
        value: val === undefined || val === null ? '' : String(val),
        provenance,
      });
    }
  }

  const category = artifact.capabilities.categoryLabel ?? artifact.targetId;
  return [
    {
      id: `mount-interface:${artifact.artifactKey.componentName}`,
      title: isDrilledIn
        ? `${artifact.artifactKey.componentName} · ${category}`
        : `Mounted ${category} · ${artifact.artifactKey.componentName}`,
      scope: isDrilledIn ? 'scene' : 'entity',
      controls,
    },
  ];
}
