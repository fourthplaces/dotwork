/**
 * Pure, React-free domain model for Paperclip / Dotwork AI Standards & Taste Knobs.
 * Shared across Studio Spotlight panes, command builders, session hooks, and unit tests.
 */

export type ContrastPolicy = 'off' | 'wcag-aa' | 'wcag-aa+apca' | 'apca' | 'wcag-aaa';
export type AiStandardsPosture = 'freeform' | 'crafted' | 'strict';

export interface AiStandardsConfig {
  posture: AiStandardsPosture;
  readability: ContrastPolicy;
  mediaScrims: boolean;
  focusErgonomics: boolean;
  opticalCraft: boolean;
  tokensAndRestraint: boolean;
  rtlAndStress: boolean;
}

export type AiStandardSwitchKey = keyof Pick<
  AiStandardsConfig,
  'mediaScrims' | 'focusErgonomics' | 'opticalCraft' | 'tokensAndRestraint' | 'rtlAndStress'
>;

export interface AiStandardRowMeta {
  readonly key: AiStandardSwitchKey;
  readonly title: string;
  readonly description: string;
  readonly isA11y: boolean;
}

export const DEFAULT_AI_STANDARDS: AiStandardsConfig = {
  posture: 'crafted',
  readability: 'wcag-aa+apca',
  mediaScrims: true,
  focusErgonomics: true,
  opticalCraft: false,
  tokensAndRestraint: true,
  rtlAndStress: false,
};

export const AI_STANDARD_ROWS: readonly AiStandardRowMeta[] = [
  {
    key: 'mediaScrims',
    title: 'Media & Shader Scrims',
    description: 'Auto-protect text over glass, gradients, photos & shaders',
    isA11y: true,
  },
  {
    key: 'focusErgonomics',
    title: 'Focus & Tap Ergonomics',
    description: 'Visible focus rings, accessible names & 44px hit targets',
    isA11y: true,
  },
  {
    key: 'rtlAndStress',
    title: 'Long-Text & RTL Stress',
    description: 'Verify narrow 320px viewports & logical RTL spacing',
    isA11y: true,
  },
  {
    key: 'opticalCraft',
    title: 'Optical Craft (Concentric Radii)',
    description: 'Match nested border radii to container padding & rhythm',
    isA11y: false,
  },
  {
    key: 'tokensAndRestraint',
    title: 'Tokens Only · No Emoji Icons',
    description: 'Reuse workspace tokens & mixins; prefer vector icons',
    isA11y: false,
  },
];

const STANDARDS_GROUP_TRIGGERS: ReadonlySet<string> = new Set([
  'ai',
  'standards',
  'standard',
  'settings',
  'project',
  'a11y',
  'accessibility',
  'lint',
  'rules',
  'guardrails',
  'toml',
  'craft',
  'taste',
]);

export function formatReadabilityLabel(policy: ContrastPolicy): string {
  switch (policy) {
    case 'off':
      return 'Off';
    case 'wcag-aa':
      return 'AA';
    case 'wcag-aa+apca':
      return 'AA+';
    case 'apca':
      return 'APCA';
    case 'wcag-aaa':
      return 'AAA';
  }
}

export function cycleReadabilityPolicy(policy: ContrastPolicy): ContrastPolicy {
  const order: readonly ContrastPolicy[] = ['off', 'wcag-aa', 'wcag-aa+apca', 'wcag-aaa'];
  const idx = order.indexOf(policy);
  return order[(idx + 1) % order.length] ?? 'wcag-aa+apca';
}

/**
 * iOS-Settings-style filter for AI Standard switch rows.
 * Broad group triggers ("a11y", "ai standards") keep all scoped rows visible;
 * specific terms ("scrim", "focus", "radii", "emoji") narrow to matching controls.
 */
export function filterStandardRows(
  scopedRows: readonly AiStandardRowMeta[],
  filterQuery: string,
): { rows: readonly AiStandardRowMeta[]; isFiltered: boolean } {
  const specificTerms = filterQuery
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter((t) => t.length >= 2 && !STANDARDS_GROUP_TRIGGERS.has(t));

  if (specificTerms.length === 0) {
    return { rows: scopedRows, isFiltered: false };
  }
  const matched = scopedRows.filter((row) => {
    const haystack = `${row.title} ${row.description} ${row.key}`.toLowerCase();
    return specificTerms.every((term) => haystack.includes(term));
  });
  if (matched.length === 0) {
    return { rows: scopedRows, isFiltered: false };
  }
  return {
    rows: matched,
    isFiltered: matched.length < scopedRows.length,
  };
}

/** Serialize AI Standards knobs to the exact `[paperclip.lint]` `dotwork.toml` snippet. */
export function formatStandardsToml(cfg: AiStandardsConfig): string {
  const preset =
    cfg.posture === 'freeform'
      ? 'relaxed'
      : cfg.posture === 'strict'
        ? 'strict'
        : 'recommended';
  const lines = [
    '[paperclip.lint]',
    `preset = "${preset}"`,
    `contrast_policy = "${cfg.readability}"`,
  ];
  if (cfg.readability === 'off') lines.push('check_wcag_contrast = false');
  if (cfg.rtlAndStress) lines.push('require_logical_properties = true');
  const rules: string[] = [];
  if (!cfg.mediaScrims && cfg.readability !== 'off') {
    rules.push('"a11y-rendered-contrast" = "off"');
  }
  if (!cfg.focusErgonomics) {
    rules.push('"html-focus-visible" = "off"');
    rules.push('"a11y-focus-ring-visible" = "off"');
  }
  if (cfg.opticalCraft) {
    rules.push('"optical-concentric-radius" = "warn"');
  }
  if (cfg.tokensAndRestraint) {
    rules.push('"taste-no-emoji-icons" = "warn"');
  } else {
    rules.push('"no-magic-color" = "off"');
  }
  if (rules.length > 0) {
    lines.push('', '[paperclip.lint.rules]', ...rules);
  }
  return lines.join('\n');
}
