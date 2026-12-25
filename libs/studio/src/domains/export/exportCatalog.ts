// Pure, target-agnostic export format resolver for Studio's Code & Export Drawer.
// Composes engine-declared `RenderEnginePlugin.exportFormats` first, followed by
// session Paperclip multi-target codegen and universal bundle/snapshot formats —
// zero engine-name branching in Studio core, zero dead ends across any engine.

import type { EngineExportFormat } from '@dotwork/stage-protocol';

export type ExportDrawerSource =
  | 'engine'
  | 'pcTarget'
  | 'pcSource'
  | 'dotworkBundle'
  | 'bookJson'
  | 'pngFrame';

export interface ExportDrawerFormat {
  readonly id: string;
  readonly label: string;
  readonly filename: string;
  readonly mimeType: string;
  readonly language: string;
  readonly binary: boolean;
  readonly source: ExportDrawerSource;
  readonly engineFormatId?: string;
  readonly pcTarget?: string;
}

export interface ResolveExportFormatsInput {
  readonly engineExportFormats?: readonly EngineExportFormat[] | null;
  readonly hasSessionClient: boolean;
  readonly activePcPath?: string | null;
  readonly projectTitle?: string | null;
  readonly hasBookDocument?: boolean;
  readonly supportsPngCapture?: boolean;
}

export function sanitizeExportStem(raw: string | null | undefined, fallback = 'design'): string {
  const cleaned = (raw ?? '')
    .trim()
    .replace(/^.*\//, '')
    .replace(/\.[^.]+$/, '')
    .replace(/[^a-zA-Z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '');
  return cleaned || fallback;
}

export function resolveExportFormats(input: ResolveExportFormatsInput): ExportDrawerFormat[] {
  const out: ExportDrawerFormat[] = [];
  const seenLabels = new Set<string>();
  const stem = sanitizeExportStem(input.activePcPath ?? input.projectTitle, 'design');
  const pcFilename = input.activePcPath
    ? input.activePcPath.replace(/^\/+/, '').split('/').pop() || `${stem}.pc`
    : `${stem}.pc`;

  const pushUnique = (fmt: ExportDrawerFormat) => {
    const key = fmt.label.trim().toLowerCase();
    if (seenLabels.has(key)) return;
    seenLabels.add(key);
    out.push(fmt);
  };

  // 1. Engine-declared production formats (Lottie, SVG Studio, custom engines, etc.)
  for (const ef of input.engineExportFormats ?? []) {
    pushUnique({
      id: `engine:${ef.id}`,
      label: ef.label,
      filename: ef.filename,
      mimeType: ef.mimeType,
      language: ef.language ?? 'text',
      binary: Boolean(ef.binary),
      source: 'engine',
      engineFormatId: ef.id,
    });
  }

  // 2. Universal Paperclip multi-target codegen when backed by a live session + `.pc` file
  if (input.hasSessionClient && input.activePcPath) {
    pushUnique({
      id: 'pc:react',
      label: 'React TSX',
      filename: `${stem}.pc.tsx`,
      mimeType: 'text/typescript',
      language: 'tsx',
      binary: false,
      source: 'pcTarget',
      pcTarget: 'react',
    });
    pushUnique({
      id: 'pc:swiftui',
      label: 'SwiftUI',
      filename: `${stem}.swift`,
      mimeType: 'text/x-swift',
      language: 'swift',
      binary: false,
      source: 'pcTarget',
      pcTarget: 'swiftui',
    });
    pushUnique({
      id: 'pc:compose',
      label: 'Compose',
      filename: `${stem}.kt`,
      mimeType: 'text/x-kotlin',
      language: 'kotlin',
      binary: false,
      source: 'pcTarget',
      pcTarget: 'compose',
    });
    pushUnique({
      id: 'pc:tokens-css',
      label: 'Tokens CSS',
      filename: `${stem}.tokens.css`,
      mimeType: 'text/css',
      language: 'css',
      binary: false,
      source: 'pcTarget',
      pcTarget: 'tokens:css',
    });
    pushUnique({
      id: 'pc:source',
      label: 'Paperclip .pc',
      filename: pcFilename,
      mimeType: 'text/plain',
      language: 'paperclip',
      binary: false,
      source: 'pcSource',
    });
  }

  // 3. Universal `.dotwork` portable bundle when session-backed
  if (input.hasSessionClient) {
    pushUnique({
      id: 'bundle:dotwork',
      label: '.dotwork',
      filename: `${stem}.dotwork`,
      mimeType: 'application/octet-stream',
      language: 'text',
      binary: true,
      source: 'dotworkBundle',
    });
  }

  // 4. Offline document JSON (for offline Brushwork / Skin projects with zero server)
  if (!input.hasSessionClient && input.hasBookDocument) {
    pushUnique({
      id: 'book:json',
      label: 'Scene JSON',
      filename: `${stem}.json`,
      mimeType: 'application/json',
      language: 'json',
      binary: false,
      source: 'bookJson',
    });
  }

  // 5. Universal PNG Snapshot (works on every engine, online or offline)
  if (input.supportsPngCapture !== false) {
    pushUnique({
      id: 'frame:png',
      label: 'PNG Snapshot',
      filename: `${stem}.png`,
      mimeType: 'image/png',
      language: 'text',
      binary: true,
      source: 'pngFrame',
    });
  }

  return out;
}

export function resolveDefaultFormatId(
  formats: readonly ExportDrawerFormat[],
  previousId?: string | null,
): string {
  if (previousId && formats.some((f) => f.id === previousId)) {
    return previousId;
  }
  return formats[0]?.id ?? '';
}

export function formatByteCount(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function formatExportArtifactMeta(opts: {
  readonly filename: string;
  readonly text?: string | null;
  readonly byteSize?: number | null;
  readonly binary?: boolean;
}): string {
  const parts: string[] = [];
  if (opts.filename) parts.push(opts.filename);
  if (opts.binary) {
    if (typeof opts.byteSize === 'number' && opts.byteSize > 0) {
      parts.push(formatByteCount(opts.byteSize));
    } else {
      parts.push('Ready to export');
    }
    return parts.join(' · ');
  }
  const text = opts.text ?? '';
  const lines = text.length === 0 ? 0 : text.split('\n').length;
  const size = typeof opts.byteSize === 'number' && opts.byteSize > 0
    ? opts.byteSize
    : new TextEncoder().encode(text).length;
  parts.push(`${lines} ${lines === 1 ? 'line' : 'lines'}`);
  parts.push(formatByteCount(size));
  return parts.join(' · ');
}
