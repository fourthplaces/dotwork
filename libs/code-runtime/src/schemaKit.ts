// Typed `schema.json` -> Inspector sections, `engine.d.ts`, and `aiManifest` synthesis.
// Lets any vibe-coded custom engine declare elements & typed args once in `schema.json`
// and immediately get Inspector controls, TypeScript autocomplete, LSP validation, and AI docs.

import type {
  EngineAiManifest,
  InspectorControlSpec,
  InspectorControlValue,
  InspectorSection,
  InspectorTokenSwatch,
  PcEvaluatedNode,
  PcGraphInterface,
  PcInspectedNode,
  PcMutationOp,
  EnginePcStyleSchema,
} from '@dotwork/stage-protocol';

export interface EngineArgSpec {
  name: string;
  label?: string;
  type?: 'number' | 'color' | 'string' | 'boolean' | 'length' | 'angle' | 'enum' | 'vec2' | 'any';
  default?: unknown;
  min?: number;
  max?: number;
  step?: number;
  sweetRange?: [number, number];
  options?: string[];
  unit?: string;
  prefix?: string;
  group?: string;
  rowGroup?: string;
  display?: 'slider' | 'box' | 'select' | 'pills' | 'segmented';
  placeholder?: string;
  doc?: string;
  required?: boolean;
}

export interface EngineElementSchema {
  tag?: string;
  name?: string;
  description?: string;
  doc?: string;
  allowedArgs?: string[];
  args?: EngineArgSpec[];
  strictArgs?: boolean;
  children?: 'any' | 'none' | string[];
  /** Hide this backing override/plumbing element from the Layers tree when virtual sub-layers are active. */
  hiddenInLayers?: boolean;
}

export interface EngineTriggerSchema {
  kind: string;
  example?: string;
  description?: string;
}

export interface EnginePipelineClarifierSpec {
  id: string;
  when?: string;
  question: string;
  options?: string[];
}

export interface EnginePipelineSpec {
  label?: string;
  description?: string;
  platforms?: Array<'web' | 'ios' | 'android' | 'macos' | string>;
  intentTags?: string[];
  doodleSemantics?: string;
  clarifiers?: EnginePipelineClarifierSpec[];
  supportsDoodleInput?: boolean;
  supportsMotionArrows?: boolean;
  supportsLayerSlicing?: boolean;
  supportsPrivateDrafts?: boolean;
  promptGuide?: string;
}

export interface EngineTargetSchema {
  id?: string;
  target?: string;
  label?: string;
  description?: string;
  runtime?: 'portable-gpu' | 'web-dom' | 'native-ui' | 'platform-adapter';
  runtimeKind?: 'portable-gpu' | 'web-dom' | 'native-ui' | 'platform-adapter';
  /** Preferred web rendering surface mode (`'2d'` default, `'webgl2'`, `'webgpu'`, `'dom'`, `'custom'`). */
  surface?: '2d' | 'webgl2' | 'webgpu' | 'dom' | 'custom';
  /** Wrapper canvas layer placement (`'underlay'` behind HTML, `'overlay'` over HTML with pointer-events: none, or `'both'`). */
  layer?: 'underlay' | 'overlay' | 'both';
  /** Optional bleed padding in CSS px allowing underlay/overlay effects to spill past the content box. */
  bleed?: number;
  mountable?: boolean;
  embedModes?: string[];
  acceptsChildrenFrom?: string[];
  allowUnknownElements?: boolean;
  platforms?: Array<'web' | 'ios' | 'android' | 'macos' | string>;
  intentTags?: string[];
  doodleSemantics?: string;
  clarifiers?: EnginePipelineClarifierSpec[];
  pipeline?: EnginePipelineSpec;
  elements?: EngineElementSchema[];
  triggers?: EngineTriggerSchema[];
}

export function getSchemaTargetId(schema: EngineTargetSchema): string {
  return (schema.id ?? schema.target ?? '').trim();
}

export function getElementTag(el: EngineElementSchema): string {
  return (el.tag ?? el.name ?? '').trim();
}

function normalizeElementArgs(el: EngineElementSchema): EngineArgSpec[] {
  if (el.args && el.args.length > 0) return el.args;
  return (el.allowedArgs ?? []).map((name) => ({ name, type: inferArgTypeFromName(name) }));
}

function inferArgTypeFromName(name: string): EngineArgSpec['type'] {
  const lower = name.toLowerCase();
  if (lower.includes('color') || lower.includes('tint') || lower.includes('fill') || lower.includes('stroke')) {
    return 'color';
  }
  if (
    lower === 'x' ||
    lower === 'y' ||
    lower === 'dx' ||
    lower === 'dy' ||
    lower.includes('radius') ||
    lower.includes('opacity') ||
    lower.includes('strength') ||
    lower.includes('wetness') ||
    lower.includes('grain') ||
    lower.includes('scale') ||
    lower.includes('speed') ||
    lower.includes('amount')
  ) {
    return 'number';
  }
  if (lower.startsWith('is') || lower.startsWith('has') || lower === 'enabled' || lower === 'visible') {
    return 'boolean';
  }
  return 'string';
}

function defaultRangeForArg(arg: EngineArgSpec): { min: number; max: number; step: number } {
  if (arg.min !== undefined || arg.max !== undefined) {
    const min = arg.min ?? 0;
    const max = arg.max ?? 1;
    const step = arg.step ?? (max - min <= 2 ? 0.01 : 1);
    return { min, max, step };
  }
  const lower = arg.name.toLowerCase();
  if (lower === 'dx' || lower === 'dy') return { min: -1, max: 1, step: 0.01 };
  if (lower === 'x' || lower === 'y' || lower === 'opacity' || lower === 'wetness' || lower === 'grain' || lower === 'strength' || lower === 'radius') {
    return { min: 0, max: 1, step: 0.01 };
  }
  return { min: 0, max: 100, step: 1 };
}

function titleCase(id: string): string {
  return id
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .replace(/[-_]+/g, ' ')
    .replace(/\b\w/g, (m) => m.toUpperCase());
}

function unwrapEvaluatedArg(raw: unknown): {
  value: unknown;
  tokenRef?: string;
  hasExplicitValue: boolean;
} {
  if (raw && typeof raw === 'object' && 'value' in raw && 'origin' in raw) {
    const ev = raw as { value: unknown; tokenRef?: unknown };
    return {
      value: ev.value,
      tokenRef: typeof ev.tokenRef === 'string' && ev.tokenRef.trim() ? ev.tokenRef.trim() : undefined,
      hasExplicitValue: ev.value !== undefined,
    };
  }
  return {
    value: raw,
    hasExplicitValue: raw !== undefined,
  };
}

function coerceNumericValue(raw: unknown): number | null {
  if (typeof raw === 'number' && Number.isFinite(raw)) return raw;
  if (typeof raw === 'string') {
    const parsed = Number.parseFloat(raw.trim());
    if (Number.isFinite(parsed)) return parsed;
  }
  if (raw && typeof raw === 'object' && 'value' in raw) {
    const inner = (raw as { value: unknown }).value;
    if (typeof inner === 'number' && Number.isFinite(inner)) return inner;
  }
  return null;
}

function coerceVec2Value(raw: unknown, fallback: unknown): [number, number] {
  if (Array.isArray(raw) && raw.length >= 2) {
    const x = coerceNumericValue(raw[0]);
    const y = coerceNumericValue(raw[1]);
    if (x !== null && y !== null) return [x, y];
  }
  if (Array.isArray(fallback) && fallback.length >= 2) {
    const x = coerceNumericValue(fallback[0]) ?? 0;
    const y = coerceNumericValue(fallback[1]) ?? 0;
    return [x, y];
  }
  return [0, 0];
}

function valueToPcExpr(
  value: InspectorControlValue,
  argKind?: EngineArgSpec['type'],
): Record<string, unknown> {
  if (Array.isArray(value)) {
    return {
      kind: 'list',
      value: value.map((item) => valueToPcExpr(item as InspectorControlValue, 'number')),
    };
  }
  if (typeof value === 'boolean') {
    return { kind: 'bool', value };
  }
  if (typeof value === 'number' && Number.isFinite(value)) {
    return { kind: 'number', value };
  }
  if (typeof value === 'string') {
    const trimmed = value.trim();
    const varMatch = /^var\(\s*([a-zA-Z_][\w.-]*)\s*\)$/.exec(trimmed);
    if (varMatch) {
      return { kind: 'var', value: { segments: varMatch[1]!.split('.') } };
    }
    if (/^#[0-9a-fA-F]{3,8}$/.test(trimmed)) {
      return { kind: 'hexColor', value: trimmed };
    }
    if (argKind === 'number' || argKind === 'length' || argKind === 'angle') {
      const n = Number(trimmed);
      if (trimmed !== '' && Number.isFinite(n)) {
        return { kind: 'number', value: n };
      }
    }
    return { kind: 'str', value };
  }
  return { kind: 'str', value: String(value ?? '') };
}

/**
 * Compile a custom engine's `schema.json` into grouped Lego Inspector sections for the selected
 * element tag (supporting `group`, `rowGroup`, `prefix`, `display`, `angle`, `vec2`, `segmented`,
 * and token-preserving `color` swatches). Zero custom React/UI adapter code required.
 */
export function compileSchemaToControls(
  schema: EngineTargetSchema,
  tag: string,
  currentArgs: Record<string, unknown> = {},
  tokenSwatches?: InspectorTokenSwatch[],
): InspectorSection[] {
  const targetId = getSchemaTargetId(schema);
  const el = (schema.elements ?? []).find((e) => getElementTag(e) === tag);
  if (!el) return [];
  const args = normalizeElementArgs(el);
  if (args.length === 0) return [];

  const swatchByRef = new Map<string, string>();
  for (const sw of tokenSwatches ?? []) {
    swatchByRef.set(sw.ref, sw.value);
    swatchByRef.set(sw.name, sw.value);
  }

  const defaultSectionTitle = `${tag} Properties`;
  const sectionsByKey = new Map<string, { title: string; controls: InspectorControlSpec[] }>();

  for (const arg of args) {
    const id = `schemaArg.${arg.name}`;
    const label = arg.label?.trim() || titleCase(arg.name);
    const unwrapped = unwrapEvaluatedArg(currentArgs[arg.name]);
    const raw = unwrapped.hasExplicitValue ? unwrapped.value : arg.default;
    const kind = arg.type ?? inferArgTypeFromName(arg.name);
    const provenance = unwrapped.tokenRef
      ? ({ kind: 'token', label: unwrapped.tokenRef } as const)
      : undefined;
    const rowGroup = arg.rowGroup?.trim() || undefined;

    let spec: InspectorControlSpec;
    if (kind === 'color') {
      let resolvedColor = typeof raw === 'string' ? raw : '#ffffff';
      if (unwrapped.tokenRef && !resolvedColor.startsWith('#')) {
        resolvedColor =
          swatchByRef.get(unwrapped.tokenRef) ??
          swatchByRef.get(`var(${unwrapped.tokenRef})`) ??
          resolvedColor;
      }
      spec = {
        id,
        label,
        kind: 'color',
        value: resolvedColor,
        supportsTokenRef: true,
        ...(tokenSwatches && tokenSwatches.length > 0 ? { tokenSwatches } : {}),
        ...(rowGroup ? { rowGroup } : {}),
        ...(provenance ? { provenance } : {}),
      };
    } else if (kind === 'boolean') {
      spec = {
        id,
        label,
        kind: 'toggle',
        value: Boolean(raw),
        ...(rowGroup ? { rowGroup } : {}),
        ...(provenance ? { provenance } : {}),
      };
    } else if (kind === 'enum' && arg.options && arg.options.length > 0) {
      const value = typeof raw === 'string' ? raw : arg.options[0]!;
      const options = arg.options.map((o) => ({ value: o, label: titleCase(o) }));
      if (arg.display === 'segmented') {
        spec = {
          id,
          label,
          kind: 'segmented',
          value,
          options,
          ...(rowGroup ? { rowGroup } : {}),
          ...(provenance ? { provenance } : {}),
        };
      } else if (arg.display === 'pills') {
        spec = {
          id,
          label,
          kind: 'pills',
          value,
          options,
          ...(rowGroup ? { rowGroup } : {}),
          ...(provenance ? { provenance } : {}),
        };
      } else {
        spec = {
          id,
          label,
          kind: 'select',
          value,
          options,
          ...(rowGroup ? { rowGroup } : {}),
          ...(provenance ? { provenance } : {}),
        };
      }
    } else if (kind === 'angle') {
      const coerced = coerceNumericValue(raw);
      const fallback = coerceNumericValue(arg.default) ?? 0;
      spec = {
        id,
        label,
        kind: 'angle',
        value: coerced ?? fallback,
        ...(arg.step !== undefined ? { step: arg.step } : { step: 1 }),
        ...(rowGroup ? { rowGroup } : {}),
        ...(provenance ? { provenance } : {}),
      };
    } else if (kind === 'vec2') {
      spec = {
        id,
        label,
        kind: 'vec2',
        value: coerceVec2Value(raw, arg.default),
        ...(arg.min !== undefined ? { min: arg.min } : {}),
        ...(arg.max !== undefined ? { max: arg.max } : {}),
        ...(arg.step !== undefined ? { step: arg.step } : {}),
        ...(arg.unit ? { unit: arg.unit } : {}),
        ...(rowGroup ? { rowGroup } : {}),
        ...(provenance ? { provenance } : {}),
      };
    } else if (kind === 'number' || kind === 'length') {
      const { min, max, step } = defaultRangeForArg(arg);
      const coerced = coerceNumericValue(raw);
      const fallback = coerceNumericValue(arg.default) ?? min;
      const num = coerced ?? fallback;
      if (arg.display === 'box') {
        spec = {
          id,
          label,
          kind: 'number',
          value: num,
          min,
          max,
          step,
          ...(arg.prefix ? { prefix: arg.prefix } : {}),
          ...(arg.unit ? { unit: arg.unit } : {}),
          ...(rowGroup ? { rowGroup } : {}),
          ...(provenance ? { provenance } : {}),
        };
      } else {
        spec = {
          id,
          label,
          kind: 'slider',
          value: num,
          min,
          max,
          step,
          ...(arg.unit ? { unit: arg.unit } : {}),
          ...(arg.sweetRange ? { sweetRange: arg.sweetRange } : {}),
          ...(rowGroup ? { rowGroup } : {}),
          ...(provenance ? { provenance } : {}),
        };
      }
    } else {
      spec = {
        id,
        label,
        kind: 'text',
        value: raw === undefined || raw === null ? '' : String(raw),
        ...(arg.placeholder ? { placeholder: arg.placeholder } : {}),
        ...(rowGroup ? { rowGroup } : {}),
        ...(provenance ? { provenance } : {}),
      };
    }

    const groupTitle = arg.group?.trim() || defaultSectionTitle;
    const sectionKey = arg.group?.trim() ? `group:${groupTitle.toLowerCase()}` : 'default';
    let bucket = sectionsByKey.get(sectionKey);
    if (!bucket) {
      bucket = { title: groupTitle, controls: [] };
      sectionsByKey.set(sectionKey, bucket);
    }
    bucket.controls.push(spec);
  }

  return Array.from(sectionsByKey.entries()).map(([key, bucket]) => ({
    id: key === 'default' ? `schema.${targetId}.${tag}` : `schema.${targetId}.${tag}.${key.slice(6)}`,
    title: bucket.title,
    scope: 'entity' as const,
    tab: 'design' as const,
    controls: bucket.controls,
  }));
}

/**
 * Create a full `EnginePcStyleSchema` directly from `schema.json` so Studio's Inspector
 * edits custom engine element args via canonical `PcMutationOp[]` (`setElementArg`).
 */
export function createSchemaPcStyleSchema(schema: EngineTargetSchema): EnginePcStyleSchema {
  const argKindByName = new Map<string, EngineArgSpec['type']>();
  const argKindByTag = new Map<string, Map<string, EngineArgSpec['type']>>();
  for (const el of schema.elements ?? []) {
    const tag = getElementTag(el);
    let perTag = tag ? argKindByTag.get(tag) : undefined;
    if (tag && !perTag) {
      perTag = new Map<string, EngineArgSpec['type']>();
      argKindByTag.set(tag, perTag);
    }
    for (const arg of normalizeElementArgs(el)) {
      const kind = arg.type ?? inferArgTypeFromName(arg.name);
      if (perTag && !perTag.has(arg.name)) {
        perTag.set(arg.name, kind);
      }
      if (!argKindByName.has(arg.name)) {
        argKindByName.set(arg.name, kind);
      }
    }
  }

  return {
    ownsControl(controlId: string) {
      return controlId.startsWith('schemaArg.');
    },
    buildSections(args: {
      node: PcInspectedNode | PcEvaluatedNode;
      iface: PcGraphInterface | null;
      tokenSwatches: InspectorTokenSwatch[];
    }) {
      const node = args.node as { tag?: string; args?: Record<string, unknown> };
      if (!node.tag) return [];
      return compileSchemaToControls(schema, node.tag, node.args ?? {}, args.tokenSwatches);
    },
    buildMutations(controlId: string, value: InspectorControlValue, ctx) {
      const argName = controlId.slice('schemaArg.'.length);
      if (!argName) return [];
      const tag = (ctx.node as { tag?: string } | null | undefined)?.tag;
      const argKind = (tag ? argKindByTag.get(tag)?.get(argName) : undefined) ?? argKindByName.get(argName);
      return [
        {
          op: 'setElementArg',
          elementId: ctx.elementId,
          arg: argName,
          value: valueToPcExpr(value, argKind),
        } as unknown as PcMutationOp,
      ];
    },
    buildResetMutations(controlId: string, ctx) {
      const argName = controlId.slice('schemaArg.'.length);
      if (!argName) return [];
      return [
        {
          op: 'removeElementArg',
          elementId: ctx.elementId,
          arg: argName,
        } as unknown as PcMutationOp,
      ];
    },
  };
}

/**
 * Generate a typed `engine.d.ts` declaration file from `schema.json` so custom engine authors
 * (and AI coding agents) get full TypeScript autocomplete on their `.pc` element nodes & args.
 */
export function generateEngineDts(schema: EngineTargetSchema): string {
  const targetId = getSchemaTargetId(schema);
  const lines: string[] = [
    `// Generated from schema.json for target "${targetId}". Do not edit by hand.`,
    '',
  ];
  const nodeUnion: string[] = [];
  for (const el of schema.elements ?? []) {
    const tag = getElementTag(el);
    if (!tag) continue;
    const typeName = `${tag.replace(/[^A-Za-z0-9_]/g, '')}Node`;
    nodeUnion.push(typeName);
    const args = normalizeElementArgs(el);
    lines.push(`export interface ${typeName}Args {`);
    for (const arg of args) {
      const tsType = argToTsType(arg);
      const opt = arg.required ? '' : '?';
      if (arg.doc) lines.push(`  /** ${arg.doc} */`);
      lines.push(`  ${arg.name}${opt}: ${tsType};`);
    }
    lines.push('}');
    lines.push('');
    lines.push(`export interface ${typeName} {`);
    lines.push(`  readonly id: string;`);
    lines.push(`  readonly tag: ${JSON.stringify(tag)};`);
    lines.push(`  readonly name?: string;`);
    lines.push(`  readonly args: ${typeName}Args;`);
    lines.push(`  readonly children: readonly EngineSceneNode[];`);
    lines.push('}');
    lines.push('');
  }
  lines.push(
    `export type EngineSceneNode = ${nodeUnion.length > 0 ? nodeUnion.join(' | ') : 'Record<string, unknown>'};`,
  );
  lines.push('');
  return lines.join('\n');
}

function argToTsType(arg: EngineArgSpec): string {
  switch (arg.type) {
    case 'number':
    case 'angle':
      return 'number';
    case 'boolean':
      return 'boolean';
    case 'vec2':
      return '[number, number]';
    case 'enum':
      return arg.options && arg.options.length > 0
        ? arg.options.map((o) => JSON.stringify(o)).join(' | ')
        : 'string';
    case 'color':
    case 'string':
    case 'length':
      return 'string';
    default:
      return 'unknown';
  }
}

/**
 * Synthesize a self-describing `EngineAiManifest` directly from `schema.json` so AI agents
 * immediately know every valid tag, arg, and starter `.pc` snippet for this custom engine.
 */
export function synthesizeAiManifest(schema: EngineTargetSchema): EngineAiManifest {
  const targetId = getSchemaTargetId(schema) || 'custom/engine';
  const label = schema.label?.trim() || titleCase(targetId.split('/').pop() ?? 'Custom Engine');
  const elements = schema.elements ?? [];
  const tags = elements.map(getElementTag).filter(Boolean);
  const summary =
    schema.description?.trim() ||
    `Custom Dotwork engine (${targetId}) supporting ${tags.join(', ') || 'declarative scene'} nodes.`;

  const root = elements[0];
  const children = elements.slice(1, 3);
  const formatSampleArgs = (el: EngineElementSchema): string => {
    const args = normalizeElementArgs(el).slice(0, 4);
    if (args.length === 0) return '';
    const parts = args.map((a) => {
      if (a.default !== undefined) return `${a.name}: ${JSON.stringify(a.default)}`;
      switch (a.type ?? inferArgTypeFromName(a.name)) {
        case 'color':
          return `${a.name}: "#38a3a5"`;
        case 'number':
          return `${a.name}: 0.5`;
        case 'boolean':
          return `${a.name}: true`;
        default:
          return `${a.name}: "${a.name}"`;
      }
    });
    return `(${parts.join(', ')})`;
  };

  const exampleLines: string[] = [
    `target ${targetId}`,
    '',
    'public component Scene {',
  ];
  if (root) {
    const rootTag = getElementTag(root);
    if (children.length > 0) {
      exampleLines.push(`  render ${rootTag} root${formatSampleArgs(root)} {`);
      for (const ch of children) {
        const chTag = getElementTag(ch);
        exampleLines.push(`    ${chTag} ${chTag.toLowerCase()}${formatSampleArgs(ch)}`);
      }
      exampleLines.push('  }');
    } else {
      exampleLines.push(`  render ${rootTag} root${formatSampleArgs(root)}`);
    }
  }
  exampleLines.push('}');

  return {
    targetId,
    label,
    summary,
    examplePc: `${exampleLines.join('\n')}\n`,
    exportFormats: ['png', 'pc'],
  };
}
