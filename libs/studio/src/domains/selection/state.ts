import type { Box, NodeRef, PcEvaluatedValue } from '@dotwork/stage-protocol';

export type DraftPin = {
  /** Normalized [0..1] stage coordinates (Particle/WGSL stages). */
  x: number;
  y: number;
  /** Infinite-canvas world coordinates (Paperclip HTML surfaces). */
  worldX?: number;
  worldY?: number;
  entityId: string | null;
  entityName: string | null;
  sourceId?: string | null;
  sourceFile?: string | null;
  targetRef?: NodeRef | null;
  targetBox?: Box | null;
};

export type EditingScopeKind = 'document' | 'mount' | 'component';

/**
 * One level in Studio's unified editing scope stack:
 * - depth 0 = root document (`kind: 'document'`)
 * - cross-target `<Mount>` drill-in (`kind: 'mount'`)
 * - same-target Component Workshop drill-in (`kind: 'component'`)
 */
export type EditingScope = {
  kind?: EditingScopeKind;
  /** `null` at depth 0 (root); `MountedTarget.virtId` for `'mount'`; `componentVirtId` for `'component'`. */
  instanceVirtId: string | null;
  /** Compiled artifact lookup key (`sourceFile::componentName`) for mounted child scopes. */
  artifactKey: string | null;
  targetId: string;
  label: string;
  sourceFile: string;
  readOnly: boolean;
  usageCount: number;
  /** Component Workshop metadata (`kind === 'component'`). */
  componentName?: string;
  componentVirtId?: string;
  componentSourceId?: string | null;
  /** Instance id we entered from (restored when stepping back out). */
  returnEntityId?: string | null;
  /** Live scene instance runtime entity id (e.g. `"boat"`), when present in the active scene. */
  liveInstanceEntityId?: string | null;
  /** Component Workshop view mode (`'context'` dims siblings; `'isolated'` solos the component). */
  viewMode?: 'context' | 'isolated';
  /** Component-local active variant combo (kept strictly separate from global `stage.activeDocVariants`). */
  activeVariants?: string[];
  /** Call-site evaluated args captured on `<Mount>` drill-in so override provenance survives selection clear. */
  callSiteArgs?: Record<string, PcEvaluatedValue>;
};

export type MarqueeOriginSnapshot = {
  entityIds: string[];
  selectedRef: NodeRef | null;
};

export type SelectionState = {
  /** Primary selected entity / node ID — always equals `entityIds[0] ?? null`. */
  entityId: string | null;
  /** Ordered canonical selection set (`length > 1` activates Batch & AI Selection Mode). */
  entityIds: string[];
  selectedRef: NodeRef | null;
  /** Pre-marquee selection snapshot owned by the store for live additive shrink & Escape cancel. */
  marqueeOrigin: MarqueeOriginSnapshot | null;
  /** Unified editing scope stack; `scopeStack[scopeStack.length - 1]` is the active scope. */
  scopeStack: EditingScope[];
  focusedEntityId: string | null;
  hoveredEntityId: string | null;
  pinId: string | null;
  draftPin: DraftPin | null;
};

export const initialSelectionState: SelectionState = {
  entityId: null,
  entityIds: [],
  selectedRef: null,
  marqueeOrigin: null,
  scopeStack: [],
  focusedEntityId: null,
  hoveredEntityId: null,
  pinId: null,
  draftPin: null,
};
