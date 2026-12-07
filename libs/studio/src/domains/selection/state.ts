import type { NodeRef } from '@dotwork/stage-protocol';

export type DraftPin = {
  /** Normalized [0..1] stage coordinates (Particle/WGSL stages). */
  x: number;
  y: number;
  /** Infinite-canvas world coordinates (Paperclip HTML surfaces). */
  worldX?: number;
  worldY?: number;
  entityId: string | null;
  entityName: string | null;
};

/**
 * One level in Studio's unified editing scope stack (depth 0 = root document;
 * double-clicking a cross-target `<Mount>` pushes a child scope onto the stack).
 */
export type EditingScope = {
  /** `null` at depth 0 (root); `MountedTarget.virtId` when drilled into a mounted child. */
  instanceVirtId: string | null;
  /** Compiled artifact lookup key (`sourceFile::componentName`) for mounted child scopes. */
  artifactKey: string | null;
  targetId: string;
  label: string;
  sourceFile: string;
  readOnly: boolean;
  usageCount: number;
};

export type SelectionState = {
  entityId: string | null;
  selectedRef: NodeRef | null;
  /** Unified editing scope stack; `scopeStack[scopeStack.length - 1]` is the active scope. */
  scopeStack: EditingScope[];
  focusedEntityId: string | null;
  hoveredEntityId: string | null;
  pinId: string | null;
  draftPin: DraftPin | null;
};

export const initialSelectionState: SelectionState = {
  entityId: null,
  selectedRef: null,
  scopeStack: [],
  focusedEntityId: null,
  hoveredEntityId: null,
  pinId: null,
  draftPin: null,
};
