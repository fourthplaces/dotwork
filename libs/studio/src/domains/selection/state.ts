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

export type SelectionState = {
  entityId: string | null;
  focusedEntityId: string | null;
  hoveredEntityId: string | null;
  pinId: string | null;
  draftPin: DraftPin | null;
};

export const initialSelectionState: SelectionState = {
  entityId: null,
  focusedEntityId: null,
  hoveredEntityId: null,
  pinId: null,
  draftPin: null,
};
