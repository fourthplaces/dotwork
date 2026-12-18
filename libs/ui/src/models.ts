// Pure, zero-CSS, zero-React UI domain models (safe for Node.js tests, Tinkertank kernels, and SSR).
export {
  AI_STANDARD_ROWS,
  DEFAULT_AI_STANDARDS,
  cycleReadabilityPolicy,
  filterStandardRows,
  formatReadabilityLabel,
  formatStandardsToml,
  type AiStandardRowMeta,
  type AiStandardSwitchKey,
  type AiStandardsConfig,
  type AiStandardsPosture,
  type ContrastPolicy,
} from './views/modals/aiStandardsModel.ts';
export {
  SEARCH_BUCKETS,
  buildQuickFindIndex,
  inferItemBuckets,
  searchQuickFindIndex,
  type QuickFindIndex,
  type ScoredQuickFindResult,
  type SearchBucket,
  type SearchBucketId,
  type SearchableQuickFindItem,
} from './views/modals/quickFindIndex.ts';

export const SPOTLIGHT_PROPERTY_GROUPS: ReadonlyArray<{
  readonly title: string;
  readonly props: readonly string[];
}> = [
  {
    title: 'Layout & Sizing',
    props: ['display', 'flexDirection', 'alignItems', 'justifyContent', 'gap', 'padding', 'margin', 'width', 'height'],
  },
  {
    title: 'Surface & Borders',
    props: ['background', 'color', 'border', 'radius', 'shadow', 'opacity', 'backdropFilter'],
  },
  {
    title: 'Typography',
    props: ['font', 'fontSize', 'fontWeight', 'lineHeight', 'letterSpacing', 'textAlign'],
  },
  {
    title: 'Motion & Position',
    props: ['position', 'inset', 'zIndex', 'transform', 'transition', 'overflow'],
  },
];
