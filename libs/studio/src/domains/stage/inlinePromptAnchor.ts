// Pure world-to-viewport anchor calculation and viewport clamping for the
// Inline Studio Canvas Prompt Pill ("Cmd+K / Cmd+J on what you clicked").
// Target-agnostic: operates strictly on canonical world `Box` + camera `Transform`.

import type { Box, Transform } from '@dotwork/stage-protocol';
import {
  selectActiveProject,
  selectExtraSelectedBoxes,
  selectSelectedBox,
} from '../../app/selectors.ts';
import type { DotworkState } from '../../app/state.ts';

export interface InlinePromptAnchorInput {
  readonly box: Box;
  readonly transform: Transform;
  readonly viewportWidth: number;
  readonly viewportHeight: number;
  readonly expanded: boolean;
  readonly safeTop?: number;
  readonly safeBottom?: number;
  readonly safeLeft?: number;
  readonly safeRight?: number;
  readonly safeMarginX?: number;
}

export interface InlinePromptAnchorResult {
  readonly visible: boolean;
  readonly x: number;
  readonly y: number;
  readonly placement: 'below' | 'above';
}

const COMPACT_WIDTH = 152;
const COMPACT_HEIGHT = 32;
const EXPANDED_WIDTH = 384;
const EXPANDED_HEIGHT = 42;
const GAP_BELOW = 12;
const GAP_ABOVE = 28; // clears top-left selection name badge (-20px) + breathing room

export function computeUnionSelectionBox(boxes: readonly Box[]): Box | null {
  let minX = Number.POSITIVE_INFINITY;
  let minY = Number.POSITIVE_INFINITY;
  let maxX = Number.NEGATIVE_INFINITY;
  let maxY = Number.NEGATIVE_INFINITY;
  for (const b of boxes) {
    if (
      !Number.isFinite(b.x) ||
      !Number.isFinite(b.y) ||
      !Number.isFinite(b.width) ||
      !Number.isFinite(b.height) ||
      b.width <= 0 ||
      b.height <= 0
    ) {
      continue;
    }
    if (b.x < minX) minX = b.x;
    if (b.y < minY) minY = b.y;
    if (b.x + b.width > maxX) maxX = b.x + b.width;
    if (b.y + b.height > maxY) maxY = b.y + b.height;
  }
  if (!Number.isFinite(minX) || !Number.isFinite(minY)) return null;
  return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
}

export function computeInlinePromptAnchor(
  input: InlinePromptAnchorInput,
): InlinePromptAnchorResult {
  const { box, transform, viewportWidth, viewportHeight, expanded } = input;
  const safeTop = input.safeTop ?? 64;
  const safeBottom = input.safeBottom ?? 88;
  const fallbackMarginX = input.safeMarginX ?? 16;
  const safeLeft = input.safeLeft ?? fallbackMarginX;
  const safeRight = input.safeRight ?? fallbackMarginX;

  if (
    viewportWidth <= 0 ||
    viewportHeight <= 0 ||
    box.width <= 0 ||
    box.height <= 0 ||
    !Number.isFinite(transform.x) ||
    !Number.isFinite(transform.y) ||
    !Number.isFinite(transform.z) ||
    transform.z <= 0
  ) {
    return { visible: false, x: 0, y: 0, placement: 'below' };
  }

  const left = transform.x + box.x * transform.z;
  const top = transform.y + box.y * transform.z;
  const width = box.width * transform.z;
  const height = box.height * transform.z;
  const right = left + width;
  const bottom = top + height;

  // Hide when selection is completely outside the visible viewport.
  if (right < -8 || left > viewportWidth + 8 || bottom < -8 || top > viewportHeight + 8) {
    return { visible: false, x: 0, y: 0, placement: 'below' };
  }

  const availableWidth = Math.max(0, viewportWidth - safeLeft - safeRight);
  const estWidth = expanded
    ? Math.min(EXPANDED_WIDTH, Math.max(220, availableWidth))
    : Math.min(COMPACT_WIDTH, Math.max(120, availableWidth));
  const estHeight = expanded ? EXPANDED_HEIGHT : COMPACT_HEIGHT;

  const minY = safeTop;
  const maxY = Math.max(minY, viewportHeight - safeBottom - estHeight);

  const belowY = bottom + GAP_BELOW;
  const aboveY = top - estHeight - GAP_ABOVE;

  let placement: 'below' | 'above' = 'below';
  let rawY = belowY;
  if (belowY > maxY && aboveY >= minY) {
    placement = 'above';
    rawY = aboveY;
  } else if (belowY > maxY) {
    rawY = maxY;
  } else if (belowY < minY) {
    rawY = minY;
  }

  const centerX = left + width / 2;
  const minX = safeLeft;
  const maxX = Math.max(minX, viewportWidth - estWidth - safeRight);
  const rawX = Math.min(maxX, Math.max(minX, centerX - estWidth / 2));

  return {
    visible: true,
    x: Math.round(rawX),
    y: Math.round(rawY),
    placement,
  };
}

export function resolveCanvasSafeInsets(st: DotworkState): {
  readonly safeLeft: number;
  readonly safeRight: number;
} {
  const safeLeft = st.workspace.leftPanelOpen
    ? Math.max(16, Math.round(st.workspace.leftPanelWidth) + 26)
    : 16;
  const safeRight = st.workspace.rightPanelOpen
    ? Math.max(16, Math.round(st.workspace.rightPanelWidth) + 26)
    : 16;
  return { safeLeft, safeRight };
}

export function resolveSelectionUnionBox(st: DotworkState): Box | null {
  const selected = selectSelectedBox(st);
  if (!selected) return null;
  const extras = selectExtraSelectedBoxes(st);
  if (extras.length === 0) return selected.box;
  return computeUnionSelectionBox([selected.box, ...extras.map((e) => e.box)]) ?? selected.box;
}

/**
 * Single source of truth for whether the floating Inline Selection Prompt Pill
 * should claim the selected layer (and handle `Cmd+J` in place instead of opening
 * the bottom dock Direct drawer).
 */
export function isInlineSelectionPromptEligible(
  st: DotworkState,
  historyActive: boolean,
  viewportDims?: { width: number; height: number },
  inlineTextEditing = false,
): boolean {
  if (historyActive) return false;
  if (!selectActiveProject(st)) return false;
  if (st.workspace.previewMode) return false;
  if (st.workspace.isFileDragging || st.workspace.activeDragSource) return false;
  if (st.canvas.placingComment || inlineTextEditing) return false;
  if (st.session.doodleMode !== 'off') return false;
  if (
    st.session.followingPeerId ||
    (st.session.followMode.kind === 'auto' && !st.session.followMode.paused)
  ) {
    return false;
  }
  if (
    st.modals.doodle ||
    st.modals.newProject ||
    st.modals.quickFind ||
    st.modals.shortcuts
  ) {
    return false;
  }
  const box = resolveSelectionUnionBox(st);
  if (!box) return false;
  const width = viewportDims && viewportDims.width > 0 ? viewportDims.width : st.canvas.size.width;
  const height = viewportDims && viewportDims.height > 0 ? viewportDims.height : st.canvas.size.height;
  if (width > 0 && height > 0) {
    const anchor = computeInlinePromptAnchor({
      box,
      transform: st.canvas.transform,
      viewportWidth: width,
      viewportHeight: height,
      expanded: false,
    });
    return anchor.visible;
  }
  return true;
}
