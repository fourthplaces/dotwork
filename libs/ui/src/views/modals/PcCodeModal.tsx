import { useMemo, useState, type ReactNode } from 'react';
import { Modal } from '../../primitives/Modal.tsx';
import { JsonPreBox, PillButton } from '../../studio-ui.dotproj/pc/modals.pc.tsx';
import { packFilesToZip } from '../../utils/zip.ts';

export type PcCodeTarget =
  | 'react'
  | 'swiftui'
  | 'swiftui-app'
  | 'compose'
  | 'tokens:json'
  | 'tokens:swift';

export type PcCompiledFileView = {
  filename: string;
  language: string;
  code: string;
  /** Optional raw binary payload downloaded directly (e.g. `.lottie`, `.zip`, `.glb`). */
  bytes?: Uint8Array;
  mimeType?: string;
};

const TARGET_OPTIONS: ReadonlyArray<{ id: PcCodeTarget; label: string }> = [
  { id: 'react', label: 'React TSX' },
  { id: 'swiftui', label: 'SwiftUI (Swift 6)' },
  { id: 'swiftui-app', label: 'iOS App (Xcode)' },
  { id: 'compose', label: 'Jetpack Compose' },
  { id: 'tokens:json', label: 'Tokens (JSON)' },
  { id: 'tokens:swift', label: 'Tokens (Swift)' },
];

const TOKEN_ONLY_TARGETS: ReadonlyArray<{ id: PcCodeTarget; label: string }> = [
  { id: 'tokens:json', label: 'Tokens (JSON)' },
  { id: 'tokens:swift', label: 'Tokens (Swift)' },
];

const KEYWORDS = new Set([
  'import', 'export', 'from', 'as', 'default', 'function', 'const', 'let', 'var', 'return',
  'type', 'interface', 'extends', 'implements', 'if', 'else', 'switch', 'case', 'for', 'of', 'in',
  'true', 'false', 'null', 'undefined', 'new', 'readonly', 'async', 'await',
  // Swift
  'struct', 'class', 'enum', 'public', 'private', 'internal', 'fileprivate', 'func', 'some',
  'View', 'body', 'self', 'Self', 'init', 'static', 'mutating', 'nil', 'guard', 'where',
  // Kotlin / Compose
  'package', 'fun', 'val', 'object', 'data', 'sealed', 'when', 'is', 'override', 'companion',
  // CSS
  'media', 'supports', 'keyframes', 'root', 'var',
]);

/**
 * Lightweight, zero-dependency syntax highlighter for TSX, CSS, Swift, Kotlin, and JSON (`T32`).
 * Uses theme-aware CSS variables so both Dark and Light themes remain crisp and accessible.
 */
function highlightCode(code: string, language: string): ReactNode[] {
  const isJson = language === 'json';
  const tokenRe =
    /(\/\/[^\n]*|\/\*[\s\S]*?\*\/|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`|@[A-Za-z_][A-Za-z0-9_]*|\b\d+(?:\.\d+)?(?:px|rem|em|sp|dp|%|deg|ms|s)?\b|\b[A-Z][A-Za-z0-9_]*\b|\b[a-z_][A-Za-z0-9_]*\b)/g;

  const out: ReactNode[] = [];
  let lastIndex = 0;
  let key = 0;
  for (const match of code.matchAll(tokenRe)) {
    const idx = match.index ?? 0;
    if (idx > lastIndex) {
      out.push(code.slice(lastIndex, idx));
    }
    const tok = match[0]!;
    lastIndex = idx + tok.length;

    let color: string | undefined;
    if (tok.startsWith('//') || tok.startsWith('/*')) {
      color = 'var(--dw-muted, var(--dw-muted, #8b949e))';
    } else if (tok.startsWith('"') || tok.startsWith("'") || tok.startsWith('`')) {
      const nextChar = code[lastIndex];
      color =
        isJson && nextChar === ':'
          ? 'var(--dw-accent, #818cf8)'
          : 'var(--dw-successInk, #6ee7b7)';
    } else if (tok.startsWith('@')) {
      color = 'var(--dw-warnInk, #fbbf24)';
    } else if (/^\d/.test(tok)) {
      color = 'var(--dw-warnInk, #f59e0b)';
    } else if (!isJson && KEYWORDS.has(tok)) {
      color = 'var(--dw-accent, #a78bfa)';
    } else if (!isJson && /^[A-Z]/.test(tok)) {
      color = 'var(--dw-componentInk, #38bdf8)';
    }

    if (color) {
      out.push(
        <span key={key++} style={{ color }}>
          {tok}
        </span>,
      );
    } else {
      out.push(tok);
    }
  }
  if (lastIndex < code.length) {
    out.push(code.slice(lastIndex));
  }
  return out;
}

export function PcCodeModal(props: {
  entry: string;
  target: string;
  onSelectTarget: (target: string) => void;
  /** Optional engine-declared production export targets (e.g. Lottie JSON, .lottie, GLB). */
  extraTargets?: ReadonlyArray<{ id: string; label: string }>;
  /** When true, show `extraTargets` + Tokens targets instead of HTML/SwiftUI/Compose UI codegen tabs. */
  hideBuiltinUiTargets?: boolean;
  files: PcCompiledFileView[];
  emittedTypes: string[];
  emittedComponents: string[];
  loading: boolean;
  error: string | null;
  /** Kotlin package name when `target === 'compose'`. */
  packageName?: string;
  onPackageNameChange?: (pkg: string) => void;
  /** Live compiler diagnostic counts for the active file/workspace. */
  diagnosticCounts?: { errors: number; warnings: number } | null;
  /** True when the session revision advanced since this output was compiled. */
  stale?: boolean;
  onRefresh?: () => void;
  onClose: () => void;
}) {
  const [selectedFileIndex, setSelectedFileIndex] = useState(0);
  const [copied, setCopied] = useState(false);

  const visibleTargetOptions = useMemo(() => {
    const extras = props.extraTargets ?? [];
    const base = props.hideBuiltinUiTargets ? TOKEN_ONLY_TARGETS : TARGET_OPTIONS;
    return [...extras, ...base];
  }, [props.extraTargets, props.hideBuiltinUiTargets]);

  const safeIdx =
    selectedFileIndex >= 0 && selectedFileIndex < props.files.length ? selectedFileIndex : 0;
  const activeFile = props.files[safeIdx] ?? null;

  const highlighted = useMemo(
    () => (activeFile ? highlightCode(activeFile.code, activeFile.language) : null),
    [activeFile],
  );

  const handleCopy = () => {
    if (!activeFile) return;
    void navigator.clipboard?.writeText(activeFile.code);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1400);
  };

  const handleDownload = () => {
    if (!activeFile) return;
    const blob = activeFile.bytes
      ? new Blob([activeFile.bytes as BlobPart], {
          type: activeFile.mimeType ?? 'application/octet-stream',
        })
      : new Blob([activeFile.code], {
          type: activeFile.mimeType ?? 'text/plain;charset=utf-8',
        });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = activeFile.filename.split('/').pop() || activeFile.filename;
    a.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  };

  const handleDownloadProjectZip = () => {
    if (props.files.length === 0) return;
    const zipBytes = packFilesToZip(props.files);
    const stem =
      props.entry
        .replace(/\.pc$/i, '')
        .split('/')
        .filter((s) => s && s !== 'app' && s !== 'index')
        .pop() || 'dotwork-project';
    const safeStem = stem.replace(/[^a-zA-Z0-9_-]+/g, '-');
    const zipName = `${safeStem}-${props.target.replace(/[^a-zA-Z0-9_-]+/g, '-')}.zip`;
    const blob = new Blob([zipBytes as BlobPart], { type: 'application/zip' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = zipName;
    a.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  };

  const errCount = props.diagnosticCounts?.errors ?? 0;
  const warnCount = props.diagnosticCounts?.warnings ?? 0;

  return (
    <Modal title={`Export Code · ${props.entry}`} wide onClose={props.onClose}>
      <div
        style={{
          display: 'flex',
          flexWrap: 'wrap',
          gap: 6,
          alignItems: 'center',
          justifyContent: 'space-between',
        }}
      >
        <div
          style={{ display: 'flex', flexWrap: 'wrap', gap: 6, alignItems: 'center' }}
          role="tablist"
          aria-label="Compilation target"
        >
          {visibleTargetOptions.map((opt) => (
            <PillButton
              key={opt.id}
              tone={props.target === opt.id ? 'primary' : 'subtle'}
              root={{
                role: 'tab',
                'aria-selected': props.target === opt.id,
                'data-testid': `pc-code-target-${opt.id}`,
                onClick: () => {
                  setSelectedFileIndex(0);
                  props.onSelectTarget(opt.id);
                },
              }}
            >
              {opt.label}
            </PillButton>
          ))}
        </div>

        <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
          {errCount > 0 || warnCount > 0 ? (
            <span
              data-testid="pc-code-diag-badge"
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 4,
                padding: '3px 8px',
                borderRadius: 999,
                fontSize: 11,
                fontWeight: 560,
                background:
                  errCount > 0 ? 'rgba(244, 63, 94, 0.14)' : 'rgba(245, 158, 11, 0.14)',
                color: errCount > 0 ? 'var(--dw-dangerInk, #fda4af)' : 'var(--dw-warnInk, #fcd34d)',
              }}
            >
              {errCount > 0 ? `${errCount} err` : ''}
              {errCount > 0 && warnCount > 0 ? ' · ' : ''}
              {warnCount > 0 ? `${warnCount} warn` : ''}
            </span>
          ) : null}
          {props.onRefresh ? (
            <PillButton
              tone={props.stale ? 'primary' : 'subtle'}
              disabled={props.loading}
              root={{
                'data-testid': 'pc-code-refresh-btn',
                title: props.stale
                  ? 'Session changed — click to recompile latest AST'
                  : 'Recompile from latest session state',
                onClick: props.onRefresh,
              }}
            >
              {props.loading ? 'Compiling…' : props.stale ? 'Refresh (Updated)' : 'Refresh'}
            </PillButton>
          ) : null}
        </div>
      </div>

      {props.target === 'compose' && props.onPackageNameChange ? (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 8,
            fontSize: 11.5,
            color: 'var(--dw-muted, var(--dw-muted))',
          }}
        >
          <label htmlFor="dw-compose-pkg" style={{ fontWeight: 550 }}>
            Kotlin package
          </label>
          <input
            id="dw-compose-pkg"
            data-testid="pc-code-compose-package"
            type="text"
            value={props.packageName ?? 'com.dotwork.ui'}
            onChange={(e) => props.onPackageNameChange?.(e.target.value)}
            placeholder="com.example.ui"
            style={{
              flex: 1,
              maxWidth: 260,
              height: 26,
              padding: '0 8px',
              borderRadius: 6,
              border: '1px solid var(--dw-border, var(--dw-border))',
              background: 'var(--dw-surface, var(--dw-surface))',
              color: 'var(--dw-ink, var(--dw-ink))',
              fontSize: 11.5,
              fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
            }}
          />
        </div>
      ) : null}

      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          gap: 8,
          flexWrap: 'wrap',
        }}
      >
        <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          {props.files.length > 1
            ? props.files.map((f, idx) => (
                <PillButton
                  key={f.filename}
                  tone={idx === safeIdx ? 'primary' : 'subtle'}
                  root={{
                    'data-testid': `pc-code-file-${idx}`,
                    onClick: () => setSelectedFileIndex(idx),
                  }}
                >
                  {f.filename}
                </PillButton>
              ))
            : activeFile ? (
                <span style={{ fontSize: 11.5, color: 'var(--dw-muted)' }}>
                  {activeFile.filename}
                  {props.emittedTypes.length > 0 ? ` · ${props.emittedTypes.length} types` : ''}
                  {props.emittedComponents.length > 0
                    ? ` · ${props.emittedComponents.length} components`
                    : ''}
                  {` · ${activeFile.code.length.toLocaleString()} bytes`}
                </span>
              ) : null}
        </div>
        <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
          <PillButton
            tone="subtle"
            disabled={!activeFile}
            root={{
              'data-testid': 'pc-code-copy-btn',
              onClick: handleCopy,
            }}
          >
            {copied ? 'Copied' : 'Copy'}
          </PillButton>
          <PillButton
            tone={props.files.length > 1 ? 'subtle' : 'primary'}
            disabled={!activeFile}
            root={{
              'data-testid': 'pc-code-download-btn',
              onClick: handleDownload,
            }}
          >
            Download
          </PillButton>
          {props.files.length > 1 ? (
            <PillButton
              tone="primary"
              disabled={props.loading}
              root={{
                'data-testid': 'pc-code-download-zip-btn',
                title: 'Download all generated files as a ready-to-open project .zip archive',
                onClick: handleDownloadProjectZip,
              }}
            >
              Download Project (.zip)
            </PillButton>
          ) : null}
        </div>
      </div>

      {props.error ? (
        <div
          style={{
            padding: '10px 12px',
            borderRadius: 8,
            background: 'rgba(255, 92, 124, 0.12)',
            color: 'var(--dw-danger, #ff6b81)',
            fontSize: 12,
          }}
        >
          {props.error}
        </div>
      ) : props.loading && !activeFile ? (
        <JsonPreBox>Compiling {props.entry}…</JsonPreBox>
      ) : (
        <JsonPreBox root={{ 'data-testid': 'pc-code-preview' }}>
          {highlighted ?? '// No output generated for this file.'}
        </JsonPreBox>
      )}
    </Modal>
  );
}
