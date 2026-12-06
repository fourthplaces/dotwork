import type { QueuedMessage, QueuedMessageAttachment } from './state.ts';

export type CoalescedBatch = {
  matched: QueuedMessage[];
  remaining: QueuedMessage[];
  projectId: string;
  entityId: string | null;
  pinId: string | null;
  combinedText: string;
  combinedAttachments: QueuedMessageAttachment[];
};

/**
 * Pure FIFO coalescer for queued draft messages:
 * Groups all pending drafts sharing the earliest item's `(projectId, pinId)` scope into a
 * single chronological directive so rapid-fire message blasts become 1 coherent turn instead
 * of N redundant turns, while preserving drafts anchored to different pins/projects separately.
 */
export function coalesceNextQueuedBatch(
  items: readonly QueuedMessage[],
  preferredProjectId?: string | null,
): CoalescedBatch | null {
  if (items.length === 0) return null;
  const anchor =
    (preferredProjectId
      ? items.find((m) => m.projectId === preferredProjectId)
      : undefined) ?? items[0]!;

  const matched: QueuedMessage[] = [];
  const remaining: QueuedMessage[] = [];

  for (const item of items) {
    if (item.projectId === anchor.projectId && item.pinId === anchor.pinId) {
      matched.push(item);
    } else {
      remaining.push(item);
    }
  }

  if (matched.length === 0) return null;

  const combinedText =
    matched.length === 1
      ? matched[0]!.text
      : matched.map((m, i) => `${i + 1}) ${m.text}`).join('\n');

  const seenAtts = new Set<string>();
  const combinedAttachments: QueuedMessageAttachment[] = [];
  for (const m of matched) {
    for (const att of m.attachments) {
      if (!seenAtts.has(att.id)) {
        seenAtts.add(att.id);
        combinedAttachments.push(att);
      }
    }
  }

  // Use the latest non-null target entity in the batch (so follow-ups refining target win).
  let entityId: string | null = null;
  for (const m of matched) {
    if (m.entityId) entityId = m.entityId;
  }

  return {
    matched,
    remaining,
    projectId: anchor.projectId,
    entityId,
    pinId: anchor.pinId,
    combinedText,
    combinedAttachments,
  };
}
