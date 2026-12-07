// Canonical project color token resolution & mutation planning.
//
// Guarantees every project has ONE predictable home for saved color tokens:
//   1. An already-imported color token file (`tokens.pc`, `theme.pc`, `groove-theme.pc`, etc.)
//   2. Otherwise a discovered `target any` token/theme `.pc` file in the workspace
//   3. Otherwise the active `.pc` file itself.

import type { PcExpr, PcGraphInterface, PcMutationOp } from './types.ts';

export type PcPageLike = {
  path: string;
  target?: string | null;
};

const HEX_RE = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;

export type CanonicalColorTokenTarget = {
  /** Workspace-relative path of the `.pc` file where tokens live. */
  filePath: string;
  /** Short display label shown in the picker (e.g. `tokens.pc`, `groove-theme.pc`). */
  displayFile: string;
  /** Import alias in the active file (e.g. `theme`), or `null` if local to active file. */
  namespace: string | null;
  /** True when the active file needs an `ensureImport` op before referencing `var(<ns>.<name>)`. */
  needsImport: boolean;
  /** Relative import specifier from `activePcPath` to `filePath` (when `needsImport` is true). */
  relativeImportPath: string | null;
};

/** Sanitize any designer-entered token label (e.g. `"Sky Glow"`, `"brand-500"`) into a valid Paperclip identifier. */
export function sanitizeColorTokenName(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return '';
  const parts = trimmed
    .replace(/[^a-zA-Z0-9_]+/g, ' ')
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  if (parts.length === 0) return '';
  let ident = parts
    .map((p, idx) =>
      idx === 0
        ? p.charAt(0).toLowerCase() + p.slice(1)
        : p.charAt(0).toUpperCase() + p.slice(1),
    )
    .join('');
  if (/^[0-9]/.test(ident)) {
    ident = `c${ident}`;
  }
  return ident;
}

/** Compute a clean POSIX relative import path between two workspace-relative `.pc` paths. */
export function computeRelativePcImportPath(fromFile: string, toFile: string): string {
  const fromParts = fromFile.replace(/^\/+/, '').split('/');
  fromParts.pop(); // remove filename
  const toParts = toFile.replace(/^\/+/, '').split('/');

  let common = 0;
  while (
    common < fromParts.length &&
    common < toParts.length - 1 &&
    fromParts[common] === toParts[common]
  ) {
    common += 1;
  }
  const ups = fromParts.length - common;
  const rel = [...Array(ups).fill('..'), ...toParts.slice(common)].join('/');
  return rel.startsWith('.') ? rel : `./${rel}`;
}

function basenameOf(path: string): string {
  const clean = path.replace(/\\/g, '/');
  const idx = clean.lastIndexOf('/');
  return idx >= 0 ? clean.slice(idx + 1) : clean;
}

/** Resolve the single canonical `.pc` file for saving project color tokens. */
export function resolveCanonicalColorTokenTarget(
  iface: PcGraphInterface | null | undefined,
  pcPages: readonly PcPageLike[] | undefined,
  activePcPath: string | null | undefined,
): CanonicalColorTokenTarget | null {
  const active = activePcPath?.replace(/^\/+/, '') || iface?.entry?.replace(/^\/+/, '') || null;
  if (!active) return null;

  const tokens = iface?.tokens ?? [];

  // 1. Prefer an imported file that already declares color tokens (preserves its existing namespace!).
  for (const tok of tokens) {
    const isColor =
      tok.category === 'color' || tok.inferredType?.kind === 'color' || tok.typeName === 'color';
    if (!isColor || !tok.file) continue;
    const tokFile = tok.file.replace(/^\/+/, '');
    if (tokFile === active) continue;
    const refPath = tok.refPath ?? tok.name;
    const ns = refPath.includes('.') ? refPath.split('.')[0]! : 'theme';
    return {
      filePath: tokFile,
      displayFile: basenameOf(tokFile),
      namespace: ns,
      needsImport: false,
      relativeImportPath: null,
    };
  }

  // 2. Otherwise check any imported token file (even if it only holds spacing/other tokens so far).
  for (const tok of tokens) {
    if (!tok.file) continue;
    const tokFile = tok.file.replace(/^\/+/, '');
    if (tokFile === active) continue;
    const refPath = tok.refPath ?? tok.name;
    const ns = refPath.includes('.') ? refPath.split('.')[0]! : 'theme';
    return {
      filePath: tokFile,
      displayFile: basenameOf(tokFile),
      namespace: ns,
      needsImport: false,
      relativeImportPath: null,
    };
  }

  // 3. Otherwise discover a workspace `target any` token/theme `.pc` file (e.g. `tokens.pc`, `theme.pc`).
  const pages = pcPages ?? [];
  const tokenFileCandidate =
    pages.find((p) => {
      const base = basenameOf(p.path).toLowerCase();
      return (p.target === 'any' || !p.target) && (base.includes('token') || base.includes('theme'));
    }) ??
    pages.find((p) => {
      const base = basenameOf(p.path).toLowerCase();
      return base === 'tokens.pc' || base === 'theme.pc';
    });

  if (tokenFileCandidate) {
    const dest = tokenFileCandidate.path.replace(/^\/+/, '');
    if (dest !== active) {
      return {
        filePath: dest,
        displayFile: basenameOf(dest),
        namespace: 'theme',
        needsImport: true,
        relativeImportPath: computeRelativePcImportPath(active, dest),
      };
    }
  }

  // 4. Fall back cleanly to the active `.pc` file itself.
  return {
    filePath: active,
    displayFile: basenameOf(active),
    namespace: null,
    needsImport: false,
    relativeImportPath: null,
  };
}

/** Build the AST expression for a saved color/gradient token value. */
export function colorValueToTokenExpr(rawValue: string): PcExpr {
  const s = rawValue.trim();
  if (HEX_RE.test(s)) {
    return { kind: 'hexColor', value: s.toLowerCase() };
  }
  return { kind: 'raw', value: s };
}

/**
 * Plan the token file mutation op (`addToken` or `setToken` if overwriting an existing name)
 * plus the symbolic `var(...)` reference string for binding controls.
 */
export function buildSaveColorTokenPlan(args: {
  rawName: string;
  colorValue: string;
  target: CanonicalColorTokenTarget;
  iface: PcGraphInterface | null | undefined;
}): {
  tokenName: string;
  refPath: string;
  varRef: string;
  tokenOp: PcMutationOp;
  ensureImportOp: PcMutationOp | null;
} | null {
  const tokenName = sanitizeColorTokenName(args.rawName);
  const val = args.colorValue.trim();
  if (!tokenName || !val) return null;

  const refPath = args.target.namespace ? `${args.target.namespace}.${tokenName}` : tokenName;
  const alreadyExists = (args.iface?.tokens ?? []).some(
    (t) =>
      (t.file?.replace(/^\/+/, '') ?? '') === args.target.filePath &&
      (t.name === tokenName || (t.refPath ?? t.name) === refPath),
  );

  const expr = colorValueToTokenExpr(val);
  const tokenOp: PcMutationOp = alreadyExists
    ? { op: 'setToken', name: tokenName, value: expr }
    : { op: 'addToken', name: tokenName, isPublic: true, value: expr };

  const ensureImportOp: PcMutationOp | null =
    args.target.needsImport && args.target.relativeImportPath && args.target.namespace
      ? {
          op: 'ensureImport',
          path: args.target.relativeImportPath,
          namespace: args.target.namespace,
        }
      : null;

  return {
    tokenName,
    refPath,
    varRef: `var(${refPath})`,
    tokenOp,
    ensureImportOp,
  };
}
