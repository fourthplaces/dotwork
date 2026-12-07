import { useState } from 'react';
import { Modal } from '../../primitives/Modal.tsx';
import { JsonPreBox, PillButton } from '../../studio-ui.dotproj/pc/modals.pc.tsx';

export type PcCodeTarget =
  | 'react'
  | 'swiftui'
  | 'compose'
  | 'tokens:json'
  | 'tokens:swift';

export type PcCompiledFileView = {
  filename: string;
  language: string;
  code: string;
};

const TARGET_OPTIONS: ReadonlyArray<{ id: PcCodeTarget; label: string }> = [
  { id: 'react', label: 'React TSX' },
  { id: 'swiftui', label: 'SwiftUI (Swift 6)' },
  { id: 'compose', label: 'Jetpack Compose' },
  { id: 'tokens:json', label: 'Tokens (JSON)' },
  { id: 'tokens:swift', label: 'Tokens (Swift)' },
];

export function PcCodeModal(props: {
  entry: string;
  target: PcCodeTarget;
  onSelectTarget: (target: PcCodeTarget) => void;
  files: PcCompiledFileView[];
  emittedTypes: string[];
  emittedComponents: string[];
  loading: boolean;
  error: string | null;
  onClose: () => void;
}) {
  const [selectedFileIndex, setSelectedFileIndex] = useState(0);
  const [copied, setCopied] = useState(false);

  const safeIdx =
    selectedFileIndex >= 0 && selectedFileIndex < props.files.length ? selectedFileIndex : 0;
  const activeFile = props.files[safeIdx] ?? null;

  const handleCopy = () => {
    if (!activeFile) return;
    void navigator.clipboard?.writeText(activeFile.code);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1400);
  };

  const handleDownload = () => {
    if (!activeFile) return;
    const blob = new Blob([activeFile.code], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = activeFile.filename;
    a.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  };

  return (
    <Modal title={`Export Code · ${props.entry}`} wide onClose={props.onClose}>
      <div
        style={{
          display: 'flex',
          flexWrap: 'wrap',
          gap: 6,
          alignItems: 'center',
        }}
        role="tablist"
        aria-label="Compilation target"
      >
        {TARGET_OPTIONS.map((opt) => (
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
            tone="primary"
            disabled={!activeFile}
            root={{
              'data-testid': 'pc-code-download-btn',
              onClick: handleDownload,
            }}
          >
            Download
          </PillButton>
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
          {activeFile?.code ?? '// No output generated for this file.'}
        </JsonPreBox>
      )}
    </Modal>
  );
}
