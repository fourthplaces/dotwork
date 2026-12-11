// Four-track Agentic UI & Vibe-Coding Benchmark Tasks:
//   Track 1 (web-parity): Paperclip vs Tailwind vs StyleX (compiled TSX + AST + visual oracle)
//   Track 2 (universal-multi-target): Shared tokens + contracts across Web + SwiftUI 6 + Compose
//   Track 3 (brownfield-edit): Day-2 multi-file edit preserving callers, @frame, mixins & tokens
//   Track 4 (interactive-mixed-media): Real host React integration + custom engine mount parity

export const TRACK1_WEB_TASKS = [
  {
    id: 'settings-card',
    title: 'SaaS Profile Settings Card',
    track: 'web-parity',
    prompt:
      'Build an accessible profile settings card component with a title, subtitle, labeled email input, helper text, and primary/secondary action buttons. Requirements: 100% tokenized colors/spacing/radii, light and dark theme parity with WCAG AA contrast >= 4.5:1, semantic HTML (<article>, <label>, <button type="button">), visible keyboard focus ring, >= 44px touch targets on every control, responsive padding, reduced-motion awareness, and zero !important or global CSS leaks.',
  },
  {
    id: 'command-dialog',
    title: 'Accessible Confirmation Dialog',
    track: 'web-parity',
    prompt:
      'Build an accessible confirmation dialog using native <dialog> (or role="dialog" aria-modal="true") with backdrop scrim, heading, description, body slot, and confirm/cancel buttons. Requirements: 100% semantic tokens across light and dark modes (WCAG AA >= 4.5:1), >= 44px touch targets on every interactive control, focus-visible outlines, responsive max-width, reduced-motion safety, and zero !important.',
  },
  {
    id: 'pricing-filter-bar',
    title: 'Responsive Filter Bar & Plan Card',
    track: 'web-parity',
    prompt:
      'Build a responsive filter bar with selectable chips and a plan summary card. Requirements: 100% semantic tokens across light/dark modes (WCAG AA >= 4.5:1), <button type="button"> interactive chips with selected state and focus-visible rings, >= 44px touch targets on all chips and CTA buttons, mobile breakpoint adaptation, reduced-motion safety, and zero cascade leaks.',
  },
];

export const TRACK2_MULTITARGET_TASKS = [
  {
    id: 'multi-target-card',
    title: 'Universal Signal Card (Web + SwiftUI 6 + Jetpack Compose)',
    track: 'universal-multi-target',
    targets: ['html', 'swiftui', 'compose'],
    prompt:
      'Build one shared semantic token system (light + dark WCAG AA) and one shared target-agnostic component contract (`SignalCardProps`) implemented cleanly across Web (`target html`), iOS (`target swiftui`), and Android (`target compose`) with strict-lint purity (0 errors, 0 warnings, >= 44pt iOS / 48dp Android / 44px Web touch targets).',
  },
];

export const TRACK3_BROWNFIELD_TASKS = [
  {
    id: 'day2-settings-upgrade',
    title: 'Day-2 Brownfield Multi-File Component Edit',
    track: 'brownfield-edit',
    prompt:
      'Update the existing `SettingsCard` component in `settings-card.pc` to add a `compact` variant and a status badge while preserving its existing `@frame` coordinates, `actionBtn` mixin inheritance, all existing props used by `page.pc`, and 100% token adherence with zero caller breakage.',
  },
];

export const TRACK4_INTERACTIVE_MIXED_MEDIA_TASKS = [
  {
    id: 'interactive-host-card',
    title: 'Real Interactive Host Wiring (.pc + React TSX)',
    track: 'interactive-mixed-media',
    kind: 'host-integration',
    prompt:
      'Author an interactive `SettingsCard` in `settings-card.pc` and wire it into `App.tsx` with real React state (`useState`), controlled input/action handlers, and clean TypeScript compilation.',
  },
  {
    id: 'mixed-media-marker-banner',
    title: 'Mixed-Media Custom Engine Composition (HTML + custom/marker)',
    track: 'interactive-mixed-media',
    kind: 'mixed-media',
    prompt:
      'Author a `custom/marker` scene component (`marker-accent.pc`) using the workspace `engines/marker/schema.json` engine and mount it inside an accessible, tokenized HTML `HeroBanner` component (`hero-banner.pc`).',
  },
];

export const ALL_TASKS = [
  ...TRACK1_WEB_TASKS,
  ...TRACK2_MULTITARGET_TASKS,
  ...TRACK3_BROWNFIELD_TASKS,
  ...TRACK4_INTERACTIVE_MIXED_MEDIA_TASKS,
];
