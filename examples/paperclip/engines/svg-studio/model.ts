/**
 * Pure TypeScript SVG Vector Studio model, lightweight zero-DOM SVG parser, built-in
 * curated multi-layer vector marks, and clean SVG / React TSX / Paperclip exporters.
 */

export type SvgStyleMode = 'default' | 'outline' | 'duotone' | 'mono';
export type SvgLineCap = 'round' | 'square' | 'butt';
export type SvgShapeKind = 'path' | 'circle' | 'rect' | 'polygon';

export interface SvgBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface SvgVectorLayer {
  id: string;
  name: string;
  kind: SvgShapeKind;
  fill?: string | null;
  stroke?: string | null;
  strokeWidth?: number;
  opacity?: number;
  visible?: boolean;
  dx?: number;
  dy?: number;
  scale?: number;
  rotation?: number;
  /** Path data (`kind === 'path'`). */
  d?: string;
  /** Circle geometry (`kind === 'circle'`). */
  cx?: number;
  cy?: number;
  r?: number;
  /** Rect geometry (`kind === 'rect'`). */
  x?: number;
  y?: number;
  width?: number;
  height?: number;
  rx?: number;
  /** Polygon vertices (`kind === 'polygon'`). */
  points?: Array<[number, number]>;
  /** Local viewBox bounding box used for canvas hit-testing & selection outlines. */
  bbox: SvgBounds;
}

export interface SvgVectorDocument {
  id: string;
  title: string;
  viewBox: { x: number; y: number; width: number; height: number };
  layers: SvgVectorLayer[];
}

export interface SvgLayerOverride {
  match: string;
  fill?: string;
  stroke?: string;
  strokeWidth?: number;
  opacity?: number;
  dx?: number;
  dy?: number;
  scale?: number;
  rotation?: number;
  visible?: boolean;
}

export const SVG_STYLE_MODES: ReadonlyArray<{ id: SvgStyleMode; label: string }> = [
  { id: 'default', label: 'Default' },
  { id: 'outline', label: 'Outline' },
  { id: 'duotone', label: 'Duotone' },
  { id: 'mono', label: 'Mono' },
];

export const BUILTIN_SVG_PRESETS: Record<string, SvgVectorDocument> = {
  'spark-mark': {
    id: 'spark-mark',
    title: 'Spark Mark',
    viewBox: { x: 0, y: 0, width: 256, height: 256 },
    layers: [
      {
        id: 'outer-frame',
        name: 'Outer Squircle',
        kind: 'rect',
        x: 24,
        y: 24,
        width: 208,
        height: 208,
        rx: 56,
        fill: '#1e1b4b',
        stroke: '#818cf8',
        strokeWidth: 4,
        opacity: 1,
        bbox: { x: 24, y: 24, width: 208, height: 208 },
      },
      {
        id: 'orbit-ring',
        name: 'Orbit Halo',
        kind: 'circle',
        cx: 128,
        cy: 128,
        r: 74,
        fill: null,
        stroke: '#38bdf8',
        strokeWidth: 3.5,
        opacity: 0.72,
        bbox: { x: 54, y: 54, width: 148, height: 148 },
      },
      {
        id: 'primary-spark',
        name: 'North Spark',
        kind: 'path',
        d: 'M 128 52 C 135 98 158 121 204 128 C 158 135 135 158 128 204 C 121 158 98 135 52 128 C 98 121 121 98 128 52 Z',
        fill: '#f8fafc',
        stroke: '#c4b5fd',
        strokeWidth: 3,
        opacity: 1,
        bbox: { x: 52, y: 52, width: 152, height: 152 },
      },
      {
        id: 'core-gem',
        name: 'Core Gem',
        kind: 'circle',
        cx: 128,
        cy: 128,
        r: 18,
        fill: '#f472b6',
        stroke: '#fdf2f8',
        strokeWidth: 2.5,
        opacity: 1,
        bbox: { x: 110, y: 110, width: 36, height: 36 },
      },
      {
        id: 'corner-glint',
        name: 'Corner Glint',
        kind: 'polygon',
        points: [
          [184, 58],
          [190, 70],
          [202, 76],
          [190, 82],
          [184, 94],
          [178, 82],
          [166, 76],
          [178, 70],
        ],
        fill: '#fbbf24',
        stroke: '#fef3c7',
        strokeWidth: 1.5,
        opacity: 0.95,
        bbox: { x: 166, y: 58, width: 36, height: 36 },
      },
    ],
  },
  'aperture-lens': {
    id: 'aperture-lens',
    title: 'Aperture Lens',
    viewBox: { x: 0, y: 0, width: 256, height: 256 },
    layers: [
      {
        id: 'chassis',
        name: 'Lens Ring',
        kind: 'circle',
        cx: 128,
        cy: 128,
        r: 96,
        fill: '#131624',
        stroke: '#60a5fa',
        strokeWidth: 5,
        opacity: 1,
        bbox: { x: 32, y: 32, width: 192, height: 192 },
      },
      {
        id: 'blade-north',
        name: 'Upper Blade',
        kind: 'path',
        d: 'M 128 46 L 194 94 L 154 114 L 88 66 Z',
        fill: '#38bdf8',
        stroke: '#e0f2fe',
        strokeWidth: 2,
        opacity: 0.9,
        bbox: { x: 88, y: 46, width: 106, height: 68 },
      },
      {
        id: 'blade-east',
        name: 'Right Blade',
        kind: 'path',
        d: 'M 206 128 L 162 198 L 142 158 L 186 88 Z',
        fill: '#a78bfa',
        stroke: '#ede9fe',
        strokeWidth: 2,
        opacity: 0.9,
        bbox: { x: 142, y: 88, width: 64, height: 110 },
      },
      {
        id: 'blade-south',
        name: 'Lower Blade',
        kind: 'path',
        d: 'M 128 210 L 62 162 L 102 142 L 168 190 Z',
        fill: '#34d399',
        stroke: '#d1fae5',
        strokeWidth: 2,
        opacity: 0.9,
        bbox: { x: 62, y: 142, width: 106, height: 68 },
      },
      {
        id: 'blade-west',
        name: 'Left Blade',
        kind: 'path',
        d: 'M 50 128 L 94 58 L 114 98 L 70 168 Z',
        fill: '#fb7185',
        stroke: '#ffe4e6',
        strokeWidth: 2,
        opacity: 0.9,
        bbox: { x: 50, y: 58, width: 64, height: 110 },
      },
      {
        id: 'iris-center',
        name: 'Iris Core',
        kind: 'circle',
        cx: 128,
        cy: 128,
        r: 26,
        fill: '#f8fafc',
        stroke: '#818cf8',
        strokeWidth: 3,
        opacity: 1,
        bbox: { x: 102, y: 102, width: 52, height: 52 },
      },
    ],
  },
  'orbit-badge': {
    id: 'orbit-badge',
    title: 'Orbit Badge',
    viewBox: { x: 0, y: 0, width: 256, height: 256 },
    layers: [
      {
        id: 'shield-base',
        name: 'Hex Shield',
        kind: 'polygon',
        points: [
          [128, 26],
          [214, 76],
          [214, 180],
          [128, 230],
          [42, 180],
          [42, 76],
        ],
        fill: '#171923',
        stroke: '#a78bfa',
        strokeWidth: 4,
        opacity: 1,
        bbox: { x: 42, y: 26, width: 172, height: 204 },
      },
      {
        id: 'orbit-arc',
        name: 'Orbit Arc',
        kind: 'path',
        d: 'M 66 154 C 74 96 156 68 194 106 C 216 128 192 178 128 188',
        fill: null,
        stroke: '#34d399',
        strokeWidth: 5,
        opacity: 0.95,
        bbox: { x: 66, y: 84, width: 138, height: 104 },
      },
      {
        id: 'planet-core',
        name: 'Planet Core',
        kind: 'circle',
        cx: 128,
        cy: 128,
        r: 34,
        fill: '#fbbf24',
        stroke: '#fef3c7',
        strokeWidth: 3,
        opacity: 1,
        bbox: { x: 94, y: 94, width: 68, height: 68 },
      },
      {
        id: 'satellite',
        name: 'Satellite Dot',
        kind: 'circle',
        cx: 186,
        cy: 98,
        r: 12,
        fill: '#f472b6',
        stroke: '#ffffff',
        strokeWidth: 2.5,
        opacity: 1,
        bbox: { x: 174, y: 86, width: 24, height: 24 },
      },
    ],
  },
  'pulse-grid': {
    id: 'pulse-grid',
    title: 'Pulse Grid',
    viewBox: { x: 0, y: 0, width: 256, height: 256 },
    layers: [
      {
        id: 'tile-nw',
        name: 'NW Tile',
        kind: 'rect',
        x: 36,
        y: 36,
        width: 82,
        height: 82,
        rx: 20,
        fill: '#818cf8',
        stroke: '#c7d2fe',
        strokeWidth: 2.5,
        opacity: 1,
        bbox: { x: 36, y: 36, width: 82, height: 82 },
      },
      {
        id: 'tile-ne',
        name: 'NE Tile',
        kind: 'rect',
        x: 138,
        y: 36,
        width: 82,
        height: 82,
        rx: 41,
        fill: '#34d399',
        stroke: '#a7f3d0',
        strokeWidth: 2.5,
        opacity: 1,
        bbox: { x: 138, y: 36, width: 82, height: 82 },
      },
      {
        id: 'tile-sw',
        name: 'SW Tile',
        kind: 'rect',
        x: 36,
        y: 138,
        width: 82,
        height: 82,
        rx: 41,
        fill: '#fbbf24',
        stroke: '#fde68a',
        strokeWidth: 2.5,
        opacity: 1,
        bbox: { x: 36, y: 138, width: 82, height: 82 },
      },
      {
        id: 'tile-se',
        name: 'SE Tile',
        kind: 'rect',
        x: 138,
        y: 138,
        width: 82,
        height: 82,
        rx: 20,
        fill: '#f472b6',
        stroke: '#fbcfe8',
        strokeWidth: 2.5,
        opacity: 1,
        bbox: { x: 138, y: 138, width: 82, height: 82 },
      },
      {
        id: 'center-cross',
        name: 'Center Anchor',
        kind: 'circle',
        cx: 128,
        cy: 128,
        r: 22,
        fill: '#0f172a',
        stroke: '#f8fafc',
        strokeWidth: 4,
        opacity: 1,
        bbox: { x: 106, y: 106, width: 44, height: 44 },
      },
    ],
  },
};

function readAttr(attrs: string, name: string): string | null {
  const re = new RegExp(`(?:^|\\s)${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)')`, 'i');
  const m = re.exec(attrs);
  return m ? (m[1] ?? m[2] ?? null) : null;
}

function numAttr(attrs: string, name: string, fallback = 0): number {
  const raw = readAttr(attrs, name);
  if (raw == null) return fallback;
  const n = Number.parseFloat(raw);
  return Number.isFinite(n) ? n : fallback;
}

function normalizeColorAttr(raw: string | null): string | null | undefined {
  if (raw == null) return undefined;
  const trimmed = raw.trim();
  if (!trimmed || trimmed.toLowerCase() === 'none' || trimmed.toLowerCase() === 'transparent') {
    return null;
  }
  return trimmed;
}

function estimatePathBbox(d: string, fallbackW: number, fallbackH: number): SvgBounds {
  const nums = d.match(/-?\d*\.?\d+(?:e[-+]?\d+)?/gi)?.map(Number).filter(Number.isFinite) ?? [];
  if (nums.length < 2) {
    return { x: fallbackW * 0.15, y: fallbackH * 0.15, width: fallbackW * 0.7, height: fallbackH * 0.7 };
  }
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (let i = 0; i + 1 < nums.length; i += 2) {
    const x = nums[i]!;
    const y = nums[i + 1]!;
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
  }
  const width = Math.max(4, maxX - minX);
  const height = Math.max(4, maxY - minY);
  return { x: minX, y: minY, width, height };
}

/** Parse raw SVG markup (or `data:image/svg+xml,...`) into editable virtual vector layers. */
export function parseSvgMarkup(rawInput: string, title = 'Imported SVG'): SvgVectorDocument | null {
  let svg = rawInput.trim();
  if (svg.startsWith('data:image/svg+xml')) {
    const comma = svg.indexOf(',');
    if (comma < 0) return null;
    const header = svg.slice(0, comma);
    const body = svg.slice(comma + 1);
    svg = header.includes(';base64')
      ? typeof atob === 'function'
        ? atob(body)
        : Buffer.from(body, 'base64').toString('utf8')
      : decodeURIComponent(body);
  }
  const svgOpen = /<svg\b([^>]*)>/i.exec(svg);
  if (!svgOpen) return null;
  const rootAttrs = svgOpen[1] ?? '';
  let vx = 0;
  let vy = 0;
  let vw = numAttr(rootAttrs, 'width', 256) || 256;
  let vh = numAttr(rootAttrs, 'height', 256) || 256;
  const vbRaw = readAttr(rootAttrs, 'viewBox');
  if (vbRaw) {
    const parts = vbRaw.trim().split(/[\s,]+/).map(Number).filter(Number.isFinite);
    if (parts.length === 4 && parts[2]! > 0 && parts[3]! > 0) {
      [vx, vy, vw, vh] = [parts[0]!, parts[1]!, parts[2]!, parts[3]!];
    }
  }

  const layers: SvgVectorLayer[] = [];
  const elemRe = /<(path|circle|rect|polygon)\b([^>]*)\/?>/gi;
  let m: RegExpExecArray | null;
  let idx = 0;
  while ((m = elemRe.exec(svg)) !== null) {
    const tag = m[1]!.toLowerCase() as SvgShapeKind;
    const attrs = m[2] ?? '';
    const explicitName = readAttr(attrs, 'data-name') || readAttr(attrs, 'id');
    const fillAttr = normalizeColorAttr(readAttr(attrs, 'fill'));
    const strokeAttr = normalizeColorAttr(readAttr(attrs, 'stroke'));
    const strokeWidthRaw = readAttr(attrs, 'stroke-width');
    const opacityRaw = readAttr(attrs, 'opacity');
    const base = {
      id: explicitName ? explicitName.replace(/[^a-zA-Z0-9_-]+/g, '-').toLowerCase() : `${tag}-${idx}`,
      name: explicitName || `${tag[0]!.toUpperCase()}${tag.slice(1)} ${idx + 1}`,
      fill: fillAttr !== undefined ? fillAttr : strokeAttr ? null : '#e2e8f0',
      stroke: strokeAttr ?? null,
      strokeWidth: strokeWidthRaw ? Math.max(0, Number.parseFloat(strokeWidthRaw) || 2) : strokeAttr ? 2 : 0,
      opacity: opacityRaw ? Math.max(0, Math.min(1, Number.parseFloat(opacityRaw) || 1)) : 1,
      visible: true,
    };
    idx += 1;

    if (tag === 'circle') {
      const cx = numAttr(attrs, 'cx', vw / 2);
      const cy = numAttr(attrs, 'cy', vh / 2);
      const r = Math.max(1, numAttr(attrs, 'r', Math.min(vw, vh) * 0.25));
      layers.push({
        ...base,
        kind: 'circle',
        cx,
        cy,
        r,
        bbox: { x: cx - r, y: cy - r, width: r * 2, height: r * 2 },
      });
    } else if (tag === 'rect') {
      const x = numAttr(attrs, 'x', 0);
      const y = numAttr(attrs, 'y', 0);
      const width = Math.max(1, numAttr(attrs, 'width', vw * 0.5));
      const height = Math.max(1, numAttr(attrs, 'height', vh * 0.5));
      const rx = Math.max(0, numAttr(attrs, 'rx', 0));
      layers.push({
        ...base,
        kind: 'rect',
        x,
        y,
        width,
        height,
        rx,
        bbox: { x, y, width, height },
      });
    } else if (tag === 'polygon') {
      const rawPts = readAttr(attrs, 'points') ?? '';
      const nums = rawPts.trim().split(/[\s,]+/).map(Number).filter(Number.isFinite);
      const pts: Array<[number, number]> = [];
      for (let i = 0; i + 1 < nums.length; i += 2) {
        pts.push([nums[i]!, nums[i + 1]!]);
      }
      if (pts.length >= 3) {
        const xs = pts.map((p) => p[0]);
        const ys = pts.map((p) => p[1]);
        const minX = Math.min(...xs);
        const minY = Math.min(...ys);
        layers.push({
          ...base,
          kind: 'polygon',
          points: pts,
          bbox: {
            x: minX,
            y: minY,
            width: Math.max(4, Math.max(...xs) - minX),
            height: Math.max(4, Math.max(...ys) - minY),
          },
        });
      }
    } else if (tag === 'path') {
      const d = readAttr(attrs, 'd');
      if (d) {
        layers.push({
          ...base,
          kind: 'path',
          d,
          bbox: estimatePathBbox(d, vw, vh),
        });
      }
    }
  }

  if (layers.length === 0) return null;
  return {
    id: title.toLowerCase().replace(/[^a-z0-9]+/g, '-'),
    title,
    viewBox: { x: vx, y: vy, width: vw, height: vh },
    layers,
  };
}

export function resolveSvgDocument(src: string): SvgVectorDocument {
  const key = (src || 'spark-mark').trim();
  if (BUILTIN_SVG_PRESETS[key]) {
    const preset = BUILTIN_SVG_PRESETS[key]!;
    return {
      ...preset,
      viewBox: { ...preset.viewBox },
      layers: preset.layers.map((l) => ({
        ...l,
        bbox: { ...l.bbox },
        ...(l.points ? { points: l.points.map(([x, y]) => [x, y] as [number, number]) } : {}),
      })),
    };
  }
  const parsed = parseSvgMarkup(key);
  if (parsed) return parsed;
  return resolveSvgDocument('spark-mark');
}

export function applyOverridesAndStyle(
  layer: SvgVectorLayer,
  overrides: readonly SvgLayerOverride[],
  opts: { styleMode: SvgStyleMode; accent: string; baseStrokeWidth: number },
): SvgVectorLayer {
  const out: SvgVectorLayer = { ...layer };
  const nameLower = layer.name.toLowerCase();
  const idLower = layer.id.toLowerCase();
  for (const ov of overrides) {
    const needle = ov.match.trim().toLowerCase();
    if (!needle) continue;
    if (nameLower === needle || idLower === needle || nameLower.includes(needle)) {
      if (ov.fill !== undefined) out.fill = ov.fill;
      if (ov.stroke !== undefined) out.stroke = ov.stroke;
      if (ov.strokeWidth !== undefined) out.strokeWidth = ov.strokeWidth;
      if (ov.opacity !== undefined) out.opacity = ov.opacity;
      if (ov.dx !== undefined) out.dx = ov.dx;
      if (ov.dy !== undefined) out.dy = ov.dy;
      if (ov.scale !== undefined) out.scale = ov.scale;
      if (ov.rotation !== undefined) out.rotation = ov.rotation;
      if (ov.visible !== undefined) out.visible = ov.visible;
    }
  }

  if (opts.styleMode === 'outline') {
    out.fill = null;
    out.stroke = out.stroke || opts.accent || '#e2e8f0';
    out.strokeWidth = Math.max(1.5, out.strokeWidth ?? opts.baseStrokeWidth);
  } else if (opts.styleMode === 'duotone') {
    out.fill = out.fill ? opts.accent : null;
    out.opacity = out.fill ? Math.min(0.45, out.opacity ?? 1) : (out.opacity ?? 1);
    out.stroke = opts.accent;
    out.strokeWidth = Math.max(1.5, out.strokeWidth ?? opts.baseStrokeWidth);
  } else if (opts.styleMode === 'mono') {
    out.fill = out.fill ? '#f8fafc' : null;
    out.stroke = out.stroke ? '#cbd5e1' : null;
  }

  return out;
}

function escapeXml(value: string): string {
  return value.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

function layerTransformAttr(layer: SvgVectorLayer): string {
  const dx = layer.dx ?? 0;
  const dy = layer.dy ?? 0;
  const scale = layer.scale ?? 1;
  const rot = layer.rotation ?? 0;
  const hasOffset = Math.abs(dx) >= 1e-3 || Math.abs(dy) >= 1e-3;
  const hasScaleOrRot = Math.abs(scale - 1) >= 1e-4 || Math.abs(rot) >= 1e-4;
  if (!hasOffset && !hasScaleOrRot) return '';
  const parts: string[] = [];
  if (hasOffset) parts.push(`translate(${dx.toFixed(1)} ${dy.toFixed(1)})`);
  if (hasScaleOrRot) {
    const cx = layer.bbox.x + layer.bbox.width / 2;
    const cy = layer.bbox.y + layer.bbox.height / 2;
    parts.push(`translate(${cx.toFixed(1)} ${cy.toFixed(1)})`);
    if (Math.abs(rot) >= 1e-4) parts.push(`rotate(${rot.toFixed(1)})`);
    if (Math.abs(scale - 1) >= 1e-4) parts.push(`scale(${scale.toFixed(3)})`);
    parts.push(`translate(${(-cx).toFixed(1)} ${(-cy).toFixed(1)})`);
  }
  return ` transform="${parts.join(' ')}"`;
}

/** Export clean production SVG markup with all overrides & style modes baked in. */
export function exportCleanSvg(
  doc: SvgVectorDocument,
  overrides: readonly SvgLayerOverride[],
  opts: {
    width: number;
    height: number;
    styleMode: SvgStyleMode;
    accent: string;
    baseStrokeWidth: number;
    lineCap: SvgLineCap;
  },
): string {
  const vb = `${doc.viewBox.x} ${doc.viewBox.y} ${doc.viewBox.width} ${doc.viewBox.height}`;
  const lines: string[] = [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${opts.width}" height="${opts.height}" viewBox="${vb}" fill="none">`,
  ];
  for (const rawLayer of doc.layers) {
    const l = applyOverridesAndStyle(rawLayer, overrides, opts);
    if (l.visible === false) continue;
    const fill = l.fill ? escapeXml(l.fill) : 'none';
    const strokeAttrs = l.stroke
      ? ` stroke="${escapeXml(l.stroke)}" stroke-width="${l.strokeWidth ?? opts.baseStrokeWidth}" stroke-linecap="${opts.lineCap}" stroke-linejoin="round"`
      : '';
    const opAttr = (l.opacity ?? 1) < 0.999 ? ` opacity="${(l.opacity ?? 1).toFixed(2)}"` : '';
    const tfAttr = layerTransformAttr(l);
    const idAttr = ` id="${escapeXml(l.id)}" data-name="${escapeXml(l.name)}"`;

    if (l.kind === 'circle') {
      lines.push(`  <circle${idAttr} cx="${l.cx ?? 0}" cy="${l.cy ?? 0}" r="${l.r ?? 10}" fill="${fill}"${strokeAttrs}${opAttr}${tfAttr} />`);
    } else if (l.kind === 'rect') {
      const rxAttr = l.rx ? ` rx="${l.rx}"` : '';
      lines.push(`  <rect${idAttr} x="${l.x ?? 0}" y="${l.y ?? 0}" width="${l.width ?? 10}" height="${l.height ?? 10}"${rxAttr} fill="${fill}"${strokeAttrs}${opAttr}${tfAttr} />`);
    } else if (l.kind === 'polygon' && l.points?.length) {
      const pts = l.points.map(([x, y]) => `${x},${y}`).join(' ');
      lines.push(`  <polygon${idAttr} points="${pts}" fill="${fill}"${strokeAttrs}${opAttr}${tfAttr} />`);
    } else if (l.kind === 'path' && l.d) {
      lines.push(`  <path${idAttr} d="${escapeXml(l.d)}" fill="${fill}"${strokeAttrs}${opAttr}${tfAttr} />`);
    }
  }
  lines.push('</svg>');
  return lines.join('\n');
}

/** Export a typed React TSX icon component. */
export function exportReactSvgComponent(
  doc: SvgVectorDocument,
  overrides: readonly SvgLayerOverride[],
  opts: {
    width: number;
    height: number;
    styleMode: SvgStyleMode;
    accent: string;
    baseStrokeWidth: number;
    lineCap: SvgLineCap;
  },
): string {
  const compName =
    doc.title
      .replace(/[^a-zA-Z0-9]+/g, ' ')
      .trim()
      .split(/\s+/)
      .map((w) => w[0]!.toUpperCase() + w.slice(1))
      .join('') || 'VectorMark';
  const rawSvg = exportCleanSvg(doc, overrides, opts)
    .replace(/stroke-width=/g, 'strokeWidth=')
    .replace(/stroke-linecap=/g, 'strokeLinecap=')
    .replace(/stroke-linejoin=/g, 'strokeLinejoin=')
    .replace(/<svg\b([^>]*)>/, `<svg$1 {...props}>`)
    .split('\n')
    .map((line) => `    ${line}`)
    .join('\n');

  return [
    `import type { SVGProps } from 'react';`,
    ``,
    `export function ${compName}(props: SVGProps<SVGSVGElement>) {`,
    `  return (`,
    rawSvg,
    `  );`,
    `}`,
  ].join('\n');
}
