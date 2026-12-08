// Lossless bidirectional codec between canonical `AttentionStop` JSON and URI params
// (`#file=...&node=...` on Web/Embedded AND `dotwork://session/<id>?...` on Apple/Native).

import type { AttentionStop, PreviewFrame, TargetRef } from './attentionTypes.ts';

const MAX_CAPTION_LEN = 140;

function sanitizeText(raw: string | null | undefined, maxLen = MAX_CAPTION_LEN): string | null {
  if (!raw) return null;
  // Strip Unicode bidi & ASCII control chars (C0/C1/DEL)
  const clean = raw
    .replace(/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/g, '')
    .trim()
    .slice(0, maxLen);
  return clean.length > 0 ? clean : null;
}

function normalizeFilePath(raw: string | null | undefined): string | null {
  const s = sanitizeText(raw, 260);
  if (!s) return null;
  // Block traversal or scheme injection
  if (s.includes('..') || /^[a-z]+:/i.test(s)) return null;
  const cleaned = s.replace(/^\/+/, '').replace(/^pc\//, '');
  return cleaned.length > 0 ? cleaned : null;
}

function formatNum(v: number, digits = 4): string {
  return Number(v.toFixed(digits)).toString();
}

/** Encode a canonical `AttentionStop` into a query/fragment param string (`file=...&node=...`). */
export function encodeAttentionParams(stop: AttentionStop): string {
  const qs = new URLSearchParams();
  const t = stop.target;
  switch (t.kind) {
    case 'node': {
      const f = normalizeFilePath(t.file);
      if (f) qs.set('file', f);
      const id = sanitizeText(t.id, 256);
      if (id) qs.set('node', id);
      if (typeof t.instance === 'number' && Number.isInteger(t.instance) && t.instance >= 0) {
        qs.set('instance', String(t.instance));
      }
      break;
    }
    case 'region': {
      const f = normalizeFilePath(t.file);
      if (f) qs.set('file', f);
      const nums = (t.rect ?? []).filter((n) => typeof n === 'number' && Number.isFinite(n)).slice(0, 4);
      if (nums.length >= 2) {
        qs.set('region', nums.map((n) => formatNum(n, 4)).join(','));
      }
      if (t.space === 'world' || t.space === 'norm') {
        qs.set('space', t.space);
      }
      break;
    }
    case 'layer': {
      const f = normalizeFilePath(t.file);
      if (f) qs.set('file', f);
      const id = sanitizeText(t.id, 256);
      if (id) qs.set('layer', id);
      break;
    }
    case 'control': {
      const f = normalizeFilePath(t.file);
      if (f) qs.set('file', f);
      const id = sanitizeText(t.id, 256);
      if (id) qs.set('control', id);
      const nid = sanitizeText(t.nodeId, 256);
      if (nid) qs.set('node', nid);
      break;
    }
    case 'file': {
      const f = normalizeFilePath(t.file);
      if (f) qs.set('file', f);
      break;
    }
  }

  if (stop.preview) {
    const sc = sanitizeText(stop.preview.scene, 120);
    if (sc) qs.set('scene', sc);
    const vr = sanitizeText(stop.preview.variant, 120);
    if (vr) qs.set('variant', vr);
    const cu = sanitizeText(stop.preview.cue, 120);
    if (cu) qs.set('cue', cu);
    if (typeof stop.preview.t === 'number' && Number.isFinite(stop.preview.t) && stop.preview.t >= 0) {
      qs.set('t', formatNum(stop.preview.t, 3));
    }
  }
  if (stop.select === true) {
    qs.set('select', '1');
  }
  const cap = sanitizeText(stop.caption, MAX_CAPTION_LEN);
  if (cap) {
    qs.set('caption', cap);
  }
  return qs.toString();
}

/** Parse either a `#hash` fragment or `?query` param string into a canonical `AttentionStop`. */
export function parseAttentionParams(raw: string): {
  stop: AttentionStop;
  by?: string | null;
  nonce?: string | null;
} | null {
  const trimmed = raw.trim().replace(/^[#?]+/, '');
  if (!trimmed) return null;
  const qs = new URLSearchParams(trimmed);

  const file = normalizeFilePath(qs.get('file'));
  const control = sanitizeText(qs.get('control'), 256);
  const layer = sanitizeText(qs.get('layer'), 256);
  const node = sanitizeText(qs.get('node') ?? qs.get('focus'), 256);
  const regionRaw = qs.get('region');
  const spaceRaw = qs.get('space')?.trim().toLowerCase();
  const space: 'norm' | 'world' | null =
    spaceRaw === 'world' ? 'world' : spaceRaw === 'norm' || spaceRaw === 'normalized' ? 'norm' : null;
  const instRaw = qs.get('instance');
  const instance =
    instRaw !== null && /^\d+$/.test(instRaw.trim()) ? Number.parseInt(instRaw.trim(), 10) : null;

  let target: TargetRef | null = null;
  if (control) {
    target = {
      kind: 'control',
      id: control,
      ...(file ? { file } : {}),
      ...(node ? { nodeId: node } : {}),
    };
  } else if (layer) {
    target = {
      kind: 'layer',
      id: layer,
      ...(file ? { file } : {}),
    };
  } else if (regionRaw) {
    const nums = regionRaw
      .split(',')
      .map((s) => Number.parseFloat(s.trim()))
      .filter((n) => Number.isFinite(n));
    if (nums.length === 2 || nums.length === 4) {
      target = {
        kind: 'region',
        rect: nums,
        ...(file ? { file } : {}),
        ...(space ? { space } : {}),
      };
    }
  } else if (node) {
    target = {
      kind: 'node',
      id: node,
      ...(file ? { file } : {}),
      ...(instance !== null ? { instance } : {}),
    };
  } else if (file) {
    target = { kind: 'file', file };
  }

  if (!target) return null;

  const scene = sanitizeText(qs.get('scene'), 120);
  const variant = sanitizeText(qs.get('variant'), 120);
  const cue = sanitizeText(qs.get('cue'), 120);
  const tRaw = qs.get('t');
  const tParsed = tRaw !== null ? Number.parseFloat(tRaw) : Number.NaN;
  const t = Number.isFinite(tParsed) && tParsed >= 0 ? tParsed : null;

  const preview: PreviewFrame | null =
    scene || variant || cue || t !== null
      ? {
          ...(scene ? { scene } : {}),
          ...(variant ? { variant } : {}),
          ...(cue ? { cue } : {}),
          ...(t !== null ? { t } : {}),
        }
      : null;

  const selectRaw = qs.get('select')?.trim().toLowerCase();
  const select = selectRaw === '1' || selectRaw === 'true' ? true : null;
  const caption = sanitizeText(qs.get('caption'), MAX_CAPTION_LEN);
  const by = sanitizeText(qs.get('by'), 64);
  const nonce = sanitizeText(qs.get('nonce'), 64);

  return {
    stop: {
      target,
      ...(caption ? { caption } : {}),
      ...(preview ? { preview } : {}),
      ...(select ? { select } : {}),
    },
    ...(by ? { by } : {}),
    ...(nonce ? { nonce } : {}),
  };
}

/** Build a Web `#hash` focus URL from a base `studioUrl` + `AttentionStop`. */
export function buildFocusUrl(studioUrl: string, stop: AttentionStop): string {
  const base = studioUrl.split('#')[0] ?? studioUrl;
  const params = encodeAttentionParams(stop);
  return params ? `${base}#${params}` : base;
}

/** Build a native `dotwork://session/<id>?...` deep link (macOS / iOS / iPadOS `.onOpenURL`). */
export function buildDeepLink(sessionId: string, stop: AttentionStop): string {
  const params = encodeAttentionParams(stop);
  const encSid = encodeURIComponent(sessionId);
  return params ? `dotwork://session/${encSid}?${params}` : `dotwork://session/${encSid}`;
}

/** Parse either a `/studio/...#...` Web URL or a `dotwork://session/<id>?...` deep link. */
export function parseAttentionFromUrl(urlString: string): {
  sessionId: string | null;
  stop: AttentionStop;
  by?: string | null;
  nonce?: string | null;
} | null {
  const raw = urlString.trim();
  if (!raw) return null;

  // 1. Native `dotwork://session/<id>?...`
  const dwMatch = /^dotwork:\/\/session\/([^/?#]+)(?:\?([^#]*))?(?:#(.*))?$/i.exec(raw);
  if (dwMatch) {
    const sid = decodeURIComponent(dwMatch[1] ?? '');
    const parsed = parseAttentionParams(dwMatch[3] || dwMatch[2] || '');
    if (!parsed) return null;
    return { sessionId: sid || null, ...parsed };
  }

  // 2. Web `/studio/?session=<id>#...` (relative or http/https)
  try {
    const u = new URL(raw, 'http://localhost');
    if (u.protocol !== 'http:' && u.protocol !== 'https:') return null;
    const sid = u.searchParams.get('session')?.trim() || null;
    const parsed = parseAttentionParams(u.hash || u.search);
    if (!parsed) return null;
    return { sessionId: sid, ...parsed };
  } catch {
    return null;
  }
}
