import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  DEFAULT_AI_STANDARDS,
  formatStandardsToml,
  type AiStandardsConfig,
} from '@dotwork/ui';

export interface UseAiStandardsResult {
  standards: AiStandardsConfig;
  tomlSnippet: string | null;
  saving: boolean;
  syncedToDisk: boolean;
  updateStandards: (next: AiStandardsConfig) => void;
}

/**
 * Syncs the flat AI Standards configuration bidirectionally with `dotwork-server`
 * (`/api/dotwork/sessions/{id}/standards` or `/api/dotwork/standards` -> `dotwork.toml`),
 * falling back cleanly to local state when running offline/embedded.
 */
export function useAiStandards(refreshKey: boolean): UseAiStandardsResult {
  const [standards, setStandards] = useState<AiStandardsConfig>(DEFAULT_AI_STANDARDS);
  const [tomlSnippet, setTomlSnippet] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [syncedToDisk, setSyncedToDisk] = useState(false);

  const endpoint = useMemo(() => {
    if (typeof window === 'undefined') return null;
    const params = new URLSearchParams(window.location.search);
    const serverParam = params.get('server')?.replace(/\/+$/, '') ?? '';
    const sessionParam = params.get('session') ?? '';
    const base = serverParam || window.location.origin;
    if (!base.startsWith('http://') && !base.startsWith('https://')) return null;
    return sessionParam
      ? `${base}/api/dotwork/sessions/${encodeURIComponent(sessionParam)}/standards`
      : `${base}/api/dotwork/standards`;
  }, []);

  useEffect(() => {
    if (!endpoint) return;
    let cancelled = false;
    fetch(endpoint)
      .then((res) => (res.ok ? res.json() : null))
      .then((data) => {
        if (cancelled || !data?.ok || !data.standards) return;
        setStandards(data.standards as AiStandardsConfig);
        if (typeof data.tomlSnippet === 'string') setTomlSnippet(data.tomlSnippet);
        setSyncedToDisk(true);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [endpoint, refreshKey]);

  const updateStandards = useCallback(
    (next: AiStandardsConfig) => {
      setStandards(next);
      setTomlSnippet(formatStandardsToml(next));
      if (!endpoint) return;
      setSaving(true);
      fetch(endpoint, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(next),
      })
        .then((res) => (res.ok ? res.json() : null))
        .then((data) => {
          if (data?.ok) {
            if (typeof data.tomlSnippet === 'string') setTomlSnippet(data.tomlSnippet);
            setSyncedToDisk(true);
          }
        })
        .catch(() => {})
        .finally(() => setSaving(false));
    },
    [endpoint],
  );

  return { standards, tomlSnippet, saving, syncedToDisk, updateStandards };
}
