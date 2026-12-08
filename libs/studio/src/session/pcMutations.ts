// Invertible Paperclip AST mutation routing for Studio Inspector controls.
//
// Routes typed `PcControlTarget` IDs (and engine-registered style schemas) into atomic
// `PcMutationOp[]` payloads with sibling-default seeding and discriminated-union preservation.

import type { EnginePcStyleSchema, InspectorControlValue } from '@dotwork/stage-protocol';
import { findStyleSchemaForControl } from '../app/inspector.ts';
import type {
  PcExpr,
  PcGraphInterface,
  PcInferredProp,
  PcMutationOp,
  PcPrimitiveType,
  PcPropConstraints,
} from './types.ts';
import { parsePcControlId } from './pcControlId.ts';
import {
  buildUnionBranchRecordExpr,
  isPlainRecord,
  overlayDefaultTokenRefs,
  synthesizeDefaultExprForSchema,
  toPcExpr,
  unwrapOptionalSchema,
  type PcInspectableNode,
} from './pcExpr.ts';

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
 * When editing or resetting styles on a shadow child inside a component instance
 * (`ownerInstanceSourceId` present), rewrite element-level style mutations into
 * instance-scoped `override <path>` ops so the shared component definition is never
 * accidentally mutated.
 */
function rewriteOpsForInstanceOverride(
  ops: PcMutationOp[],
  node: PcInspectableNode | null | undefined,
): PcMutationOp[] {
  if (!node || !('ownerInstanceSourceId' in node) || !node.ownerInstanceSourceId) {
    return ops;
  }
  const instanceId = node.ownerInstanceSourceId;
  const styles = node.styles ?? {};
  // Prefer an existing override path on this node (e.g. `["body", "heading"]`), falling back to `[node.name]`
  const existingPath =
    Object.values(styles).find((v) => v.origin.kind === 'override')?.origin.kind === 'override'
      ? (
          Object.values(styles).find((v) => v.origin.kind === 'override')!.origin as {
            kind: 'override';
            path: string[];
          }
        ).path
      : node.name
        ? [node.name]
        : null;

  return ops.map((op) => {
    if (op.op === 'removeElementStyleDecl') {
      const decl = styles[op.property];
      const path = decl?.origin.kind === 'override' ? decl.origin.path : existingPath;
      if (path && path.length > 0) {
        return {
          op: 'removeOverrideStyleDecl',
          instanceId,
          path,
          ...(op.variantCombo && op.variantCombo.length > 0
            ? { variantCombo: op.variantCombo }
            : {}),
          property: op.property,
        };
      }
    }
    if (op.op === 'setElementStyleDecl') {
      const decl = styles[op.property];
      const path = decl?.origin.kind === 'override' ? decl.origin.path : existingPath;
      if (path && path.length > 0) {
        return {
          op: 'setOverrideStyleDecl',
          instanceId,
          path,
          ...(op.variantCombo && op.variantCombo.length > 0
            ? { variantCombo: op.variantCombo }
            : {}),
          property: op.property,
          value: op.value,
        };
      }
    }
    return op;
  });
}

/**
 * Translate any `pc.*` inspector control edit (engine-registered style schema controls or
 * typed `PcControlTarget` IDs) into atomic `PcMutationOp[]`.
 */
export function buildPcControlMutations(
  controlId: string,
  value: InspectorControlValue,
  context: PcControlMutationContext,
): PcMutationOp[] {
  const styleSchema =
    (context.styleSchema?.ownsControl(controlId) ? context.styleSchema : null) ??
    findStyleSchemaForControl(controlId, context.iface?.target);
  if (styleSchema && context.elementId) {
    const raw = styleSchema.buildMutations(controlId, value, {
      elementId: context.elementId,
      node: context.node ?? null,
      iface: context.iface ?? null,
      variantCombo: context.variantCombo,
    });
    return rewriteOpsForInstanceOverride(raw, context.node);
  }

  const target = parsePcControlId(controlId);
  if (!target) return [];
  const iface = context.iface ?? null;

  switch (target.kind) {
    case 'optprop': {
      if (!context.componentName) return [];
      if (!value) {
        return [{ op: 'clearPropDefault', component: context.componentName, prop: target.prop }];
      }
      const { prop } = lookupPropAndFieldHint(iface, context.componentName, target.prop, []);
      const expr = prop?.typeSchema
        ? synthesizeDefaultExprForSchema(prop.typeSchema, iface, prop.constraints)
        : ({ kind: 'map', value: [] } as PcExpr);
      return [
        { op: 'setPropDefault', component: context.componentName, prop: target.prop, value: expr },
      ];
    }

    case 'optarg': {
      if (!context.elementId) return [];
      if (!value) {
        return [{ op: 'removeElementArg', elementId: context.elementId, arg: target.arg }];
      }
      const { prop } = lookupPropAndFieldHint(iface, context.componentName, target.arg, []);
      const expr = prop?.typeSchema
        ? synthesizeDefaultExprForSchema(prop.typeSchema, iface, prop.constraints)
        : ({ kind: 'map', value: [] } as PcExpr);
      return [
        { op: 'setElementArg', elementId: context.elementId, arg: target.arg, value: expr },
      ];
    }

    case 'unionprop': {
      if (!context.componentName) return [];
      const targetTag = String(value);
      const { prop } = lookupPropAndFieldHint(iface, context.componentName, target.prop, []);
      const unwrapped = prop?.typeSchema
        ? unwrapOptionalSchema(prop.typeSchema, iface).schema
        : null;
      if (unwrapped?.kind === 'discriminatedUnion') {
        const branch = unwrapped.branches.find((b) => b.tag === targetTag);
        if (branch) {
          const curEv = context.node?.args?.[target.prop];
          const isInherited = !curEv || curEv.origin.kind === 'propDefault';
          const curRaw = curEv?.value ?? prop?.defaultValue;
          const existingRec = isPlainRecord(curRaw)
            ? overlayDefaultTokenRefs(curRaw, prop, isInherited)
            : {};
          const expr = buildUnionBranchRecordExpr(target.discriminator, branch, existingRec, iface);
          return [
            {
              op: 'setPropDefault',
              component: context.componentName,
              prop: target.prop,
              value: expr,
            },
          ];
        }
      }
      return [
        {
          op: 'setPropDefaultSubKey',
          component: context.componentName,
          prop: target.prop,
          path: [target.discriminator],
          value: { kind: 'str', value: targetTag },
        },
      ];
    }

    case 'unionarg': {
      if (!context.elementId) return [];
      const targetTag = String(value);
      const { prop } = lookupPropAndFieldHint(iface, context.componentName, target.arg, []);
      const unwrapped = prop?.typeSchema
        ? unwrapOptionalSchema(prop.typeSchema, iface).schema
        : null;
      if (unwrapped?.kind === 'discriminatedUnion') {
        const branch = unwrapped.branches.find((b) => b.tag === targetTag);
        if (branch) {
          const curEv = context.node?.args?.[target.arg];
          const isInherited = !curEv || curEv.origin.kind === 'propDefault';
          const curRaw = curEv?.value ?? prop?.defaultValue;
          const existingRec = isPlainRecord(curRaw)
            ? overlayDefaultTokenRefs(curRaw, prop, isInherited)
            : {};
          const expr = buildUnionBranchRecordExpr(target.discriminator, branch, existingRec, iface);
          return [
            { op: 'setElementArg', elementId: context.elementId, arg: target.arg, value: expr },
          ];
        }
      }
      return [
        {
          op: 'setElementArg',
          elementId: context.elementId,
          arg: target.arg,
          path: [target.discriminator],
          value: { kind: 'str', value: targetTag },
        },
      ];
    }

    case 'arg': {
      if (!context.elementId) return [];
      const { arg, path } = target;
      const argEv = context.node?.args?.[arg];
      const curVal = argEv?.value;
      const hint = lookupPropAndFieldHint(iface, context.componentName, arg, path, curVal);
      const expr = toPcExpr(value, hint);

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
                entries.push([
                  f.name,
                  toPcExpr(prev, { primitive: prim, unit: f.constraints?.unit }),
                ]);
              } else if (!f.optional) {
                entries.push([
                  f.name,
                  synthesizeDefaultExprForSchema(f.schema, iface, f.constraints),
                ]);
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
          const branch = unwrapped.branches.find((b) => b.tag === tag) ?? unwrapped.branches[0];
          if (branch) {
            const patched = { ...baseRec, [path[0]!]: value };
            const mapExpr = buildUnionBranchRecordExpr(
              unwrapped.discriminator,
              branch,
              patched,
              iface,
            );
            return [
              { op: 'setElementArg', elementId: context.elementId, arg, value: mapExpr },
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

    case 'prop': {
      if (!context.componentName) return [];
      const { prop, path } = target;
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
  }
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
    iface?: PcGraphInterface | null;
    variantCombo?: string[];
    styleSchema?: EnginePcStyleSchema | null;
    targetId?: string | null;
  },
): PcMutationOp[] {
  const styleSchema =
    (context.styleSchema?.ownsControl(controlId) ? context.styleSchema : null) ??
    findStyleSchemaForControl(controlId, context.targetId);
  if (styleSchema && context.elementId) {
    const raw = styleSchema.buildResetMutations(controlId, {
      elementId: context.elementId,
      node: context.node ?? null,
      iface: context.iface ?? null,
      variantCombo: context.variantCombo,
    });
    return rewriteOpsForInstanceOverride(raw, context.node);
  }
  const target = parsePcControlId(controlId);
  if (target?.kind === 'arg' && context.elementId) {
    return [
      {
        op: 'removeElementArg',
        elementId: context.elementId,
        arg: target.arg,
        ...(target.path.length > 0 ? { path: target.path } : {}),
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
