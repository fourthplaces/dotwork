// Pure FieldLock path builders, snapshot parsers, and hierarchical conflict checks.
// Byte-for-byte aligned with `libs/rust/dotwork-server/src/reconciler.rs` (`FieldPath`)
// and `paperclip::MutationOp::address_segments()`.

import type { StudioSessionSnapshot } from '../../session/types.ts';

export interface FieldLockItem {
  readonly path: string;
  readonly owner: string | null;
}

export interface FieldLockStatus {
  readonly locked: boolean;
  readonly exact: boolean;
  readonly inherited: boolean;
  readonly owner: string | null;
  readonly matchedPath: string | null;
}

function normalizeRelPcPath(raw: string, stripLeadingPc = true): string {
  let cleaned = raw.trim().replace(/\\/g, '/').replace(/^\/+/, '');
  if (stripLeadingPc) {
    cleaned = cleaned.replace(/^pc\//, '');
  }
  const parts = cleaned.split('/');
  const stack: string[] = [];
  for (const seg of parts) {
    if (!seg || seg === '.') continue;
    if (seg === '..') {
      stack.pop();
    } else {
      stack.push(seg);
    }
  }
  return stack.join('/');
}

/**
 * Canonicalize any `FieldPath` (string or segment array) into a slash-delimited string
 * matching `dotwork-server`'s `FieldPath::canonical_segments_for_conflict`.
 */
export function normalizeFieldLockPath(raw: string | readonly string[]): string {
  const segs = (Array.isArray(raw) ? raw : String(raw).split('/'))
    .map((s) => String(s).trim())
    .filter((s) => s.length > 0);
  if (segs.length === 0) return '';
  if (segs[0] === 'pc' && segs.length >= 2) {
    const pcIdx = segs.findIndex((s, i) => i >= 1 && s.endsWith('.pc'));
    if (pcIdx >= 1) {
      // `segs[0] === 'pc'` already consumed the namespace prefix; preserve any nested `pc/` dir!
      const joined = normalizeRelPcPath(segs.slice(1, pcIdx + 1).join('/'), false);
      return ['pc', joined, ...segs.slice(pcIdx + 1)].join('/');
    }
  }
  if ((segs[0] === 'code' || segs[0] === 'engines' || segs[0] === 'sources') && segs.length >= 2) {
    return ['file', ...segs].join('/');
  }
  return segs.join('/');
}

function canonicalSegments(path: string): string[] {
  const norm = normalizeFieldLockPath(path);
  if (!norm) return [];
  const raw = norm.split('/').filter(Boolean);
  if (raw[0] === 'pc' && raw.length >= 2) {
    const pcIdx = raw.findIndex((s, i) => i >= 1 && s.endsWith('.pc'));
    if (pcIdx >= 1) {
      return ['pc', raw.slice(1, pcIdx + 1).join('/'), ...raw.slice(pcIdx + 1)];
    }
  }
  return raw;
}

export function isFieldPathPrefixOf(prefix: string, target: string): boolean {
  const p = canonicalSegments(prefix);
  const t = canonicalSegments(target);
  if (p.length === 0 || t.length === 0 || p.length > t.length) return false;
  for (let i = 0; i < p.length; i += 1) {
    if (p[i] !== t[i]) return false;
  }
  return true;
}

/**
 * Canonical `FieldPath` for a Paperclip layer node, matching `MutationOp::address_segments()`:
 * - `kind === 'component'` with `componentName` -> `pc/<rel>/component/<componentName>`
 *   (checked BEFORE `sourceId` because `paperclip/src/tree.rs` projects components with `source_id: Some(comp.id)`,
 *   while `MutationOp::{CreateComponent,RemoveComponent,UpsertComponentSource}` address `component/<name>`)
 * - `kind === 'text'` with `sourceId` -> `pc/<rel>/text/<sourceId>`
 * - element / instance with `sourceId` -> `pc/<rel>/el/<sourceId>`
 */
export function buildPcLayerLockPath(opts: {
  readonly filePath: string | null | undefined;
  readonly sourceId?: string | null;
  readonly kind?: string | null;
  readonly componentName?: string | null;
  /** True when `filePath` is already PC-relative (e.g. `pcNode.sourceFile`), preserving nested `pc/` dirs. */
  readonly isPcRelative?: boolean;
}): string | null {
  const rel = opts.filePath ? normalizeRelPcPath(opts.filePath, !opts.isPcRelative) : '';
  if (!rel) return null;
  const comp = opts.componentName?.trim() ?? '';
  if (opts.kind === 'component' && comp) {
    return `pc/${rel}/component/${comp}`;
  }
  const sid = opts.sourceId?.trim() ?? '';
  if (opts.kind === 'text' && sid) {
    return `pc/${rel}/text/${sid}`;
  }
  if (sid) {
    return `pc/${rel}/el/${sid}`;
  }
  return null;
}

/**
 * Single canonical lock-path resolver shared by Left Sidebar, Right Panel, and Canvas
 * Context Menu. Returns ONLY paths that `dotwork-server`'s `Reconciler` enforces
 * (`pc/<rel>/{component,el,text}/...`); returns `null` for non-Paperclip entities that
 * have no enforceable reconciler `StateOp` address so UI never advertises false protection.
 */
export function resolveCanonicalLayerLockPath(opts: {
  readonly pcNode?: {
    readonly sourceFile?: string | null;
    readonly sourceId?: string | null;
    readonly kind?: string | null;
    readonly label?: string | null;
  } | null;
  readonly fallbackSourceId?: string | null;
  readonly fallbackKind?: string | null;
  readonly fallbackName?: string | null;
  readonly fallbackFilePath?: string | null;
  readonly designId?: string | null;
  readonly entityId?: string | null;
}): string | null {
  if (opts.pcNode) {
    const fromPcNodeFile = Boolean(opts.pcNode.sourceFile);
    const pcPath = buildPcLayerLockPath({
      filePath: opts.pcNode.sourceFile ?? opts.fallbackFilePath ?? null,
      sourceId: opts.pcNode.sourceId ?? opts.fallbackSourceId ?? null,
      kind: opts.pcNode.kind ?? opts.fallbackKind ?? null,
      componentName: opts.pcNode.label ?? opts.fallbackName ?? null,
      isPcRelative: fromPcNodeFile,
    });
    if (pcPath) return pcPath;
  }
  if (opts.fallbackSourceId && opts.fallbackFilePath) {
    const pcPath = buildPcLayerLockPath({
      filePath: opts.fallbackFilePath,
      sourceId: opts.fallbackSourceId,
      kind: opts.fallbackKind ?? null,
      componentName: opts.fallbackName ?? null,
    });
    if (pcPath) return pcPath;
  }
  return null;
}

/**
 * Resolve the exact lock path & next state for a Lock/Unlock toggle click.
 * When unlocking an inherited lock, targets the matched ancestor lock path (`matchedPath`)
 * so `reconciler.rs` actually clears the protecting lock instead of sending a no-op child clear.
 */
export function resolveToggleLockTarget(
  locks: readonly FieldLockItem[],
  targetPath: string | null | undefined,
): { readonly path: string; readonly nextLocked: boolean; readonly inherited: boolean } | null {
  if (!targetPath) return null;
  const norm = normalizeFieldLockPath(targetPath);
  if (!norm) return null;
  const status = resolveFieldLockStatus(locks, norm);
  if (status.locked) {
    return {
      path: status.matchedPath ?? norm,
      nextLocked: false,
      inherited: status.inherited,
    };
  }
  return { path: norm, nextLocked: true, inherited: false };
}

/**
 * Canonical `FieldPath` for a Paperclip token, matching `MutationOp::SetToken::address_segments()`:
 * `pc/<rel>/token/<seg1>/<seg2>...`
 */
export function buildPcTokenLockPath(
  tokenFile: string | null | undefined,
  tokenName: string,
  opts?: { readonly isPcRelative?: boolean },
): string | null {
  const rel = tokenFile ? normalizeRelPcPath(tokenFile, !opts?.isPcRelative) : '';
  const cleanName = tokenName.trim();
  if (!rel || !cleanName) return null;
  const nameSegs = cleanName
    .split('.')
    .map((s) => s.trim())
    .filter(Boolean);
  if (nameSegs.length === 0) return null;
  return `pc/${rel}/token/${nameSegs.join('/')}`;
}

/**
 * Canonical `FieldPath` for a non-Paperclip stage entity (Brushwork / Lottie / custom engine).
 */
export function buildEntityLayerLockPath(
  designId: string | null | undefined,
  entityId: string,
): string | null {
  const cleanEntity = entityId.trim();
  if (!cleanEntity) return null;
  const cleanDesign = designId?.trim() || 'main';
  return `design/${cleanDesign}/layer/${cleanEntity}`;
}

export function resolveFieldLockStatus(
  locks: readonly FieldLockItem[],
  targetPath: string | null | undefined,
): FieldLockStatus {
  if (!targetPath) {
    return { locked: false, exact: false, inherited: false, owner: null, matchedPath: null };
  }
  const normTarget = normalizeFieldLockPath(targetPath);
  if (!normTarget) {
    return { locked: false, exact: false, inherited: false, owner: null, matchedPath: null };
  }
  let inheritedMatch: FieldLockItem | null = null;
  for (const lock of locks) {
    const normLock = normalizeFieldLockPath(lock.path);
    if (!normLock) continue;
    if (normLock === normTarget) {
      return {
        locked: true,
        exact: true,
        inherited: false,
        owner: lock.owner,
        matchedPath: normLock,
      };
    }
    if (!inheritedMatch && isFieldPathPrefixOf(normLock, normTarget)) {
      inheritedMatch = { path: normLock, owner: lock.owner };
    }
  }
  if (inheritedMatch) {
    return {
      locked: true,
      exact: false,
      inherited: true,
      owner: inheritedMatch.owner,
      matchedPath: inheritedMatch.path,
    };
  }
  return { locked: false, exact: false, inherited: false, owner: null, matchedPath: null };
}

export function applyFieldLockUpdate(
  locks: readonly FieldLockItem[],
  path: string,
  owner: string | null,
  locked: boolean,
): FieldLockItem[] {
  const norm = normalizeFieldLockPath(path);
  if (!norm) return [...locks];
  const filtered = locks.filter((item) => normalizeFieldLockPath(item.path) !== norm);
  if (!locked) return filtered;
  return [...filtered, { path: norm, owner }];
}

export function parseSnapshotFieldLocks(snap: StudioSessionSnapshot | null | undefined): FieldLockItem[] {
  const rawLocks = snap?.reconciler?.locks;
  if (!Array.isArray(rawLocks)) return [];
  const seen = new Set<string>();
  const out: FieldLockItem[] = [];
  for (const entry of rawLocks) {
    if (!entry || typeof entry !== 'object') continue;
    const rawPath = (entry as { path?: unknown }).path;
    if (typeof rawPath !== 'string' && !Array.isArray(rawPath)) continue;
    const norm = normalizeFieldLockPath(rawPath as string | string[]);
    if (!norm || seen.has(norm)) continue;
    seen.add(norm);
    const ownerRaw = (entry as { owner?: unknown }).owner;
    const owner = typeof ownerRaw === 'string' && ownerRaw.trim().length > 0 ? ownerRaw : null;
    out.push({ path: norm, owner });
  }
  return out;
}
