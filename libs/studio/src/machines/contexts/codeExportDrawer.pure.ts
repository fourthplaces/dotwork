import { defineCodeExportDrawerPure } from './codeExportDrawer.gen.ts';

function formatBytesInline(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function fileMetaInline(filename: string, code: string): string {
  const lines = code.length === 0 ? 0 : code.split('\n').length;
  const bytes = new TextEncoder().encode(code).length;
  return `${filename} · ${lines} ${lines === 1 ? 'line' : 'lines'} · ${formatBytesInline(bytes)}`;
}

export const codeExportDrawerPure = defineCodeExportDrawerPure({
  flow: {
    closed: {
      opened(_st, ev, next, data) {
        if (ev.formats.length === 0) return next.stay();
        const chosen =
          ev.formats.find((f) => f.id === ev.activeFormatId)?.id ?? ev.formats[0]!.id;
        data.title = ev.title || 'Code & Export';
        data.subtitle = ev.subtitle || '';
        data.formats = [...ev.formats];
        data.activeFormatId = chosen;
        data.files = [];
        data.activeFilename = '';
        data.isBinary = false;
        data.binarySummary = '';
        data.errorText = '';
        data.metaText = 'Compiling…';
        data.copied = false;
        data.emitFormatId = chosen;
        return next['open.loading']();
      },
    },
    open: {
      closed(_st, _ev, next, data) {
        data.errorText = '';
        data.copied = false;
        return next.closed();
      },
      formatClicked(_st, ev, next, data) {
        const hit = data.formats.find((f) => f.id === ev.id);
        if (!hit) return next.stay();
        if (ev.id === data.activeFormatId && !data.errorText) return next.stay();
        data.activeFormatId = hit.id;
        data.files = [];
        data.activeFilename = hit.filename;
        data.isBinary = hit.binary;
        data.binarySummary = '';
        data.errorText = '';
        data.metaText = 'Compiling…';
        data.copied = false;
        data.emitFormatId = hit.id;
        return next['open.loading']();
      },
    },
    'open.loading': {
      artifactLoaded(_st, ev, next, data) {
        if (ev.formatId !== data.activeFormatId) return next.stay();
        data.files = [...ev.files];
        data.activeFilename = ev.activeFilename || ev.files[0]?.filename || '';
        data.isBinary = ev.isBinary;
        data.binarySummary = ev.binarySummary;
        data.errorText = '';
        data.metaText = ev.metaText;
        data.copied = false;
        return ev.isBinary ? next['open.readyBinary']() : next['open.readyText']();
      },
      artifactFailed(_st, ev, next, data) {
        if (ev.formatId !== data.activeFormatId) return next.stay();
        data.files = [];
        data.errorText = ev.error || 'Failed to generate export.';
        data.metaText = '';
        data.copied = false;
        return next['open.error']();
      },
    },
    'open.readyText': {
      fileClicked(_st, ev, data) {
        const hit = data.files.find((f) => f.filename === ev.filename);
        if (!hit) return;
        data.activeFilename = hit.filename;
        data.metaText = fileMetaInline(hit.filename, hit.code);
        data.copied = false;
      },
      copyClicked(_st, _ev, next, data) {
        const active =
          data.files.find((f) => f.filename === data.activeFilename) ?? data.files[0];
        data.emitText = active?.code ?? '';
        data.copied = Boolean(data.emitText);
        return next.stay();
      },
      downloadClicked(_st, _ev, next, data) {
        const active =
          data.files.find((f) => f.filename === data.activeFilename) ?? data.files[0];
        data.emitFormatId = data.activeFormatId;
        data.emitFilename = active?.filename ?? data.activeFilename;
        return next.stay();
      },
    },
    'open.readyBinary': {
      downloadClicked(_st, _ev, next, data) {
        data.emitFormatId = data.activeFormatId;
        data.emitFilename = data.activeFilename;
        return next.stay();
      },
    },
    'open.error': {
      artifactLoaded(_st, ev, next, data) {
        if (ev.formatId !== data.activeFormatId) return next.stay();
        data.files = [...ev.files];
        data.activeFilename = ev.activeFilename || ev.files[0]?.filename || '';
        data.isBinary = ev.isBinary;
        data.binarySummary = ev.binarySummary;
        data.errorText = '';
        data.metaText = ev.metaText;
        data.copied = false;
        return ev.isBinary ? next['open.readyBinary']() : next['open.readyText']();
      },
    },
    properties: {
      'closed state always clears error text': (_before, after) =>
        after.flow.state !== 'closed' || after.flowData.errorText === '',
      'open states always have an active format': (_before, after) =>
        after.flow.state === 'closed' || after.flowData.activeFormatId.length > 0,
    },
  },
  views: {
    ui(state, d) {
      const open = state.state !== 'closed';
      const loading = state.state === 'open.loading';
      const hasError = state.state === 'open.error';
      const isBinary = state.state === 'open.readyBinary' || (loading && d.isBinary);
      const activeFile =
        d.files.find((f) => f.filename === d.activeFilename) ?? d.files[0] ?? null;
      const activeFormat = d.formats.find((f) => f.id === d.activeFormatId) ?? null;
      const resolvedFilename =
        activeFile?.filename || d.activeFilename || activeFormat?.filename || '';
      return {
        open,
        loading,
        hasError,
        isBinary,
        hasMultipleFiles: !isBinary && d.files.length > 1,
        copied: d.copied,
        title: d.title || 'Code & Export',
        subtitle: d.subtitle,
        activeFilename: resolvedFilename,
        codeText: activeFile?.code ?? '',
        binarySummary: d.binarySummary,
        errorText: d.errorText,
        metaText: d.metaText,
        copyLabel: d.copied ? 'Copied' : 'Copy',
        downloadLabel: resolvedFilename ? `Download ${resolvedFilename}` : 'Download',
        formats: d.formats.map((f) => ({
          id: f.id,
          label: f.label,
          active: f.id === d.activeFormatId,
          isBinary: f.binary,
        })),
        files: d.files.map((f) => ({
          filename: f.filename,
          language: f.language,
          active: f.filename === resolvedFilename,
        })),
      };
    },
  },
});
