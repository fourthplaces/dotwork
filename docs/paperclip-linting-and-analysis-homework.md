# Design Homework — Paperclip Multi-Altitude Static Analysis & Design-System Linting

> **Status:** Design Homework (Pre-Architecture — **zero premature architecture, schemas, or implementation picks**).  
> **Companion Catalog:** See [paperclip-static-analysis-catalog.md](./paperclip-static-analysis-catalog.md) for the exhaustive 70+ scenario & anti-pattern inventory across CSS, HTML, tokens, DRY mixins/components, motion, accessibility, and organizational knobs.  
> **Scope:** A standalone, Paperclip-native mechanical static analyzer and configurable multi-altitude linter — cleanly separated from Studio/runtime, yet feeding directly into every consumer that already reads Paperclip diagnostics (**LSP**, **CLI/CI**, **MCP verification**, and **Studio's AI self-cleanup loop**).

---

## 1. Problem & Non-Goals

### The Real User Job
When building real interfaces — especially with AI agents generating and iterating on screens at high speed — visual and structural drift creeps in almost immediately:

1. **The "Why are my buttons different?" problem.** One screen uses `radius: 6px` and `padding: 6px 12px`; another uses `radius: 7px` and `padding: 8px 12px`; a third uses `rgba(96, 149, 255, 0.12)` inline instead of a theme token. Nobody notices until the product feels subtly inconsistent.
2. **The "Nagging the AI to be clean" tax.** Today, keeping a design system disciplined depends on the human constantly policing the AI: *"Don't hardcode colors"*, *"Put that token in `theme.pc`"*, *"Use the card mixin we already have"*, *"Stop writing weird CSS hacks"*, *"Make this consistent with the rest of the app."* That burns human attention and still leaks regressions whenever the human isn't watching.
3. **Diagnose cleanly instead of fragile compiler magic.** Real usage bugs happen all the time — for instance, writing `public token fontSans = "Geist, -apple-system, sans-serif"` (one single quoted string containing commas) instead of a first-class comma list `"Geist", -apple-system, sans-serif`. Trying to silently "guess and unwrap" values inside the compiler is fragile and breaks legitimate strings; emitting a crisp, semantic Paperclip diagnostic lets the AI (or human) fix the source cleanly in one turn.
4. **Standalone Paperclip strictness that flows automatically into every AI loop.** Because Paperclip is declarative, zero-cascade, and sees the entire multi-file UI graph (tokens, variants, mixins, components, targets, and imports) at once, a standalone Paperclip linter can catch value misuse, CSS/HTML hazards, magic values, mixin/style overlap, and user-defined organizational violations **mechanically**. Because Dotwork's edit/verify/brief pipelines already pass Paperclip diagnostics back to the AI — and gate writes on `error` — simply turning lint knobs from `warn` to `error` makes the AI clean up after itself automatically.

### The Five Altitudes of Mechanical Analysis
Rather than treating linting as one flat list of style nits, Paperclip analyzes a project across five clear altitudes that users can dial independently:

1. **Altitude 1 — Token Discipline ("Zero Magic Values"):**
   - Every design-system value (colors, spacing, radii, typography sizes/weights/families, shadows, border widths, elevation/z-index, motion durations/easings) comes from a reusable token rather than an ad-hoc literal — while naturally allowing universal structural values (`0`, `1px` hairlines, `100%`, `auto`, `none`, `transparent`, `inherit`, `currentColor`).
   - Detects **exact matches** to existing tokens, **near-matches / visual drift** (e.g., `#131317` when `theme.surface` is `#121216`, or `7px` sitting between `theme.space02` = `4px` and `theme.space03` = `8px`), and **unregistered magic values** (including literals buried inside compound properties like shadows, borders, `calc(...)`, or `rgba(...)`).
2. **Altitude 2 — Reuse, Overlap & Drift Analysis ("Keep Everything Cohesive"):**
   - **Use mixins whenever available:** Detects when an element's styles match or substantially overlap an existing reusable style mixin, nudging or requiring reuse.
   - **Style overlap & extractable patterns:** Detects repeated multi-property style clusters across components (e.g., several components independently recreating the same card surface, pill badge, or focus ring) and flags the duplication before it diverges.
   - **Duplicate & colliding tokens:** Flags tokens with identical or perceptually indistinguishable raw values when they do not carry distinct theme-variant meaning.
   - **Component & primitive drift:** Surfaces when components hand-roll styled native primitives (e.g., bespoke `<button>` styling) despite a shared design-system primitive existing, or when two components exhibit suspiciously high structural and stylistic overlap.
3. **Altitude 3 — Strict Target Hygiene (HTML & CSS first, extensible to all targets):**
   - **Strict CSS cleanliness & value semantics:** Catches subtle value bugs that compile silently (such as a quoted comma-separated font stack `"Geist, -apple-system, sans-serif"` where Paperclip expects an unquoted comma list `"Geist", -apple-system, sans-serif`), unknown or typoed CSS properties, `!important` overrides, dead or immediately overwritten declarations in the same block, impossible/no-op property combinations (e.g., `gap` without `flex`/`grid`, `justifyContent` on `display: block`), layout hazards (arbitrary magic `z-index`, `position: fixed` inside reusable leaf components, ungrounded negative margins), and raw CSS escape hatches where canonical Paperclip structured shorthands exist.
   - **Strict HTML semantics & accessibility:** Catches clickable non-interactive elements (`div`/`span` acting as buttons), `<button>` missing explicit `type`, `<img>` missing `alt`, nested interactive elements (`button` inside `a` or `button`), empty interactive controls lacking accessible labels, and broken heading structure.
4. **Altitude 4 — User-Defined Architectural & Organizational Rules ("Project Knobs"):**
   - Lets each project declare **where things belong** and **how the system is organized**:
     - **Token placement:** e.g., *"All tokens must be declared in `theme.pc` (or `tokens/*.pc`)"* — forbidding scattered local tokens inside component files.
     - **Mixin placement:** e.g., *"Reusable public style mixins must live in `styles.pc` (or `foundations/*.pc`)."*
     - **Primitive ownership:** e.g., *"Raw `<button>` / `<input>` elements may only be authored inside `primitives/*.pc`; all other files must compose shared components."*
     - **Layering / import boundaries:** e.g., *"Atoms cannot import organisms; components may import tokens and primitives, not sibling page layouts."*
     - **Theme-variant completeness:** e.g., *"Every color token defined in the base theme must also define a value for every declared theme variant (such as `light`)"* — preventing half-themed UIs.
5. **Altitude 5 — Graph & Dead-Code Cleanliness:**
   - Unused private tokens, unused mixins, unused components, unused variants, unused slots, unused imports, and redundant overrides that re-state the exact inherited value.

### Explicit Non-Goals (v1)
- **Not a runtime visual-diff / pixel-screenshot comparison engine:** All analysis is pure, fast, mechanical static analysis over Paperclip source and graph state — no browser rendering required to run checks.
- **Not a JavaScript / TypeScript / React logic linter:** App behavior and TS logic belong to existing JS/TS tooling; Paperclip linting owns UI design tokens, styles, mixins, markup semantics, component structure, and design-system architecture.
- **Not a whitespace or formatting checker:** Formatting is deterministic and automatic; lint rules never complain about indentation, quotes, or line breaks.
- **Never a blocker on creative visual exploration:** Live rendering on the Studio Stage never breaks or refuses to display because of lint errors; strictness governs validation gates, checks, CI, and AI completion.

---

## 2. Required User Affordances

Every capability below is described strictly in plain user-visible terms.

### Family A — Zero-Config Auto-Inference, Knobs & Project Rules
1. **Zero-Config Auto-Inference ("Just Works"):**
   - Because Paperclip already classifies files (`TokenFile`, `StyleLibrary`, `Canvas`), reads every `token variant` (`light`, `compact`), and indexes every `public style` mixin, turning on `recommended` or `strict` **automatically infers** the project's token home (`tokens.pc`/`theme.pc`), spacing/radius scale, theme variants, and mixin library with zero boilerplate config.
2. **Graduated Strictness Presets & Per-Rule Knobs:**
   - A project can pick a starting posture — from permissive (`off` / `relaxed`) to balanced (`recommended`) to mechanically strict (`strict`) — and override any individual altitude or rule to `off`, `warn`, or `error`.
   - Supports Stylelint-style **value-type token enforcement** (`color`, `length`) and **property → token namespace binding** (e.g., `background` → surface tokens, `color` → ink/text tokens, `padding`/`gap` → spacing tokens).
3. **User-Defined Design-System Rules:**
   - A project owner can declare plain, readable rules for their workspace:
     - Which file(s) are allowed to declare tokens (e.g., `theme.pc` only).
     - Which file(s) are allowed to declare shared mixins.
     - Which file(s) own raw interactive primitives (e.g., only `primitives.pc` may author raw `<button>`).
     - Which theme variants must be kept complete across token sets.
     - Ordered UI layers / import walls (e.g., `tokens` → `styles` → `primitives` → `molecules` → `organisms` → `pages`).
     - Which directories are governed strictly (e.g., `components/**`) versus relaxed for drafting (e.g., `playground/**`, `explorations/**`).
     - Custom allowlists, denylists, or thresholds (e.g., minimum property count before flagging style overlap, or extra permitted CSS properties/values).
4. **One-Command Strict Escalation & Design System Report Card:**
   - From CLI or CI, a user can run standard checks respecting project settings, escalate warnings to errors (`--strict`), apply safe deterministic fixes (`--fix`), or print a holistic **Design System Report Card** (unique vs. tokenized colors/spacing/radii/fonts, token adoption ratio, overlap clusters, theme coverage, and active `pc-allow` summary).

### Family B — Actionable Single-Turn Diagnostics (Built for Humans & AI Alike)
5. **Rich, Multi-Span, Single-Turn Diagnostic Payloads:**
   - Every warning or error identifies:
     - **Primary & secondary labeled locations** (e.g., pointing at *both* `position: sticky` on the child and `overflow: hidden` on the ancestor, or *both* near-duplicate button components).
     - **Altitude & rule name** (so the user immediately knows *what kind* of rule fired and how to tune it).
     - **Why it failed** in plain language.
     - **Pre-joined single-turn fix context** — so an AI never ping-pongs across 3 turns:
       - Exact token home path (`tokens.pc`), current import alias (`theme`), nearest existing tokens with distance (`theme.surface` `#121216`, ΔE 0.8), and required theme variants (`light`) if a new token must be created.
       - Candidate mixin (`styles.cardSurface`) with exact shared vs. differing declarations.
6. **Safe vs. Guided Auto-Fixes (Biome Discipline):**
   - Zero-risk deterministic violations offer safe mechanical `--fix` rewrites (exact token swap, pruning unused imports/dead decls, removing redundant overrides, converting exact-match style blocks to `extends`, adding `type: "button"`, removing stale `pc-allow`).
   - Judgment-requiring refactors (choosing a semantic token name, deciding whether `7px` should snap to `4px` or `8px`, or unifying two components) remain structured guided hints rather than silent layout-altering guesses.

### Family C — Closed-Loop AI Self-Cleanup
6. **Automatic Post-Edit Feedback to Any AI Agent:**
   - Whether edits come from built-in Studio Designer, MCP tools, or an external coding agent running CLI checks, strict lint errors appear immediately as structured validation failures with exact hints.
   - The agent fixes violations in the same turn (promoting tokens to `theme.pc`, snapping spacing to the scale, extending available mixins, fixing HTML/CSS hygiene) until validation passes cleanly — without the user ever intervening.
7. **Structured, Auditable Escape Hatch (Never Trapping Good Judgment):**
   - Sometimes a rule *is* too strict for a specific craft moment (an optical `-2px` icon nudge, an intentionally bespoke editorial gradient, a deliberately unique hero layout). Without a local escape hatch, an AI will either fail in a loop, distort the design, or pollute `theme.pc` with fake one-off tokens ("malicious compliance").
   - Therefore, Paperclip supports **narrow, inline `// pc-allow(...)` comments** (e.g., `// pc-allow(no-magic-spacing): optical icon alignment` above a declaration, block, or component, or trailing on the same line) with four lightweight guardrails so good judgment stays clean and auditable:
     1. **Specific rule + mandatory reason (`// pc-allow(<rule>): <reason>`):** Every inline allowance names the exact rule(s) inside `(...)` and states *why* after `:` (no silent blanket ignore).
     2. **Lint-only scope:** Only lint/policy/heuristic rules can be allowed inline — never syntax, graph, type, or broken-target errors.
     3. **Round-trip preserved:** Formatting (`pc-fmt`) and visual Studio edits never silently strip `// pc-allow(...)` comments.
     4. **Self-pruning & visible:** Stale/unnecessary allowances are automatically flagged for cleanup, active allowances are surfaced cleanly in check summaries / Studio Health, and a project can optionally lock specific non-negotiable rules against inline bypass.

### Family D — Studio, Editor (LSP), and CLI / CI Experience
8. **Calm Design Health Panel in Studio (Never Blocking the Canvas):**
   - Live Stage preview always renders even when lint errors exist.
   - A lightweight **Design Health** indicator shows counts grouped by altitude (Tokens, Reuse & Overlap, HTML/CSS, Architecture, Dead Code).
   - Clicking any finding highlights the exact element(s) on the Stage (including *both* elements when viewing an overlap/drift finding!), offers **Apply Quick Fix** when deterministic, or **Ask AI to Clean Up** for semantic consolidation.
9. **Token-First Direct Manipulation in Studio:**
   - When a human adjusts spacing, radius, color, or typography in the Inspector, Studio defaults to snapping/picking from existing tokens (and offers a 1-click **"Save as token in `theme.pc`"** action) so normal visual design work stays clean naturally instead of tripping magic-value errors on every drag.
10. **Real-Time Editor (LSP) Integration:**
    - Diagnostics appear live as squiggles at their configured severity (`Warning` vs `Error`), with hover explanations, jump-to-matching-token/mixin links, and editor quick-fix code actions.
11. **Unified CLI & CI Reporting:**
    - `check` reports errors, warnings, and hints cleanly for humans and in structured machine-readable output for agents/CI, returning a non-zero exit code whenever any active `error`-severity rule triggers.

### Family E — Gradual Adoption & Legitimate Exceptions
12. **Baseline / Ratchet Mode for Existing Workspaces:**
    - Existing projects can snapshot current legacy violations so turning on `strict` immediately blocks *new* drift while allowing teams to burn down old debt incrementally.
13. **Clean, Auditable Exceptions:**
    - Universal structural values (`0`, `1px` hairlines, `100%`, `auto`, `none`, `transparent`, `inherit`, `currentColor`, unitless layout ratios) never need suppression.
    - Genuine one-offs (an optical `-2px` nudge, an intentionally bespoke hero gradient) can use a **rule-specific, reason-annotated inline comment allowance** so the human or AI can exercise judgment without polluting `theme.pc` or disabling the rule project-wide — while still keeping every exception readable, self-cleaning when stale, and auditable.
    - Whole folders (e.g., `explorations/**`) can also be relaxed in project config.

---

## 3. End-to-End User Flows

### Flow 1 — The Closed AI Self-Healing Loop (Happy Path)
1. A project enables `strict` linting with `"tokens only in theme.pc"`, `"no magic colors/spacing/radii"`, `"prefer existing mixins"`, and `"strict HTML/CSS"`.
2. The user prompts an AI agent: *"Add a subtle warning banner at the top of the Inspector with a dismiss button."*
3. On its first draft, the AI edits `inspector.pc` with:
   - `background: rgba(251, 191, 36, 0.14)` (magic color),
   - `padding: { x: 10px, y: 6px }` (off-scale spacing),
   - `borderRadius: 5px` (matches `theme.radiusSm`),
   - a `<div onClick=...>` for the dismiss icon (HTML accessibility violation),
   - 5 surface declarations duplicating `styles.bannerBase`.
4. The AI runs validation (automatically via MCP/staging or CLI `check`). Validation fails with 5 structured `error` diagnostics — each pointing directly to `theme.pc`, `theme.radiusSm`, nearest spacing tokens (`space02`/`space03`/`space04`), `styles.bannerBase`, and `<button type="button">`.
5. Without the user saying a word, the AI:
   - Adds `warnBg` (for both base dark and `light` variant!) into `theme.pc`,
   - Replaces `5px` with `theme.radiusSm` and snaps padding to `{ x: theme.space04, y: theme.space02 }`,
   - Applies `style extends styles.bannerBase`,
   - Changes the dismiss control to `<button type="button" aria-label="Dismiss">`.
6. Validation re-runs → **0 errors, 0 warnings**. The user sees a clean, on-system banner on the first look.

### Flow 2 — Enforcing Organizational Boundaries ("All Tokens in `theme.pc`")
1. The user defines two project rules:
   - Tokens may only be declared in `theme.pc`.
   - Every color token in `theme.pc` must define overrides for the `light` theme variant.
2. During a later task, an agent declares `token chipBg = #1f2230` locally at the top of `sidebar.pc`.
3. Validation rejects it with `error`: *"Token `chipBg` cannot be declared in `sidebar.pc`; project policy restricts token declarations to `theme.pc`."*
4. The agent moves `chipBg` to `theme.pc`, forgets the `light` variant override, and re-checks.
5. Validation flags `error`: *"Color token `chipBg` is missing an override in `token variant light`."*
6. The agent adds the `light` value in `theme.pc` and references `theme.chipBg` in `sidebar.pc`. Both dark and light themes stay 100% intact automatically.

### Flow 3 — Catching Visual & Structural Overlap Before Drift Sets In
1. Over several sessions, an AI builds `ToolbarButton` in `stage-bars.pc` and `PanelActionBtn` in `right-panel.pc`.
2. Both render a `<button>` with nearly identical flex layout, icon sizing, hover background, radius, and transition, differing only by `padding: 6px` vs `padding: 8px`.
3. Workspace overlap analysis surfaces a clear diagnostic linking both components: *"High style overlap (86%, 7 shared declarations) between `ToolbarButton.root` and `PanelActionBtn.root` — consider extracting a shared mixin or reusing a common primitive."*
4. In Studio's Design Health panel, clicking the finding highlights both components and displays the shared vs. differing declarations side by side.
5. The user clicks **Ask AI to consolidate** (or refactors directly); both buttons converge onto one shared primitive/mixin.

### Flow 4 — Freeform Exploration on the Studio Canvas (Recovery / Non-Blocking Flow)
1. A human designer wants to experiment boldly with a new hero card look in Studio without worrying about token names yet.
2. They drag custom colors and tweak spacing directly in the Inspector/Canvas.
3. Even though the project runs in `strict` mode, the Stage keeps rendering smoothly at 60fps — zero blocking modal, zero blank canvas.
4. A quiet badge in the chrome shows `4 design-system warnings (strict)`.
5. When the designer likes the result, they open the Design Health popover:
   - Two values already match existing tokens → 1 click applies deterministic fixes.
   - Two new brand colors are intentional → 1 click promotes them into `theme.pc` (prompting for names or letting AI name them and generate `light` counterparts).
6. Health returns to `0`.

### Flow 5 — Adopting Strict Linting on an Existing Project (Ratchet Flow)
1. A team with 30 existing `.pc` files switches their project from `relaxed` to `strict`.
2. Running `check` reveals 142 findings: 65 deterministic exact-token/shorthand matches, 18 unused imports/tokens, and 59 legacy magic values/overlaps.
3. The user runs `check --fix` → 83 deterministic issues vanish cleanly in one pass.
4. For the remaining 59 legacy items, the user either:
   - Asks an AI agent to burn them down file by file, OR
   - Records a baseline so existing lines stay non-blocking while **any newly introduced violation immediately fails as an error**.

### Flow 6 — Handling a Legitimate One-Off Value (Recovery Flow)
1. A custom badge needs an optical `-1px` vertical nudge (`marginTop: -1px`) and a `1px solid` border.
2. Neither triggers a magic-value error because `0`, `±1px` hairlines/nudges, `100%`, `transparent`, and `currentColor` are built-in structural exemptions.
3. Later, a marketing hero banner uses a unique bespoke linear gradient that will never be reused elsewhere.
4. Because `explorations/**` or `marketing-hero.pc` is scoped in project config (or granted a targeted rule exception), the hero renders cleanly without weakening `strict` enforcement across the rest of the application UI.

---

## 4. Adversarial & Edge Scenarios

### 1. AI "Malicious Compliance" / Token Explosion
- **Scenario:** `no-magic-color` and `no-magic-spacing` are set to `error`. Rather than reusing existing tokens, a lazy AI dumps `token myRandomGray = #131317`, `token pad13 = 13px`, and `token gap7 = 7px` into `theme.pc` just to silence the linter.
- **Required Behavior:** Token discipline must work in concert with **near-duplicate token detection** (flagging `#131317` as perceptually colliding with `#121216`), **duplicate-value token checks**, and optional **scale / single-use token warnings** (warning when a brand-new spacing/color token in `theme.pc` is off-scale or only referenced once while a close neighbor already exists). Diagnostics must always present existing reusable tokens *first*.

### 2. Inline Allowance Abuse vs. Trapping AI Judgment
- **Scenario:** Two opposite failure modes exist:
  - *No escape hatch at all:* The linter flags a genuinely intentional optical tweak or bespoke hero treatment; the AI cannot satisfy strict mode honestly, so it either loops forever, breaks the visual craft, or pollutes `theme.pc` with throwaway tokens.
  - *Unrestricted blank ignores:* An AI lazily slaps `// ignore` everywhere without naming rules or reasons, silently rotting the design system.
- **Required Behavior:** Support targeted inline comment allowances that **require the exact rule name + a short reason**, disallow blanket/wildcard ignores, reject allowances on real compiler/type/graph errors, warn when an allowance becomes stale/unnecessary, surface active allowance counts clearly to the user, and allow projects to lock specific non-negotiable rules (e.g. `tokens-only-in`) against inline bypass if desired.

### 3. Circular / Oscillating Rule Conflicts (AI Fix-Loop Thrashing)
- **Scenario:** Rule A demands moving a token into `theme.pc`; Rule B complains the token in `theme.pc` is only used once; or Rule C tells the AI to extend a mixin, and after extending it, Rule D flags an override as redundant/conflicting, sending the AI into an infinite edit loop.
- **Required Behavior:** All rules must form a **strictly convergent hierarchy**. Applying any diagnostic's suggested fix must monotonically reduce total findings and never introduce a new finding from a sibling rule.

### 4. False-Positive Fatigue on Universal Structural Values
- **Scenario:** Rules flag `padding: 0`, `border: { width: 1px, ... }`, `width: 100%`, `height: auto`, `opacity: 0`, `opacity: 1`, `flexShrink: 0`, `lineHeight: 1.3`, `background: transparent`, `color: inherit`, `radius: 50%`, or `gridTemplateColumns: 1fr auto` as "magic numbers/colors".
- **Required Behavior:** Universal structural, reset, percentage-layout, and hairline values are exempted out of the box per property semantics (e.g., `0` and `1px` are structural on borders/hairlines, `0` and `100%` are structural on sizing, `transparent`/`inherit`/`currentColor` are structural on colors, unitless `flex`/`opacity: 0|1` are structural).

### 5. Legitimate Semantic Token Aliases vs. Accidental Duplicates
- **Scenario:** In dark mode, `theme.panelBorder` and `theme.inputBorder` both happen to be `#24242c`, **but** in `token variant light`, `panelBorder` is `#e2e8f0` while `inputBorder` is `#cbd5e1` — OR `theme.primaryBg` explicitly aliases `theme.accent` (`primaryBg: accent`).
- **Required Behavior:** Duplicate-token analysis must never flag:
  - Tokens that explicitly reference/alias another token (semantic aliasing is a *good* design-system pattern!), OR
  - Tokens that share a base value but diverge in at least one declared variant (`light`, `compact`, etc.).
  - It *should* flag two raw literals that are identical across all variants (e.g., `space2: 8px` and `space03: 8px` with identical values and no alias relationship).

### 6. Mixin & Style Overlap Noise on Trivial Layout Idioms
- **Scenario:** Half the components in a UI share `display: flex; alignItems: center; gap: theme.space02`. Naive set-overlap flags 400 "duplicate style" warnings for basic flex alignment!
- **Required Behavior:** Overlap detection must weight/filter out trivial 2–3 property layout primitives (`display`, `flexDirection`, `alignItems`, `justifyContent`, `gap`) unless they match an **explicitly declared mixin** or combine with distinctive visual styling (surface, border, radius, shadow, typography) crossing a meaningful similarity threshold.

### 7. Base vs. Variant Overrides vs. Dead Declarations
- **Scenario:** An element declares `background: theme.surface` in base `style {}` and `background: theme.surfaceHover` in `style variant hovered {}` — or extends `styles.cardSurface` and overrides `padding` for a compact variant.
- **Required Behavior:**
  - Same property declared twice in the **same** style block → flag as dead/shadowed declaration.
  - Same property re-declared in a variant or after `extends` with the **exact same value** → flag as redundant override.
  - Different value in a variant or deliberate single-property customization over a mixin → completely valid!

### 8. Compound, Nested, and Computed Values
- **Scenario:** Magic values hide inside compound expressions:
  - `shadow: { x: 0, y: 14px, blur: 36px, color: rgba(0, 0, 0, 0.62) }`
  - `border: { width: 1px, style: solid, color: #24242c }`
  - `padding: { x: 7px, y: theme.space02 }`
  - `top: calc(100% + 6px)`
  - `transition: background 90ms ease`
- **Required Behavior:** Token analysis inspects *inside* structured maps, lists, and CSS functions (extracting the `#24242c` inside `border`, the `rgba(...)` inside `shadow`, the `7px` inside `padding.x`, the `6px` inside `calc(...)`), while preserving property-specific semantics (not treating `100%` in `calc(100% + 6px)` as a magic spacing token, only the `6px`).

### 9. Multi-Target & Custom-Engine Workspaces
- **Scenario:** A single Dotwork project mixes `target any` token files, `target html` Studio UI components, `target swiftui` native views, and `target dotwork/skin` GPU scenes.
- **Required Behavior:**
  - HTML/CSS hygiene rules (semantic tags, CSS property checks, `aria-label`, `zIndex`) run **only** on `target html` documents.
  - Target-agnostic rules (token discipline, token placement, duplicate tokens, theme completeness, unused symbols, mixin reuse within the same target) apply cleanly across **every** target without leaking HTML assumptions into GPU or native targets.

### 10. Read-Only External Packages / Mounted Design Kits
- **Scenario:** A project imports a shared design kit package (`import "@company/kit/tokens.pc" as kit`).
- **Required Behavior:**
  - Tokens, mixins, and components exported by external packages are fully indexed as **suggested remedies** (e.g., *"Use `kit.space03`"* or *"Extend `kit.cardSurface`"*).
  - Lint diagnostics are **never** reported against read-only external package files themselves, so a consumer's strict build doesn't fail on third-party source code.

### 11. Mid-Keystroke Streaming Edits & Scale
- **Scenario:** A human is half-way through typing a `style` block, or an AI is streaming edits across a 300-file project.
- **Required Behavior:**
  - Syntax/parse errors suppress cascading downstream lint diagnostics in the broken file so the user isn't flooded with phantom "unused" or "invalid property" noise.
  - Workspace-wide overlap and drift checks remain responsive during live editing (never stalling typing, canvas interaction, or sub-second CLI checks).

---

## 5. Behavioral Quirks & Invariants

These are non-negotiable rules that every eventual design must uphold:

1. **Live Preview Never Bricks on Lint:** Lint findings — even at `error` severity — must **never** prevent Studio's live Stage from rendering a syntactically valid document.
2. **100% Deterministic & Mechanical:** Given the same workspace files and configuration, analysis always produces the exact same diagnostics in deterministic order across every surface. No probabilistic/LLM judgment ever lives inside the linter itself.
3. **Single Source of Truth Across Every Surface:** Studio, `pc-lsp`, `dotwork check`, `dotwork build`, and MCP tools always evaluate the exact same rule definitions, configuration knobs, and severities — never "green in Studio, red in CI" or vice versa.
4. **Monotonic Convergence (Zero Rule Wars):** Following a diagnostic's prescribed fix must strictly decrease the number of diagnostics and never bounce the user or AI into an opposing rule's error.
5. **Reuse-First Bias (Anti-Token-Bloat):** Whenever an existing token, mixin, or primitive can satisfy a violation (exact or perceptual near-match), diagnostics always recommend reusing it *before* suggesting creating anything new.
6. **Transparent, Justified `// pc-allow(...)` Exceptions (Never Blind Suppression, Never Trapped, Never Stripped):** Inline `// pc-allow(<rule>): <reason>` comments give humans and AI a clean escape hatch for real judgment calls, while requiring a specific rule + plain-language reason, surviving formatting/visual round-trips intact, auto-warning when stale, and remaining visible in audit/health summaries.
7. **Token-Aware Visual Editing:** Direct visual editing in Studio (color pickers, spacing controls, Inspector fields) works *with* the token rules — preferring token selection and 1-click promotion to the configured token file rather than fighting the user with instant errors.
8. **Target Isolation:** HTML/CSS lint rules never fire on non-HTML targets; target-agnostic core never assumes HTML/CSS semantics.
9. **Parse Errors Silence Cascading Lint Noise:** Incomplete or syntactically invalid files report their parse error cleanly without emitting misleading graph/lint fallout.
10. **Smooth Gradual Adoption:** Users can start with zero friction (`off` or `warn`), ratchet up altitude-by-altitude (`tokens`, `reuse/overlap`, `html/css`, `architecture`, `dead-code`), and enforce `error` strictly on new code without an all-or-nothing rewrite day one.
