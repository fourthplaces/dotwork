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
  type?: 'number' | 'color' | 'string' | 'boolean' | 'length' | 'angle' | 'enum' | 'vec2' | 'any';
  default?: unknown;
  min?: number;
  max?: number;
  step?: number;
  options?: string[];
  unit?: string;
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
}

export interface EngineTriggerSchema {
  kind: string;
  example?: string;
  description?: string;
}

export interface EngineTargetSchema {
  id?: string;
  target?: string;
  label?: string;
  description?: string;
  runtime?: 'portable-gpu' | 'web-dom' | 'native-ui' | 'platform-adapter';
  runtimeKind?: 'portable-gpu' | 'web-dom' | 'native-ui' | 'platform-adapter';
  mountable?: boolean;
  embedModes?: string[];
  acceptsChildrenFrom?: string[];
  allowUnknownElements?: boolean;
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

/**
 * Compile a custom engine's `schema.json` into Inspector sections for the selected element tag.
 * Zero custom React/UI adapter code required.
 */
export function compileSchemaToControls(
  schema: EngineTargetSchema,
  tag: string,
  currentArgs: Record<string, unknown> = {},
): InspectorSection[] {
  const targetId = getSchemaTargetId(schema);
  const el = (schema.elements ?? []).find((e) => getElementTag(e) === tag);
  if (!el) return [];
  const args = normalizeElementArgs(el);
  if (args.length === 0) return [];

  const controls: InspectorControlSpec[] = args.map((arg): InspectorControlSpec => {
    const id = `schemaArg.${arg.name}`;
    const label = titleCase(arg.name);
    const raw = currentArgs[arg.name] ?? arg.default;
    const kind = arg.type ?? inferArgTypeFromName(arg.name);

    if (kind === 'color') {
      return {
        id,
        label,
        kind: 'color',
        value: typeof raw === 'string' ? raw : '#ffffff',
      };
    }
    if (kind === 'boolean') {
      return {
        id,
        label,
        kind: 'toggle',
        value: Boolean(raw),
      };
    }
    if (kind === 'enum' && arg.options && arg.options.length > 0) {
      return {
        id,
        label,
        kind: 'select',
        value: typeof raw === 'string' ? raw : arg.options[0],
        options: arg.options.map((o) => ({ value: o, label: titleCase(o) })),
      };
    }
    if (kind === 'number' || kind === 'length' || kind === 'angle') {
      const { min, max, step } = defaultRangeForArg(arg);
      const num = typeof raw === 'number' && Number.isFinite(raw) ? raw : min;
      return {
        id,
        label,
        kind: 'slider',
        value: num,
        min,
        max,
        step,
        unit: arg.unit,
      };
    }
    return {
      id,
      label,
      kind: 'text',
      value: raw === undefined || raw === null ? '' : String(raw),
    };
  });

  return [
    {
      id: `schema.${targetId}.${tag}`,
      title: `${tag} Properties`,
      scope: 'entity',
      controls,
    },
  ];
}

/**
 * Create a full `EnginePcStyleSchema` directly from `schema.json` so Studio's Inspector
 * edits custom engine element args via canonical `PcMutationOp[]` (`setArg`).
 */
export function createSchemaPcStyleSchema(schema: EngineTargetSchema): EnginePcStyleSchema {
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
      return compileSchemaToControls(schema, node.tag, node.args ?? {});
    },
    buildMutations(controlId: string, value: InspectorControlValue, ctx) {
      const argName = controlId.slice('schemaArg.'.length);
      if (!argName) return [];
      return [
        {
          op: 'setArg',
          targetId: ctx.elementId,
          name: argName,
          value,
        } as unknown as PcMutationOp,
      ];
    },
    buildResetMutations(controlId: string, ctx) {
      const argName = controlId.slice('schemaArg.'.length);
      if (!argName) return [];
      return [
        {
          op: 'removeArg',
          targetId: ctx.elementId,
          name: argName,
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
