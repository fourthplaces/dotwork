// Pure, engine-agnostic Paperclip Language Layer adapter for Studio.
//
// Barrel re-exporting focused modules:
// - `pcControlId.ts`    — typed `PcControlTarget` control-ID codec
// - `pcExpr.ts`         — Paperclip AST expression synthesis, token-category bucketing, provenance
// - `pcTypeControls.ts` — declarative Lego-block control compilers, palette, mounted interfaces
// - `pcMutations.ts`    — invertible AST mutation routing for inspector edits & resets

export {
  PC_ARG_PREFIX,
  PC_OPTARG_PREFIX,
  PC_OPTPROP_PREFIX,
  PC_PROP_PREFIX,
  PC_UNIONARG_PREFIX,
  PC_UNIONPROP_PREFIX,
  encodePcControlId,
  parsePcControlId,
  type PcControlTarget,
} from './pcControlId.ts';

export {
  describeProvenance,
  extractColorTokenSwatches,
  extractPcTokenChips,
  synthesizeDefaultExprForSchema,
  toPcExpr,
  type PcInspectableNode,
  type PcTokenChipBuckets,
} from './pcExpr.ts';

export {
  buildComponentPaletteItems,
  buildMountedInterfaceSections,
  buildPcInspectorSections,
  enrichSectionsWithTokenSwatches,
  findComponentForSelection,
  type ComponentPaletteItem,
} from './pcTypeControls.ts';

export {
  buildInsertComponentOp,
  buildPcControlMutation,
  buildPcControlMutations,
  buildPcResetMutation,
  buildPcResetMutations,
  type PcControlMutationContext,
} from './pcMutations.ts';
