// Pure Paperclip expression, type-schema, token-bucket, and provenance utilities
// shared across Studio's declarative Lego Inspector and AST mutation router.

import type {
  InspectorControlProvenance,
  InspectorControlValue,
  InspectorQuadValue,
  InspectorTokenSwatch,
} from '@dotwork/stage-protocol';
import type {
  PcEvaluatedNode,
  PcEvaluatedValue,
  PcExpr,
  PcGraphInterface,
  PcInferredProp,
  PcInferredToken,
  PcInferredTypeSchema,
  PcInferredUnionBranch,
  PcInspectedNode,
  PcPrimitiveType,
  PcPropConstraints,
} from './types.ts';

export const HEX_RE = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;
export const CSS_COLOR_OR_GRAD_RE = /^(#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})|(rgba?|hsla?|oklch|linear-gradient|radial-gradient|conic-gradient)\()/i;
export const VAR_RE = /^var\(\s*([a-zA-Z0-9_.-]+)\s*\)$/;
export const MEAS_RE = /^(-?\d+(?:\.\d+)?)\s*(px|rem|em|%|vw|vh|deg|rad|turn|s|ms)$/i;

export type PcInspectableNode = PcEvaluatedNode | PcInspectedNode;

export type PcTokenChipBuckets = {
  colors: InspectorTokenSwatch[];
  lengths: InspectorTokenSwatch[];
  radii: InspectorTokenSwatch[];
};

export function humanizePropName(name: string): string {
  const leaf = name.includes('.') ? name.split('.').pop() ?? name : name;
  return leaf
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .replace(/[_-]+/g, ' ')
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

/** Produce crisp short prefixes for 2-up paired rowGroup number boxes (e.g. `Card Width` -> `W`, `Card Height` -> `H`). */
export function compactRowPrefix(label: string): string {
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

export function isPlainRecord(val: unknown): val is Record<string, unknown> {
  return typeof val === 'object' && val !== null && !Array.isArray(val);
}

/** Convert an evaluated style/prop value back into a lossless Paperclip AST `PcExpr`. */
export function evaluatedValueToPcExpr(val: PcEvaluatedValue): PcExpr {
  if (val.tokenRef) {
    return { kind: 'var', value: { segments: val.tokenRef.split('.').filter(Boolean) } };
  }
  if (val.propRef) {
    return { kind: 'var', value: { segments: val.propRef.split('.').filter(Boolean) } };
  }
  const raw = val.value;
  if (typeof raw === 'number' && Number.isFinite(raw)) {
    return { kind: 'number', value: raw };
  }
  if (typeof raw === 'boolean') {
    return { kind: 'bool', value: raw };
  }
  if (isPlainRecord(raw) && typeof raw.value === 'number' && typeof raw.unit === 'string') {
    return { kind: 'measurement', value: { value: raw.value, unit: raw.unit } };
  }
  const s = String(raw ?? '').trim();
  if (HEX_RE.test(s)) return { kind: 'hexColor', value: s };
  const meas = MEAS_RE.exec(s);
  if (meas) return { kind: 'measurement', value: { value: Number(meas[1]), unit: meas[2]! } };
  if (/^-?\d+(?:\.\d+)?$/.test(s)) return { kind: 'number', value: Number(s) };
  if (/^[a-zA-Z_][a-zA-Z0-9_]*(\.[a-zA-Z_][a-zA-Z0-9_]*)+$/.test(s)) {
    return { kind: 'var', value: { segments: s.split('.') } };
  }
  return { kind: 'str', value: s };
}

/** Overlay `prop.defaultTokenRefs` (e.g. `{"radius": "var(theme.radiusPill)"}`) onto an unoverridden default record. */
export function overlayDefaultTokenRefs(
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

export function isQuadValue(val: unknown): val is InspectorQuadValue {
  return (
    isPlainRecord(val) &&
    'top' in val &&
    'right' in val &&
    'bottom' in val &&
    'left' in val
  );
}

export function parseNumericWithUnit(val: unknown, fallback = 0): { num: number; unit?: string } {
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

export function parseQuadFromValue(val: unknown): InspectorQuadValue {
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

export function resolveSchemaRef(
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

export function unwrapOptionalSchema(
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
          return toPcExpr(
            { top: 0, right: 0, bottom: 0, left: 0 },
            { primitive: 'insets', unit: constraints?.unit ?? 'px' },
          );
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

export function buildUnionBranchRecordExpr(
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

function classifyFallbackCategory(tok: PcInferredToken, strVal: string): string {
  if (tok.category) return tok.category;
  if (tok.inferredType?.kind === 'color' || tok.typeName === 'color' || HEX_RE.test(strVal)) {
    return 'color';
  }
  const isLengthTok =
    tok.typeName === 'length' ||
    tok.inferredType?.kind === 'length' ||
    (tok.inferredType?.kind === 'number' && Boolean(tok.inferredType.unit)) ||
    (MEAS_RE.test(strVal) && /(?:px|rem|em|%)$/i.test(strVal));
  if (isLengthTok && strVal) {
    const lower = tok.name.toLowerCase();
    return lower.includes('radius') || lower.includes('round') ? 'radius' : 'spacing';
  }
  return 'other';
}

/** Bucket visible design tokens by compiler-derived `TokenCategory` (`color`, `radius`, `spacing`/`length`). */
export function extractPcTokenChips(iface: PcGraphInterface | null): PcTokenChipBuckets {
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
    const cat = classifyFallbackCategory(tok, strVal);

    if (cat === 'color') {
      if (CSS_COLOR_OR_GRAD_RE.test(strVal) && !seenColor.has(tok.name)) {
        seenColor.add(tok.name);
        colors.push({ name: tok.name, value: strVal, ref });
      }
      continue;
    }
    if (!strVal) continue;
    if (cat === 'radius') {
      if (!seenRadius.has(tok.name)) {
        seenRadius.add(tok.name);
        radii.push({ name: tok.name, value: strVal, ref });
      }
    } else if (cat === 'spacing' || cat === 'length') {
      if (!seenLen.has(tok.name)) {
        seenLen.add(tok.name);
        lengths.push({ name: tok.name, value: strVal, ref });
      }
    }
  }
  return { colors, lengths, radii };
}

/** Extract all visible color tokens from `PcGraphInterface` as live swatch descriptors. */
export function extractColorTokenSwatches(iface: PcGraphInterface | null): InspectorTokenSwatch[] {
  if (!iface?.tokens?.length) return [];
  const out: InspectorTokenSwatch[] = [];
  const seen = new Set<string>();
  for (const tok of iface.tokens) {
    const raw = tok.value ?? tok.resolvedValue;
    const val = typeof raw === 'string' ? raw.trim() : '';
    const isColorTok =
      tok.category === 'color' ||
      tok.inferredType?.kind === 'color' ||
      tok.typeName === 'color' ||
      CSS_COLOR_OR_GRAD_RE.test(val);
    if (!isColorTok || !CSS_COLOR_OR_GRAD_RE.test(val)) continue;
    const key = `${tok.name}:${val.toLowerCase()}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({
      name: tok.name,
      value: val,
      ref: `var(${tok.refPath ?? tok.name})`,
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
