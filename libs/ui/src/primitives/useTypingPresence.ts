import { useCallback, useEffect, useRef } from 'react';

const TYPING_RENEW_MS = 2000;
const TYPING_IDLE_CLEAR_MS = 2600;

/**
 * Edge-triggered + TTL-renewed typing presence hook.
 *
 * Instead of dispatching a global state event & network RPC on every single keystroke,
 * emits `onTypingChange(true)` once when typing starts, renews at most every 2s while
 * actively typing (comfortably inside the 3.5s server TTL), and emits `false` on clear,
 * submit, unmount, or 2.6s of inactivity.
 */
export function useTypingPresence(onTypingChange?: (typing: boolean) => void) {
  const cbRef = useRef(onTypingChange);
  cbRef.current = onTypingChange;
  const activeRef = useRef(false);
  const lastSentAtRef = useRef(0);
  const idleTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const clearTimer = () => {
    if (idleTimerRef.current !== null) {
      clearTimeout(idleTimerRef.current);
      idleTimerRef.current = null;
    }
  };

  const notifyTyping = useCallback((hasContent: boolean) => {
    const cb = cbRef.current;
    if (!cb) return;
    if (!hasContent) {
      clearTimer();
      if (activeRef.current) {
        activeRef.current = false;
        lastSentAtRef.current = 0;
        cb(false);
      }
      return;
    }

    const now = Date.now();
    if (!activeRef.current || now - lastSentAtRef.current >= TYPING_RENEW_MS) {
      activeRef.current = true;
      lastSentAtRef.current = now;
      cb(true);
    }

    clearTimer();
    idleTimerRef.current = setTimeout(() => {
      idleTimerRef.current = null;
      if (activeRef.current) {
        activeRef.current = false;
        lastSentAtRef.current = 0;
        cbRef.current?.(false);
      }
    }, TYPING_IDLE_CLEAR_MS);
  }, []);

  useEffect(() => {
    return () => {
      clearTimer();
      if (activeRef.current) {
        activeRef.current = false;
        cbRef.current?.(false);
      }
    };
  }, []);

  return notifyTyping;
}
