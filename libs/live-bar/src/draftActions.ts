import type { ImpactGalleryCardItem, ImpactGateBanner } from '@dotwork/ui/live-bar';

export type FetchLike = (
  input: string,
  init?: { method?: string; headers?: Record<string, string>; body?: string },
) => Promise<{ ok: boolean; status: number; json(): Promise<unknown> }>;

export interface DraftActionResult {
  ok: boolean;
  error?: string;
  durabilityWarnings?: string[];
}

export interface LiveDraftPreparePayload {
  refName?: string;
  beatId?: string;
  draftTreeSha256?: string;
  mainTreeSha256?: string;
  compatibility?:
    | 'clean'
    | 'needsDependencies'
    | 'blockedByLock'
    | 'hasConflicts'
    | 'hasDiagnostics';
  changedPaths?: string[];
  affectedComponentCount?: number;
  compositionConflicts?: Array<{ path: string; reason: string }>;
  missingDependencyPaths?: string[];
  lockedConflicts?: string[];
  diagnostics?: Array<{ message: string; file?: string }>;
  gateVerdict?: ImpactGateBanner | null;
  impactGallery?: ImpactGalleryCardItem[];
}

export interface PrepareDraftResult {
  ok: boolean;
  error?: string;
  needsReview: boolean;
  payload?: LiveDraftPreparePayload;
}

async function parseJsonSafe(res: { json(): Promise<unknown> }): Promise<Record<string, unknown>> {
  try {
    const val = await res.json();
    return val && typeof val === 'object' ? (val as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

export async function toggleCompareMode(
  fetchFn: FetchLike,
  mode: 'draft' | 'disk',
): Promise<DraftActionResult> {
  const res = await fetchFn('/__dotwork/compare', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ mode }),
  });
  const data = await parseJsonSafe(res);
  if (!res.ok || data.ok !== true) {
    return {
      ok: false,
      error:
        typeof data.error === 'string' && data.error.trim()
          ? data.error
          : `Compare request failed (HTTP ${res.status})`,
    };
  }
  const durabilityWarnings: string[] = [];
  if (Array.isArray(data.durabilityWarnings)) {
    for (const w of data.durabilityWarnings) {
      if (typeof w === 'string' && w.trim()) durabilityWarnings.push(w.trim());
    }
  }
  if (typeof data.persistenceWarning === 'string' && data.persistenceWarning.trim()) {
    if (!durabilityWarnings.includes(data.persistenceWarning.trim())) {
      durabilityWarnings.push(data.persistenceWarning.trim());
    }
  }
  return {
    ok: true,
    durabilityWarnings: durabilityWarnings.length > 0 ? durabilityWarnings : undefined,
  };
}

export interface DiscardDraftGuards {
  expectedBeatId?: string;
  expectedTreeSha256?: string;
}

export async function discardLiveDraft(
  fetchFn: FetchLike,
  sessionId: string,
  refName: string,
  guards?: DiscardDraftGuards,
): Promise<DraftActionResult> {
  const payload: Record<string, unknown> = { refName };
  if (guards?.expectedBeatId) payload.expectedBeatId = guards.expectedBeatId;
  if (guards?.expectedTreeSha256) payload.expectedTreeSha256 = guards.expectedTreeSha256;
  const res = await fetchFn(
    `/__dotwork/api/sessions/${encodeURIComponent(sessionId)}/draft/discard`,
    {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(payload),
    },
  );
  const data = await parseJsonSafe(res);
  if (!res.ok || data.ok !== true) {
    return {
      ok: false,
      error:
        typeof data.error === 'string' && data.error.trim()
          ? data.error
          : `Revert failed (HTTP ${res.status})`,
    };
  }
  const durabilityWarnings: string[] = [];
  if (Array.isArray(data.durabilityWarnings)) {
    for (const w of data.durabilityWarnings) {
      if (typeof w === 'string' && w.trim()) durabilityWarnings.push(w.trim());
    }
  }
  if (typeof data.persistenceWarning === 'string' && data.persistenceWarning.trim()) {
    if (!durabilityWarnings.includes(data.persistenceWarning.trim())) {
      durabilityWarnings.push(data.persistenceWarning.trim());
    }
  }
  return {
    ok: true,
    durabilityWarnings: durabilityWarnings.length > 0 ? durabilityWarnings : undefined,
  };
}

export type LiveDraftStrategySpec =
  | { kind: 'detach'; preserveHeadProps: boolean }
  | { kind: 'fork'; componentName?: string }
  | { kind: 'upstream'; includeSharedTokens: boolean };

function serializeDraftStrategy(
  strategy: LiveDraftStrategySpec | undefined,
  scopeFile?: string,
  scopeElementId?: string,
) {
  if (!strategy) return undefined;
  const cleanFile = scopeFile?.trim();
  const cleanElementId = scopeElementId?.trim();
  return {
    kind: strategy.kind,
    file: cleanFile || undefined,
    elementId: cleanElementId || undefined,
    preserveHeadProps: strategy.kind === 'detach' ? strategy.preserveHeadProps : undefined,
    componentName: strategy.kind === 'fork' ? strategy.componentName : undefined,
    includeSharedTokens: strategy.kind === 'upstream' ? strategy.includeSharedTokens : undefined,
  };
}

export async function prepareLiveDraftSave(
  fetchFn: FetchLike,
  sessionId: string,
  refName: string,
  requestedScope?: { file?: string; nodeId?: string; componentName?: string },
  strategy?: LiveDraftStrategySpec,
  scopeFile?: string,
  scopeElementId?: string,
): Promise<PrepareDraftResult> {
  const scopePayload =
    requestedScope?.file && requestedScope?.componentName
      ? {
          kind: 'instanceOnly',
          file: requestedScope.file,
          componentName: requestedScope.componentName,
        }
      : undefined;
  const serializedStrategy = serializeDraftStrategy(
    strategy,
    scopeFile ?? requestedScope?.file,
    scopeElementId ?? requestedScope?.nodeId,
  );
  const res = await fetchFn(
    `/__dotwork/api/sessions/${encodeURIComponent(sessionId)}/draft/prepare`,
    {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        refName,
        requestedScope: scopePayload,
        strategy: serializedStrategy,
      }),
    },
  );
  const data = (await parseJsonSafe(res)) as LiveDraftPreparePayload & {
    ok?: boolean;
    error?: string;
  };
  if (!res.ok || (data.ok !== undefined && data.ok !== true)) {
    return {
      ok: false,
      needsReview: false,
      error:
        typeof data.error === 'string' && data.error.trim()
          ? data.error
          : `Prepare save failed (HTTP ${res.status})`,
    };
  }
  if (typeof data.refName !== 'string' || data.refName.trim() !== refName) {
    return {
      ok: false,
      needsReview: false,
      error: `Prepare save returned missing or mismatched refName (${String(data.refName ?? 'missing')} !== ${refName}).`,
    };
  }
  const verdictStatus = data.gateVerdict?.status;
  if (verdictStatus !== 'autoPass' && verdictStatus !== 'requireReview') {
    return {
      ok: false,
      needsReview: false,
      error: 'Prepare save returned an invalid or missing gate verdict.',
    };
  }
  if (typeof data.beatId !== 'string' || !data.beatId.trim()) {
    return {
      ok: false,
      needsReview: false,
      error: 'Prepare save returned a missing or empty beatId.',
    };
  }
  const validCompat =
    data.compatibility === 'clean' ||
    data.compatibility === 'needsDependencies' ||
    data.compatibility === 'blockedByLock' ||
    data.compatibility === 'hasConflicts' ||
    data.compatibility === 'hasDiagnostics';
  if (!validCompat) {
    return {
      ok: false,
      needsReview: false,
      error: 'Prepare save returned an invalid or missing compatibility status.',
    };
  }
  if (typeof data.draftTreeSha256 !== 'string' || !data.draftTreeSha256.trim()) {
    return {
      ok: false,
      needsReview: false,
      error: 'Prepare save returned a missing or invalid draftTreeSha256.',
    };
  }
  if (typeof data.mainTreeSha256 !== 'string' || !data.mainTreeSha256.trim()) {
    return {
      ok: false,
      needsReview: false,
      error: 'Prepare save returned a missing or invalid mainTreeSha256.',
    };
  }
  const needsReview =
    verdictStatus === 'requireReview' ||
    data.compatibility !== 'clean' ||
    (data.lockedConflicts?.length ?? 0) > 0 ||
    (data.compositionConflicts?.length ?? 0) > 0 ||
    (data.missingDependencyPaths?.length ?? 0) > 0 ||
    (data.diagnostics?.length ?? 0) > 0;
  return {
    ok: true,
    needsReview,
    payload: data,
  };
}

export interface CommitLiveDraftSaveInput {
  sessionId: string;
  refName: string;
  strategy?: LiveDraftStrategySpec;
  scopeFile?: string;
  scopeElementId?: string;
  expectedBeatId?: string;
  expectedTreeSha256?: string;
  expectedMainTreeSha256?: string;
  allowWarnings?: boolean;
  allowDiskOverwrite?: boolean;
}

export interface CommitLiveDraftSaveResult {
  ok: boolean;
  error?: string;
  diskWrittenPaths?: string[];
  regenerationWarnings?: string[];
  persistenceWarning?: string | null;
}

export async function commitLiveDraftSave(
  fetchFn: FetchLike,
  input: CommitLiveDraftSaveInput,
): Promise<CommitLiveDraftSaveResult> {
  const cleanBeatId = input.expectedBeatId?.trim();
  const cleanTreeSha = input.expectedTreeSha256?.trim();
  const cleanMainTreeSha = input.expectedMainTreeSha256?.trim();
  if (!cleanBeatId || !cleanTreeSha || !cleanMainTreeSha) {
    return {
      ok: false,
      error:
        'Save requires expectedBeatId, expectedTreeSha256, and expectedMainTreeSha256 from /draft/prepare.',
    };
  }
  const cleanFile = input.scopeFile?.trim();
  const cleanElementId = input.scopeElementId?.trim();
  const requiresElementScope =
    input.strategy &&
    (input.strategy.kind === 'detach' ||
      input.strategy.kind === 'fork' ||
      (input.strategy.kind === 'upstream' && input.strategy.includeSharedTokens === false));
  if (requiresElementScope && (!cleanFile || !cleanElementId)) {
    return {
      ok: false,
      error: `Scoped save strategy \`${input.strategy!.kind}\` requires both file and elementId.`,
    };
  }
  const serializedStrategy = serializeDraftStrategy(
    input.strategy,
    cleanFile,
    cleanElementId,
  );

  const res = await fetchFn(
    `/__dotwork/api/sessions/${encodeURIComponent(input.sessionId)}/draft/save`,
    {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        refName: input.refName,
        regenerateCompiled: true,
        allowWarnings: Boolean(input.allowWarnings),
        allowDiskOverwrite: Boolean(input.allowDiskOverwrite),
        expectedBeatId: cleanBeatId,
        expectedTreeSha256: cleanTreeSha,
        expectedMainTreeSha256: cleanMainTreeSha,
        strategy: serializedStrategy,
      }),
    },
  );
  const data = (await parseJsonSafe(res)) as {
    ok?: boolean;
    error?: string;
    diskWrittenPaths?: unknown;
    regenerationWarnings?: unknown;
    persistenceWarning?: unknown;
  };
  if (
    !res.ok ||
    data.ok !== true ||
    !Array.isArray(data.diskWrittenPaths) ||
    !data.diskWrittenPaths.every((x): x is string => typeof x === 'string')
  ) {
    return {
      ok: false,
      error:
        typeof data.error === 'string' && data.error.trim()
          ? data.error
          : `Save failed (HTTP ${res.status})`,
    };
  }
  return {
    ok: true,
    diskWrittenPaths: data.diskWrittenPaths,
    regenerationWarnings: Array.isArray(data.regenerationWarnings)
      ? data.regenerationWarnings.filter((x): x is string => typeof x === 'string')
      : [],
    persistenceWarning:
      typeof data.persistenceWarning === 'string' ? data.persistenceWarning : null,
  };
}
