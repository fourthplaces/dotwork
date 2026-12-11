# Architecture Spec — Automatic Accessibility, Rendered Readability & Studio Guardrails

> **Status:** Architecture Spec (Minimal Occam's-Razor Design).  
> **Design Homework:** [paperclip-accessibility-homework.md](./paperclip-accessibility-homework.md)  
> **Architectural Walls Verified:** Respects all 6 rules in `scripts/check-walls.mjs` (`paperclip` stays zero `dotwork-*` / zero HTML/CSS; `paperclip-html` stays dotwork-agnostic; `dotwork-runtime` stays zero I/O / zero GPU; zero CSS outside `libs/ui`; zero cross-designer imports).

---

## 1. Design Principle — Five Minimal Primitives

Every affordance, flow, adversarial scenario, and creative designer feature in [paperclip-accessibility-homework.md](./paperclip-accessibility-homework.md) reduces to **five orthogonal primitives** that extend infrastructure Dotwork already ships (`ALL_RULES`, `dotwork.toml`, `LintFinding` + `fixContext`, `emit_html_matrix_sheet`, `ChromeCdpPool`, `dotwork heal`, `session_brief`, and `ColorPickerControl`):

```mermaid
flowchart LR
  subgraph Core["1. Pure Rust Readability & Policy (paperclip)"]
    C1["color.rs: WCAG 2.1 + APCA-W3 + OKLCH Solver"]
    C2["config.rs: RuleMeta (speed/autoFix) + ContrastPolicy"]
    C3["heal.rs: Root-Cause & Workspace-Safe Token Planner"]
  end

  subgraph Oracle["2. Dual-Pass Rendered Oracle (paperclip-html + cli/server)"]
    O1["Pass A: Normal Render + DOM Rects + Computed Styles"]
    O2["Pass B: Clean-BG Capture (Hide Text/Icons Only, ~10ms)"]
    O3["Rust Patch Analyzer: P5/Median Contrast + Variance + Scrim Math"]
    O4["CDP Pseudo-States: :hover + :focus-visible Visibility"]
  end

  subgraph Sync["3. Single-Source Config Bridge (dotwork-server)"]
    S1["GET / PATCH /api/workspace/lint-config"]
    S2["Minimal-Delta dotwork.toml Writer + Live Re-Eval"]
  end

  subgraph Studio["4. Studio UI & Designer Lenses (libs/ui + libs/studio)"]
    U1["Guardrails Panel (Preset + Categories + Off/Warn/Error)"]
    U2["Stage Lenses (Readability Badges, Hotspots, Focus Map, Vision Sim)"]
    U3["ColorPicker Iso-Contrast Curve + Token Contrast Matrix"]
  end

  subgraph AI["5. Existing AI & CLI Loops (Zero New Wiring)"]
    A1["dotwork lint / verify / test / heal / MCP / session_brief"]
  end

  Core --> Oracle
  Core --> Sync
  Oracle --> Core
  Sync --> Studio
  Sync --> AI
  Oracle --> AI
  Oracle --> Studio
```

No third-party accessibility engines, no duplicate config files, no extra browser installs, and zero wall violations.

---

## 2. Primitive-by-Primitive Specification

### Primitive 1 — Perceptual Readability Math, Rules Metadata & Policy (`libs/rust/paperclip`)

**Files touched:**
- `libs/rust/paperclip/src/lint/color.rs`
- `libs/rust/paperclip/src/lint/config.rs`
- `libs/rust/paperclip/src/lint/rules.rs`
- `libs/rust/paperclip/src/lint/report.rs`
- `libs/rust/paperclip/src/lint/mod.rs`

#### 1.1 Perceptual Color & Solver Extensions (`color.rs`)
Keep `color.rs` 100% zero-dependency pure Rust (so it runs identically in CLI, LSP, server, and WASM):
- **`apca_contrast(fg: Rgba, bg: Rgba) -> f64`**: Implements the APCA-W3 (0.0.98G-4g) polarity-aware perceptual lightness contrast `Lc` (`-108.0..=106.0`), returning signed `Lc` so callers know light-on-dark vs. dark-on-light polarity.
- **`apca_min_lc(font_px: f64, font_weight: u16) -> f64`**: Standard APCA lookup table mapping `(fontSize, fontWeight)` → required `|Lc|` (e.g., `16px/400` → `Lc 60`, `14px/300` → `Lc 75`, `24px/700` → `Lc 45`, non-text UI → `Lc 45`).
- **`evaluate_readability(fg, bg, font_px, font_weight, policy) -> ReadabilityVerdict`**:
  - Computes both `wcag_ratio` and `apca_lc` and resolves **one unambiguous pass/fail verdict** per active `ContrastPolicy`:
    - `WcagAa` — strict WCAG 2.1 AA (`4.5:1` / `3.0:1` large).
    - `WcagAaPlusApca` *(default)* — must satisfy WCAG 2.1 AA **and** APCA perceptual floor for thin/small/dark-mode text; records `disagreement: Option<String>` whenever WCAG and APCA diverge so diagnostics explain both cleanly without contradicting themselves.
    - `Apca` — APCA-W3 size/weight-aware gate (allows vibrant brand buttons like bold white-on-orange when `|Lc|` passes).
    - `WcagAaa` — enhanced WCAG 2.1 AAA (`7.0:1` / `4.5:1` large).
- **`to_oklch(self) -> (f64, f64, f64)` & `from_oklch(l, c, h, a) -> Rgba`**: Exact Björn Ottosson OKLab/OKLCH round-trip with gamut clamping so lightness adjustments never shift perceived hue.
- **`solve_minimal_lightness(fg, bg, target) -> Option<Rgba>`**: Binary searches OKLCH `L` in both lighter and darker directions, picking the passing color with minimum perceptual ΔE from `fg` while preserving hue & chroma.
- **`solve_scrim_opacity(fg, bg_samples: &[Rgba], scrim_rgb: Rgba, target) -> Option<f64>`**: Binary searches minimum translucent dark/light scrim alpha (`0.0..=0.85`) needed behind text so every background patch in `bg_samples` passes `target` — directly powering the Scrim & Glass Sweet-Spot helper!

#### 1.2 Unified Rule Metadata & Accessibility Policy (`config.rs`)
Extend `RuleMeta` (zero breaking change to existing `dotwork.toml` files):
- Add `RuleCategory::Accessibility` (grouping existing a11y rules like `wcag-contrast`, `html-img-alt`, `html-focus-visible`, `html-icon-button-label`, `html-target-size`, `html-min-font-size`, `native-target-size`, `native-a11y-label`, `native-min-font-size` under one human-facing category while keeping `html`/`tokens` altitude aliases working).
- Add lightweight UI/steering-wheel metadata fields on `RuleMeta`:
  - `title: &'static str` — plain-English label for the Studio Guardrails panel (e.g., `"Text Contrast & Readability"`).
  - `speed: RuleSpeed` (`Instant` vs. `Visual`) — distinguishes sub-15ms static rules from rendered-pixel/layout rules in the same list.
  - `auto_fixable: bool` — indicates deterministic `--fix` / `heal` support.
- Register the new visual/accessibility rule IDs in `ALL_RULES` so they are first-class toggleable rules in `dotwork.toml`, CLI, MCP, and Studio:
  - `wcag-contrast` *(upgraded, `Instant`, `auto_fixable: true`)* — solid-on-solid static contrast across all theme variants + root-cause token grouping + `LintFix` token snap; marks complex surfaces (`gradient`, `translucent`, `image`, `mounted-engine`, `unknown-slot-bg`) as `deferredToVisual` in `DesignSystemReport`.
  - `a11y-rendered-contrast` *(`Visual`, `auto_fixable: true`)* — ground-truth pixel readability behind text over gradients, glass, images, shaders, cross-component slots, and `:hover` states.
  - `a11y-nontext-contrast` *(`Visual`, `auto_fixable: true`)* — standalone SVG icons, input/control borders, toggles, and dividers (`>= 3.0:1` against rendered surroundings).
  - `a11y-focus-ring-visible` *(`Visual`, `auto_fixable: true`)* — verifies `:focus-visible` produces an unclipped, `>= 3.0:1` visible indicator on interactive elements.
  - `a11y-accessible-name` *(`Visual`, `auto_fixable: false`)* — verifies every rendered interactive control has a non-empty computed accessible name.
  - `a11y-placeholder-contrast` *(`Visual`, `auto_fixable: true`)* — verifies input `::placeholder` readability.
  - `a11y-reduced-motion` *(`Instant`, `auto_fixable: false`)* — warns/errors when a component authors non-trivial animations/transitions without reduced-motion awareness.
  - *(Also register existing visual layout oracle checks — `visual-horizontal-overflow`, `visual-text-clipping`, `visual-touch-target` — as `Visual` rules in `ALL_RULES` so every single Paperclip/Dotwork guardrail lives in one unified Steering Wheel!)*
- Add two tiny knobs on `LintConfig`:
  - `contrast_policy: ContrastPolicy` (default `WcagAaPlusApca`).
  - `protected_brand_tokens: Vec<String>` (tokens auto-heal will never mutate as surfaces; defaults to adjusting foreground first anyway).

#### 1.3 Root-Cause Grouping & Accessibility Summary (`rules.rs`, `report.rs`)
- In `check_static_wcag_contrast`:
  - Instead of emitting 20 separate findings when `(fg_token, bg_token, theme_variant)` fails across 20 elements, group findings by `(fg_token_id, bg_token_id, theme_variant)` when both sides are tokens, emitting **1 root-cause finding** pointing at the token definition (with `related` spans listing sample call sites + `affectedCount` in `fix_context`).
  - Skip WCAG-exempt elements automatically (`disabled` / `aria-disabled="true"` / `variant disabled`, `aria-hidden="true"`, `sr-only` pattern).
  - Populate `fix_context` with top 3 passing workspace tokens in the same semantic family (ranked by ΔE hue/lightness closeness) + exact OKLCH lightness target.
- Extend `DesignSystemReport` with an `accessibility: AccessibilitySummary` struct (`staticPairsChecked`, `staticPairsPassed`, `deferredComplexSurfaces`, `renderedNodesChecked`, `renderedNodesPassed`, `autoHealedCount`, `worstPairs`).

---

### Primitive 2 — Two-Pass Rendered Pixel & Interactive State Oracle (`paperclip-html`, `dotwork-cli`, `dotwork-server`)

**Files touched:**
- `libs/rust/paperclip-html/src/css.rs` (`emit_html_matrix_sheet` DOM collector)
- `libs/rust/dotwork-cli/src/visual_matrix.rs` (Rust pixel analyzer + annotated contact sheet)
- `libs/rust/dotwork-server/src/cdp_pool.rs` (warm CDP Pass A + Pass B + pseudo-state capture)
- `libs/rust/dotwork-server/src/mcp.rs` (merge rendered findings into `dotwork_verify` JSON + PNG)

#### 2.1 Why Dual-Pass Clean-Background Capture Solves Every Screenshot Trap
A single screenshot cannot cleanly separate anti-aliased glyph pixels from the background behind them. Instead, we exploit the fact that Chrome CDP is *already* rendering the matrix sheet:

1. **Settle Animations Deterministically:** Before Pass A, inject a deterministic settle step (`document.fonts.ready`, pause/seek CSS entrance animations to `finish()` so `opacity: 0` fade-ins never falsely fail, hide blinking carets).
2. **Pass A (Normal Render + DOM Geometry Extraction):**
   - Capture the normal tile PNG (already done today for contact sheets & snapshot diffs!).
   - Inside `#dw-matrix-report`, extract a compact `a11yNodes[]` inventory for each tile:
     - For every visible text node (skipping `display: none`, `visibility: hidden`, effective `opacity == 0`, `aria-hidden="true"`, `disabled`, and `sr-only` 1×1 clip boxes):
       - Per-line client rects via `Range.getClientRects()` (handles multi-line wrapping across split backgrounds!), mapped to sheet pixel coordinates + `data-pc-id` + computed `color`, `fontSize`, `fontWeight`, effective ancestor `opacity`, `textShadow` flag, `backgroundClip: text` flag, and whether background is provably solid-opaque vs. complex (`complexBg: true` when any ancestor/underlay has gradient, image, `backdrop-filter`, `mix-blend-mode`, `canvas`/`svg` sibling beneath via `elementsFromPoint`, or alpha `< 0.995`).
     - For every visible interactive element (`button`, `a[href]`, `input`, `select`, `textarea`, `[role=button|tab|menuitem|checkbox|switch]`):
       - Computed accessible name (textContent / `aria-label` / `aria-labelledby` / `<label>` / `title`), border rect + border color, and whether it is focusable.
     - For standalone `<svg>` icons (without adjacent text inside a button/control): bounding rect + primary fill/stroke color.
     - For inputs with `placeholder`: computed `getComputedStyle(el, '::placeholder').color` + input text rect.
3. **Pass B (Clean-Background Capture — Conditional & ~10ms):**
   - **Fast-path skip:** If a tile has zero `complexBg` nodes and zero non-text/gradient-text checks, **skip Pass B completely (0ms overhead)** — pure DOM compositing computes exact contrast in Rust directly from Pass A's computed styles!
   - When `complexBg` nodes exist (gradients, glass blur, images, custom Dotwork shaders/brushwork canvases):
     - Toggle one CSS class `.__dw_a11y_hide_fg` on the iframe document (`color: transparent !important; -webkit-text-fill-color: transparent !important; text-shadow: none !important; caret-color: transparent !important;` and hide target `<svg>` strokes/fills). All backgrounds, gradients, images, blurred glass panels, and mounted shader canvases remain pixel-for-pixel intact!
     - Wait 1 animation frame (`requestAnimationFrame`) and capture the Clean-BG PNG via CDP `Page.captureScreenshot`.
     - For animated custom engines (`#dw-engine-report` mounted count > 0), optionally capture 1 extra mid-cycle frame (`t = 0.0`, `t = 1.5s` via engine deterministic tick when supported) to flag time-varying background hotspots.
4. **Pure-Rust Spatial Patch Analyzer (`visual_matrix.rs` / shared helper):**
   - For each text line rect in Pass B's Clean-BG PNG:
     - Partition the rect into small local patches (e.g., `8×8px` grid, minimum 1 patch) and average each patch's RGB to eliminate 1px noise/sparkles.
     - Compute `evaluate_readability(effective_fg, patch_bg, font_px, font_weight, policy)` for every patch.
     - Extract **P5 worst-case patch** (5th-percentile lowest contrast, plus its `(x, y)` hotspot coordinate!) and **median patch**, plus **luminance spread** (`max_L - min_L` across patches).
     - If `textShadow` is present and Pass A shows a strong halo immediately surrounding glyphs (computed from Pass A vs. Pass B luminance delta in the glyph band), credit the effective halo contrast so readable shadowed hero headlines aren't falsely flagged.
     - **Classify the remedy cleanly:**
       - `luminance_spread < 0.25` (uniformly too light or too dark) → **Color/Token Healable** (run `find_passing_tokens` / `solve_minimal_lightness`).
       - `luminance_spread >= 0.25` (background spans both bright & dark behind the same text, e.g., busy photo or bright shader corner) → **Creative Scrim/Plate Escalation** (run `solve_scrim_opacity` to give the AI/designer the exact dark/light scrim alpha needed + return the hotspot box coordinates!).
5. **Interactive `:hover` & `:focus-visible` Verification (CDP `CSS.forcePseudoState`):**
   - On up to `N` unique interactive controls per component (deduplicated by `data-pc-id`), force `:focus-visible` via CDP, capture the clipped crop around the control, and verify:
     - The rendered outline/ring pixels changed vs. Pass A (not clipped away by ancestor `overflow: hidden`!), AND
     - The ring color achieves `>= 3.0:1` contrast against adjacent pixels.
   - Similarly verify `:hover` contrast when a component defines `:hover` style rules.
6. **Annotated Visual Contact Sheet:**
   - When any tile has rendered a11y failures, draw crisp subtle outlines + worst-patch hotspot markers + `2.9 FAIL` pill badges directly onto the verification PNG (reusing our existing `image` crate!) so both humans and multimodal AI agents *immediately see* what failed.

---

### Primitive 3 — Unified Token-Safe Accessibility Self-Healer (`paperclip::lint::heal` + `dotwork heal` + `dotwork verify --fix`)

**Files touched:**
- `libs/rust/paperclip/src/lint/heal.rs` *(new pure-Rust planner, ~300 LOC)*
- `libs/rust/dotwork-cli/src/heal_cmd.rs` (wire rendered a11y healing alongside existing layout/touch-target healing)
- `libs/rust/dotwork-cli/src/agent_cmd.rs` (propagate safe a11y fixes in `execute_verify_local(..., auto_fix=true)`)

#### Deterministic Fix Hierarchy (Mathematically Oscillation-Free)
Given a workspace `PcGraph`, active `LintConfig`, and any static or rendered accessibility findings:

1. **Step 1 — Existing Sibling Token Snap (Preferred, Safe Everywhere):**
   - Look up all color tokens in the workspace's `TokenFile` whose semantic prefix matches the current property/token family (e.g., `text*` / `ink*` / `fg*` for `color`), or fallback to same-hue tokens within `ΔH <= 25°`.
   - Filter to tokens that **pass** `evaluate_readability` in *every* active theme variant where this element appears.
   - Pick the token with minimum perceptual ΔE to the original color → emit a `LintFix` replacing the token reference.
   - *Why zero oscillation:* Replacing a token with another canonical workspace token ALWAYS satisfies `no-magic-color` and `property_tokens`.
2. **Step 2 — Root-Cause Theme Token Lightness Nudge (When a Token Pair Fails Globally):**
   - Triggered when a failing `(fg_token, bg_token, theme_variant)` is grouped at root cause, `fg_token` is not in `protected_brand_tokens`, and no existing sibling token fits.
   - Compute `candidate = solve_minimal_lightness(fg, bg, policy)` in OKLCH.
   - **Whole-Workspace Safety Check:** Scan every other usage of `fg_token` across the entire `PcGraph` in that theme variant. Apply the single token-definition edit in `tokens.pc` **only if zero other surfaces regress**.
3. **Step 3 — Local Literal OKLCH Lightness Nudge (Only When Allowed by Policy):**
   - Triggered ONLY when the element already uses a raw color literal AND `no-magic-color` is `Off` or `Warn` (never when `no-magic-color` is `Error` — eliminating any possibility of lint/heal oscillation!).
4. **Step 4 — Safe Mechanical Interactive Fixes:**
   - Missing `type="button"` on `<button>` inside non-form context.
   - Missing `:focus-visible` style when the workspace defines a canonical focus-ring mixin/token (adds `style ":focus-visible" { extends: <focusMixin> }` or `outline: 2px solid <focusToken>`).
   - Undersized touch target (`minHeight: 44px` on mobile / `24px` desktop, reusing `heal_cmd.rs`'s existing AST patcher).
5. **Step 5 — Creative Judgment Escalation (No Silent Mutation):**
   - High-variance background (scrim/plate needed), brand-protected surface where neither white nor black text passes, missing semantic `alt` text or `aria-label` copy, or cross-surface token conflict → leave untouched, emit pinpoint diagnostic with ranked options (`passingTokens`, `recommendedScrim`, `hotspotRect`) so the AI fixes it in 1 turn.
6. **Transparent Audit Trail:**
   - Every applied fix emits a structured `HealedChange { file, line, ruleId, before, after, beforeScore, afterScore, rationale }` returned in CLI/MCP JSON and shown as an undoable summary in Studio.

---

### Primitive 4 — Single-Source `dotwork.toml` Rules Bridge (`dotwork-server`)

**Files touched:**
- `libs/rust/dotwork-server/src/routes/lint_config.rs` *(new lightweight route module, ~180 LOC)*
- `libs/rust/dotwork-server/src/sessions/pc_live.rs` (reload `LintConfig` on `dotwork.toml` change + broadcast live counts)

#### API Contract (Zero Duplicate State)
- **`GET /api/workspace/lint-config`**
  - Loads current `dotwork.toml` via `DotworkProjectConfig::load`, joins with `paperclip::ALL_RULES` + current live session findings, and returns:
    - `preset` (`off | relaxed | recommended | strict`)
    - `contrastPolicy` (`wcag-aa | wcag-aa+apca | apca | wcag-aaa`)
    - `categories[]` (each with `id`, `title`, `errorCount`, `warnCount`, `autoFixableCount`, and `rules[]` carrying `id`, `title`, `description`, `speed: "instant" | "visual"`, `autoFixable`, `defaultLevelForPreset`, `effectiveLevel`, `isOverridden`, `liveCount`)
    - `activeAllowances[]`
- **`PATCH /api/workspace/lint-config`**
  - Accepts partial updates (`preset`, `contrastPolicy`, `rules: { [ruleId]: "off" | "warn" | "error" | null }`).
  - Uses format-preserving TOML editing (`toml_edit`, or minimal section rewrite keeping unrelated sections/comments intact) to write **only non-default rule overrides** into `[paperclip.lint]` in `dotwork.toml`.
  - Triggers immediate live Paperclip re-evaluation over WS → Studio canvas updates instantly AND the next `session_brief`, `designer_turn`, `dotwork_verify`, CLI `dotwork lint`, and LSP automatically enforce the new toggles!
- **`POST /api/workspace/lint-heal`**
  - Runs Primitive 3 on the active file (or single finding ID) and returns the clean AST patch + `HealedChange[]` summary so Studio can apply it through its normal undoable edit pipeline (Cmd+Z works cleanly!).

---

### Primitive 5 — Project Settings Modal (`⌘,`), `⌘/` Spotlight Knobs & Quiet Color Curve (`libs/ui` + `libs/studio`)

> **Zero-Chrome, Zero-Issues Principle:** AI Standards are project-level defaults you set once and rarely touch. They do **not** take a permanent Right Panel tab or clutter the Stage with badges or floating bars. Their primary home is **`Project Settings` (`⌘,`) → `AI Standards`**, with instant keyboard toggling via **`⌘/` Spotlight Quick Find** (and clicking `dotwork.toml`).

**Files touched:**
- `libs/ui/src/studio-cleanroom.dotproj/pc/w09-guardrails-and-a11y.pc` *(canonical 4-artboard cleanroom design)*
- `libs/ui/src/views/modals/ProjectSettingsModal.tsx` *(add `AI Standards` as 4th nav item alongside `Appearance`, `Targets`, `Live Room`)*
- `libs/ui/src/views/modals/QuickFindModal.tsx` *(index active AI Standards knobs & optional Vision/Focus preview lenses in `⌘/` Spotlight)*
- `libs/ui/src/views/panels/ColorPickerControl.tsx` *(quiet dashed `AA+` safe curve + harmonious workspace tokens when editing a color)*

#### 5.1 Project Settings → `AI Standards` (`⌘,`) & `⌘/` Spotlight Quick-Toggle
- **`Project Settings` modal (`⌘,`):** Adds **`AI Standards`** to the existing left nav (`Appearance`, `Targets`, `Live Room`, `AI Standards`). Shows Posture (`Freeform | Crafted | Strict`), Readability (`Off | AA | AA+ | AAA`), and tactile `KitSwitch` knobs for Media & Shader Scrims, Focus & Tap Ergonomics, Optical Craft, Tokens/No-Emoji/Real-Copy, and Long-Text/RTL Stress — with a `"View TOML"` toggle synced directly to `dotwork.toml`.
- **`⌘/` Spotlight Quick Find:** Searching `"standards"`, `"contrast"`, `"accessibility"`, `"radii"`, or `"protanopia"` surfaces direct inline toggle rows (e.g., `Readability Standard · AA+`, `↵` to cycle) plus `Open All AI Standards... (⌘,)` — zero mouse hunting.
- **Invisible Enforcement Loop:** All static checks, dual-pass rendered pixel checks, scrim-opacity math, and deterministic token healing run silently inside the AI's own verify/heal pipeline (`dotwork_verify` / `session_brief` / `designer_turn`). When an explicit user prompt conflicts with a knob, the AI asks in one natural conversational line (`"Keep Crisp"` vs. `"Soften Here"`).

#### 5.2 Everyday Canvas Stays Pure
- No permanent Standards tab in the Right Panel, no permanent floating readability bar on the Stage.
- The only quiet in-context aid is the subtle dashed `AA+` curve tucked inside the Color Picker popover when manually picking a color, plus on-demand Vision/Focus preview lenses invoked from `⌘/` Spotlight or the View menu.

---

## 3. Traceability Matrix (Homework → Architecture)

Every hard scenario and invariant from [paperclip-accessibility-homework.md](./paperclip-accessibility-homework.md) maps to an exact mechanism:

| Homework Scenario / Invariant | Exact Mechanism |
|---|---|
| **Anti-aliased glyph contamination** (Scenario #1, Invariant #6) | Dual-pass Clean-BG capture (`__dw_a11y_hide_fg`) measures unobstructed background pixels behind each `Range.getClientRects()` line box. |
| **Busy photos / gradients / hotspots** (Scenario #2) | `8×8px` spatial patch grid → P5 worst-patch + median + luminance spread separates color-fixable vs. scrim-needed (with `solve_scrim_opacity`). |
| **Animated shaders & fade-in entrance states** (Scenario #3, Invariant #9) | Deterministic animation settle (`finish()` + `fonts.ready`) before Pass A; optional second frame sample on mounted custom engines. |
| **Glass blur, translucency, ancestor `opacity`, `mix-blend-mode`** (Scenario #4) | Final composited Pass B pixels capture true blurred/blended background; DOM walk multiplies ancestor opacities into effective foreground. |
| **Gradient text, SVG icons, variable weights** (Scenario #5) | `background-clip: text` sampled from Pass A vs. Pass B diff; SVG `fill`/`stroke` checked at `>= 3:1`; APCA lookup uses rendered `(fontSize, fontWeight)`. |
| **WCAG 2.1 vs. APCA disagreement** (Scenario #6, Invariant #3) | Single `ContrastPolicy` enum (`WcagAaPlusApca` default) produces one unambiguous verdict + explains divergence cleanly in `fixContext`. |
| **Cross-surface token ripple** (Scenario #7, Invariant #5) | Primitive 3 simulates every workspace usage of a candidate token edit in `PcGraph` before allowing a root-cause `tokens.pc` fix. |
| **Auto-heal vs. `no-magic-color` oscillation** (Scenario #8, Invariant #1) | Strict hierarchy: existing token snap first; local literal nudge is **forbidden** whenever `no-magic-color` is `Error`. |
| **`sr-only`, `disabled`, `aria-hidden` false positives** (Scenario #9, Invariant #6) | Explicit DOM + AST exemption filter (`sr-only` 1×1 clip detection, `disabled`, `aria-disabled`, `aria-hidden`, `opacity: 0`). |
| **Placeholders & multi-line wrapping** (Scenario #10) | `::placeholder` computed style extraction + per-line `Range.getClientRects()` sampling. |
| **Inner-loop latency at scale** (Scenario #12) | Fast-path skips Pass B (0ms) on solid-color tiles; warm `ChromeCdpPool` runs Pass B in ~10–25ms only on complex surfaces; deduplicates identical token pairs. |
| **Clipped or invisible focus rings** (Scenario #13, Invariant #8) | CDP `CSS.forcePseudoState(":focus-visible")` verifies actual rendered pixel delta around element AND `>= 3:1` ring contrast. |
| **Root-cause grouping over error spam** (Invariant #4) | Static + rendered findings grouped by `(fg_token, bg_token, theme_variant)` with `affectedCount` and sample `related` spans. |
| **Honest coverage reporting** (Invariant #7) | `AccessibilitySummary` explicitly separates `staticPairsChecked` vs. `deferredComplexSurfaces` vs. `renderedNodesChecked`. |
| **Zero drift between Studio UI & `dotwork.toml`** (Invariant #12) | `PATCH /api/workspace/lint-config` writes minimal non-default deltas to `dotwork.toml` and broadcasts reload; external file edits flow back over WS. |
| **Reversibility & live preview safety** (Invariants #10, #11) | Studio applies fixes through standard undoable edits with `HealedChange[]` summary; lint errors never block Stage rendering. |

---

## 4. Phased Implementation Plan (4 Clean Waves)

Each wave ships end-to-end value independently and passes `pnpm check:all`:

| Wave | Scope | Concrete User Value Unlocked |
|---|---|---|
| **Wave 1 — Perceptual Core & Token-Safe Static Heal** | `paperclip/src/lint/{color,config,rules,report,heal}.rs` + `dotwork-cli/{lint_cmd,agent_cmd}.rs` | APCA-W3 + OKLCH solver, `ContrastPolicy`, `RuleCategory::Accessibility`, `RuleMeta` (`title`/`speed`/`auto_fixable`), root-cause token grouping, and oscillation-free deterministic `--fix` for solid contrast across themes. |
| **Wave 2 — Dual-Pass Rendered Pixel Oracle & `dotwork heal`** | `paperclip-html/src/css.rs` + `dotwork-cli/{visual_matrix,heal_cmd}.rs` + `dotwork-server/{cdp_pool,mcp}.rs` | Clean-BG Pass B pixel contrast over gradients/glass/images/shaders, non-text icon/border contrast, `:hover`/`:focus-visible` CDP visibility checks, computed accessible names, Scrim Sweet-Spot math, and annotated verification PNGs. |
| **Wave 3 — Unified `dotwork.toml` API & Studio "AI Standards" Panel** | `dotwork-server/src/routes/lint_config.rs` + `libs/ui/.../AiStandardsPanel` + `libs/studio` wiring | Calm, zero-issues Studio Standards tab (posture bar, `Off \| AA \| AA+ \| AAA` readability dial, tactile switches for scrims, focus, optical craft, tokens & restraint) synced silently to `dotwork.toml` and picked up automatically by every AI turn. |
| **Wave 4 — Quiet Positive Creative Aids** | `ColorPickerControl.tsx` + `Stage.tsx` preview lenses | Subtle dashed `AA+` safe-contrast curve inside the Color Picker (`Snap to Curve` + harmonious tokens) and optional Vision Simulation (`Protanopia`, `Deuteranopia`, `Low-Vision Blur`) + Focus Path preview lenses on the Stage. |
