// HOW MANY STROKES A COMPARISON ASKS OF AN ENGINE: all of them, or no more than an exported book may
// draw. The cap is BRUSHWORK_MAX_INSTANCES in the compiler's portable_gpu.rs, and a test holds the two
// together (test/brushwork-comparison.test.mjs).
export const EXPORT_INSTANCE_LIMIT = 65_536;

export function instanceLimit(count, exportLimit) {
  if (!Number.isSafeInteger(count) || count < 0)
    throw new RangeError('A stroke count must be a whole number, 0 or more: ' + count);
  return exportLimit ? Math.min(count, EXPORT_INSTANCE_LIMIT) : count;
}
