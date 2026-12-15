// Declarative Lego-block Inspector compilers for Paperclip components,
// typed `InferredTypeSchema` props, Component Palette items, and cross-target mounts.

import {
  matchCompatibleTokens,
  type CompiledMountArtifact,
  type InspectorControlProvenance,
  type InspectorControlSpec,
  type InspectorSection,
  type InspectorTokenSwatch,
  type PcInferredToken,
} from '@dotwork/stage-protocol';
import type {
  PcComponentInterface,
  PcEvaluatedValue,
  PcGraphInterface,
  PcInferredProp,
  PcInferredTypeField,
  PcPrimitiveType,
  PcPropConstraints,
} from './types.ts';
import { encodePcControlId } from './pcControlId.ts';
import {
  HEX_RE,
  VAR_RE,
  compactRowPrefix,
  describeProvenance,
  extractColorTokenSwatches,
  extractPcTokenChips,
  humanizePropName,
  isPlainRecord,
  overlayDefaultTokenRefs,
  parseNumericWithUnit,
  parseQuadFromValue,
  unwrapOptionalSchema,
  type PcInspectableNode,
  type PcTokenChipBuckets,
} from './pcExpr.ts';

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
    const colorVal =
      typeof rawVal === 'string' && rawVal.trim().length > 0 ? rawVal.trim() : '#e8c47a';
    return [
      {
        kind: 'color',
        id,
        label,
        value: colorVal,
        livePreview: true,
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
    const arr =
      Array.isArray(rawVal) && rawVal.length >= 2
        ? ([Number(rawVal[0]) || 0, Number(rawVal[1]) || 0] as [number, number])
        : ([0, 0] as [number, number]);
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
    const arr =
      Array.isArray(rawVal) && rawVal.length >= 3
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

  if (
    primitive === 'length' ||
    primitive === 'percent' ||
    primitive === 'int' ||
    primitive === 'number' ||
    primitive === 'seed'
  ) {
    const isTokenStr = typeof rawVal === 'string' && VAR_RE.test(rawVal.trim());
    const parsed = parseNumericWithUnit(rawVal, 0);
    const num = parsed.num;
    const isInt = primitive === 'int' || primitive === 'seed';
    const hasBounds = typeof constraints?.min === 'number' && typeof constraints?.max === 'number';
    const min =
      typeof constraints?.min === 'number'
        ? constraints.min
        : primitive === 'percent' || primitive === 'length'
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
            : num > 1
              ? Math.ceil(num * 2)
              : 1;
    const span = Math.max(0.001, max - min);
    const step =
      typeof constraints?.step === 'number'
        ? constraints.step
        : isInt || primitive === 'length'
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
            primitive === 'length' && chipsForLength.length > 0 ? chipsForLength : undefined,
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

  const formatTextPropValue = (v: unknown): string => {
    if (v === null || v === undefined) return '';
    if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') return String(v);
    if (typeof v === 'object') {
      const obj = v as Record<string, unknown>;
      if (obj.kind === 'icon') {
        const ref =
          (typeof obj.react === 'string' && obj.react) ||
          (typeof obj.name === 'string' && obj.name) ||
          (typeof obj.symbol === 'string' && obj.symbol) ||
          '';
        if (ref) {
          const hashIdx = ref.lastIndexOf('#');
          return hashIdx >= 0 ? ref.slice(hashIdx + 1) : ref;
        }
      }
      if (typeof obj.kind === 'string') {
        const named = Object.entries(obj)
          .filter(([k]) => k !== 'kind')
          .map(([k, val]) => `${k}: ${formatTextPropValue(val)}`);
        return `${obj.kind}(${named.join(', ')})`;
      }
      try {
        return JSON.stringify(v);
      } catch {
        return '';
      }
    }
    return String(v);
  };

  return [
    {
      kind: 'text',
      id,
      label,
      value: formatTextPropValue(rawVal),
      placeholder:
        ctrlOverride === 'icon'
          ? 'Icon symbol'
          : primitive === 'asset'
            ? 'asset("...")'
            : undefined,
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
  const current =
    typeof rawVal === 'string' && options.includes(rawVal) ? rawVal : (options[0] ?? '');
  const mappedOpts = options.map((opt) => ({ value: opt, label: humanizePropName(opt) }));
  const ctrlOverride = constraints?.control?.toLowerCase();
  const rowGroup = constraints?.row;

  const isShort =
    options.length >= 2 && options.length <= 4 && options.every((o) => o.length <= 12);

  if (ctrlOverride === 'pills') {
    return { kind: 'pills', id, label, value: current, options: mappedOpts, rowGroup };
  }
  if (
    ctrlOverride === 'segmented' ||
    (ctrlOverride !== 'select' && preferSegmentedByDefault && isShort)
  ) {
    return {
      kind: 'segmented',
      id,
      label,
      value: current,
      options: mappedOpts,
      rowGroup,
      provenance,
    };
  }
  return { kind: 'select', id, label, value: current, options: mappedOpts, rowGroup, provenance };
}

function compileFieldsToControls(args: {
  fields: PcInferredTypeField[];
  isInstanceScope: boolean;
  rootName: string;
  pathPrefix: string[];
  recordVal: Record<string, unknown>;
  iface: PcGraphInterface | null;
  provenance?: InspectorControlProvenance;
  tokenSwatches: InspectorTokenSwatch[];
  tokenChips: PcTokenChipBuckets;
  depth?: number;
}): InspectorControlSpec[] {
  const {
    fields,
    isInstanceScope,
    rootName,
    pathPrefix,
    recordVal,
    iface,
    provenance,
    tokenSwatches,
    tokenChips,
    depth = 0,
  } = args;
  if (depth > 4) return [];
  const controls: InspectorControlSpec[] = [];

  for (const field of fields) {
    if (field.constraints?.hidden) continue;
    const nextPath = [...pathPrefix, field.name];
    const fieldId = encodePcControlId(
      isInstanceScope
        ? { kind: 'arg', arg: rootName, path: nextPath }
        : { kind: 'prop', prop: rootName, path: nextPath },
    );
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
          isInstanceScope,
          rootName,
          pathPrefix: nextPath,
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
  const id = encodePcControlId(
    isInstanceScope
      ? { kind: 'arg', arg: prop.name, path: [] }
      : { kind: 'prop', prop: prop.name, path: [] },
  );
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

  if (t.kind === 'angle' || t.kind === 'vec2' || t.kind === 'vec3') {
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

  if (t.kind === 'number' || t.kind === 'length') {
    const unit = prop.constraints?.unit ?? ('unit' in t && t.unit ? t.unit : undefined);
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
      'componentRef' in evaluated && evaluated.componentRef
        ? evaluated.componentRef
        : evaluated.tag;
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
    const optControlId = encodePcControlId(
      match.isInstanceScope
        ? { kind: 'optarg', arg: prop.name }
        : { kind: 'optprop', prop: prop.name },
    );

    if (prop.typeSchema) {
      const unwrapped = unwrapOptionalSchema(prop.typeSchema, iface);
      const schema = unwrapped.schema;
      const isOptionalProp = Boolean(prop.optional) || unwrapped.isOptional;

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
            ? { active: isActive, controlId: optControlId, addLabel: label }
            : undefined,
          controls:
            !isOptionalProp || isActive
              ? compileFieldsToControls({
                  fields: schema.fields,
                  isInstanceScope: match.isInstanceScope,
                  rootName: prop.name,
                  pathPrefix: [],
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
              id: encodePcControlId(
                match.isInstanceScope
                  ? { kind: 'unionarg', arg: prop.name, discriminator: schema.discriminator }
                  : { kind: 'unionprop', prop: prop.name, discriminator: schema.discriminator },
              ),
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
              isInstanceScope: match.isInstanceScope,
              rootName: prop.name,
              pathPrefix: [],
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
            ? { active: isActive, controlId: optControlId, addLabel: label }
            : undefined,
          controls: unionControls,
        });
        continue;
      }

      const scalarId = encodePcControlId(
        match.isInstanceScope
          ? { kind: 'arg', arg: prop.name, path: [] }
          : { kind: 'prop', prop: prop.name, path: [] },
      );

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
            id: scalarId,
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

      if (schema.kind === 'enum' && schema.options.length > 0) {
        pushGrouped(groupTitle, [
          compileEnumToControl({
            id: scalarId,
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

    pushGrouped(
      groupTitle,
      inferredPropToLegacyControl(prop, evalVal, match.isInstanceScope, tokenSwatches, tokenChips),
    );
  }

  const sections: InspectorSection[] = [];
  for (const [title, controls] of groupedControls.entries()) {
    const slug =
      title === defaultSectionTitle ? '' : `.${title.toLowerCase().replace(/\s+/g, '_')}`;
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

/**
 * Enrich any engine-emitted inspector controls across existing sections with:
 * 1. Live color token swatches on `kind: 'color'` controls
 * 2. Type-inferred compatible design tokens on any control declaring `acceptedTokenTypes`
 *    (so every engine gets Paperclip-style token autocomplete automatically with zero coupling).
 */
export function enrichSectionsWithTokenSwatches(
  sections: InspectorSection[],
  swatches: InspectorTokenSwatch[],
  allTokens?: readonly PcInferredToken[],
): InspectorSection[] {
  if (swatches.length === 0 && (!allTokens || allTokens.length === 0)) return sections;
  return sections.map((sec) => ({
    ...sec,
    controls: sec.controls.map((ctrl) => {
      if (ctrl.kind === 'color' && (!ctrl.tokenSwatches || ctrl.tokenSwatches.length === 0)) {
        return swatches.length > 0 ? { ...ctrl, tokenSwatches: swatches } : ctrl;
      }
      if (
        (ctrl.kind === 'number' || ctrl.kind === 'quad' || ctrl.kind === 'text' || ctrl.kind === 'angle') &&
        ctrl.acceptedTokenTypes &&
        ctrl.acceptedTokenTypes.length > 0 &&
        (!ctrl.tokenChips || ctrl.tokenChips.length === 0) &&
        allTokens &&
        allTokens.length > 0
      ) {
        const matched = matchCompatibleTokens(allTokens, ctrl.acceptedTokenTypes);
        return matched.length > 0 ? { ...ctrl, tokenChips: matched } : ctrl;
      }
      return ctrl;
    }),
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

/**
 * Build target-agnostic `InspectorSection[]` for a mounted cross-target component:
 * - Outer scope (`isDrilledIn = false`): edits call-site args in the parent `.pc` (`pc.arg:*`).
 * - Inner scope (`isDrilledIn = true`): edits component defaults in the child `.pc` (`pc.prop:*`)
 *   and flags any prop currently overridden at the outer call site with `"Overridden at call site"`.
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
    const id = encodePcControlId(
      isDrilledIn ? { kind: 'prop', prop: p.name, path: [] } : { kind: 'arg', arg: p.name, path: [] },
    );
    const provenance: InspectorControlProvenance | undefined = isDrilledIn
      ? hasCallSiteOverride
        ? { label: 'Overridden at call site', kind: 'override', resettable: true }
        : { label: 'Default', kind: 'default', resettable: false }
      : hasCallSiteOverride
        ? { label: 'Override', kind: 'override', resettable: true }
        : { label: 'Default', kind: 'default', resettable: false };

    const rawOptions = Array.isArray(p.constraints?.['options'])
      ? (p.constraints!['options'] as unknown[]).filter((o): o is string => typeof o === 'string')
      : p.name === 'scene' &&
          Array.isArray(artifact.interface.scenes) &&
          artifact.interface.scenes.length > 0
        ? artifact.interface.scenes
        : null;

    if (p.paramType === 'color' || typeof p.constraints?.['role'] === 'string') {
      controls.push({
        id,
        label,
        kind: 'color',
        value: typeof val === 'string' && val.trim() ? val.trim() : '#ffffff',
        livePreview: true,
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
      const step =
        typeof p.constraints?.['step'] === 'number' ? (p.constraints['step'] as number) : 0.01;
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
      role: 'inputs',
      controls,
    },
  ];
}
