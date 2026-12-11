import { useCallback, useRef } from 'react';

/**
 * Pure, clockless typing presence hook for `@dotwork/ui`.
 *
 * - Emits `onTypingChange(true)` on active keystrokes so downstream engines (`roomEngine`)
 *   can accurately reset their idle TTL timer for both fast and slow typists (while
 *   `roomEngine` throttles network RPCs to <= 1 per 2s and `rootReducer` treats
 *   `ui/typingChanged` as a zero-state-write no-op -> 0 React re-renders).
 * - Deduplicates `onTypingChange(false)` so repeated clear/blur calls only emit once
 *   when transitioning from active -> idle.
 * - Keeps `@dotwork/ui` completely free of clocks and `useEffect`.
 */
export function useTypingPresence(onTypingChange?: (typing: boolean) => void) {
  const cbRef = useRef(onTypingChange);
  cbRef.current = onTypingChange;
  const activeRef = useRef(false);

  return useCallback((hasContent: boolean) => {
    const cb = cbRef.current;
    if (!cb) return;
    if (!hasContent) {
      if (activeRef.current) {
        activeRef.current = false;
        cb(false);
      }
      return;
    }

    activeRef.current = true;
    cb(true);
  }, []);
}
