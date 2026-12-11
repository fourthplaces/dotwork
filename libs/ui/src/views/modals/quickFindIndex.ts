/**
 * Pure, framework-free semantic keyword & concept-bucket search index for `⌘/` Spotlight Quick Find.
 *
 * Design principles:
 * - Zero React/DOM dependencies — runs identically in UI, tests, and headless tooling.
 * - Pre-normalizes and auto-classifies items once per item-list change (`buildQuickFindIndex`).
 * - Supports multi-word AND queries (`"a11y scrim"`, `"properties radius"`) and synonym bucket
 *   expansion (`"a11y"` -> contrast, scrims, focus, aria; `"properties"` -> inspector, style tokens,
 *   colors, spacing, radii, typography) while always ranking direct name matches first.
 */

export type SearchBucketId =
  | 'a11y'
  | 'properties'
  | 'colors'
  | 'craft'
  | 'layout'
  | 'typography'
  | 'motion'
  | 'icons'
  | 'workspace';

export interface SearchBucket {
  readonly id: SearchBucketId;
  readonly label: string;
  readonly aliases: readonly string[];
}

export const SEARCH_BUCKETS: readonly SearchBucket[] = [
  {
    id: 'a11y',
    label: 'Accessibility',
    aliases: [
      'a11y',
      'accessibility',
      'accessible',
      'wcag',
      'apca',
      'contrast',
      'readable',
      'readability',
      'legible',
      'legibility',
      'focus',
      'keyboard',
      'aria',
      'screenreader',
      'tap',
      'touch',
      'target',
      'scrim',
      'colorblind',
      'vision',
      'protanopia',
      'deuteranopia',
      'reduced-motion',
    ],
  },
  {
    id: 'properties',
    label: 'Properties & Style',
    aliases: [
      'properties',
      'property',
      'props',
      'prop',
      'inspector',
      'styles',
      'style',
      'css',
      'attributes',
      'design',
      'variables',
      'vars',
      'tokens',
      'token',
    ],
  },
  {
    id: 'colors',
    label: 'Colors & Theme',
    aliases: [
      'color',
      'colors',
      'colour',
      'colours',
      'palette',
      'theme',
      'themes',
      'fill',
      'background',
      'bg',
      'ink',
      'surface',
      'accent',
      'swatch',
      'dark',
      'light',
      'daylight',
      'hex',
      'oklch',
      'rgba',
    ],
  },
  {
    id: 'craft',
    label: 'Craft, Taste & Rules',
    aliases: [
      'craft',
      'taste',
      'lint',
      'linter',
      'rules',
      'rule',
      'standards',
      'standard',
      'guardrails',
      'guardrail',
      'quality',
      'optical',
      'concentric',
      'slop',
      'restraint',
      'polish',
      'toml',
      'settings',
      'preferences',
      'config',
      'ai',
    ],
  },
  {
    id: 'layout',
    label: 'Layout & Spacing',
    aliases: [
      'layout',
      'spacing',
      'space',
      'gap',
      'padding',
      'margin',
      'radius',
      'radii',
      'border',
      'size',
      'width',
      'height',
      'grid',
      'flex',
      'responsive',
      'mobile',
      '320px',
      'rtl',
      'i18n',
      'overflow',
      'clip',
    ],
  },
  {
    id: 'typography',
    label: 'Typography',
    aliases: [
      'typography',
      'type',
      'font',
      'fonts',
      'text',
      'heading',
      'measure',
      'leading',
      'line-height',
      'mono',
      'sans',
      'caption',
      'body',
      'title',
    ],
  },
  {
    id: 'motion',
    label: 'Motion & Animation',
    aliases: [
      'motion',
      'animate',
      'animation',
      'spring',
      'transition',
      'easing',
      'duration',
      'keyframes',
      'blend',
      'timeline',
    ],
  },
  {
    id: 'icons',
    label: 'Icons & Vector',
    aliases: ['icon', 'icons', 'svg', 'glyph', 'symbol', 'vector', 'emoji', 'lucide'],
  },
  {
    id: 'workspace',
    label: 'Workspace & Panels',
    aliases: [
      'workspace',
      'panel',
      'panels',
      'sidebar',
      'layers',
      'files',
      'chat',
      'canvas',
      'stage',
      'view',
      'hotkeys',
      'shortcuts',
      'keys',
      'command',
      'commands',
      'settings',
      'preferences',
    ],
  },
] as const;

const BUCKET_BY_ID: ReadonlyMap<SearchBucketId, SearchBucket> = new Map(
  SEARCH_BUCKETS.map((b) => [b.id, b]),
);

/** Minimal item shape required by the search index (decoupled from UI rendering types). */
export interface SearchableQuickFindItem {
  id: string;
  kind: 'component' | 'file' | 'folder' | 'token' | 'command';
  name: string;
  path: string;
  subtitle?: string;
  tokenValue?: string;
  description?: string;
  keywords?: readonly string[];
  buckets?: readonly SearchBucketId[];
}

export interface IndexedQuickFindEntry<T extends SearchableQuickFindItem> {
  readonly item: T;
  readonly nameLower: string;
  readonly pathLower: string;
  readonly subtitleLower: string;
  readonly valueLower: string;
  readonly descLower: string;
  readonly keywordsLower: readonly string[];
  readonly buckets: ReadonlySet<SearchBucketId>;
}

export interface QuickFindIndex<T extends SearchableQuickFindItem> {
  readonly entries: readonly IndexedQuickFindEntry<T>[];
}

function isColorLiteral(value?: string): boolean {
  if (!value) return false;
  const v = value.trim().toLowerCase();
  return (
    v.startsWith('#') ||
    v.startsWith('rgb(') ||
    v.startsWith('rgba(') ||
    v.startsWith('hsl(') ||
    v.startsWith('hsla(') ||
    v.startsWith('oklch(')
  );
}

/**
 * Automatically infer semantic concept buckets from an item's explicit tags, kind, naming
 * conventions, path, and token value so newly added tokens/components participate immediately.
 */
export function inferItemBuckets(item: SearchableQuickFindItem): SearchBucketId[] {
  const out = new Set<SearchBucketId>(item.buckets ?? []);
  const nameL = item.name.toLowerCase();
  const pathL = item.path.toLowerCase();
  const valL = (item.tokenValue ?? '').trim().toLowerCase();

  if (item.kind === 'token') {
    out.add('properties');
    if (
      isColorLiteral(valL) ||
      /(color|bg|ink|surface|accent|border|shadow|danger|warn|live|prop|tint|wash|glass)/.test(nameL)
    ) {
      out.add('colors');
    }
    if (/(space|gap|pad|radius|control|width|height|inset|size)/.test(nameL) || /^-?\d+(\.\d+)?(px|rem|em|%)$/.test(valL)) {
      out.add('layout');
    }
    if (/(font|text|line|letter|heading|caption|mono|sans)/.test(nameL)) {
      out.add('typography');
    }
    if (/(motion|spring|ease|duration|delay)/.test(nameL) || /^\d+(\.\d+)?m?s$/.test(valL)) {
      out.add('motion');
    }
    if (/(icon)/.test(nameL)) {
      out.add('icons');
    }
  }

  if (item.kind === 'component') {
    if (nameL.startsWith('icon') || pathL.includes('icon')) {
      out.add('icons');
    } else if (/(button|input|switch|checkbox|radio|slider|modal|dialog|tab|menu)/.test(nameL)) {
      out.add('a11y');
    }
    if (/(color|picker|swatch|field|inspector|prop)/.test(nameL)) {
      out.add('properties');
    }
  }

  if (item.kind === 'file') {
    if (/(token|theme|palette|color)/.test(nameL) || /(token|theme)/.test(pathL)) {
      out.add('colors');
      out.add('properties');
    }
    if (nameL.includes('icon')) {
      out.add('icons');
    }
    if (nameL === 'dotwork.toml' || nameL.endsWith('.toml')) {
      out.add('craft');
      out.add('workspace');
    }
  }

  // Inherit buckets matching explicit keywords on commands or annotated items.
  if (item.keywords && item.keywords.length > 0) {
    const kwSet = new Set(item.keywords.map((k) => k.toLowerCase()));
    for (const bucket of SEARCH_BUCKETS) {
      if (kwSet.has(bucket.id) || bucket.aliases.some((a) => kwSet.has(a))) {
        out.add(bucket.id);
      }
    }
  }

  return Array.from(out);
}

/** Build a pre-normalized search index once whenever `items` changes. */
export function buildQuickFindIndex<T extends SearchableQuickFindItem>(
  items: readonly T[],
): QuickFindIndex<T> {
  const entries: IndexedQuickFindEntry<T>[] = items.map((item) => ({
    item,
    nameLower: item.name.toLowerCase(),
    pathLower: item.path.toLowerCase(),
    subtitleLower: (item.subtitle ?? '').toLowerCase(),
    valueLower: (item.tokenValue ?? '').toLowerCase(),
    descLower: (item.description ?? '').toLowerCase(),
    keywordsLower: (item.keywords ?? []).map((k) => k.toLowerCase()),
    buckets: new Set(inferItemBuckets(item)),
  }));
  return { entries };
}

/** Resolve which concept buckets match a single normalized query term (exact or >= 3-char prefix). */
function matchingBucketsForTerm(term: string): Map<SearchBucketId, number> {
  const matched = new Map<SearchBucketId, number>();
  for (const bucket of SEARCH_BUCKETS) {
    if (bucket.id === term) {
      matched.set(bucket.id, 74);
      continue;
    }
    let best = 0;
    for (const alias of bucket.aliases) {
      if (alias === term) {
        best = Math.max(best, 72);
        break;
      }
      if (term.length >= 3 && alias.startsWith(term)) {
        best = Math.max(best, 52);
      }
    }
    if (best > 0) {
      matched.set(bucket.id, best);
    }
  }
  return matched;
}

function isSubsequence(needle: string, haystack: string): boolean {
  let ni = 0;
  for (let i = 0; i < haystack.length && ni < needle.length; i += 1) {
    if (haystack[i] === needle[ni]) ni += 1;
  }
  return ni === needle.length;
}

function scoreSingleTerm<T extends SearchableQuickFindItem>(
  entry: IndexedQuickFindEntry<T>,
  term: string,
  termBuckets: ReadonlyMap<SearchBucketId, number>,
  usedBuckets: Set<SearchBucketId>,
): { score: number; matchedBucket?: SearchBucketId } {
  let score = 0;

  // 1. Direct name matching (highest priority so exact hits always win).
  if (entry.nameLower === term) score = Math.max(score, 120);
  else if (entry.nameLower.startsWith(term)) score = Math.max(score, 92);
  else if (entry.nameLower.includes(term)) score = Math.max(score, 68);

  // 2. Explicit item keywords.
  for (const kw of entry.keywordsLower) {
    if (kw === term) {
      score = Math.max(score, 64);
      break;
    }
    if (term.length >= 2 && kw.startsWith(term)) {
      score = Math.max(score, 54);
    } else if (term.length >= 3 && kw.includes(term)) {
      score = Math.max(score, 44);
    }
  }

  // 3. Path, subtitle, description & value.
  if (entry.pathLower.includes(term)) score = Math.max(score, 42);
  if (entry.subtitleLower && entry.subtitleLower.includes(term)) score = Math.max(score, 36);
  if (entry.descLower && entry.descLower.includes(term)) score = Math.max(score, 32);
  if (entry.valueLower && entry.valueLower.includes(term)) score = Math.max(score, 26);

  // 4. Semantic bucket expansion (`a11y`, `properties`, `colors`, `craft`, etc.).
  //    Never reuse a bucket already consumed by an earlier term in the same multi-word query,
  //    so `"a11y scrim"` genuinely narrows to scrim items instead of matching every a11y item.
  let matchedBucket: SearchBucketId | undefined;
  let bestBucketScore = 0;
  for (const [bucketId, bucketScore] of termBuckets.entries()) {
    if (entry.buckets.has(bucketId) && !usedBuckets.has(bucketId) && bucketScore > bestBucketScore) {
      bestBucketScore = bucketScore;
      matchedBucket = bucketId;
    }
  }
  if (bestBucketScore > score) {
    score = bestBucketScore;
  }

  // 5. Fuzzy subsequence fallback on item name.
  if (score === 0 && term.length >= 2 && isSubsequence(term, entry.nameLower)) {
    score = 16;
  }

  return { score, matchedBucket };
}

export interface ScoredQuickFindResult<T extends SearchableQuickFindItem> {
  readonly item: T;
  readonly score: number;
  readonly matchedBucketLabel?: string;
}

/**
 * Execute a multi-word, bucket-aware search against a pre-built [`QuickFindIndex`].
 * Every space-separated query term must match (AND semantics), sorted by descending score.
 */
export function searchQuickFindIndex<T extends SearchableQuickFindItem>(
  index: QuickFindIndex<T>,
  rawQuery: string,
): ScoredQuickFindResult<T>[] {
  const terms = rawQuery
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean);

  if (terms.length === 0) {
    return index.entries.map((e) => ({ item: e.item, score: 1 }));
  }

  const termBucketsList = terms.map((t) => matchingBucketsForTerm(t));
  const results: ScoredQuickFindResult<T>[] = [];

  for (const entry of index.entries) {
    let totalScore = 0;
    let matchedAll = true;
    let bucketLabel: string | undefined;
    const usedBuckets = new Set<SearchBucketId>();

    for (let i = 0; i < terms.length; i += 1) {
      const term = terms[i]!;
      const tb = termBucketsList[i]!;
      const { score, matchedBucket } = scoreSingleTerm(entry, term, tb, usedBuckets);
      if (score === 0) {
        matchedAll = false;
        break;
      }
      totalScore += score;
      if (matchedBucket) {
        usedBuckets.add(matchedBucket);
        if (!bucketLabel) {
          bucketLabel = BUCKET_BY_ID.get(matchedBucket)?.label;
        }
      }
    }

    if (matchedAll) {
      results.push({ item: entry.item, score: totalScore, matchedBucketLabel: bucketLabel });
    }
  }

  results.sort((a, b) => b.score - a.score || a.item.name.localeCompare(b.item.name));
  return results;
}
