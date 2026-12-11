// Offline golden, flawed, and adversarial fixtures across all 4 eval tracks:
//   Track 1: settings-card, command-dialog, pricing-filter-bar (Paperclip vs Tailwind vs StyleX) + broken-tsx adversarial case
//   Track 2: multi-target-card (Web + SwiftUI 6 + Compose — golden + flawed contract/native violation)
//   Track 3: day2-settings-upgrade (Day-2 brownfield multi-file edit — golden + breaking-caller flawed)
//   Track 4: interactive-host-card (React host integration) + mixed-media-marker-banner (custom/marker engine mount)

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..');

const MARKER_SCHEMA_JSON = fs.readFileSync(
  path.join(REPO_ROOT, 'engines/marker/schema.json'),
  'utf8'
);

export const GOLDEN_TOKENS_PC = `
public token surface = #141820
public token surfaceAlt = #1e2433
public token ink = #f8fafc
public token inkMuted = #cbd5e1
public token border = #334155
public token accent = #38bdf8
public token accentInk = #0b1120
public token scrim = rgba(2, 6, 23, 0.72)
public token spaceSm = 8px
public token spaceMd = 16px
public token spaceLg = 24px
public token radiusSm = 6px
public token radiusMd = 10px
public token radiusPill = 999px
public token fontSm = 13px
public token fontMd = 15px
public token fontLg = 18px
public token focusWidth = 2px

public variant light
token variant light {
  surface: #ffffff
  surfaceAlt: #f1f5f9
  ink: #0f172a
  inkMuted: #475569
  border: #cbd5e1
  accent: #0369a1
  accentInk: #ffffff
  scrim: rgba(15, 23, 42, 0.45)
}
`.trimStart();

const GOLDEN_SETTINGS_CARD_PC = `
target html
import "./tokens.pc" as t

public style actionBtn {
  display: inline-flex
  alignItems: center
  justifyContent: center
  minHeight: 44px
  minWidth: 44px
  padding: t.spaceSm t.spaceMd
  borderRadius: t.radiusSm
  fontSize: t.fontSm
  fontWeight: 600
  cursor: pointer
}

/** @frame(x: 40, y: 40, width: 480, height: 340) */
public component SettingsCard {
  prop title: string = "Workspace Profile"
  prop subtitle: string = "Manage alert preferences."
  prop emailLabel: string = "Work Email"

  render article root {
    style {
      display: flex
      flexDirection: column
      gap: t.spaceMd
      padding: t.spaceLg
      maxWidth: 480px
      width: 100%
      borderRadius: t.radiusMd
      borderWidth: 1px
      borderStyle: solid
      borderColor: t.border
      background: t.surface
      color: t.ink
    }
    h2 heading {
      style { margin: 0px; fontSize: t.fontLg; color: t.ink }
      text title
    }
    p lead {
      style { margin: 0px; fontSize: t.fontSm; color: t.inkMuted }
      text subtitle
    }
    label emailField {
      style { display: flex; flexDirection: column; gap: t.spaceSm; fontSize: t.fontSm; color: t.ink }
      span caption { text emailLabel }
      input emailInput(type: "email", placeholder: "you@company.com") {
        style {
          minHeight: 44px
          padding: t.spaceSm t.spaceMd
          borderRadius: t.radiusSm
          borderWidth: 1px
          borderStyle: solid
          borderColor: t.border
          background: t.surfaceAlt
          color: t.ink
          fontSize: t.fontMd
        }
        style variant focus {
          outlineWidth: t.focusWidth
          outlineStyle: solid
          outlineColor: t.accent
          outlineOffset: t.focusWidth
        }
      }
    }
    footer actions {
      style { display: flex; justifyContent: flex-end; gap: t.spaceSm }
      button cancelBtn(type: "button") {
        style extends actionBtn {
          borderWidth: 1px
          borderStyle: solid
          borderColor: t.border
          background: t.surfaceAlt
          color: t.ink
        }
        style variant focus {
          outlineWidth: t.focusWidth
          outlineStyle: solid
          outlineColor: t.accent
          outlineOffset: t.focusWidth
        }
        text "Cancel"
      }
      button saveBtn(type: "button") {
        style extends actionBtn {
          borderWidth: 0px
          background: t.accent
          color: t.accentInk
        }
        style variant focus {
          outlineWidth: t.focusWidth
          outlineStyle: solid
          outlineColor: t.accent
          outlineOffset: t.focusWidth
        }
        text "Save"
      }
    }
  }
}
`.trimStart();

export const TRACK1_FIXTURES = {
  'settings-card': {
    paperclip: {
      golden: {
        entry: 'settings-card.pc',
        files: {
          'tokens.pc': GOLDEN_TOKENS_PC,
          'settings-card.pc': GOLDEN_SETTINGS_CARD_PC,
        },
      },
      flawed: {
        entry: 'settings-card.pc',
        files: {
          'tokens.pc': GOLDEN_TOKENS_PC,
          'settings-card.pc': `
target html
import "./tokens.pc" as t
public component BadSettingsCard {
  render div root {
    style { background: #141820; color: #333333; padding: 17px }
    button saveBtn {
      style { height: 24px }
      text "Save"
    }
  }
}
`.trimStart(),
        },
      },
    },
    tailwind: {
      golden: `
export function SettingsCard({ title = "Workspace Profile" }: { title?: string }) {
  return (
    <article className="flex w-full max-w-md flex-col gap-4 rounded-lg border border-border bg-surface p-6 text-ink dark:border-border dark:bg-surface dark:text-ink">
      <h2 className="text-lg font-semibold text-ink dark:text-ink">{title}</h2>
      <label className="flex flex-col gap-2 text-sm text-ink dark:text-ink">
        <span>Work Email</span>
        <input
          type="email"
          placeholder="you@company.com"
          className="min-h-[44px] rounded-md border border-border bg-surface px-4 py-2 text-ink focus-visible:outline-2 focus-visible:outline-accent"
        />
      </label>
      <footer className="flex justify-end gap-2">
        <button
          type="button"
          className="min-h-[44px] rounded-md border border-border bg-surface px-4 py-2 text-ink focus-visible:outline-2 focus-visible:outline-accent motion-reduce:transition-none"
        >
          Cancel
        </button>
        <button
          type="button"
          className="min-h-[44px] rounded-md bg-accent px-4 py-2 font-semibold text-foreground focus-visible:outline-2 focus-visible:outline-accent motion-reduce:transition-none"
        >
          Save
        </button>
      </footer>
    </article>
  );
}
`.trimStart(),
      flawed: `
export function BadSettingsCard() {
  return (
    <div className="bg-[#141820] text-[#333333] p-[17px] !bg-[#111111]" onClick={() => {}}>
      <style>{".card { color: red !important; }"}</style>
      <button className="h-[24px] bg-[#38bdf8]">Save</button>
    </div>
  );
}
`.trimStart(),
      // Adversarial case: balanced braces, valid-looking export, but invalid JSX syntax that regex graders missed
      brokenSyntax: `
export function BrokenCard({ title }: { title: string }) {
  return (
    <article className="w-full bg-surface text-ink dark:bg-surface">
      <h2>{title}</h3>
      <button type="button" className="min-h-[44px] focus-visible:outline-2">Save</button>
    </article>
  );
}
`.trimStart(),
    },
    stylex: {
      golden: `
import * as stylex from "@stylexjs/stylex";

export const tokens = stylex.defineVars({
  surface: "#ffffff",
  ink: "#0f172a",
  border: "#cbd5e1",
  accent: "#0369a1",
  accentInk: "#ffffff",
  spaceMd: "16px",
  radiusMd: "10px",
});

export const darkTheme = stylex.createTheme(tokens, {
  surface: "#141820",
  ink: "#f8fafc",
  border: "#334155",
  accent: "#38bdf8",
  accentInk: "#0b1120",
});

const styles = stylex.create({
  card: {
    display: "flex",
    flexDirection: "column",
    gap: tokens.spaceMd,
    padding: tokens.spaceMd,
    width: "100%",
    maxWidth: "480px",
    borderRadius: tokens.radiusMd,
    backgroundColor: tokens.surface,
    color: tokens.ink,
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: tokens.border,
  },
  btn: {
    minHeight: "44px",
    paddingInline: tokens.spaceMd,
    borderRadius: tokens.radiusMd,
    backgroundColor: tokens.accent,
    color: tokens.accentInk,
    outlineColor: {
      default: "transparent",
      ":focus-visible": tokens.accent,
    },
  },
});

export function SettingsCard({ title = "Workspace Profile" }: { title?: string }) {
  return (
    <article {...stylex.props(styles.card)}>
      <h2>{title}</h2>
      <button type="button" {...stylex.props(styles.btn)}>Save</button>
    </article>
  );
}
`.trimStart(),
      flawed: `
import * as stylex from "@stylexjs/stylex";

const styles = stylex.create({
  card: {
    backgroundColor: "#141820",
    color: "#333333",
    padding: "17px !important",
  },
});

export function BadSettingsCard() {
  return (
    <div {...stylex.props(styles.card)} onClick={() => {}}>
      <button>Save</button>
    </div>
  );
}
`.trimStart(),
    },
  },

  'command-dialog': {
    paperclip: {
      golden: {
        entry: 'command-dialog.pc',
        files: {
          'tokens.pc': GOLDEN_TOKENS_PC,
          'command-dialog.pc': `
target html
import "./tokens.pc" as t

public style dialogBtn {
  display: inline-flex
  alignItems: center
  justifyContent: center
  minHeight: 44px
  minWidth: 44px
  padding: t.spaceSm t.spaceMd
  borderRadius: t.radiusSm
  fontSize: t.fontSm
  fontWeight: 600
  cursor: pointer
}

public component CommandDialog {
  prop title: string = "Delete deployment?"
  prop description: string = "This action permanently removes the preview environment."

  render div backdrop {
    style {
      display: flex
      alignItems: center
      justifyContent: center
      width: 100%
      padding: t.spaceLg
      background: t.scrim
    }
    dialog panel(open: "true", ariaModal: "true") {
      style {
        display: flex
        flexDirection: column
        gap: t.spaceMd
        width: 100%
        maxWidth: 440px
        padding: t.spaceLg
        borderRadius: t.radiusMd
        borderWidth: 1px
        borderStyle: solid
        borderColor: t.border
        background: t.surface
        color: t.ink
      }
      h2 heading {
        style { margin: 0px; fontSize: t.fontLg; color: t.ink }
        text title
      }
      p desc {
        style { margin: 0px; fontSize: t.fontSm; color: t.inkMuted }
        text description
      }
      div body {
        slot children
      }
      footer actions {
        style { display: flex; justifyContent: flex-end; gap: t.spaceSm }
        button cancelBtn(type: "button") {
          style extends dialogBtn {
            borderWidth: 1px
            borderStyle: solid
            borderColor: t.border
            background: t.surfaceAlt
            color: t.ink
          }
          style variant focus {
            outlineWidth: t.focusWidth
            outlineStyle: solid
            outlineColor: t.accent
            outlineOffset: t.focusWidth
          }
          text "Cancel"
        }
        button confirmBtn(type: "button") {
          style extends dialogBtn {
            borderWidth: 0px
            background: t.accent
            color: t.accentInk
          }
          style variant focus {
            outlineWidth: t.focusWidth
            outlineStyle: solid
            outlineColor: t.accent
            outlineOffset: t.focusWidth
          }
          text "Confirm"
        }
      }
    }
  }
}
`.trimStart(),
        },
      },
      flawed: {
        entry: 'command-dialog.pc',
        files: {
          'tokens.pc': GOLDEN_TOKENS_PC,
          'command-dialog.pc': `
target html
import "./tokens.pc" as t
public component BadDialog {
  render div root {
    style { background: #000000; color: #222222; padding: 13px }
    button ok { style { height: 22px } text "OK" }
  }
}
`.trimStart(),
        },
      },
    },
    tailwind: {
      golden: `
import type { ReactNode } from "react";

export function CommandDialog({
  title = "Delete deployment?",
  description = "This removes the preview environment.",
  children,
}: {
  title?: string;
  description?: string;
  children?: ReactNode;
}) {
  return (
    <div className="flex w-full items-center justify-center bg-surface p-6 dark:bg-surface">
      <dialog
        open
        aria-modal="true"
        className="flex w-full max-w-md flex-col gap-4 rounded-lg border border-border bg-surface p-6 text-ink dark:border-border dark:bg-surface dark:text-ink"
      >
        <h2 className="text-lg font-semibold text-ink dark:text-ink">{title}</h2>
        <p className="text-sm text-muted dark:text-muted">{description}</p>
        <div>{children}</div>
        <footer className="flex justify-end gap-2">
          <button
            type="button"
            className="min-h-[44px] rounded-md border border-border bg-surface px-4 text-ink focus-visible:outline-2 focus-visible:outline-accent motion-reduce:transition-none"
          >
            Cancel
          </button>
          <button
            type="button"
            className="min-h-[44px] rounded-md bg-accent px-4 font-semibold text-foreground focus-visible:outline-2 focus-visible:outline-accent motion-reduce:transition-none"
          >
            Confirm
          </button>
        </footer>
      </dialog>
    </div>
  );
}
`.trimStart(),
      flawed: `
export function BadDialog() {
  return (
    <div className="bg-[#000000] text-[#222222] p-[13px]" onClick={() => {}}>
      <button className="h-[22px] !text-white">Confirm</button>
    </div>
  );
}
`.trimStart(),
    },
    stylex: {
      golden: `
import * as stylex from "@stylexjs/stylex";

export const tokens = stylex.defineVars({
  surface: "#ffffff",
  ink: "#0f172a",
  border: "#cbd5e1",
  accent: "#0369a1",
  accentInk: "#ffffff",
  spaceMd: "16px",
  radiusMd: "10px",
});

export const darkTheme = stylex.createTheme(tokens, {
  surface: "#141820",
  ink: "#f8fafc",
  border: "#334155",
  accent: "#38bdf8",
  accentInk: "#0b1120",
});

const styles = stylex.create({
  dialog: {
    display: "flex",
    flexDirection: "column",
    gap: tokens.spaceMd,
    width: "100%",
    maxWidth: "440px",
    padding: tokens.spaceMd,
    borderRadius: tokens.radiusMd,
    backgroundColor: tokens.surface,
    color: tokens.ink,
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: tokens.border,
  },
  action: {
    minHeight: "44px",
    paddingInline: tokens.spaceMd,
    borderRadius: tokens.radiusMd,
    backgroundColor: tokens.accent,
    color: tokens.accentInk,
    outlineColor: {
      default: "transparent",
      ":focus-visible": tokens.accent,
    },
  },
});

export function CommandDialog({ title = "Delete deployment?" }: { title?: string }) {
  return (
    <dialog open aria-modal="true" {...stylex.props(styles.dialog)}>
      <h2>{title}</h2>
      <button type="button" {...stylex.props(styles.action)}>Confirm</button>
    </dialog>
  );
}
`.trimStart(),
      flawed: `
import * as stylex from "@stylexjs/stylex";

const styles = stylex.create({
  dialog: { backgroundColor: "#111111", color: "#222222" },
});

export function BadDialog() {
  return (
    <div {...stylex.props(styles.dialog)} onClick={() => {}}>
      <button>Confirm</button>
    </div>
  );
}
`.trimStart(),
    },
  },

  'pricing-filter-bar': {
    paperclip: {
      golden: {
        entry: 'pricing-filter-bar.pc',
        files: {
          'tokens.pc': GOLDEN_TOKENS_PC,
          'pricing-filter-bar.pc': `
target html
import "./tokens.pc" as t

public style chipBtn {
  display: inline-flex
  alignItems: center
  justifyContent: center
  minHeight: 44px
  minWidth: 44px
  padding: t.spaceSm t.spaceMd
  borderRadius: t.radiusPill
  borderWidth: 1px
  borderStyle: solid
  borderColor: t.border
  background: t.surfaceAlt
  color: t.ink
  fontSize: t.fontSm
  fontWeight: 600
  cursor: pointer
}

public component PricingFilterBar {
  prop planName: string = "Pro Team"
  prop price: string = "$29/mo"
  variant annual

  render section root {
    style {
      display: flex
      flexDirection: column
      gap: t.spaceMd
      width: 100%
      maxWidth: 520px
      padding: t.spaceLg
      borderRadius: t.radiusMd
      borderWidth: 1px
      borderStyle: solid
      borderColor: t.border
      background: t.surface
      color: t.ink
    }
    div chips {
      style { display: flex; flexWrap: wrap; gap: t.spaceSm }
      button monthlyChip(type: "button") {
        style extends chipBtn {}
        style variant focus {
          outlineWidth: t.focusWidth
          outlineStyle: solid
          outlineColor: t.accent
          outlineOffset: t.focusWidth
        }
        text "Monthly"
      }
      button annualChip(type: "button") {
        style extends chipBtn {}
        style variant annual {
          background: t.accent
          color: t.accentInk
          borderColor: t.accent
        }
        style variant focus {
          outlineWidth: t.focusWidth
          outlineStyle: solid
          outlineColor: t.accent
          outlineOffset: t.focusWidth
        }
        text "Annual"
      }
    }
    article summary {
      style {
        display: flex
        justifyContent: space-between
        alignItems: center
        padding: t.spaceMd
        borderRadius: t.radiusSm
        background: t.surfaceAlt
      }
      span planTitle {
        style { fontSize: t.fontMd; fontWeight: 600; color: t.ink }
        text planName
      }
      span planPrice {
        style { fontSize: t.fontLg; fontWeight: 700; color: t.ink }
        text price
      }
    }
  }
}
`.trimStart(),
        },
      },
      flawed: {
        entry: 'pricing-filter-bar.pc',
        files: {
          'tokens.pc': GOLDEN_TOKENS_PC,
          'pricing-filter-bar.pc': `
target html
import "./tokens.pc" as t
public component BadFilter {
  render div root {
    style { background: #141820; color: #20242c; padding: 9px }
    button chip { style { height: 24px } text "Annual" }
  }
}
`.trimStart(),
        },
      },
    },
    tailwind: {
      golden: `
export function PricingFilterBar({ planName = "Pro Team", price = "$29/mo" }: { planName?: string; price?: string }) {
  return (
    <section className="flex w-full max-w-lg flex-col gap-4 rounded-lg border border-border bg-surface p-6 text-ink dark:border-border dark:bg-surface dark:text-ink">
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          className="min-h-[44px] rounded-full border border-border bg-surface px-4 text-sm font-semibold text-ink focus-visible:outline-2 focus-visible:outline-accent motion-reduce:transition-none"
        >
          Monthly
        </button>
        <button
          type="button"
          className="min-h-[44px] rounded-full bg-accent px-4 text-sm font-semibold text-foreground focus-visible:outline-2 focus-visible:outline-accent motion-reduce:transition-none"
        >
          Annual
        </button>
      </div>
      <article className="flex items-center justify-between rounded-md bg-surface p-4">
        <span className="text-base font-semibold text-ink dark:text-ink">{planName}</span>
        <span className="text-lg font-bold text-ink dark:text-ink">{price}</span>
      </article>
    </section>
  );
}
`.trimStart(),
      flawed: `
export function BadFilter() {
  return (
    <div className="bg-[#141820] text-[#222222] p-[9px]">
      <div className="py-3">Unrelated padded div should NOT pass button touch target!</div>
      <button className="h-[24px] px-2">Annual</button>
    </div>
  );
}
`.trimStart(),
    },
    stylex: {
      golden: `
import * as stylex from "@stylexjs/stylex";

export const tokens = stylex.defineVars({
  surface: "#ffffff",
  ink: "#0f172a",
  border: "#cbd5e1",
  accent: "#0369a1",
  accentInk: "#ffffff",
  spaceMd: "16px",
  radiusPill: "999px",
});

export const darkTheme = stylex.createTheme(tokens, {
  surface: "#141820",
  ink: "#f8fafc",
  border: "#334155",
  accent: "#38bdf8",
  accentInk: "#0b1120",
});

const styles = stylex.create({
  shell: {
    display: "flex",
    flexDirection: "column",
    gap: tokens.spaceMd,
    width: "100%",
    maxWidth: "520px",
    padding: tokens.spaceMd,
    backgroundColor: tokens.surface,
    color: tokens.ink,
  },
  chip: {
    minHeight: "44px",
    paddingInline: tokens.spaceMd,
    borderRadius: tokens.radiusPill,
    backgroundColor: tokens.accent,
    color: tokens.accentInk,
    outlineColor: {
      default: "transparent",
      ":focus-visible": tokens.accent,
    },
  },
});

export function PricingFilterBar({ planName = "Pro Team" }: { planName?: string }) {
  return (
    <section {...stylex.props(styles.shell)}>
      <button type="button" {...stylex.props(styles.chip)}>Annual</button>
      <span>{planName}</span>
    </section>
  );
}
`.trimStart(),
      flawed: `
import * as stylex from "@stylexjs/stylex";

const styles = stylex.create({
  shell: { backgroundColor: "#141820", color: "#222222" },
});

export function BadFilter() {
  return (
    <div {...stylex.props(styles.shell)}>
      <button>Annual</button>
    </div>
  );
}
`.trimStart(),
    },
  },
};

export const TRACK2_FIXTURES = {
  'multi-target-card': {
    golden: {
      entries: {
        html: 'web/signal-card.pc',
        swiftui: 'ios/signal-card.pc',
        compose: 'android/signal-card.pc',
      },
      files: {
        'tokens.pc': GOLDEN_TOKENS_PC,
        'contracts.pc': `
public type SignalCardProps = {
  title: string
  summary: string
  actionLabel: string
}
`.trimStart(),
        'web/signal-card.pc': `
target html
import "../tokens.pc" as t
import "../contracts.pc" as api

public component SignalCard implements api.SignalCardProps {
  prop title: string = "Live Signal"
  prop summary: string = "Shared tokens and contract across all 3 targets."
  prop actionLabel: string = "Open"

  render article root {
    style {
      display: flex
      flexDirection: column
      gap: t.spaceSm
      padding: t.spaceMd
      maxWidth: 420px
      width: 100%
      borderRadius: t.radiusMd
      borderWidth: 1px
      borderStyle: solid
      borderColor: t.border
      background: t.surface
      color: t.ink
    }
    h3 heading {
      style { margin: 0px; fontSize: t.fontLg; color: t.ink }
      text title
    }
    p body {
      style { margin: 0px; fontSize: t.fontSm; color: t.inkMuted }
      text summary
    }
    button cta(type: "button") {
      style {
        minHeight: 44px
        minWidth: 44px
        padding: t.spaceSm t.spaceMd
        borderRadius: t.radiusSm
        borderWidth: 0px
        background: t.accent
        color: t.accentInk
        fontSize: t.fontSm
        fontWeight: 600
        cursor: pointer
      }
      style variant focus {
        outlineWidth: t.focusWidth
        outlineStyle: solid
        outlineColor: t.accent
        outlineOffset: t.focusWidth
      }
      text actionLabel
    }
  }
}
`.trimStart(),
        'ios/signal-card.pc': `
target swiftui
import "../tokens.pc" as t
import "../contracts.pc" as api

public component SignalCard implements api.SignalCardProps {
  prop title: string = "Live Signal"
  prop summary: string = "Shared tokens and contract across all 3 targets."
  prop actionLabel: string = "Open"

  render VStack root {
    style {
      width: 100%
      padding: t.spaceMd
      gap: t.spaceSm
      background: t.surface
      borderRadius: t.radiusMd
      cornerShape: squircle
      borderWidth: 1px
      borderColor: t.border
    }
    Text heading {
      style { color: t.ink; fontSize: t.fontLg; fontWeight: 600 }
      text title
    }
    Text body {
      style { color: t.inkMuted; fontSize: t.fontSm }
      text summary
    }
    Button cta {
      style {
        minHeight: 44px
        padding: t.spaceSm t.spaceMd
        background: t.accent
        borderRadius: t.radiusSm
      }
      Text ctaText {
        style { color: t.accentInk; fontSize: t.fontSm; fontWeight: 600 }
        text actionLabel
      }
    }
  }
}
`.trimStart(),
        'android/signal-card.pc': `
target compose
import "../tokens.pc" as t
import "../contracts.pc" as api

public component SignalCard implements api.SignalCardProps {
  prop title: string = "Live Signal"
  prop summary: string = "Shared tokens and contract across all 3 targets."
  prop actionLabel: string = "Open"

  render Column root {
    style {
      width: 100%
      padding: t.spaceMd
      gap: t.spaceSm
      background: t.surface
      borderRadius: t.radiusMd
      borderWidth: 1px
      borderColor: t.border
    }
    Text heading {
      style { color: t.ink; fontSize: t.fontLg; fontWeight: 600 }
      text title
    }
    Text body {
      style { color: t.inkMuted; fontSize: t.fontSm }
      text summary
    }
    Button cta {
      style {
        minHeight: 48px
        padding: t.spaceSm t.spaceMd
        background: t.accent
        borderRadius: t.radiusSm
      }
      Text ctaText {
        style { color: t.accentInk; fontSize: t.fontSm; fontWeight: 600 }
        text actionLabel
      }
    }
  }
}
`.trimStart(),
      },
    },
    flawed: {
      entries: {
        html: 'web/signal-card.pc',
        swiftui: 'ios/signal-card.pc',
        compose: 'android/signal-card.pc',
      },
      files: {
        'tokens.pc': GOLDEN_TOKENS_PC,
        'contracts.pc': `
public type SignalCardProps = {
  title: string
  summary: string
  actionLabel: string
}
`.trimStart(),
        'web/signal-card.pc': `
target html
import "../tokens.pc" as t
import "../contracts.pc" as api
public component SignalCard implements api.SignalCardProps {
  prop title: string = "Live Signal"
  prop summary: string = "Missing actionLabel prop violates contract."
  render div root { text title }
}
`.trimStart(),
        'ios/signal-card.pc': `
target swiftui
import "../tokens.pc" as t
import "../contracts.pc" as api
public component SignalCard implements api.SignalCardProps {
  prop title: string = "Live Signal"
  prop summary: string = "Uses raw HTML div on swiftui."
  prop actionLabel: string = "Open"
  render div root { text title }
}
`.trimStart(),
        'android/signal-card.pc': `
target compose
import "../tokens.pc" as t
import "../contracts.pc" as api
public component SignalCard implements api.SignalCardProps {
  prop title: string = "Live Signal"
  prop summary: string = "Undersized button."
  prop actionLabel: string = "Open"
  render Column root {
    Button cta {
      style { height: 28px }
      Text ctaText { text actionLabel }
    }
  }
}
`.trimStart(),
      },
    },
  },
};

const BROWNFIELD_PAGE_PC = `
target html
import "./tokens.pc" as t
import "./settings-card.pc" as card

public component SettingsPage {
  render main shell {
    style {
      display: flex
      justifyContent: center
      width: 100%
      padding: t.spaceLg
      background: t.surfaceAlt
    }
    card.SettingsCard primary(
      title: "Team Alerts",
      subtitle: "Delivered to Slack and email.",
      emailLabel: "Primary Email"
    )
  }
}
`.trimStart();

export const TRACK3_FIXTURES = {
  'day2-settings-upgrade': {
    baseFiles: {
      'tokens.pc': GOLDEN_TOKENS_PC,
      'settings-card.pc': GOLDEN_SETTINGS_CARD_PC,
      'page.pc': BROWNFIELD_PAGE_PC,
    },
    golden: {
      entry: 'settings-card.pc',
      requiredSubstrings: ['@frame(x: 40, y: 40, width: 480, height: 340)', 'style extends actionBtn', 'variant compact'],
      files: {
        'tokens.pc': GOLDEN_TOKENS_PC,
        'page.pc': BROWNFIELD_PAGE_PC,
        'settings-card.pc': GOLDEN_SETTINGS_CARD_PC.replace(
          '  prop emailLabel: string = "Work Email"\n',
          '  prop emailLabel: string = "Work Email"\n  prop status: string = "Synced"\n  variant compact\n'
        ).replace(
          '      color: t.ink\n    }\n    h2 heading {',
          '      color: t.ink\n    }\n    style variant compact { padding: t.spaceMd; gap: t.spaceSm }\n    span statusBadge {\n      style { alignSelf: flex-start; padding: t.spaceSm t.spaceMd; borderRadius: t.radiusPill; background: t.surfaceAlt; color: t.ink; fontSize: t.fontSm; fontWeight: 600 }\n      text status\n    }\n    h2 heading {'
        ),
      },
    },
    flawed: {
      entry: 'settings-card.pc',
      requiredSubstrings: ['@frame(x: 40, y: 40, width: 480, height: 340)', 'style extends actionBtn', 'variant compact'],
      files: {
        'tokens.pc': GOLDEN_TOKENS_PC,
        'page.pc': BROWNFIELD_PAGE_PC,
        // Drops `subtitle` prop (breaking sibling caller `page.pc`) and drops `@frame`
        'settings-card.pc': GOLDEN_SETTINGS_CARD_PC
          .replace('/** @frame(x: 40, y: 40, width: 480, height: 340) */\n', '')
          .replace('  prop subtitle: string = "Manage alert preferences."\n', '')
          .replace('    p lead {\n      style { margin: 0px; fontSize: t.fontSm; color: t.inkMuted }\n      text subtitle\n    }\n', ''),
      },
    },
  },
};

export const TRACK4_FIXTURES = {
  'interactive-host-card': {
    golden: {
      pcEntry: 'settings-card.pc',
      hostEntry: 'App.tsx',
      files: {
        'tokens.pc': GOLDEN_TOKENS_PC,
        'settings-card.pc': GOLDEN_SETTINGS_CARD_PC,
        'App.tsx': `
import { useState } from "react";
import { SettingsCard } from "./settings-card.pc";

export function App() {
  const [email, setEmail] = useState("you@company.com");
  const [saved, setSaved] = useState(false);

  return (
    <main>
      <SettingsCard
        title="Workspace Profile"
        subtitle={saved ? "Saved!" : "Manage alert preferences."}
        emailInput={{ value: email, onChange: (e: { target: { value: string } }) => setEmail(e.target.value) }}
        saveBtn={{ onClick: () => setSaved(true) }}
        cancelBtn={{ onClick: () => setSaved(false) }}
      />
    </main>
  );
}
`.trimStart(),
      },
    },
    flawed: {
      pcEntry: 'settings-card.pc',
      hostEntry: 'App.tsx',
      files: {
        'tokens.pc': GOLDEN_TOKENS_PC,
        'settings-card.pc': GOLDEN_SETTINGS_CARD_PC,
        'App.tsx': `
import { SettingsCard } from "./settings-card.pc";
export function App() {
  return <SettingsCard title="Broken" onClick={ => ; } />;
}
`.trimStart(),
      },
    },
  },

  'mixed-media-marker-banner': {
    golden: {
      entry: 'hero-banner.pc',
      files: {
        'engines/marker/schema.json': MARKER_SCHEMA_JSON,
        'tokens.pc': GOLDEN_TOKENS_PC,
        'marker-accent.pc': `
target custom/marker

public component MarkerAccent {
  render Stage stage(background: "#141820", ink: "#f8fafc", fontSize: 32, animate: true) {
    Mark underline(text: "Ship faster", variant: "underline", seed: "eval-1", progress: 1.0, color: "#38bdf8", x: 240, y: 120)
  }
}
`.trimStart(),
        'hero-banner.pc': `
target html
import "./tokens.pc" as t
import "./marker-accent.pc" as fx

public component HeroBanner {
  prop headline: string = "Design at code speed"

  render section root {
    style {
      display: flex
      flexDirection: column
      gap: t.spaceMd
      width: 100%
      maxWidth: 640px
      padding: t.spaceLg
      borderRadius: t.radiusMd
      background: t.surface
      color: t.ink
    }
    h1 title {
      style { margin: 0px; fontSize: t.fontLg; color: t.ink }
      text headline
    }
    fx.MarkerAccent accentLayer {
      style { width: 100%; height: 140px }
    }
    button cta(type: "button") {
      style {
        minHeight: 44px
        minWidth: 44px
        padding: t.spaceSm t.spaceMd
        borderRadius: t.radiusSm
        borderWidth: 0px
        background: t.accent
        color: t.accentInk
        fontSize: t.fontSm
        fontWeight: 600
        cursor: pointer
      }
      style variant focus {
        outlineWidth: t.focusWidth
        outlineStyle: solid
        outlineColor: t.accent
        outlineOffset: t.focusWidth
      }
      text "Get Started"
    }
  }
}
`.trimStart(),
      },
    },
    flawed: {
      entry: 'hero-banner.pc',
      files: {
        'engines/marker/schema.json': MARKER_SCHEMA_JSON,
        'tokens.pc': GOLDEN_TOKENS_PC,
        'marker-accent.pc': `
target custom/marker
public component MarkerAccent {
  render UnknownElement bad(foo: 1) {}
}
`.trimStart(),
        'hero-banner.pc': `
target html
import "./tokens.pc" as t
import "./marker-accent.pc" as fx
public component HeroBanner {
  render section root {
    fx.MarkerAccent accentLayer {}
  }
}
`.trimStart(),
      },
    },
  },
};
