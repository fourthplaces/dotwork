// Pure, target-agnostic value-type inference & compatible design-token matching.
//
// Inspired by Paperclip's `DeclarationValue` type inference: any inspector control across
// any engine (HTML, Brushwork, WGSL Skins, SwiftUI, Compose, Paperclip props) declares its
// accepted `TokenValueType[]` and receives only type-compatible project tokens for live
// autocomplete — keeping the Design panel completely free of inline token chip walls.

import type { PcInferredToken } from './paperclip.ts';
import type { InspectorTokenSwatch, TokenValueType } from './protocol.ts';

const HEX_COLOR_RE = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;
const CSS_COLOR_FN_RE = /^(rgba?|hsla?|oklch|oklab|lab|lch|color|linear-gradient|radial-gradient|conic-gradient)\(/i;
const LENGTH_RE = /^-?\d+(?:\.\d+)?(px|rem|em|%|vw|vh|vmin|vmax|ch|ex|pt|cm|mm|in)$/i;
const ANGLE_RE = /^-?\d+(?:\.\d+)?(deg|rad|grad|turn)$/i;
const DURATION_RE = /^-?\d+(?:\.\d+)?(ms|s)$/i;
const NUMBER_RE = /^-?\d+(?:\.\d+)?$/;
const SHADOW_RE = /(?:^|\s)-?\d+(?:\.\d+)?(?:px|rem|em)\s+-?\d+(?:\.\d+)?(?:px|rem|em)\s+/i;

function basenameOf(path?: string): string | undefined {
  if (!path) return undefined;
  const clean = path.replace(/\\/g, '/');
  const idx = clean.lastIndexOf('/');
  return idx >= 0 ? clean.slice(idx + 1) : clean;
}

/**
 * Infer all compatible `TokenValueType` tags for a Paperclip token using:
 * 1. Compiler-derived `PcInferredToken.category` & `inferredType` (highest precision)
 * 2. Value-shape + semantic name heuristics (CSS/design-token fallback)
 */
export function inferTokenValueTypes(tok: PcInferredToken): TokenValueType[] {
  const types = new Set<TokenValueType>();
  const raw = tok.value ?? tok.resolvedValue;
  const strVal = typeof raw === 'string' ? raw.trim() : typeof raw === 'number' ? String(raw) : '';
  const lowerName = tok.name.toLowerCase();

  // 1. Compiler semantic category
  switch (tok.category) {
    case 'color':
      types.add('color');
      break;
    case 'spacing':
      types.add('spacing');
      types.add('length');
      break;
    case 'radius':
      types.add('radius');
      types.add('length');
      break;
    case 'length':
      types.add('length');
      if (lowerName.includes('space') || lowerName.includes('gap') || lowerName.includes('pad')) {
        types.add('spacing');
      }
      if (lowerName.includes('radius') || lowerName.includes('round')) {
        types.add('radius');
      }
      if (lowerName.includes('text') || lowerName.includes('font') || lowerName.includes('size')) {
        types.add('typography');
      }
      break;
    case 'typography':
      types.add('typography');
      if (LENGTH_RE.test(strVal)) {
        types.add('length');
      } else if (strVal && !NUMBER_RE.test(strVal)) {
        types.add('fontFamily');
      }
      break;
    case 'angle':
      types.add('angle');
      break;
    case 'duration':
      types.add('duration');
      break;
    case 'number':
      types.add('number');
      break;
    default:
      break;
  }

  // 2. Compiler inferredType
  const inferred = tok.inferredType;
  if (inferred?.kind === 'color' || tok.typeName === 'color') {
    types.add('color');
  } else if (inferred?.kind === 'angle' || tok.typeName === 'angle') {
    types.add('angle');
  } else if (inferred?.kind === 'length' || tok.typeName === 'length') {
    types.add('length');
  } else if (inferred?.kind === 'number') {
    if (inferred.unit && /^(ms|s)$/i.test(inferred.unit)) {
      types.add('duration');
    } else if (inferred.unit && /^(deg|rad|turn)$/i.test(inferred.unit)) {
      types.add('angle');
    } else if (inferred.unit) {
      types.add('length');
    } else {
      types.add('number');
    }
  }

  // 3. Value-shape & semantic-name inference fallback (handles untyped tokens cleanly)
  if (strVal) {
    if (HEX_COLOR_RE.test(strVal) || CSS_COLOR_FN_RE.test(strVal)) {
      types.add('color');
    } else if (SHADOW_RE.test(strVal) || lowerName.includes('shadow')) {
      types.add('shadow');
    } else if (ANGLE_RE.test(strVal)) {
      types.add('angle');
    } else if (DURATION_RE.test(strVal)) {
      types.add('duration');
    } else if (LENGTH_RE.test(strVal)) {
      types.add('length');
      if (lowerName.includes('radius') || lowerName.includes('round')) {
        types.add('radius');
      } else if (
        lowerName.includes('text') ||
        lowerName.includes('font') ||
        lowerName.includes('leading') ||
        lowerName.includes('tracking')
      ) {
        types.add('typography');
      } else if (
        lowerName.includes('space') ||
        lowerName.includes('gap') ||
        lowerName.includes('pad') ||
        lowerName.includes('margin')
      ) {
        types.add('spacing');
      }
    } else if (NUMBER_RE.test(strVal)) {
      types.add('number');
    } else if (
      lowerName.includes('font') ||
      strVal.includes('sans-serif') ||
      strVal.includes('serif') ||
      strVal.includes('monospace')
    ) {
      types.add('fontFamily');
      types.add('typography');
    } else if (types.size === 0) {
      types.add('string');
      types.add('keyword');
    }
  }

  return Array.from(types);
}

/**
 * Filter all visible project tokens to those compatible with `acceptedTypes`, ordered so
 * primary semantic matches (e.g. `'spacing'` before generic `'length'`) appear first.
 */
export function matchCompatibleTokens(
  tokens: readonly PcInferredToken[] | undefined,
  acceptedTypes: readonly TokenValueType[],
): InspectorTokenSwatch[] {
  if (!tokens?.length || acceptedTypes.length === 0) return [];
  const primary = acceptedTypes[0]!;
  const acceptedSet = new Set<TokenValueType>(acceptedTypes);

  const scored: Array<{ swatch: InspectorTokenSwatch; priority: number }> = [];
  const seen = new Set<string>();

  for (const tok of tokens) {
    const raw = tok.value ?? tok.resolvedValue;
    const strVal = typeof raw === 'string' ? raw.trim() : typeof raw === 'number' ? String(raw) : '';
    if (!strVal) continue;

    const inferred = inferTokenValueTypes(tok);
    const matching = inferred.filter((t) => acceptedSet.has(t));
    if (matching.length === 0) continue;

    const refPath = tok.refPath ?? tok.name;
    const ref = `var(${refPath})`;
    if (seen.has(ref)) continue;
    seen.add(ref);

    // Primary exact category match ranks above broader fallback (e.g., radius tokens before spacing tokens in Radius)
    const isPrimary = matching.includes(primary);
    const primaryType = isPrimary ? primary : matching[0]!;
    scored.push({
      priority: isPrimary ? 0 : 1,
      swatch: {
        name: refPath,
        value: strVal,
        ref,
        valueType: primaryType,
        sourceFile: basenameOf(tok.file),
      },
    });
  }

  scored.sort((a, b) => a.priority - b.priority);
  return scored.map((s) => s.swatch);
}

/**
 * Filter & rank token autocomplete suggestions as the user types in any text/number input.
 * Matches token name, `var(...)` path, resolved value (e.g. `8px`, `12px`), and source file.
 */
export function filterTokenSuggestions(
  options: readonly InspectorTokenSwatch[],
  rawQuery: string,
): InspectorTokenSwatch[] {
  if (options.length === 0) return [];
  const cleaned = rawQuery
    .trim()
    .toLowerCase()
    .replace(/^var\(\s*/, '')
    .replace(/\s*\)$/, '')
    .trim();

  if (!cleaned) return [...options];

  // If the user is typing a pure number/length like "8" or "8px", still match tokens whose value starts with it!
  const ranked: Array<{ item: InspectorTokenSwatch; rank: number }> = [];
  for (const item of options) {
    const name = item.name.toLowerCase();
    const shortName = name.includes('.') ? name.slice(name.lastIndexOf('.') + 1) : name;
    const val = item.value.toLowerCase();
    const ref = item.ref.toLowerCase();
    const src = (item.sourceFile ?? '').toLowerCase();

    if (shortName === cleaned || name === cleaned || val === cleaned) {
      ranked.push({ item, rank: 0 });
    } else if (shortName.startsWith(cleaned) || name.startsWith(cleaned) || val.startsWith(cleaned)) {
      ranked.push({ item, rank: 1 });
    } else if (
      name.includes(cleaned) ||
      val.includes(cleaned) ||
      ref.includes(cleaned) ||
      src.includes(cleaned)
    ) {
      ranked.push({ item, rank: 2 });
    }
  }

  ranked.sort((a, b) => a.rank - b.rank);
  return ranked.map((r) => r.item);
}
