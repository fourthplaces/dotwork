// Pure, zero-DOM Paperclip expression formatting, provenance classification, and parsing
// used by the Studio Inspector projection layer.

import type { PcEvaluatedValue } from '@dotwork/stage-protocol';
import type { PcExpr } from '../../session/types.ts';

const COMMA_JOINED_STYLE_PROPS = new Set([
  'font-family',
  'fontFamily',
  'transition',
  'box-shadow',
  'boxShadow',
  'text-shadow',
  'textShadow',
  'background-image',
  'backgroundImage',
]);

export function formatPcRawValue(v: unknown, propName?: string): string {
  if (v === null || v === undefined) return '';
  if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') return String(v);
  if (Array.isArray(v)) {
    const sep = propName && COMMA_JOINED_STYLE_PROPS.has(propName) ? ', ' : ' ';
    return v
      .map((item) => formatPcRawValue(item, propName))
      .filter((s) => s.length > 0)
      .join(sep);
  }
  if (typeof v === 'object') {
    const obj = v as Record<string, unknown>;
    if (typeof obj.kind === 'string' && obj.kind.length > 0) {
      const positional: Array<[number, unknown]> = [];
      const named: Array<[string, unknown]> = [];
      for (const [k, val] of Object.entries(obj)) {
        if (k === 'kind') continue;
        const m = /^arg(\d+)$/.exec(k);
        if (m) positional.push([Number(m[1]), val]);
        else named.push([k, val]);
      }
      positional.sort((a, b) => a[0] - b[0]);
      const parts = [
        ...positional.map(([, val]) => formatPcRawValue(val)),
        ...named.map(([k, val]) => `${k}: ${formatPcRawValue(val)}`),
      ];
      return `${obj.kind}(${parts.join(', ')})`;
    }
    const entries = Object.entries(obj);
    if (entries.length > 0) {
      return entries.map(([k, val]) => `${k}: ${formatPcRawValue(val)}`).join(', ');
    }
  }
  try {
    return JSON.stringify(v);
  } catch {
    return String(v);
  }
}

export function formatPcValue(val: PcEvaluatedValue, propName?: string): string {
  if (val.tokenRef) return val.tokenRef;
  if (val.propRef) return val.propRef;
  return formatPcRawValue(val.value, propName);
}

export function classifyPcOrigin(val: PcEvaluatedValue): {
  kind: 'local' | 'inherited' | 'overridden' | 'token';
  summary: string;
} {
  const o = val.origin;
  if (o.kind === 'override') {
    return {
      kind: 'overridden',
      summary: val.tokenRef
        ? `Override at ${o.path.join('.')} · Token ${val.tokenRef}`
        : `Override at ${o.path.join('.')}`,
    };
  }
  if (val.tokenRef) return { kind: 'token', summary: `Token ${val.tokenRef}` };
  if (o.kind === 'mixin') return { kind: 'inherited', summary: `Inherited from mixin ${o.mixinPath}` };
  if (o.kind === 'variantStyle') return { kind: 'local', summary: `Variant ${o.combo.join(' + ')}` };
  if (o.kind === 'propDefault') return { kind: 'inherited', summary: 'Component default' };
  if (o.kind === 'instanceArg') return { kind: 'overridden', summary: 'Instance prop' };
  return { kind: 'local', summary: 'Local style' };
}

export function parseRawToPcExpr(raw: string): PcExpr {
  const trimmed = raw.trim();
  if (/^[a-zA-Z_][a-zA-Z0-9_]*(\.[a-zA-Z_][a-zA-Z0-9_]*)+$/.test(trimmed)) {
    return { kind: 'var', value: { segments: trimmed.split('.') } };
  }
  if (/^-?\d+(\.\d+)?$/.test(trimmed)) {
    return { kind: 'number', value: Number(trimmed) };
  }
  if (trimmed === 'true' || trimmed === 'false') {
    return { kind: 'bool', value: trimmed === 'true' };
  }
  return { kind: 'raw', value: trimmed };
}
