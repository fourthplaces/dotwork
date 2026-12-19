import {
  ALL_SPOTLIGHT_PROPERTY_KEYWORDS,
  cycleReadabilityPolicy,
  formatReadabilityLabel,
  formatStandardsToml,
  type AiStandardsConfig,
  type QuickFindItem,
} from '@dotwork/ui/models';

export interface QuickFindCommandContext {
  standards: AiStandardsConfig;
  leftPanelOpen: boolean;
  rightPanelOpen: boolean;
}

export interface QuickFindCommandHandlers {
  onOpenSettings: () => void;
  onChangeStandards: (next: AiStandardsConfig) => void;
  onOpenPropertiesInspector: () => void;
  onToggleLeftPanel: () => void;
  onOpenAiChat: () => void;
}

/**
 * Declarative registry of flat AI Standards & Workspace commands surfaced in `⌘/` Spotlight,
 * tagged with semantic concept buckets (`a11y`, `properties`, `colors`, `craft`, `layout`, `workspace`).
 */
export function buildQuickFindCommands(ctx: QuickFindCommandContext): QuickFindItem[] {
  const { standards, leftPanelOpen, rightPanelOpen } = ctx;
  return [
    {
      id: 'cmd:project-settings',
      kind: 'command',
      name: 'AI Standards · Project Settings',
      path: 'dotwork.toml',
      statusBadge: '⌘,',
      statusActive: true,
      keepOpenOnSelect: true,
      description: 'Configure flat AI readability, scrim, focus, optical craft & token standards.',
      tokenValue: formatStandardsToml(standards).split('\n').slice(0, 3).join(' · '),
      buckets: ['a11y', 'craft', 'workspace'],
      keywords: ['settings', 'standards', 'ai standards', 'lint', 'rules', 'guardrails', 'a11y', 'accessibility', 'toml'],
    },
    {
      id: 'cmd:a11y-standards',
      kind: 'command',
      name: 'Accessibility (a11y) Standards',
      path: 'dotwork.toml',
      statusBadge: formatReadabilityLabel(standards.readability),
      statusActive: standards.readability !== 'off',
      keepOpenOnSelect: true,
      description: 'Browse & tune all accessibility knobs (readability, scrims, focus rings, RTL) inline.',
      tokenValue: `contrast_policy = "${standards.readability}"`,
      buckets: ['a11y', 'colors', 'craft'],
      keywords: ['a11y', 'accessibility', 'wcag', 'apca', 'contrast', 'readable', 'scrim', 'focus', 'aria'],
    },
    {
      id: 'cmd:readability',
      kind: 'command',
      name: 'Readability Standard',
      path: 'dotwork.toml',
      statusBadge: formatReadabilityLabel(standards.readability),
      statusActive: standards.readability !== 'off',
      keepOpenOnSelect: true,
      description: 'Cycle WCAG 2.1 AA / APCA perceptual contrast standard enforced silently by AI.',
      tokenValue: `contrast_policy = "${standards.readability}"`,
      buckets: ['a11y', 'colors', 'craft'],
      keywords: ['contrast', 'a11y', 'accessibility', 'wcag', 'apca', 'readability', 'aa', 'aaa', 'lint'],
    },
    {
      id: 'cmd:media-scrims',
      kind: 'command',
      name: 'Media & Shader Scrims',
      path: 'dotwork.toml',
      statusBadge: standards.mediaScrims ? 'On' : 'Off',
      statusActive: standards.mediaScrims,
      keepOpenOnSelect: true,
      description: 'Auto-protect text readability over gradients, frosted glass, photos & shaders.',
      tokenValue: `a11y-rendered-contrast = "${standards.mediaScrims ? 'on' : 'off'}"`,
      buckets: ['a11y', 'colors', 'craft'],
      keywords: ['scrim', 'glass', 'shader', 'image', 'contrast', 'a11y', 'accessibility'],
    },
    {
      id: 'cmd:focus-ergonomics',
      kind: 'command',
      name: 'Focus & Tap Ergonomics',
      path: 'dotwork.toml',
      statusBadge: standards.focusErgonomics ? 'On' : 'Off',
      statusActive: standards.focusErgonomics,
      keepOpenOnSelect: true,
      description: 'Guarantee visible focus rings, accessible names & 44px touch targets.',
      tokenValue: `focus_ergonomics = ${standards.focusErgonomics}`,
      buckets: ['a11y', 'craft'],
      keywords: ['focus', 'ring', 'keyboard', 'tap', 'touch', 'aria', 'a11y', 'accessibility'],
    },
    {
      id: 'cmd:optical-craft',
      kind: 'command',
      name: 'Optical Craft (Concentric Radii)',
      path: 'dotwork.toml',
      statusBadge: standards.opticalCraft ? 'On' : 'Off',
      statusActive: standards.opticalCraft,
      keepOpenOnSelect: true,
      description: 'Match nested border radii to container padding & comfortable prose measure.',
      tokenValue: `optical-concentric-radius = "${standards.opticalCraft ? 'warn' : 'off'}"`,
      buckets: ['craft', 'layout', 'typography', 'properties'],
      keywords: ['radii', 'radius', 'concentric', 'optical', 'craft', 'taste', 'typography'],
    },
    {
      id: 'cmd:tokens-restraint',
      kind: 'command',
      name: 'Tokens Only · No Emoji Icons',
      path: 'dotwork.toml',
      statusBadge: standards.tokensAndRestraint ? 'On' : 'Off',
      statusActive: standards.tokensAndRestraint,
      keepOpenOnSelect: true,
      description: 'Enforce workspace tokens & mixins and ban raw emoji characters as UI icons.',
      tokenValue: `tokens_and_restraint = ${standards.tokensAndRestraint}`,
      buckets: ['craft', 'icons', 'properties'],
      keywords: ['tokens', 'emoji', 'slop', 'mixin', 'lint', 'taste', 'design system'],
    },
    {
      id: 'cmd:rtl-stress',
      kind: 'command',
      name: 'Long-Text & RTL Stress',
      path: 'dotwork.toml',
      statusBadge: standards.rtlAndStress ? 'On' : 'Off',
      statusActive: standards.rtlAndStress,
      keepOpenOnSelect: true,
      description: 'Require logical RTL spacing & verify 320px narrow viewports.',
      tokenValue: `require_logical_properties = ${standards.rtlAndStress}`,
      buckets: ['a11y', 'layout', 'craft'],
      keywords: ['rtl', 'i18n', 'german', 'arabic', 'mobile', '320px', 'overflow'],
    },
    {
      id: 'cmd:toggle-properties',
      kind: 'command',
      name: 'Properties Inspector',
      path: 'Studio · Right Panel',
      statusBadge: rightPanelOpen ? 'Open' : 'Hidden',
      statusActive: rightPanelOpen,
      keepOpenOnSelect: true,
      description: 'Browse & filter every available style property and workspace token inline.',
      buckets: ['properties', 'workspace'],
      keywords: [
        'properties',
        'props',
        'inspector',
        'styles',
        'css',
        'design',
        'right panel',
        ...ALL_SPOTLIGHT_PROPERTY_KEYWORDS,
      ],
    },
    {
      id: 'cmd:toggle-files',
      kind: 'command',
      name: 'Project Files & Layers',
      path: 'Studio · Left Panel',
      statusBadge: leftPanelOpen ? 'Open' : 'Hidden',
      statusActive: leftPanelOpen,
      description: 'Toggle the left sidebar containing Layers, Files, and Design System tokens.',
      buckets: ['workspace'],
      keywords: ['files', 'layers', 'sidebar', 'left panel', 'tree', 'system'],
    },
    {
      id: 'cmd:focus-ai-chat',
      kind: 'command',
      name: 'Open AI Design Chat',
      path: 'Studio · Right Panel',
      statusBadge: 'Tab',
      statusActive: true,
      description: 'Jump straight to the live AI co-designer thread in the right panel.',
      buckets: ['workspace', 'craft'],
      keywords: ['ai', 'chat', 'agent', 'designer', 'prompt', 'ask'],
    },
  ];
}

/** Execute a Spotlight `command` item cleanly against studio handlers. */
export function runQuickFindCommand(
  commandId: string,
  standards: AiStandardsConfig,
  handlers: QuickFindCommandHandlers,
): boolean {
  switch (commandId) {
    case 'cmd:project-settings':
    case 'cmd:a11y-standards':
      // Live interactive controls render directly inside Spotlight's right pane (zero modal hop).
      return true;
    case 'cmd:readability':
      handlers.onChangeStandards({
        ...standards,
        readability: cycleReadabilityPolicy(standards.readability),
      });
      return true;
    case 'cmd:media-scrims':
      handlers.onChangeStandards({ ...standards, mediaScrims: !standards.mediaScrims });
      return true;
    case 'cmd:focus-ergonomics':
      handlers.onChangeStandards({ ...standards, focusErgonomics: !standards.focusErgonomics });
      return true;
    case 'cmd:optical-craft':
      handlers.onChangeStandards({ ...standards, opticalCraft: !standards.opticalCraft });
      return true;
    case 'cmd:tokens-restraint':
      handlers.onChangeStandards({
        ...standards,
        tokensAndRestraint: !standards.tokensAndRestraint,
      });
      return true;
    case 'cmd:rtl-stress':
      handlers.onChangeStandards({ ...standards, rtlAndStress: !standards.rtlAndStress });
      return true;
    case 'cmd:toggle-properties':
      handlers.onOpenPropertiesInspector();
      return true;
    case 'cmd:toggle-files':
      handlers.onToggleLeftPanel();
      return true;
    case 'cmd:focus-ai-chat':
      handlers.onOpenAiChat();
      return true;
    default:
      return false;
  }
}
