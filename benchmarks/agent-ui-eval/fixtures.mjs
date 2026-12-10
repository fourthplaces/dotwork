// Golden and intentionally-flawed offline fixtures for CI self-testing the eval grader
// across Track 1 (Paperclip vs Tailwind vs StyleX) and Track 2 (Universal Web + SwiftUI + Compose).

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

export const TRACK1_FIXTURES = {
  'settings-card': {
    paperclip: {
      golden: {
        entry: 'settings-card.pc',
        files: {
          'tokens.pc': GOLDEN_TOKENS_PC,
          'settings-card.pc': `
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
`.trimStart(),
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
  },
};
