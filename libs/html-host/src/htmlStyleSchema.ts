// Declarative Framer-style HTML/CSS Inspector Schema for Paperclip HTML nodes.
// Compiles `PcInspectedNode.styles` + `PcGraphInterface.tokens` into target-agnostic
// `InspectorSection[]` Lego blocks (`Layout`, `Spacing`, `Size`, `Typography`, `Fill`,
// progressive `+ Border`, progressive `+ Effects`) and translates edits/resets back into
// variant-scoped invertible `PcMutationOp[]` payloads.
//
// Architectural boundary (Wall 20): All HTML/CSS property knowledge lives here in `@dotwork/html-host`
// and is registered on `htmlEnginePlugin.pcStyleSchema`, keeping `@dotwork/studio` and `@dotwork/ui`
// 100% target-agnostic.

import type {
  EnginePcStyleSchema,
  InspectorControlProvenance,
  InspectorControlSpec,
  InspectorControlValue,
  InspectorQuadValue,
  InspectorSection,
  InspectorTokenSwatch,
  PcEvaluatedNode,
  PcEvaluatedValue,
  PcExpr,
  PcGraphInterface,
  PcInspectedNode,
  PcMutationOp,
} from '@dotwork/stage-protocol';

export const PC_HTML_PREFIX = 'pc.html.';
export const PC_HTML_SECTION_PREFIX = 'pc.html.section.';

const HEX_RE = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;
const CSS_COLOR_OR_GRAD_RE = /^(#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})|(rgba?|hsla?|oklch|linear-gradient|radial-gradient|conic-gradient)\()/i;
const VAR_RE = /^var\(\s*([a-zA-Z0-9_.-]+)\s*\)$/;
const MEASUREMENT_RE = /^(-?\d+(?:\.\d+)?)\s*(px|rem|em|%|vw|vh|deg|rad|turn|s|ms)?$/i;
const ROTATE_RE = /^rotate\(\s*(-?\d+(?:\.\d+)?)\s*deg\s*\)$/i;

const BORDER_STYLES = new Set(['solid', 'dashed', 'dotted', 'double', 'none']);

function kebabToCamel(prop: string): string {
  return prop.replace(/-([a-z])/g, (_, ch: string) => ch.toUpperCase());
}

function camelToKebab(prop: string): string {
  return prop.replace(/[A-Z]/g, (ch) => `-${ch.toLowerCase()}`);
}

/** Normalize evaluated CSS styles so BOTH kebab-case (`flex-direction`) and camelCase (`flexDirection`) look up seamlessly. */
function normalizeStyleLookup(
  raw: Record<string, PcEvaluatedValue>,
): Record<string, PcEvaluatedValue> {
  const out: Record<string, PcEvaluatedValue> = {};
  for (const [k, v] of Object.entries(raw)) {
    out[k] = v;
    const kebab = camelToKebab(k);
    if (!(kebab in out)) out[kebab] = v;
  }
  return out;
}

/** Resolve the canonical property key to write/remove, preserving the element's existing casing (camelCase vs kebab-case). */
function resolveWritePropName(raw: Record<string, PcEvaluatedValue>, kebabProp: string): string {
  if (Object.prototype.hasOwnProperty.call(raw, kebabProp)) return kebabProp;
  const camel = kebabToCamel(kebabProp);
  if (Object.prototype.hasOwnProperty.call(raw, camel)) return camel;
  const usesCamel = Object.keys(raw).some((k) => /[A-Z]/.test(k));
  const usesKebab = Object.keys(raw).some((k) => k.includes('-'));
  return usesCamel && !usesKebab ? camel : kebabProp;
}

// ── Value Parsers & Formatters ───────────────────────────────────────────────

function rawStyleString(ev: PcEvaluatedValue | undefined): string {
  if (!ev) return '';
  if (ev.tokenRef) return ev.tokenRef;
  if (ev.value === null || ev.value === undefined) return '';
  if (typeof ev.value === 'string') return ev.value.trim();
  if (typeof ev.value === 'number' || typeof ev.value === 'boolean') return String(ev.value);
  return '';
}

function parseMeasurement(
  ev: PcEvaluatedValue | undefined,
  fallbackUnit = 'px',
): { value: number; unit: string; tokenRef?: string } | null {
  if (!ev) return null;
  if (typeof ev.value === 'number' && Number.isFinite(ev.value)) {
    return { value: ev.value, unit: fallbackUnit, tokenRef: ev.tokenRef };
  }
  const str = typeof ev.value === 'string' ? ev.value.trim() : '';
  if (!str) return null;
  const m = MEASUREMENT_RE.exec(str);
  if (!m) return null;
  const num = Number(m[1]);
  if (!Number.isFinite(num)) return null;
  return {
    value: num,
    unit: m[2] ? m[2].toLowerCase() : fallbackUnit,
    tokenRef: ev.tokenRef,
  };
}

function parseNumberOrToken(
  ev: PcEvaluatedValue | undefined,
  fallbackNum: number,
  fallbackUnit = 'px',
): { value: number | string; unit: string } {
  if (!ev) return { value: fallbackNum, unit: fallbackUnit };
  if (ev.tokenRef) return { value: ev.tokenRef, unit: '' };
  const parsed = parseMeasurement(ev, fallbackUnit);
  if (parsed) return { value: parsed.value, unit: parsed.unit };
  const raw = rawStyleString(ev);
  if (raw) return { value: raw, unit: '' };
  return { value: fallbackNum, unit: fallbackUnit };
}

function parseQuadSide(token: string): number | string {
  const s = token.trim();
  if (!s) return 0;
  if (VAR_RE.test(s)) return s;
  const m = MEASUREMENT_RE.exec(s);
  if (m) {
    const n = Number(m[1]);
    if (Number.isFinite(n)) return n;
  }
  return s;
}

/** Split CSS shorthand tokens while keeping parenthesized calls like `var(theme.gap)` intact. */
function splitCssTokens(input: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let cur = '';
  for (let i = 0; i < input.length; i++) {
    const ch = input[i]!;
    if (ch === '(') depth++;
    else if (ch === ')') depth = Math.max(0, depth - 1);
    if (depth === 0 && /\s/.test(ch)) {
      if (cur) {
        out.push(cur);
        cur = '';
      }
    } else {
      cur += ch;
    }
  }
  if (cur) out.push(cur);
  return out;
}

function parseCssQuad(
  styles: Record<string, PcEvaluatedValue>,
  shorthand: 'padding' | 'margin',
): { quad: InspectorQuadValue; unit: string; primaryEv?: PcEvaluatedValue } {
  const baseEv = styles[shorthand];
  let top: number | string = 0;
  let right: number | string = 0;
  let bottom: number | string = 0;
  let left: number | string = 0;
  let unit = 'px';

  if (baseEv) {
    if (baseEv.tokenRef) {
      top = right = bottom = left = baseEv.tokenRef;
    } else if (typeof baseEv.value === 'number' && Number.isFinite(baseEv.value)) {
      top = right = bottom = left = baseEv.value;
    } else if (typeof baseEv.value === 'string') {
      const parts = splitCssTokens(baseEv.value.trim());
      for (const p of parts) {
        const m = MEASUREMENT_RE.exec(p);
        if (m?.[2]) {
          unit = m[2].toLowerCase();
          break;
        }
      }
      if (parts.length === 1) {
        top = right = bottom = left = parseQuadSide(parts[0]!);
      } else if (parts.length === 2) {
        top = bottom = parseQuadSide(parts[0]!);
        right = left = parseQuadSide(parts[1]!);
      } else if (parts.length === 3) {
        top = parseQuadSide(parts[0]!);
        right = left = parseQuadSide(parts[1]!);
        bottom = parseQuadSide(parts[2]!);
      } else if (parts.length >= 4) {
        top = parseQuadSide(parts[0]!);
        right = parseQuadSide(parts[1]!);
        bottom = parseQuadSide(parts[2]!);
        left = parseQuadSide(parts[3]!);
      }
    }
  }

  const overrideSide = (prop: string, current: number | string): number | string => {
    const ev = styles[prop];
    if (!ev) return current;
    if (ev.tokenRef) return ev.tokenRef;
    const raw = rawStyleString(ev);
    return raw ? parseQuadSide(raw) : current;
  };

  top = overrideSide(`${shorthand}-top`, top);
  right = overrideSide(`${shorthand}-right`, right);
  bottom = overrideSide(`${shorthand}-bottom`, bottom);
  left = overrideSide(`${shorthand}-left`, left);

  const primaryEv =
    baseEv ??
    styles[`${shorthand}-top`] ??
    styles[`${shorthand}-right`] ??
    styles[`${shorthand}-bottom`] ??
    styles[`${shorthand}-left`];

  return { quad: { top, right, bottom, left }, unit, primaryEv };
}

function parseCssBorder(styles: Record<string, PcEvaluatedValue>): {
  active: boolean;
  width: number;
  style: string;
  color: string;
  primaryEv?: PcEvaluatedValue;
} {
  const borderEv = styles.border;
  const widthEv = styles['border-width'];
  const styleEv = styles['border-style'];
  const colorEv = styles['border-color'];

  const active = Boolean(borderEv || widthEv || styleEv || colorEv);
  let width = 1;
  let style = 'solid';
  let color = '#ffffff';

  if (borderEv) {
    const tokens = splitCssTokens(
      typeof borderEv.value === 'string' ? borderEv.value.trim() : rawStyleString(borderEv),
    );
    for (const tok of tokens) {
      const lower = tok.toLowerCase();
      if (BORDER_STYLES.has(lower)) {
        style = lower;
      } else if (MEASUREMENT_RE.test(tok)) {
        const m = MEASUREMENT_RE.exec(tok);
        if (m) width = Number(m[1]);
      } else if (tok) {
        color = tok;
      }
    }
    if (borderEv.tokenRef && tokens.length === 1) {
      color = borderEv.tokenRef;
    }
  }

  const wm = parseMeasurement(widthEv, 'px');
  if (wm) width = wm.value;
  if (styleEv) {
    const s = rawStyleString(styleEv).toLowerCase();
    if (BORDER_STYLES.has(s)) style = s;
  }
  if (colorEv) {
    const c = rawStyleString(colorEv);
    if (c) color = c;
  }

  return {
    active,
    width,
    style,
    color,
    primaryEv: borderEv ?? colorEv ?? widthEv ?? styleEv,
  };
}

function describeStyleProvenance(
  ev: PcEvaluatedValue | undefined,
): InspectorControlProvenance | undefined {
  if (!ev) return undefined;
  const removable =
    ev.origin.kind === 'baseStyle' ||
    ev.origin.kind === 'variantStyle' ||
    ev.origin.kind === 'override';
  if (ev.tokenRef) {
    return { label: ev.tokenRef, kind: 'token', resettable: removable };
  }
  switch (ev.origin.kind) {
    case 'variantStyle':
      return {
        label: `Variant · ${ev.origin.combo.join(' + ') || 'active'}`,
        kind: 'variant',
        resettable: true,
      };
    case 'inheritedComponentStyle':
      return { label: `Inherited · ${ev.origin.component}`, kind: 'default', resettable: false };
    case 'mixin':
      return { label: `Mixin · ${ev.origin.mixinPath}`, kind: 'mixin', resettable: false };
    case 'override':
      return { label: 'Override', kind: 'override', resettable: true };
    case 'baseStyle':
      return { label: 'Local', kind: 'override', resettable: true };
    default:
      return undefined;
  }
}



// ── Token Chip Extraction ────────────────────────────────────────────────────

export type HtmlTokenChipBuckets = {
  colors: InspectorTokenSwatch[];
  lengths: InspectorTokenSwatch[];
  radii: InspectorTokenSwatch[];
};

export function extractHtmlTokenChips(iface: PcGraphInterface | null): HtmlTokenChipBuckets {
  const colors: InspectorTokenSwatch[] = [];
  const lengths: InspectorTokenSwatch[] = [];
  const radii: InspectorTokenSwatch[] = [];
  if (!iface?.tokens?.length) return { colors, lengths, radii };

  const seenColor = new Set<string>();
  const seenLen = new Set<string>();
  const seenRadius = new Set<string>();

  for (const tok of iface.tokens) {
    const raw = tok.value ?? tok.resolvedValue;
    const strVal = typeof raw === 'string' ? raw.trim() : typeof raw === 'number' ? String(raw) : '';
    const ref = `var(${tok.refPath ?? tok.name})`;

    if (
      tok.category === 'color' ||
      tok.inferredType?.kind === 'color' ||
      tok.typeName === 'color' ||
      CSS_COLOR_OR_GRAD_RE.test(strVal)
    ) {
      if (CSS_COLOR_OR_GRAD_RE.test(strVal) && !seenColor.has(tok.name)) {
        seenColor.add(tok.name);
        colors.push({ name: tok.name, value: strVal, ref });
      }
      continue;
    }

    const isLengthTok =
      tok.typeName === 'length' ||
      tok.inferredType?.kind === 'length' ||
      (tok.inferredType?.kind === 'number' && Boolean(tok.inferredType.unit)) ||
      (MEASUREMENT_RE.test(strVal) && /(?:px|rem|em|%)$/i.test(strVal));

    if (isLengthTok && strVal) {
      const lower = tok.name.toLowerCase();
      if (lower.includes('radius') || lower.includes('round')) {
        if (!seenRadius.has(tok.name)) {
          seenRadius.add(tok.name);
          radii.push({ name: tok.name, value: strVal, ref });
        }
      } else if (!seenLen.has(tok.name)) {
        seenLen.add(tok.name);
        lengths.push({ name: tok.name, value: strVal, ref });
      }
    }
  }

  return { colors, lengths, radii };
}

// ── Section Builder ──────────────────────────────────────────────────────────

export function buildHtmlStyleSections(
  node: PcInspectedNode | null,
  iface: PcGraphInterface | null,
): InspectorSection[] {
  if (!node || !node.sourceId) return [];
  if (node.isReadOnly) return [];
  if (node.kind === 'text') return [];

  const styles = normalizeStyleLookup(node.styles ?? {});
  const targetId = node.sourceId;
  const chips = extractHtmlTokenChips(iface);
  const sections: InspectorSection[] = [];

  // ── 1. Layout ──────────────────────────────────────────────────────────────
  const displayRaw = rawStyleString(styles.display).toLowerCase() || 'block';
  const normalizedDisplay =
    displayRaw === 'inline-flex'
      ? 'flex'
      : displayRaw === 'inline-grid'
        ? 'grid'
        : displayRaw === 'inline-block'
          ? 'inline'
          : displayRaw;

  const layoutControls: InspectorControlSpec[] = [
    {
      kind: 'segmented',
      id: `${PC_HTML_PREFIX}display`,
      label: 'Display',
      value: ['block', 'flex', 'grid', 'inline', 'none'].includes(normalizedDisplay)
        ? normalizedDisplay
        : 'block',
      options: [
        { value: 'block', label: 'Block' },
        { value: 'flex', label: 'Flex' },
        { value: 'grid', label: 'Grid' },
        { value: 'inline', label: 'Inline' },
        { value: 'none', label: 'None' },
      ],
      provenance: describeStyleProvenance(styles.display),
    },
  ];

  if (normalizedDisplay === 'flex') {
    const dir = rawStyleString(styles['flex-direction']).toLowerCase() || 'row';
    const align = rawStyleString(styles['align-items']).toLowerCase() || 'stretch';
    const justify = rawStyleString(styles['justify-content']).toLowerCase() || 'flex-start';
    const wrap = rawStyleString(styles['flex-wrap']).toLowerCase() || 'nowrap';
    const gap = parseNumberOrToken(styles.gap, 0, 'px');

    layoutControls.push(
      {
        kind: 'segmented',
        id: `${PC_HTML_PREFIX}flex-direction`,
        label: 'Direction',
        value: dir === 'column' || dir === 'column-reverse' ? 'column' : 'row',
        options: [
          { value: 'row', label: 'Row →' },
          { value: 'column', label: 'Col ↓' },
        ],
        provenance: describeStyleProvenance(styles['flex-direction']),
      },
      {
        kind: 'select',
        id: `${PC_HTML_PREFIX}align-items`,
        label: 'Align',
        value: align,
        options: [
          { value: 'stretch', label: 'Stretch' },
          { value: 'flex-start', label: 'Start' },
          { value: 'center', label: 'Center' },
          { value: 'flex-end', label: 'End' },
          { value: 'baseline', label: 'Baseline' },
        ],
        provenance: describeStyleProvenance(styles['align-items']),
      },
      {
        kind: 'select',
        id: `${PC_HTML_PREFIX}justify-content`,
        label: 'Justify',
        value: justify,
        options: [
          { value: 'flex-start', label: 'Start' },
          { value: 'center', label: 'Center' },
          { value: 'flex-end', label: 'End' },
          { value: 'space-between', label: 'Between' },
          { value: 'space-around', label: 'Around' },
          { value: 'space-evenly', label: 'Evenly' },
        ],
        provenance: describeStyleProvenance(styles['justify-content']),
      },
      {
        kind: 'segmented',
        id: `${PC_HTML_PREFIX}flex-wrap`,
        label: 'Wrap',
        value: wrap === 'wrap' || wrap === 'wrap-reverse' ? 'wrap' : 'nowrap',
        options: [
          { value: 'nowrap', label: 'No Wrap' },
          { value: 'wrap', label: 'Wrap' },
        ],
        provenance: describeStyleProvenance(styles['flex-wrap']),
      },
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}gap`,
        label: 'Gap',
        value: gap.value,
        min: 0,
        max: 256,
        step: 1,
        unit: gap.unit || 'px',
        units: ['px', 'rem'],
        livePreview: true,
        acceptedTokenTypes: ['spacing', 'length'],
        tokenChips: chips.lengths.length > 0 ? chips.lengths : undefined,
        provenance: describeStyleProvenance(styles.gap),
      },
    );
  } else if (normalizedDisplay === 'grid') {
    const gap = parseNumberOrToken(styles.gap, 0, 'px');
    layoutControls.push(
      {
        kind: 'text',
        id: `${PC_HTML_PREFIX}grid-template-columns`,
        label: 'Columns',
        value: rawStyleString(styles['grid-template-columns']),
        placeholder: 'repeat(2, 1fr)',
        provenance: describeStyleProvenance(styles['grid-template-columns']),
      },
      {
        kind: 'text',
        id: `${PC_HTML_PREFIX}grid-template-rows`,
        label: 'Rows',
        value: rawStyleString(styles['grid-template-rows']),
        placeholder: 'auto',
        provenance: describeStyleProvenance(styles['grid-template-rows']),
      },
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}gap`,
        label: 'Gap',
        value: gap.value,
        min: 0,
        max: 256,
        step: 1,
        unit: gap.unit || 'px',
        units: ['px', 'rem'],
        livePreview: true,
        acceptedTokenTypes: ['spacing', 'length'],
        tokenChips: chips.lengths.length > 0 ? chips.lengths : undefined,
        provenance: describeStyleProvenance(styles.gap),
      },
    );
  }

  sections.push({
    id: 'pc.html.layout',
    title: 'Layout',
    scope: 'entity',
    role: 'dials',
    targetId,
    controls: layoutControls,
  });

  // ── 2. Spacing ─────────────────────────────────────────────────────────────
  const pad = parseCssQuad(styles, 'padding');
  const mar = parseCssQuad(styles, 'margin');
  sections.push({
    id: 'pc.html.spacing',
    title: 'Spacing',
    scope: 'entity',
    role: 'dials',
    targetId,
    controls: [
      {
        kind: 'quad',
        id: `${PC_HTML_PREFIX}padding`,
        label: 'Padding',
        value: pad.quad,
        min: 0,
        max: 256,
        step: 1,
        unit: pad.unit,
        livePreview: true,
        acceptedTokenTypes: ['spacing', 'length'],
        tokenChips: chips.lengths.length > 0 ? chips.lengths : undefined,
        provenance: describeStyleProvenance(pad.primaryEv),
      },
      {
        kind: 'quad',
        id: `${PC_HTML_PREFIX}margin`,
        label: 'Margin',
        value: mar.quad,
        min: -256,
        max: 256,
        step: 1,
        unit: mar.unit,
        livePreview: true,
        acceptedTokenTypes: ['spacing', 'length'],
        tokenChips: chips.lengths.length > 0 ? chips.lengths : undefined,
        provenance: describeStyleProvenance(mar.primaryEv),
      },
    ],
  });

  // ── 3. Size ────────────────────────────────────────────────────────────────
  const w = parseNumberOrToken(styles.width, 0, 'px');
  const h = parseNumberOrToken(styles.height, 0, 'px');
  const minW = parseNumberOrToken(styles['min-width'], 0, 'px');
  const minH = parseNumberOrToken(styles['min-height'], 0, 'px');
  const maxW = parseNumberOrToken(styles['max-width'], 0, 'px');
  const maxH = parseNumberOrToken(styles['max-height'], 0, 'px');
  const overflowRaw = rawStyleString(styles.overflow).toLowerCase() || 'visible';

  const sizeControls: InspectorControlSpec[] = [
    {
      kind: 'number',
      id: `${PC_HTML_PREFIX}width`,
      label: 'Width',
      prefix: 'W',
      rowGroup: 'size-wh',
      value: styles.width ? w.value : 'auto',
      min: 0,
      max: 4000,
      step: 1,
      unit: w.unit || undefined,
      units: ['px', '%', 'rem', 'auto'],
      livePreview: true,
      acceptedTokenTypes: ['length', 'spacing'],
      provenance: describeStyleProvenance(styles.width),
    },
    {
      kind: 'number',
      id: `${PC_HTML_PREFIX}height`,
      label: 'Height',
      prefix: 'H',
      rowGroup: 'size-wh',
      value: styles.height ? h.value : 'auto',
      min: 0,
      max: 4000,
      step: 1,
      unit: h.unit || undefined,
      units: ['px', '%', 'rem', 'auto'],
      livePreview: true,
      acceptedTokenTypes: ['length', 'spacing'],
      provenance: describeStyleProvenance(styles.height),
    },
  ];

  if (styles['min-width'] || styles['min-height']) {
    sizeControls.push(
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}min-width`,
        label: 'Min Width',
        prefix: 'Min W',
        rowGroup: 'size-min',
        value: minW.value,
        min: 0,
        max: 4000,
        step: 1,
        unit: minW.unit || 'px',
        units: ['px', '%', 'rem'],
        livePreview: true,
        provenance: describeStyleProvenance(styles['min-width']),
      },
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}min-height`,
        label: 'Min Height',
        prefix: 'Min H',
        rowGroup: 'size-min',
        value: minH.value,
        min: 0,
        max: 4000,
        step: 1,
        unit: minH.unit || 'px',
        units: ['px', '%', 'rem'],
        livePreview: true,
        provenance: describeStyleProvenance(styles['min-height']),
      },
    );
  }

  if (styles['max-width'] || styles['max-height']) {
    sizeControls.push(
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}max-width`,
        label: 'Max Width',
        prefix: 'Max W',
        rowGroup: 'size-max',
        value: maxW.value,
        min: 0,
        max: 4000,
        step: 1,
        unit: maxW.unit || 'px',
        units: ['px', '%', 'rem'],
        livePreview: true,
        provenance: describeStyleProvenance(styles['max-width']),
      },
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}max-height`,
        label: 'Max Height',
        prefix: 'Max H',
        rowGroup: 'size-max',
        value: maxH.value,
        min: 0,
        max: 4000,
        step: 1,
        unit: maxH.unit || 'px',
        units: ['px', '%', 'rem'],
        livePreview: true,
        provenance: describeStyleProvenance(styles['max-height']),
      },
    );
  }

  sizeControls.push({
    kind: 'segmented',
    id: `${PC_HTML_PREFIX}overflow`,
    label: 'Overflow',
    value: ['visible', 'hidden', 'scroll', 'auto'].includes(overflowRaw) ? overflowRaw : 'visible',
    options: [
      { value: 'visible', label: 'Visible' },
      { value: 'hidden', label: 'Hidden' },
      { value: 'scroll', label: 'Scroll' },
      { value: 'auto', label: 'Auto' },
    ],
    provenance: describeStyleProvenance(styles.overflow),
  });

  sections.push({
    id: 'pc.html.size',
    title: 'Size',
    scope: 'entity',
    role: 'dials',
    targetId,
    controls: sizeControls,
  });

  // ── 4. Position (Webflow / Figma canonical) ────────────────────────────────
  const positionRaw = rawStyleString(styles.position).toLowerCase() || 'static';
  const normalizedPosition = ['static', 'relative', 'absolute', 'fixed', 'sticky'].includes(positionRaw)
    ? positionRaw
    : 'static';
  const hasExplicitPosition =
    normalizedPosition !== 'static' ||
    Boolean(styles.top || styles.right || styles.bottom || styles.left || styles['z-index']);
  const posControls: InspectorControlSpec[] = [
    {
      kind: 'select',
      id: `${PC_HTML_PREFIX}position`,
      label: 'Position',
      value: normalizedPosition,
      options: [
        { value: 'static', label: 'Static' },
        { value: 'relative', label: 'Relative' },
        { value: 'absolute', label: 'Absolute' },
        { value: 'fixed', label: 'Fixed' },
        { value: 'sticky', label: 'Sticky' },
      ],
      provenance: describeStyleProvenance(styles.position),
    },
  ];
  if (normalizedPosition !== 'static') {
    const posTop = parseNumberOrToken(styles.top, 0, 'px');
    const posRight = parseNumberOrToken(styles.right, 0, 'px');
    const posBottom = parseNumberOrToken(styles.bottom, 0, 'px');
    const posLeft = parseNumberOrToken(styles.left, 0, 'px');
    const zIndex = parseMeasurement(styles['z-index'], '');
    posControls.push(
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}top`,
        label: 'Top',
        prefix: 'T',
        rowGroup: 'pos-tr',
        value: styles.top ? posTop.value : 'auto',
        min: -2000,
        max: 2000,
        step: 1,
        unit: posTop.unit || undefined,
        units: ['px', '%', 'auto'],
        livePreview: true,
        provenance: describeStyleProvenance(styles.top),
      },
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}right`,
        label: 'Right',
        prefix: 'R',
        rowGroup: 'pos-tr',
        value: styles.right ? posRight.value : 'auto',
        min: -2000,
        max: 2000,
        step: 1,
        unit: posRight.unit || undefined,
        units: ['px', '%', 'auto'],
        livePreview: true,
        provenance: describeStyleProvenance(styles.right),
      },
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}bottom`,
        label: 'Bottom',
        prefix: 'B',
        rowGroup: 'pos-bl',
        value: styles.bottom ? posBottom.value : 'auto',
        min: -2000,
        max: 2000,
        step: 1,
        unit: posBottom.unit || undefined,
        units: ['px', '%', 'auto'],
        livePreview: true,
        provenance: describeStyleProvenance(styles.bottom),
      },
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}left`,
        label: 'Left',
        prefix: 'L',
        rowGroup: 'pos-bl',
        value: styles.left ? posLeft.value : 'auto',
        min: -2000,
        max: 2000,
        step: 1,
        unit: posLeft.unit || undefined,
        units: ['px', '%', 'auto'],
        livePreview: true,
        provenance: describeStyleProvenance(styles.left),
      },
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}z-index`,
        label: 'Z-Index',
        prefix: 'Z',
        value: zIndex?.value ?? 0,
        min: -999,
        max: 9999,
        step: 1,
        livePreview: true,
        provenance: describeStyleProvenance(styles['z-index']),
      },
    );
  }
  sections.push({
    id: 'pc.html.position',
    title: 'Position',
    scope: 'entity',
    role: 'dials',
    targetId,
    defaultCollapsed: !hasExplicitPosition,
    controls: posControls,
  });

  // ── 5. Typography (Figma / Webflow canonical) ──────────────────────────────
  const fontFamilyRaw = rawStyleString(styles['font-family']);
  const fontSize = parseMeasurement(styles['font-size'], 'px');
  const lineHeight = parseMeasurement(styles['line-height'], '');
  const letterSpacing = parseMeasurement(styles['letter-spacing'], 'px');
  const fontWeightRaw = rawStyleString(styles['font-weight']) || '400';
  const fontStyleRaw = rawStyleString(styles['font-style']).toLowerCase() || 'normal';
  const textAlignRaw = rawStyleString(styles['text-align']).toLowerCase() || 'left';
  const textTransformRaw = rawStyleString(styles['text-transform']).toLowerCase() || 'none';
  const textDecorationRaw = rawStyleString(styles['text-decoration']).toLowerCase() || 'none';
  const textColorRaw = rawStyleString(styles.color);

  sections.push({
    id: 'pc.html.typography',
    title: 'Typography',
    scope: 'entity',
    role: 'dials',
    targetId,
    defaultCollapsed: false,
    controls: [
      {
        kind: 'text',
        id: `${PC_HTML_PREFIX}font-family`,
        label: 'Font',
        value: fontFamilyRaw,
        placeholder: 'Inter, system-ui, sans-serif',
        acceptedTokenTypes: ['fontFamily', 'typography'],
        provenance: describeStyleProvenance(styles['font-family']),
      },
      {
        kind: 'select',
        id: `${PC_HTML_PREFIX}font-weight`,
        label: 'Weight',
        value: fontWeightRaw,
        options: [
          { value: '100', label: '100 · Thin' },
          { value: '200', label: '200 · ExtraLight' },
          { value: '300', label: '300 · Light' },
          { value: '400', label: '400 · Regular' },
          { value: '500', label: '500 · Medium' },
          { value: '600', label: '600 · SemiBold' },
          { value: '700', label: '700 · Bold' },
          { value: '800', label: '800 · ExtraBold' },
          { value: '900', label: '900 · Black' },
        ],
        provenance: describeStyleProvenance(styles['font-weight']),
      },
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}font-size`,
        label: 'Size',
        prefix: 'Size',
        rowGroup: 'type-size',
        value: fontSize?.value ?? 14,
        min: 6,
        max: 192,
        step: 1,
        unit: fontSize?.unit ?? 'px',
        units: ['px', 'rem'],
        livePreview: true,
        acceptedTokenTypes: ['typography', 'length'],
        provenance: describeStyleProvenance(styles['font-size']),
      },
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}line-height`,
        label: 'Line Height',
        prefix: 'LH',
        rowGroup: 'type-size',
        value: lineHeight?.value ?? 1.4,
        min: 0.5,
        max: 4,
        step: 0.05,
        unit: lineHeight?.unit || undefined,
        livePreview: true,
        acceptedTokenTypes: ['number'],
        provenance: describeStyleProvenance(styles['line-height']),
      },
      {
        kind: 'color',
        id: `${PC_HTML_PREFIX}color`,
        label: 'Color',
        value:
          typeof styles.color?.value === 'string' && styles.color.value.trim()
            ? styles.color.value.trim()
            : textColorRaw || '#ffffff',
        tokenSwatches: chips.colors.length > 0 ? chips.colors : undefined,
        livePreview: true,
        provenance: describeStyleProvenance(styles.color),
      },
      {
        kind: 'segmented',
        id: `${PC_HTML_PREFIX}text-align`,
        label: 'Align',
        value: ['left', 'center', 'right', 'justify'].includes(textAlignRaw)
          ? textAlignRaw
          : 'left',
        options: [
          { value: 'left', label: 'Left' },
          { value: 'center', label: 'Center' },
          { value: 'right', label: 'Right' },
          { value: 'justify', label: 'Justify' },
        ],
        provenance: describeStyleProvenance(styles['text-align']),
      },
      {
        kind: 'number',
        id: `${PC_HTML_PREFIX}letter-spacing`,
        label: 'Letter Spacing',
        value: letterSpacing?.value ?? 0,
        min: -4,
        max: 24,
        step: 0.1,
        unit: letterSpacing?.unit ?? 'px',
        units: ['px', 'em'],
        livePreview: true,
        provenance: describeStyleProvenance(styles['letter-spacing']),
      },
      {
        kind: 'segmented',
        id: `${PC_HTML_PREFIX}font-style`,
        label: 'Style',
        value: fontStyleRaw === 'italic' ? 'italic' : 'normal',
        options: [
          { value: 'normal', label: 'Normal' },
          { value: 'italic', label: 'Italic' },
        ],
        provenance: describeStyleProvenance(styles['font-style']),
      },
      {
        kind: 'segmented',
        id: `${PC_HTML_PREFIX}text-transform`,
        label: 'Case',
        value: ['none', 'uppercase', 'lowercase', 'capitalize'].includes(textTransformRaw)
          ? textTransformRaw
          : 'none',
        options: [
          { value: 'none', label: '—' },
          { value: 'uppercase', label: 'AA' },
          { value: 'lowercase', label: 'aa' },
          { value: 'capitalize', label: 'Aa' },
        ],
        provenance: describeStyleProvenance(styles['text-transform']),
      },
      {
        kind: 'segmented',
        id: `${PC_HTML_PREFIX}text-decoration`,
        label: 'Decoration',
        value: textDecorationRaw.includes('underline')
          ? 'underline'
          : textDecorationRaw.includes('line-through')
            ? 'line-through'
            : 'none',
        options: [
          { value: 'none', label: 'None' },
          { value: 'underline', label: 'Underline' },
          { value: 'line-through', label: 'Strike' },
        ],
        provenance: describeStyleProvenance(styles['text-decoration']),
      },
    ],
  });

  // ── 6. Fill & Corners ──────────────────────────────────────────────────────
  const bgEv = styles.background ?? styles['background-color'];
  const bgRaw = rawStyleString(bgEv);
  const bgResolved =
    bgEv && typeof bgEv.value === 'string' && bgEv.value.trim()
      ? bgEv.value.trim()
      : bgRaw.trim();
  const bgDisplayValue = bgResolved || '#1e1f24';
  const opacityEv = styles.opacity;
  const opacityParsed = parseMeasurement(opacityEv, '');
  const radiusParsed = parseNumberOrToken(styles['border-radius'], 0, 'px');
  const radiusChips = chips.radii.length > 0 ? chips.radii : chips.lengths;

  const fillControls: InspectorControlSpec[] = [
    {
      kind: 'color',
      id: `${PC_HTML_PREFIX}background`,
      label: 'Background',
      value: bgDisplayValue,
      allowGradient: true,
      livePreview: true,
      tokenSwatches: chips.colors.length > 0 ? chips.colors : undefined,
      provenance: describeStyleProvenance(bgEv),
    },
    {
      kind: 'slider',
      id: `${PC_HTML_PREFIX}opacity`,
      label: 'Opacity',
      value: opacityParsed ? Math.max(0, Math.min(1, opacityParsed.value)) : 1,
      defaultValue: 1,
      min: 0,
      max: 1,
      step: 0.01,
      sweetRange: [0.1, 1],
      livePreview: true,
      provenance: describeStyleProvenance(opacityEv),
    },
    {
      kind: 'number',
      id: `${PC_HTML_PREFIX}border-radius`,
      label: 'Radius',
      value: radiusParsed.value,
      min: 0,
      max: 256,
      step: 1,
      unit: radiusParsed.unit || 'px',
      units: ['px', '%', 'rem'],
      livePreview: true,
      acceptedTokenTypes: ['radius', 'length'],
      tokenChips: radiusChips.length > 0 ? radiusChips : undefined,
      provenance: describeStyleProvenance(styles['border-radius']),
    },
  ];

  sections.push({
    id: 'pc.html.fill',
    title: 'Fill',
    scope: 'entity',
    role: 'dials',
    targetId,
    controls: fillControls,
  });

  // ── 6. Border (Framer Progressive Optional Section) ────────────────────────
  const border = parseCssBorder(styles);
  const borderColorVal = border.color.trim() || '#3a3d46';
  sections.push({
    id: 'pc.html.border',
    title: 'Border',
    scope: 'entity',
    role: 'dials',
    targetId,
    optional: {
      active: border.active,
      controlId: `${PC_HTML_SECTION_PREFIX}border`,
      addLabel: 'Border',
    },
    controls: border.active
      ? [
          {
            kind: 'number',
            id: `${PC_HTML_PREFIX}border.width`,
            label: 'Width',
            value: border.width,
            min: 0,
            max: 32,
            step: 1,
            unit: 'px',
            livePreview: false,
            provenance: describeStyleProvenance(styles['border-width'] ?? border.primaryEv),
          },
          {
            kind: 'segmented',
            id: `${PC_HTML_PREFIX}border.style`,
            label: 'Style',
            value: ['solid', 'dashed', 'dotted'].includes(border.style) ? border.style : 'solid',
            options: [
              { value: 'solid', label: 'Solid' },
              { value: 'dashed', label: 'Dashed' },
              { value: 'dotted', label: 'Dotted' },
            ],
            provenance: describeStyleProvenance(styles['border-style'] ?? border.primaryEv),
          },
          {
            kind: 'color',
            id: `${PC_HTML_PREFIX}border.color`,
            label: 'Color',
            value: borderColorVal,
            livePreview: true,
            tokenSwatches: chips.colors.length > 0 ? chips.colors : undefined,
            provenance: describeStyleProvenance(styles['border-color'] ?? border.primaryEv),
          },
        ]
      : [],
  });

  // ── 8. Effects (Framer Progressive Optional Section) ───────────────────────
  const shadowEv = styles['box-shadow'];
  const backdropEv = styles['backdrop-filter'];
  const transformEv = styles.transform;
  const filterEv = styles.filter;
  const cursorEv = styles.cursor;
  const cursorRaw = rawStyleString(cursorEv).toLowerCase() || 'auto';
  const effectsActive = Boolean(shadowEv || backdropEv || transformEv || filterEv || cursorEv);
  const transformRaw = rawStyleString(transformEv);
  const rotMatch = ROTATE_RE.exec(transformRaw);
  const canEditRotate = !transformRaw || Boolean(rotMatch);

  const effectControls: InspectorControlSpec[] = [];
  if (effectsActive) {
    effectControls.push(
      {
        kind: 'text',
        id: `${PC_HTML_PREFIX}box-shadow`,
        label: 'Shadow',
        value: rawStyleString(shadowEv),
        placeholder: '0 8px 24px rgba(0,0,0,0.24)',
        acceptedTokenTypes: ['shadow', 'color'],
        provenance: describeStyleProvenance(shadowEv),
      },
      {
        kind: 'text',
        id: `${PC_HTML_PREFIX}backdrop-filter`,
        label: 'Backdrop',
        value: rawStyleString(backdropEv),
        placeholder: 'blur(12px)',
        provenance: describeStyleProvenance(backdropEv),
      },
    );
    if (canEditRotate) {
      effectControls.push({
        kind: 'angle',
        id: `${PC_HTML_PREFIX}transform.rotate`,
        label: 'Rotate',
        value: rotMatch ? Number(rotMatch[1]) : 0,
        step: 1,
        livePreview: true,
        provenance: describeStyleProvenance(transformEv),
      });
    } else {
      effectControls.push({
        kind: 'text',
        id: `${PC_HTML_PREFIX}transform`,
        label: 'Transform',
        value: transformRaw,
        provenance: describeStyleProvenance(transformEv),
      });
    }
    effectControls.push({
      kind: 'select',
      id: `${PC_HTML_PREFIX}cursor`,
      label: 'Cursor',
      value: ['auto', 'default', 'pointer', 'grab', 'text', 'move', 'not-allowed'].includes(cursorRaw)
        ? cursorRaw
        : 'auto',
      options: [
        { value: 'auto', label: 'Auto' },
        { value: 'default', label: 'Default' },
        { value: 'pointer', label: 'Pointer' },
        { value: 'grab', label: 'Grab' },
        { value: 'text', label: 'Text' },
        { value: 'move', label: 'Move' },
        { value: 'not-allowed', label: 'Not Allowed' },
      ],
      provenance: describeStyleProvenance(cursorEv),
    });
  }

  sections.push({
    id: 'pc.html.effects',
    title: 'Effects',
    scope: 'entity',
    role: 'dials',
    targetId,
    optional: {
      active: effectsActive,
      controlId: `${PC_HTML_SECTION_PREFIX}effects`,
      addLabel: 'Effects',
    },
    controls: effectControls,
  });

  return sections.map((sec) => ({ ...sec, replacesRawStyles: true }));
}

// ── Mutation Translators ─────────────────────────────────────────────────────

const CSS_KEYWORD_PROPS = new Set([
  'display',
  'flex-direction',
  'align-items',
  'justify-content',
  'flex-wrap',
  'overflow',
  'position',
  'font-style',
  'text-align',
  'text-transform',
  'text-decoration',
  'border-style',
  'cursor',
]);

const CSS_PX_PROPS = new Set([
  'gap',
  'width',
  'height',
  'min-width',
  'min-height',
  'max-width',
  'max-height',
  'top',
  'right',
  'bottom',
  'left',
  'font-size',
  'letter-spacing',
  'border-radius',
]);

const CSS_UNITLESS_PROPS = new Set(['opacity', 'line-height', 'font-weight', 'z-index']);

function cssSideToPcExpr(side: number | string, defaultUnit: string): PcExpr {
  if (typeof side === 'number' && Number.isFinite(side)) {
    return side === 0
      ? { kind: 'number', value: 0 }
      : { kind: 'measurement', value: { value: side, unit: defaultUnit } };
  }
  const s = String(side).trim();
  const vm = VAR_RE.exec(s);
  if (vm) return { kind: 'var', value: { segments: vm[1]!.split('.') } };
  const mm = MEASUREMENT_RE.exec(s);
  if (mm) {
    const n = Number(mm[1]);
    if (mm[2]) return { kind: 'measurement', value: { value: n, unit: mm[2].toLowerCase() } };
    return n === 0
      ? { kind: 'number', value: 0 }
      : { kind: 'measurement', value: { value: n, unit: defaultUnit } };
  }
  return { kind: 'raw', value: s };
}

function quadToCssPcExpr(quad: InspectorQuadValue, defaultUnit = 'px'): PcExpr {
  const same = (a: number | string, b: number | string) => String(a) === String(b);
  const t = cssSideToPcExpr(quad.top, defaultUnit);
  const r = cssSideToPcExpr(quad.right, defaultUnit);
  const b = cssSideToPcExpr(quad.bottom, defaultUnit);
  const l = cssSideToPcExpr(quad.left, defaultUnit);

  if (same(quad.top, quad.right) && same(quad.top, quad.bottom) && same(quad.top, quad.left)) {
    return t;
  }
  if (same(quad.top, quad.bottom) && same(quad.right, quad.left)) {
    return { kind: 'spaced', value: [t, r] };
  }
  return { kind: 'spaced', value: [t, r, b, l] };
}

function cssColorToPcExpr(value: string): PcExpr {
  const s = value.trim();
  const vm = VAR_RE.exec(s);
  if (vm) return { kind: 'var', value: { segments: vm[1]!.split('.') } };
  if (HEX_RE.test(s)) return { kind: 'hexColor', value: s.toLowerCase() };
  return { kind: 'raw', value: s };
}

function styleDeclOp(
  elementId: string,
  property: string,
  value: PcExpr,
  variantCombo?: string[],
  rawStyles?: Record<string, PcEvaluatedValue>,
): PcMutationOp {
  const resolvedProp = rawStyles ? resolveWritePropName(rawStyles, property) : property;
  return {
    op: 'setElementStyleDecl',
    elementId,
    ...(variantCombo && variantCombo.length > 0 ? { variantCombo } : {}),
    property: resolvedProp,
    value,
  };
}

function removeStyleDeclOp(
  elementId: string,
  property: string,
  variantCombo?: string[],
  rawStyles?: Record<string, PcEvaluatedValue>,
): PcMutationOp {
  const resolvedProp = rawStyles ? resolveWritePropName(rawStyles, property) : property;
  return {
    op: 'removeElementStyleDecl',
    elementId,
    ...(variantCombo && variantCombo.length > 0 ? { variantCombo } : {}),
    property: resolvedProp,
  };
}

export function isHtmlStyleControlId(controlId: string): boolean {
  return controlId.startsWith(PC_HTML_PREFIX);
}

/** Translate any `pc.html.*` control edit into variant-scoped `PcMutationOp[]`. */
export function buildHtmlStyleMutation(
  controlId: string,
  value: InspectorControlValue,
  context: {
    elementId?: string | null;
    node?: PcInspectedNode | null;
    variantCombo?: string[];
  },
): PcMutationOp[] {
  const elementId = context.elementId ?? context.node?.sourceId;
  if (!elementId || !controlId.startsWith(PC_HTML_PREFIX)) return [];
  const variantCombo = context.variantCombo;
  const rawStyles = context.node?.styles ?? {};
  const styles = normalizeStyleLookup(rawStyles);
  const setDecl = (prop: string, expr: PcExpr) =>
    styleDeclOp(elementId, prop, expr, variantCombo, rawStyles);
  const rmDecl = (prop: string) => removeStyleDeclOp(elementId, prop, variantCombo, rawStyles);

  // Progressive optional section add/remove
  if (controlId === `${PC_HTML_SECTION_PREFIX}border`) {
    if (value) {
      return [
        setDecl('border', { kind: 'raw', value: '1px solid rgba(255, 255, 255, 0.14)' }),
      ];
    }
    const ops: PcMutationOp[] = [];
    for (const prop of ['border', 'border-width', 'border-style', 'border-color']) {
      if (styles[prop] || prop === 'border') {
        ops.push(rmDecl(prop));
      }
    }
    return ops;
  }

  if (controlId === `${PC_HTML_SECTION_PREFIX}effects`) {
    if (value) {
      return [
        setDecl('box-shadow', { kind: 'raw', value: '0 8px 24px rgba(0, 0, 0, 0.24)' }),
      ];
    }
    const ops: PcMutationOp[] = [];
    for (const prop of ['box-shadow', 'backdrop-filter', 'filter', 'transform']) {
      if (styles[prop]) {
        ops.push(rmDecl(prop));
      }
    }
    return ops;
  }

  const field = controlId.slice(PC_HTML_PREFIX.length);

  // Border composite fields (`border.width`, `border.style`, `border.color`)
  if (field === 'border.width' || field === 'border.style' || field === 'border.color') {
    const cur = parseCssBorder(styles);
    const nextWidth =
      field === 'border.width' && typeof value === 'number' && Number.isFinite(value)
        ? value
        : cur.width;
    const nextStyle = field === 'border.style' ? String(value) : cur.style;
    const nextColor = field === 'border.color' ? String(value).trim() : cur.color;

    // If the node already uses longhand declarations without `border`, update that longhand directly
    if (!styles.border) {
      if (field === 'border.width') {
        return [
          setDecl('border-width', { kind: 'measurement', value: { value: nextWidth, unit: 'px' } }),
        ];
      }
      if (field === 'border.style') {
        return [setDecl('border-style', { kind: 'keyword', value: nextStyle })];
      }
      return [setDecl('border-color', cssColorToPcExpr(nextColor))];
    }

    const parts: PcExpr[] = [
      { kind: 'measurement', value: { value: nextWidth, unit: 'px' } },
      { kind: 'keyword', value: nextStyle },
      cssColorToPcExpr(nextColor),
    ];
    return [setDecl('border', { kind: 'spaced', value: parts })];
  }

  // Rotate dial -> `transform: rotate(Xdeg)`
  if (field === 'transform.rotate' && typeof value === 'number' && Number.isFinite(value)) {
    if (value === 0) {
      return [rmDecl('transform')];
    }
    return [setDecl('transform', { kind: 'raw', value: `rotate(${value}deg)` })];
  }

  // Padding / Margin quads (clear redundant side longhands when editing shorthand)
  if ((field === 'padding' || field === 'margin') && typeof value === 'object' && value !== null && !Array.isArray(value)) {
    const quad = value as InspectorQuadValue;
    const currentUnit = parseCssQuad(styles, field).unit;
    const ops: PcMutationOp[] = [setDecl(field, quadToCssPcExpr(quad, currentUnit))];
    for (const side of ['top', 'right', 'bottom', 'left']) {
      const longhand = `${field}-${side}`;
      if (styles[longhand]) {
        ops.push(rmDecl(longhand));
      }
    }
    return ops;
  }

  // Color & gradient fields (`color`, `background`)
  if (field === 'color' || field === 'background') {
    const str = String(value).trim();
    const isGrad = /^(linear|radial|conic)-gradient\(/i.test(str);
    if (field === 'background' && isGrad) {
      const ops: PcMutationOp[] = [setDecl('background', cssColorToPcExpr(str))];
      if (styles['background-color']) ops.push(rmDecl('background-color'));
      return ops;
    }
    const prop = field === 'background' && !styles.background && styles['background-color']
      ? 'background-color'
      : field;
    if (!str) return [rmDecl(prop)];
    return [setDecl(prop, cssColorToPcExpr(str))];
  }

  // CSS keyword properties (`display`, `flex-direction`, `align-items`, `overflow`, `text-align`)
  if (CSS_KEYWORD_PROPS.has(field)) {
    const s = String(value).trim();
    return [setDecl(field, { kind: 'keyword', value: s })];
  }

  // Unitless numeric properties (`opacity`, `line-height`, `font-weight`)
  if (CSS_UNITLESS_PROPS.has(field)) {
    const n = Number(value);
    if (Number.isFinite(n)) {
      return [setDecl(field, { kind: 'number', value: n })];
    }
    return [setDecl(field, { kind: 'raw', value: String(value) })];
  }

  // Length properties (`width`, `height`, `gap`, `font-size`, `border-radius`, etc.)
  if (CSS_PX_PROPS.has(field)) {
    if (typeof value === 'string') {
      const s = value.trim();
      if (!s) return [rmDecl(field)];
      const vm = VAR_RE.exec(s);
      if (vm) {
        return [setDecl(field, { kind: 'var', value: { segments: vm[1]!.split('.') } })];
      }
      const mm = MEASUREMENT_RE.exec(s);
      if (mm) {
        const n = Number(mm[1]);
        const unit = mm[2] ? mm[2].toLowerCase() : 'px';
        return [setDecl(field, { kind: 'measurement', value: { value: n, unit } })];
      }
      return [setDecl(field, { kind: 'raw', value: s })];
    }
    if (typeof value === 'number' && Number.isFinite(value)) {
      const existingUnit = parseMeasurement(styles[field], 'px')?.unit ?? 'px';
      return [setDecl(field, { kind: 'measurement', value: { value, unit: existingUnit } })];
    }
  }

  // Free-form CSS string fields (`box-shadow`, `backdrop-filter`, `grid-template-columns`, etc.)
  const raw = String(value ?? '').trim();
  if (!raw) {
    return [rmDecl(field)];
  }
  return [setDecl(field, { kind: 'raw', value: raw })];
}

/** Translate a provenance reset click on a `pc.html.*` control into `removeElementStyleDecl` ops. */
export function buildHtmlStyleResetMutation(
  controlId: string,
  context: {
    elementId?: string | null;
    node?: PcInspectedNode | null;
    variantCombo?: string[];
  },
): PcMutationOp[] {
  const elementId = context.elementId ?? context.node?.sourceId;
  if (!elementId || !controlId.startsWith(PC_HTML_PREFIX)) return [];
  const field = controlId.slice(PC_HTML_PREFIX.length);
  const rawStyles = context.node?.styles ?? {};
  const styles = normalizeStyleLookup(rawStyles);
  const variantCombo = context.variantCombo;
  const rmDecl = (prop: string) => removeStyleDeclOp(elementId, prop, variantCombo, rawStyles);

  if (field === 'padding' || field === 'margin') {
    const ops: PcMutationOp[] = [];
    for (const p of [field, `${field}-top`, `${field}-right`, `${field}-bottom`, `${field}-left`]) {
      if (styles[p] || p === field) {
        ops.push(rmDecl(p));
      }
    }
    return ops;
  }

  if (field === 'border.width' || field === 'border.style' || field === 'border.color') {
    const longhand = field.replace('.', '-');
    if (styles[longhand]) {
      return [rmDecl(longhand)];
    }
    return [rmDecl('border')];
  }

  if (field === 'transform.rotate') {
    return [rmDecl('transform')];
  }

  if (field === 'background' && !styles.background && styles['background-color']) {
    return [rmDecl('background-color')];
  }

  return [rmDecl(field)];
}

function formatPcExprForLiveCss(expr: PcExpr): string {
  switch (expr.kind) {
    case 'hexColor':
    case 'raw':
    case 'str':
      return expr.value;
    case 'number':
      return String(expr.value);
    case 'bool':
      return expr.value ? 'true' : 'false';
    case 'measurement':
      return `${expr.value.value}${expr.value.unit}`;
    case 'var':
      return `var(--${expr.value.segments.join('-')})`;
    case 'spaced':
      return expr.value.map(formatPcExprForLiveCss).join(' ');
    default:
      return '';
  }
}

/**
 * Translate a `pc.html.*` control edit into immediate inline CSS declarations for 0ms live
 * DOM preview while `.pc` AST persistence commits asynchronously.
 */
export function buildHtmlLiveCssPreview(
  controlId: string,
  value: InspectorControlValue,
): Array<{ property: string; value: string | null }> {
  const ops = buildHtmlStyleMutation(controlId, value, { elementId: '__preview__' });
  const out: Array<{ property: string; value: string | null }> = [];
  for (const op of ops) {
    if (op.op === 'setElementStyleDecl') {
      const cssVal = formatPcExprForLiveCss(op.value).trim();
      if (cssVal) out.push({ property: op.property, value: cssVal });
    } else if (op.op === 'removeElementStyleDecl') {
      out.push({ property: op.property, value: null });
    }
  }
  return out;
}

/** Registered HTML/CSS Paperclip structured style schema mounted on `htmlEnginePlugin.pcStyleSchema`. */
export const htmlPcStyleSchema: EnginePcStyleSchema = {
  ownsControl: isHtmlStyleControlId,
  buildSections: ({ node, iface }) => {
    const inspected = node as PcInspectedNode | PcEvaluatedNode;
    if (!('virtId' in inspected)) return [];
    return buildHtmlStyleSections(inspected, iface);
  },
  buildMutations: (controlId, value, ctx) =>
    buildHtmlStyleMutation(controlId, value, {
      elementId: ctx.elementId,
      node: ctx.node && 'virtId' in ctx.node ? ctx.node : null,
      variantCombo: ctx.variantCombo,
    }),
  buildResetMutations: (controlId, ctx) =>
    buildHtmlStyleResetMutation(controlId, {
      elementId: ctx.elementId,
      node: ctx.node && 'virtId' in ctx.node ? ctx.node : null,
      variantCombo: ctx.variantCombo,
    }),
};
