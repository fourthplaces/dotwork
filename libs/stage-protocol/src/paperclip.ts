// Pure, zero-dependency, target-agnostic Paperclip Language Inference, Evaluation,
// Inspection & AST Mutation wire DTOs shared between Studio and registered target engines.

export type PcPrimitiveType =
  | 'string'
  | 'int'
  | 'number'
  | 'bool'
  | 'color'
  | 'length'
  | 'percent'
  | 'angle'
  | 'insets'
  | 'vec2'
  | 'vec3'
  | 'seed'
  | 'asset';

export type PcInferredType =
  | { kind: 'number'; unit?: string | null }
  | { kind: 'angle'; unit?: string | null }
  | { kind: 'length'; unit?: string }
  | { kind: 'color' }
  | { kind: 'bool' }
  | { kind: 'boolean' }
  | { kind: 'string' }
  | { kind: 'enum'; options: string[] }
  | { kind: 'asset' }
  | { kind: 'vec2' }
  | { kind: 'vec3' }
  | { kind: 'list' }
  | { kind: 'object' }
  | { kind: 'map' }
  | { kind: 'unknown' };

export interface PcPropConstraints {
  min?: number;
  max?: number;
  step?: number;
  unit?: string;
  sweet?: [number, number];
  options?: string[];
  label?: string;
  group?: string;
  hidden?: boolean;
  role?: string;
  /** Explicit Designer control kind override from `/** @control("slider") *\/` or `where { control: "..." }`. */
  control?: string;
  /** Paired horizontal row group key from `/** @row("size") *\/` (e.g. Width + Height 2-up). */
  row?: string;
}

export interface PcInferredTypeField {
  name: string;
  optional?: boolean;
  typeExpr?: unknown;
  schema: PcInferredTypeSchema;
  constraints?: PcPropConstraints;
  docText?: string;
}

export interface PcInferredUnionBranch {
  tag: string;
  fields: PcInferredTypeField[];
}

export type PcInferredTypeSchema =
  | { kind: 'primitive'; primitive: PcPrimitiveType }
  | { kind: 'enum'; options: string[] }
  | { kind: 'record'; name?: string; fields: PcInferredTypeField[] }
  | {
      kind: 'discriminatedUnion';
      name?: string;
      discriminator: string;
      branches: PcInferredUnionBranch[];
    }
  | { kind: 'array'; element: PcInferredTypeSchema }
  | { kind: 'tuple'; elements: PcInferredTypeSchema[] }
  | { kind: 'optional'; inner: PcInferredTypeSchema }
  | { kind: 'ref'; name: string };

export interface PcInferredTypeDecl {
  name: string;
  qualifiedName: string;
  file: string;
  isPublic: boolean;
  typeExpr?: unknown;
  schema: PcInferredTypeSchema;
  docText?: string;
}

export interface PcInferredProp {
  id?: string;
  name: string;
  label?: string;
  namespace?: string;
  sourceId?: string;
  optional?: boolean;
  inferredType: PcInferredType;
  typeName?: string;
  tsType?: string;
  typeExpr?: unknown;
  typeSchema?: PcInferredTypeSchema;
  typeOrigin?: string;
  defaultValue?: unknown;
  defaultToken?: string;
  defaultTokenRefs?: Record<string, string>;
  constraints?: PcPropConstraints;
  required?: boolean;
}

export interface PcInferredVariant {
  id?: string;
  name: string;
  kind: 'boolean' | 'exclusive';
  group?: string;
  states?: string[];
  initial?: string;
  triggers?: string[];
  /** True when triggered automatically by component props (e.g. `trigger { layout.display == "flex" }`). */
  derived?: boolean;
}

export type PcTokenCategory =
  | 'color'
  | 'radius'
  | 'spacing'
  | 'typography'
  | 'length'
  | 'angle'
  | 'duration'
  | 'number'
  | 'other';

export interface PcInferredToken {
  name: string;
  /** Dot-separated Paperclip reference path (e.g. `theme.body`) for emitting valid `var(...)` expressions. */
  refPath?: string;
  /** Canonical PC-relative declaring file (e.g. `theme.pc`), populated by the server semantic graph. */
  file?: string;
  /** Canonical authored dot-separated token name in `file` (e.g. `accent` or `palette.gold`), without import alias prefix. */
  declaredName?: string;
  isPublic?: boolean;
  typeName?: string;
  /** Canonical semantic token category derived by `paperclip::infer`. */
  category?: PcTokenCategory;
  inferredType: PcInferredType;
  value?: unknown;
  resolvedValue?: unknown;
}

export interface PcComponentUsage {
  file: string;
  inComponent?: string | null;
  elementId: string;
  line: number;
}

export interface PcComponentInterface {
  file: string;
  name: string;
  isPublic: boolean;
  target?: string;
  importAlias?: string | null;
  suggestedImportPath?: string | null;
  suggestedImportAlias?: string | null;
  /** Owning Paperclip package name (e.g. `"@mothership/kit"`) when external/workspace-linked. */
  package?: string | null;
  /** True when the owning package is read-only (`node_modules`). */
  readOnly?: boolean;
  label?: string;
  docText?: string;
  /** Optional shared `public type ...Props` contract implemented by this component (e.g. `"api.FeedStoryCardProps"`). */
  implements?: string | null;
  rootTag?: string;
  /** True when `rootTag` is declared with `ElementRole::Document` in the target's `TargetSchema`. */
  isDocumentRoot?: boolean;
  rootSourceId?: string;
  props?: PcInferredProp[];
  variants?: PcInferredVariant[];
  slots?: Array<{ name: string; defaultSlot?: boolean }>;
  drivers?: Array<{ name: string }>;
}

export interface PcDiagnosticItem {
  severity: 'error' | 'warning' | 'info' | string;
  altitude?: string;
  file: string;
  line: number;
  col: number;
  code: string;
  message: string;
  hint?: string | null;
}

export interface PcInferredDocVariant {
  name: string;
  qualifiedName: string;
  file: string;
  isPublic: boolean;
  docText?: string;
  hasTriggers: boolean;
  overrideCount: number;
}

export interface PcInferredTypographyPreview {
  fontFamily?: string;
  fontSize?: string;
  fontWeight?: string;
  fontStyle?: string;
}

export interface PcInferredStyleMixin {
  name: string;
  qualifiedName: string;
  file: string;
  isPublic: boolean;
  isTypography: boolean;
  summary?: string;
  preview?: PcInferredTypographyPreview;
  properties?: string[];
}

export interface PcGraphInterface {
  entry: string;
  target: string;
  tokens?: PcInferredToken[];
  types?: PcInferredTypeDecl[];
  docVariants?: PcInferredDocVariant[];
  styleMixins?: PcInferredStyleMixin[];
  components?: PcComponentInterface[];
  /** Cross-target public components mountable inside the active entry target (filtered by engine capabilities). */
  mountableComponents?: PcComponentInterface[];
  tokenDependents?: Record<string, Array<{ file: string; component: string; targetKind: string; targetName: string }>>;
  componentUsages?: Record<string, PcComponentUsage[]>;
}

export type PcPropertyOrigin =
  | { kind: 'baseStyle'; styleId: string }
  | { kind: 'inheritedComponentStyle'; component: string; styleId: string }
  | { kind: 'variantStyle'; combo: string[]; styleId: string }
  | { kind: 'mixin'; mixinPath: string }
  | { kind: 'elementArg'; argName: string }
  | { kind: 'instanceArg'; argName: string }
  | { kind: 'propDefault'; propName: string }
  | { kind: 'override'; path: string[]; overrideId: string };

export interface PcEvaluatedValue {
  value: unknown;
  origin: PcPropertyOrigin;
  tokenRef?: string;
  propRef?: string;
}

export interface PcEvaluatedNode {
  sourceId: string;
  tag: string;
  name?: string;
  args: Record<string, PcEvaluatedValue>;
  styles: Record<string, PcEvaluatedValue>;
  resolvedTokens?: Record<string, unknown>;
  children?: PcEvaluatedNode[];
}

export type PcSlotFillWarning =
  | { kind: 'duplicateInsert'; slotName: string; insertId: string }
  | { kind: 'shadowedDirectChildren'; instanceId: string }
  | { kind: 'unknownSlot'; slotName: string; insertId: string };

export type PcLayerKind =
  | 'component'
  | 'instance'
  | 'slot'
  | 'insert'
  | 'scene'
  | 'element'
  | 'text';

export type PcSlotState = 'filled' | 'fallback' | 'empty' | 'unrendered';

export interface PcInspectedSlotInfo {
  slotName: string;
  slotDefId: string;
  state: PcSlotState;
  ownerInstanceVirtId: string;
  ownerInstanceSourceId: string;
  ownerComponentName: string;
  explicitInsertId?: string | null;
  canOverrideInInstance: boolean;
  canClearSlot: boolean;
}

export interface PcAvailableModeOption {
  /** Valid Paperclip ref path in the inspected file (e.g. `"t.block"`, `"t.dark"`). */
  refPath: string;
  /** Unqualified variant name (e.g. `"block"`, `"dark"`). */
  name: string;
  /** Human-readable display label (e.g. `"Block"`, `"Dark"`). */
  label: string;
  /** Defining token/document file path. */
  file: string;
}

export type PcAppearance = 'light' | 'dark';
export type PcTextScale =
  | 'xSmall'
  | 'small'
  | 'medium'
  | 'default'
  | 'large'
  | 'xLarge'
  | 'xxLarge'
  | 'xxxLarge'
  | 'ax1'
  | 'ax2'
  | 'ax3'
  | 'ax4'
  | 'ax5';
export type PcContrastLevel = 'standard' | 'increased';
export type PcLayoutDir = 'ltr' | 'rtl';

export interface PcEnvironmentContext {
  appearance?: PcAppearance;
  textScale?: PcTextScale;
  contrast?: PcContrastLevel;
  reducedMotion?: boolean;
  reducedTransparency?: boolean;
  layoutDirection?: PcLayoutDir;
  deviceClass?: string | null;
  viewportSize?: [number, number] | null;
  themeSeed?: string | null;
}

export type PcValueFidelity = 'authored' | 'baseline';
export type PcLayerMode = 'replace' | 'wrap';

export type PcLayerOrigin =
  | { kind: 'platformDefault'; platform: string; label: string; tag?: string | null }
  | {
      kind: 'ancestorInherited';
      channel: string;
      ancestorVirtId: string;
      ancestorSourceId?: string | null;
      ancestorFile: string;
      ancestorTag: string;
      ancestorName?: string | null;
      styleId?: string | null;
    }
  | {
      kind: 'slotAmbient';
      slotName: string;
      slotVirtId: string;
      slotFile: string;
      styleId?: string | null;
    }
  | {
      kind: 'mixin';
      mixinPath: string;
      file: string;
      styleId: string;
      variantCombo?: string[];
    }
  | {
      kind: 'inheritedComponentStyle';
      component: string;
      file: string;
      styleId: string;
      variantCombo?: string[];
    }
  | { kind: 'baseStyle'; file: string; styleId: string }
  | { kind: 'variantStyle'; file: string; combo: string[]; styleId: string }
  | {
      kind: 'override';
      authorFile: string;
      authorComponent?: string | null;
      authorInstanceVirtId: string;
      authorInstanceSourceId: string;
      originalPath: string[];
      overrideId: string;
      variantCombo?: string[];
      callerDepth: number;
    }
  | { kind: 'elementArg'; file: string; argName: string }
  | { kind: 'instanceArg'; file: string; argName: string }
  | { kind: 'propDefault'; file: string; propName: string };

export interface PcPropHop {
  file: string;
  component?: string | null;
  instanceVirtId: string;
  argName: string;
}

export type PcOriginCause =
  | {
      kind: 'overrideVariant';
      variant: string;
      authorFile: string;
      authorComponent?: string | null;
      authorInstanceVirtId: string;
      originalPath: string[];
      overrideId: string;
    }
  | { kind: 'propChain'; propName: string; hops: PcPropHop[] }
  | { kind: 'explicitInherit'; fromLayerIndex: number }
  | { kind: 'modeScope'; mode: string; ownerVirtId: string };

export type PcLayerStatus =
  | { kind: 'active' }
  | { kind: 'shadowed'; by: number }
  | { kind: 'partiallyShadowed'; byChannels: string[] }
  | { kind: 'bridgedInherit'; sourceLayer: number };

export interface PcPropertyLayer {
  value: unknown;
  rawExpr?: string | null;
  tokenRef?: string | null;
  tokenMode?: string | null;
  propRef?: string | null;
  origin: PcLayerOrigin;
  status: PcLayerStatus;
  channel?: string | null;
  layerMode?: PcLayerMode;
  important?: boolean;
  causedBy?: PcOriginCause | null;
  fidelity?: PcValueFidelity;
}

export type PcInactiveReason =
  | { kind: 'variantOff'; combos: string[][] }
  | { kind: 'platformBranch'; platform: string }
  | { kind: 'pseudo'; pseudo: string }
  | { kind: 'modeOff'; mode: string };

export interface PcInactiveAssignment {
  reason: PcInactiveReason;
  value: unknown;
  rawExpr?: string | null;
  tokenRef?: string | null;
  origin: PcLayerOrigin;
}

export interface PcIneffectiveHint {
  code: string;
  message: string;
  suggestedFix?: string | null;
}

export interface PcPropertyStack {
  layers?: PcPropertyLayer[];
  inactive?: PcInactiveAssignment[];
  partialChannels?: Record<string, number>;
  ineffective?: PcIneffectiveHint | null;
}

export interface PcInspectedNode {
  virtId: string;
  sourceId?: string | null;
  sourceFile: string;
  kind: PcLayerKind;
  tag: string;
  name?: string | null;
  revision: number;
  isReadOnly?: boolean;
  isFallbackPreview?: boolean;
  /** True when this node is backed by an external declaration-only component (`render: None` + `script(...)`). */
  isExternal?: boolean;
  /** External package/module specifier (`script(src: "...")`) owning this component's visual internals. */
  externalSource?: string | null;
  /** Allowed wrapper style groups declared via `@editableStyleGroups(...)` (empty means unrestricted). */
  editableStyleGroups?: string[];
  ownerInstanceVirtId?: string | null;
  ownerInstanceSourceId?: string | null;
  componentRef?: string | null;
  componentFile?: string | null;
  /** Shared `public type ...Props` contract implemented by this component (when inspecting a component root). */
  implementsContract?: string | null;
  slotInfo?: PcInspectedSlotInfo | null;
  /** Active frame/element modes declared via `mode: t.block` or `mode: [t.dark, t.block]`. */
  modes?: string[];
  /** All `public variant`s backed by `token variant` blocks reachable from this file. */
  availableModes?: PcAvailableModeOption[];
  args: Record<string, PcEvaluatedValue>;
  styles: Record<string, PcEvaluatedValue>;
  pseudoStyles?: Record<string, Record<string, PcEvaluatedValue>>;
  globalStyles?: Record<string, Record<string, PcEvaluatedValue>>;
  styleExtends?: string[];
  text?: PcEvaluatedValue | null;
  activeVariants?: string[];
  resolvedTokens?: Record<string, unknown>;
  warnings?: PcSlotFillWarning[];
  diagnostics?: PcDiagnosticItem[];
  /** Effective target ID (`"html"`, `"swiftui"`, `"compose"`, etc.). */
  target?: string | null;
  /** Resolved preview environment context used for platform baselines & viewport triggers. */
  environment?: PcEnvironmentContext | null;
  /** Complete ordered assignment stacks + dormant assignments per property. */
  propertyStacks?: Record<string, PcPropertyStack>;
  /** Isolated per-pseudo-element property stacks (`"::before"`, `"::placeholder"`, etc.). */
  pseudoPropertyStacks?: Record<string, Record<string, PcPropertyStack>>;
}

export interface PcInspectedStyleMixin {
  id: string;
  name: string;
  isPublic: boolean;
  sourceFile: string;
  target?: string;
  reuseCount?: number;
  extends?: string[];
  styles: Record<string, PcEvaluatedValue>;
  pseudoStyles?: Record<string, Record<string, PcEvaluatedValue>>;
  globalStyles?: Record<string, Record<string, PcEvaluatedValue>>;
  nestedVariants?: string[][];
  resolvedTokens?: Record<string, unknown>;
  revision?: number;
}

/**
 * Discriminated union for Studio's Paperclip Inspector target:
 * - `'node'`: a live canvas element, component root, instance, text, or slot.
 * - `'styleMixin'`: a standalone top-level `public style` / `style` asset (never fakes a canvas `virtId`).
 */
export type PcInspectedTarget =
  | { kind: 'node'; node: PcInspectedNode }
  | { kind: 'styleMixin'; mixin: PcInspectedStyleMixin };

export type PcExpr =
  | { kind: 'number'; value: number }
  | { kind: 'measurement'; value: { value: number; unit: string } }
  | { kind: 'hexColor'; value: string }
  | { kind: 'bool'; value: boolean }
  | { kind: 'str'; value: string }
  | { kind: 'keyword'; value: string }
  | { kind: 'var'; value: { segments: string[] } }
  | { kind: 'list'; value: PcExpr[] }
  | { kind: 'map'; value: Array<[string, PcExpr]> }
  | { kind: 'spaced'; value: PcExpr[] }
  | { kind: 'raw'; value: string };

export type PcMutationOp =
  | { op: 'setPropDefault'; component: string; prop: string; value: PcExpr }
  | { op: 'setPropDefaultSubKey'; component: string; prop: string; path: string[]; value: PcExpr }
  | { op: 'clearPropDefault'; component: string; prop: string }
  | { op: 'setElementTag'; elementId: string; tag: string }
  | { op: 'setElementArg'; elementId: string; arg: string; path?: string[]; value: PcExpr }
  | { op: 'removeElementArg'; elementId: string; arg: string; path?: string[] }
  | {
      op: 'setElementStyleDecl';
      elementId: string;
      variantCombo?: string[];
      property: string;
      value: PcExpr;
    }
  | {
      op: 'setElementStyleSubKey';
      elementId: string;
      variantCombo?: string[];
      property: string;
      path: string[];
      value: PcExpr;
    }
  | {
      op: 'removeElementStyleSubKey';
      elementId: string;
      variantCombo?: string[];
      property: string;
      path: string[];
    }
  | {
      op: 'removeElementStyleDecl';
      elementId: string;
      variantCombo?: string[];
      property: string;
    }
  | {
      op: 'setOverrideStyleDecl';
      instanceId: string;
      path: string[];
      variantCombo?: string[];
      property: string;
      value: PcExpr;
    }
  | {
      op: 'removeOverrideStyleDecl';
      instanceId: string;
      path: string[];
      variantCombo?: string[];
      property: string;
    }
  | {
      op: 'setOverrideAttr';
      instanceId: string;
      path: string[];
      attr: string;
      value: PcExpr;
    }
  | {
      op: 'removeOverrideAttr';
      instanceId: string;
      path: string[];
      attr: string;
    }
  | {
      op: 'setOverrideVariants';
      instanceId: string;
      path: string[];
      variants: string[];
    }
  | {
      op: 'setStyleExtends';
      elementId: string;
      variantCombo?: string[];
      mixins: string[];
    }
  | {
      op: 'insertChildElement';
      parentId: string;
      index?: number;
      element: {
        id: string;
        namespace?: string | null;
        tag: string;
        name?: string | null;
        args: Array<[string, PcExpr]>;
        styles: unknown[];
        overrides: unknown[];
        children: unknown[];
      };
    }
  | { op: 'removeChildElement'; parentId: string; childId: string }
  | { op: 'createComponent'; name: string; isPublic?: boolean; rootTag?: string }
  | { op: 'convertToComponent'; elementId: string; name: string }
  | { op: 'detachInstance'; instanceId: string }
  | { op: 'convertToSlot'; elementId: string; name: string }
  | { op: 'unwrapSlot'; slotId: string }
  | { op: 'addSlot'; parentId: string; name: string; index?: number }
  | {
      op: 'insertIntoSlot';
      instanceId: string;
      slotName: string;
      index?: number;
      element: {
        id: string;
        namespace?: string | null;
        tag: string;
        name?: string | null;
        args: Array<[string, PcExpr]>;
        styles: unknown[];
        overrides: unknown[];
        children: unknown[];
      };
    }
  | { op: 'moveNode'; nodeId: string; targetId: string; position: 'before' | 'inside' | 'after' }
  | { op: 'renameNode'; nodeId: string; name: string }
  | { op: 'deleteNode'; nodeId: string }
  | { op: 'setFrameBounds'; targetId: string; x: number; y: number; width: number; height: number }
  | { op: 'removeFrameBounds'; targetId: string }
  | { op: 'setTextValue'; textId: string; value: PcExpr }
  | { op: 'ensureImport'; path: string; namespace: string }
  | { op: 'removeImport'; path: string; namespace: string }
  | {
      op: 'setElementPseudoStyleDecl';
      elementId: string;
      variantCombo?: string[];
      pseudo: string;
      property: string;
      value: PcExpr;
    }
  | {
      op: 'removeElementPseudoStyleDecl';
      elementId: string;
      variantCombo?: string[];
      pseudo: string;
      property: string;
    }
  | {
      op: 'setSlotStyleDecl';
      slotId: string;
      variantCombo?: string[];
      property: string;
      value: PcExpr;
      styleIndex?: number;
    }
  | {
      op: 'removeSlotStyleDecl';
      slotId: string;
      variantCombo?: string[];
      property: string;
    }
  | {
      op: 'setNodeGlobalStyleDecl';
      nodeId: string;
      variantCombo?: string[];
      globalTarget: string;
      property: string;
      value: PcExpr;
      styleIndex?: number;
    }
  | {
      op: 'removeNodeGlobalStyleDecl';
      nodeId: string;
      variantCombo?: string[];
      globalTarget: string;
      property: string;
    }
  | {
      op: 'setStyleMixinNestedDecl';
      mixinName: string;
      variantCombo?: string[];
      pseudo?: string | null;
      globalTarget?: string | null;
      property: string;
      value: PcExpr;
      styleIndex?: number;
    }
  | {
      op: 'removeStyleMixinNestedDecl';
      mixinName: string;
      variantCombo?: string[];
      pseudo?: string | null;
      globalTarget?: string | null;
      property: string;
    }
  | { op: 'duplicateNode'; nodeId: string }
  | { op: 'addProp'; component: string; name: string; propType?: string; default?: PcExpr }
  | { op: 'removeProp'; component: string; name: string }
  | { op: 'addVariant'; component: string; name: string; states?: string[] }
  | { op: 'removeVariant'; component: string; name: string }
  | { op: 'addToken'; name: string; isPublic?: boolean; value: PcExpr }
  | { op: 'setToken'; name: string; value: PcExpr }
  | { op: 'removeToken'; name: string }
  | {
      op: 'addStyleMixin';
      name: string;
      isPublic?: boolean;
      declarations: Array<[string, PcExpr]>;
    }
  | { op: 'removeStyleMixin'; name: string }
  | {
      op: 'setBlendProp';
      component: string;
      blendIndex: number;
      property: string;
      value?: PcExpr | null;
    }
  | {
      op: 'upsertBlendStop';
      component: string;
      blendIndex: number;
      stopIndex?: number | null;
      insertAt?: number | null;
      at: PcExpr;
      state: string;
      easing?: PcExpr | null;
    }
  | {
      op: 'retimeBlendStop';
      component: string;
      blendIndex: number;
      stopIndex: number;
      at: PcExpr;
    }
  | {
      op: 'removeBlendStop';
      component: string;
      blendIndex: number;
      stopIndex: number;
    };

export type PcRefactorDeletePolicy =
  | 'refuseIfUsed'
  | 'detachAndInline'
  | 'leaveBrokenRef'
  | 'cascadeDelete';

export interface PcRefactorImpactSite {
  file: string;
  component?: string | null;
  nodeId: string;
  kind: string;
  detail: string;
}

export interface PcRefactorResult {
  ok: boolean;
  dryRun?: boolean;
  rev?: number;
  changedFiles?: string[];
  addedFiles?: string[];
  removedFiles?: string[];
  impact?: { sites: PcRefactorImpactSite[] };
  externalApiImpacts?: Array<{
    file: string;
    symbolKind: string;
    oldName: string;
    newName?: string | null;
  }>;
  error?: string;
}

export interface PcRefactorSuggestion {
  id: string;
  title: string;
  confidence?: number;
  impact?: { sites: PcRefactorImpactSite[] };
  suggestedOp: Record<string, unknown>;
}

export interface PcLayerNode {
  virtId: string;
  sourceId?: string | null;
  sourceFile?: string | null;
  kind: PcLayerKind;
  label: string;
  tagType?: string | null;
  sceneIndex?: number | null;
  componentRef?: string | null;
  componentSourceId?: string | null;
  instanceId?: string | null;
  slotName?: string | null;
  slotDefId?: string | null;
  slotState?: PcSlotState | null;
  isFallbackPreview?: boolean;
  isCycle?: boolean;
  inComponent?: boolean;
  hasScript?: boolean;
  /** True when backed by an external declaration-only component (`render: None` + `script(...)`). */
  isExternal?: boolean;
  isPublic?: boolean;
  /** True when this component's root element is declared with `ElementRole::Document` in its target schema. */
  isDocumentRoot?: boolean;
  children?: PcLayerNode[];
}

export interface PcLayerTree {
  entry: string;
  target: string;
  revision?: number;
  nodes: PcLayerNode[];
}

export interface PcEntryInfo {
  id: string;
  path: string;
  target: string;
  label: string;
  active: boolean;
}

export interface PcComponentUsageHit {
  file: string;
  component: string;
  nodeId: string;
}

export interface PcProjectIndex {
  tokenFiles?: Array<{ path: string; tokens: Record<string, unknown> }>;
  styleLibraries?: Array<{ path: string; target: string; styles: string[]; triggers: string[] }>;
  canvases?: Array<{ path: string; target: string; label: string; components: string[] }>;
  embeddableWidgets?: Array<{ path: string; target: string; component: string }>;
  allTokens?: Record<string, unknown>;
  importersByFile?: Record<string, string[]>;
  componentUsedBy?: Record<string, PcComponentUsageHit[]>;
}

export interface PcFilesListing {
  entries: PcEntryInfo[];
  files: Record<string, string>;
  index?: PcProjectIndex;
}

/**
 * Shared canonical sanitizer turning a user-entered Text Style name (e.g. `"hero title"` or
 * `"2xl-heading"`) into a valid PascalCase Paperclip `style` identifier.
 */
export function sanitizeStyleMixinName(raw: string): string {
  const words = raw
    .trim()
    .split(/[^a-zA-Z0-9]+/)
    .filter(Boolean);
  if (words.length === 0) return '';
  const pascal = words.map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join('');
  return /^[0-9]/.test(pascal) ? `Style${pascal}` : pascal;
}
