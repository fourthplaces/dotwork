// Pure, engine-agnostic Paperclip Language Layer adapter for Studio:
// Converts `paperclip::infer` (`PcGraphInterface`) + `paperclip::eval` (`PcEvaluatedNode`)
// into declarative `InspectorSection[]`, live token swatches, provenance badges,
// Component Palette entries, and invertible `PcMutationOp` payloads.

import type {
  CompiledMountArtifact,
  InspectorControlProvenance,
  InspectorControlSpec,
  InspectorControlValue,
  InspectorSection,
  InspectorTokenSwatch,
} from '@dotwork/stage-protocol';
import type {
  PcComponentInterface,
  PcEvaluatedNode,
  PcEvaluatedValue,
  PcExpr,
  PcGraphInterface,
  PcInferredProp,
  PcMutationOp,
} from './types.ts';

const HEX_RE = /^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i;
const VAR_RE = /^var\(\s*([a-zA-Z0-9_.-]+)\s*\)$/;

export const PC_PROP_PREFIX = 'pc.prop:';
export const PC_ARG_PREFIX = 'pc.arg:';

function humanizePropName(name: string): string {
  const leaf = name.includes('.') ? name.split('.').pop() ?? name : name;
  return leaf
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .replace(/[_-]+/g, ' ')
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

/** Convert a Studio inspector value into a canonical Paperclip AST `Expr` JSON payload. */
export function toPcExpr(value: InspectorControlValue | unknown): PcExpr {
  if (typeof value === 'boolean') {
    return { kind: 'bool', value };
  }
  if (typeof value === 'number' && Number.isFinite(value)) {
    return { kind: 'number', value };
  }
  if (typeof value === 'string') {
    const trimmed = value.trim();
    const varMatch = VAR_RE.exec(trimmed);
    if (varMatch) {
      return { kind: 'var', value: { segments: varMatch[1].split('.') } };
    }
    if (HEX_RE.test(trimmed)) {
      return { kind: 'hexColor', value: trimmed.toLowerCase() };
    }
    return { kind: 'str', value };
  }
  return { kind: 'str', value: String(value ?? '') };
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

function inferredPropToControl(
  prop: PcInferredProp,
  evalVal: PcEvaluatedValue | undefined,
  isInstanceScope: boolean,
  tokenSwatches: InspectorTokenSwatch[],
): InspectorControlSpec | null {
  const id = `${isInstanceScope ? PC_ARG_PREFIX : PC_PROP_PREFIX}${prop.name}`;
  const label = prop.label ?? humanizePropName(prop.name);
  const rawVal = evalVal !== undefined ? evalVal.value : prop.defaultValue;
  const provenance = describeProvenance(evalVal, isInstanceScope);
  const t = prop.inferredType;
  if (!t || typeof t.kind !== 'string') return null;

  if (t.kind === 'color') {
    const hex = typeof rawVal === 'string' && HEX_RE.test(rawVal) ? rawVal : '#e8c47a';
    return {
      kind: 'color',
      id,
      label,
      value: hex,
      tokenSwatches: tokenSwatches.length > 0 ? tokenSwatches : undefined,
      provenance,
    };
  }

  if (t.kind === 'boolean') {
    return {
      kind: 'toggle',
      id,
      label,
      value: Boolean(rawVal),
      provenance,
    };
  }

  if (t.kind === 'enum' && Array.isArray(t.options) && t.options.length > 0) {
    const current = typeof rawVal === 'string' ? rawVal : t.options[0];
    return {
      kind: 'select',
      id,
      label,
      value: current,
      options: t.options.map((opt) => ({ value: opt, label: humanizePropName(opt) })),
      provenance,
    };
  }

  if (t.kind === 'number' || t.kind === 'length') {
    const num = typeof rawVal === 'number' && Number.isFinite(rawVal) ? rawVal : 0;
    const min =
      typeof prop.constraints?.min === 'number'
        ? prop.constraints.min
        : num < 0
          ? Math.floor(num * 2)
          : 0;
    const max =
      typeof prop.constraints?.max === 'number'
        ? prop.constraints.max
        : num > 10
          ? Math.ceil(num * 2)
          : num > 1
            ? Math.ceil(num * 2)
            : 1;
    const span = Math.max(0.001, max - min);
    const step =
      typeof prop.constraints?.step === 'number'
        ? prop.constraints.step
        : span >= 100
          ? 1
          : span >= 10
            ? 0.1
            : 0.01;
    const unit = prop.constraints?.unit ?? (t.kind === 'length' ? t.unit : undefined);
    const sweet =
      Array.isArray(prop.constraints?.sweet) && prop.constraints!.sweet.length === 2
        ? (prop.constraints!.sweet as [number, number])
        : undefined;
    return {
      kind: 'slider',
      id,
      label,
      value: num,
      defaultValue: typeof prop.defaultValue === 'number' ? prop.defaultValue : undefined,
      min,
      max,
      step,
      unit,
      sweetRange: sweet,
      livePreview: false,
      provenance,
    };
  }

  if (t.kind === 'string' || t.kind === 'asset') {
    return {
      kind: 'text',
      id,
      label,
      value: rawVal == null ? '' : String(rawVal),
      placeholder: t.kind === 'asset' ? 'asset("...")' : undefined,
      provenance,
    };
  }

  return null;
}

/** Find the matching `PcComponentInterface` for a selected node or component tag. */
export function findComponentForSelection(
  iface: PcGraphInterface | null,
  evaluated: PcEvaluatedNode | null,
  selectedLabel?: string | null,
): { component: PcComponentInterface; isInstanceScope: boolean } | null {
  if (!iface?.components?.length) return null;
  if (evaluated) {
    const byTag = iface.components.find((c) => c.name === evaluated.tag);
    if (byTag) {
      const isInstance = evaluated.sourceId !== byTag.rootSourceId;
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
 * automatically skipping any prop already represented by an engine-native control with the same leaf name.
 */
export function buildPcInspectorSections(
  iface: PcGraphInterface | null,
  evaluated: PcEvaluatedNode | null,
  options?: {
    selectedLabel?: string | null;
    existingControlIds?: Set<string>;
  },
): InspectorSection[] {
  const match = findComponentForSelection(iface, evaluated, options?.selectedLabel);
  const propsList = match?.component.props ?? [];
  if (!match || propsList.length === 0) return [];

  const tokenSwatches = extractColorTokenSwatches(iface);
  const controls: InspectorControlSpec[] = [];
  for (const prop of propsList) {
    if (
      options?.existingControlIds?.has(prop.name) ||
      options?.existingControlIds?.has(`param:${prop.name}`)
    ) {
      continue;
    }
    const evalVal = evaluated?.args?.[prop.name];
    const ctrl = inferredPropToControl(prop, evalVal, match.isInstanceScope, tokenSwatches);
    if (ctrl) controls.push(ctrl);
  }

  if (controls.length === 0) return [];
  return [
    {
      id: `pc.props.${match.component.name}`,
      title: match.isInstanceScope ? `${match.component.name} Props` : 'Component Props',
      scope: match.isInstanceScope ? 'entity' : 'scene',
      role: 'inputs',
      targetId: evaluated?.sourceId ?? match.component.name,
      controls,
    },
  ];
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
    .filter((c) => c.isPublic && c.rootTag !== 'Book' && c.rootTag !== 'Skin')
    .map((c) => ({
      id: `comp:${c.file}:${c.name}`,
      componentName: c.name,
      label: c.label ?? c.name,
      propCount: c.props?.length ?? 0,
      variantCount: c.variants?.length ?? 0,
    }));
}

/** Translate a `pc.prop:*` or `pc.arg:*` control edit into an invertible `PcMutationOp`. */
export function buildPcControlMutation(
  controlId: string,
  value: InspectorControlValue,
  context: {
    elementId?: string | null;
    componentName?: string | null;
  },
): PcMutationOp | null {
  const expr = toPcExpr(value);
  if (controlId.startsWith(PC_ARG_PREFIX) && context.elementId) {
    const arg = controlId.slice(PC_ARG_PREFIX.length);
    return { op: 'setElementArg', elementId: context.elementId, arg, value: expr };
  }
  if (controlId.startsWith(PC_PROP_PREFIX) && context.componentName) {
    const prop = controlId.slice(PC_PROP_PREFIX.length);
    return { op: 'setPropDefault', component: context.componentName, prop, value: expr };
  }
  return null;
}

/** Translate a provenance reset click on a `pc.arg:*` control into `RemoveElementArg`. */
export function buildPcResetMutation(
  controlId: string,
  context: { elementId?: string | null },
): PcMutationOp | null {
  if (controlId.startsWith(PC_ARG_PREFIX) && context.elementId) {
    const arg = controlId.slice(PC_ARG_PREFIX.length);
    return { op: 'removeElementArg', elementId: context.elementId, arg };
  }
  return null;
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

    if (p.paramType === 'color' || typeof p.constraints?.['role'] === 'string') {
      controls.push({
        id,
        label,
        kind: 'color',
        value: typeof val === 'string' ? val : '#ffffff',
        tokenSwatches: tokenSwatches.length > 0 ? tokenSwatches : undefined,
        provenance,
      });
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
        provenance,
      });
    } else {
      controls.push({
        id,
        label,
        kind: 'text',
        value: val == null ? '' : String(val),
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
