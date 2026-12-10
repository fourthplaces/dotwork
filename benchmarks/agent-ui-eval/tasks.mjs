// Standardized benchmark tasks for Track 1 (Web Parity: Paperclip vs Tailwind vs StyleX)
// and Track 2 (Universal Multi-Target: Web + SwiftUI 6 + Jetpack Compose).

export const TRACK1_WEB_TASKS = [
  {
    id: 'settings-card',
    title: 'SaaS Profile Settings Card',
    track: 'web-parity',
    prompt:
      'Build an accessible profile settings card component with a title, subtitle, labeled email input, helper text, and primary/secondary action buttons. Requirements: 100% tokenized colors/spacing/radii, light and dark theme parity with WCAG AA contrast >= 4.5:1, semantic HTML (<article>, <label>, <button type="button">), visible keyboard focus ring, >= 44px touch targets, responsive padding, reduced-motion awareness, and zero !important or global CSS leaks.',
  },
  {
    id: 'command-dialog',
    title: 'Accessible Confirmation Dialog',
    track: 'web-parity',
    prompt:
      'Build an accessible confirmation dialog using native <dialog> (or role="dialog" aria-modal="true") with backdrop scrim, heading, description, body slot, and confirm/cancel buttons. Requirements: 100% semantic tokens across light and dark modes (WCAG AA >= 4.5:1), >= 44px touch targets, focus-visible outlines, responsive max-width, reduced-motion safety, and zero !important.',
  },
  {
    id: 'pricing-filter-bar',
    title: 'Responsive Filter Bar & Plan Card',
    track: 'web-parity',
    prompt:
      'Build a responsive filter bar with selectable chips and a plan summary card. Requirements: 100% semantic tokens across light/dark modes (WCAG AA >= 4.5:1), <button type="button"> interactive chips with selected state and focus-visible rings, >= 44px touch targets, mobile breakpoint adaptation, reduced-motion safety, and zero cascade leaks.',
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
