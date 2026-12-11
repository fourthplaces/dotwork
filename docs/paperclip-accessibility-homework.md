# Design Homework — Automatic Accessibility & Visual Readability in Paperclip + Dotwork

> **Status:** Design Homework — Approved & Updated with Studio Rules UI + Designer Superpowers.  
> **Architecture Spec:** [paperclip-accessibility-architecture.md](./paperclip-accessibility-architecture.md)  
> **Scope:** Making accessibility and visual readability feel *automatic* across Paperclip (`.pc`) and Dotwork — combining a unified, toggleable **Rules & Guardrails UI** backed by `dotwork.toml`, instant static guardrails, ground-truth rendered readability verification (including over gradients, glass, images, and custom Dotwork engines/shaders), token-preserving self-healing, designer-first creative tools, and pinpoint single-turn AI diagnostics.

---

## 1. Problem & Non-Goals

### The Real User Job (The "Magic Moment")
Today, accessibility is almost always a painful afterthought — an audit run at the end of a sprint that produces a wall of cryptic warnings nobody wants to fix, especially when an AI coding agent is iterating on screens at high speed.

Paperclip and Dotwork are uniquely positioned to flip this completely: because Paperclip owns the declarative UI structure, design tokens, themes, variants, and component graph — and Dotwork can actually render every component across its themes, viewports, and visual surfaces — **accessibility can happen automatically as part of authoring and verifying UI**, rather than as a separate manual discipline.

Specifically, this unlocks four concrete user jobs:

1. **Catching the readability failures static CSS math can never see.**
   - Paperclip already catches basic static contrast mistakes when solid text sits directly on a solid opaque background.
   - Real modern UIs rarely stay that simple. Readability routinely breaks on **gradients**, **frosted glass / translucent overlays**, **hero photographs**, **live Dotwork shaders / brushwork / custom engine canvases**, **ancestor opacity**, **cross-component slot compositions** (where the background comes from a parent card or banner in another file), and **interactive states** (`:hover`, `:focus-visible`, active tabs, selected rows).
   - Non-text UI cues — **focus rings, input borders, toggle tracks, dividers, and standalone icons** — routinely vanish in dark mode or on tinted surfaces even when body text passes.
2. **Matching how human eyes actually read (especially in dark mode and modern typography).**
   - Classic WCAG 2.1 contrast ratios alone have well-known blind spots: they routinely misjudge dark-mode pairs (flagging crisp white text on vibrant orange/blue buttons while approving muddy dark-on-colored pairs) and ignore **font weight** and subtle size gradations (a `14px` light/thin weight can be unreadable at a ratio where bold text is effortless).
   - Pairing **WCAG 2.1 AA** (standard compliance baseline) with **APCA perceptual readability** (polarity-, size-, and weight-aware legibility) lets Paperclip tell the truth about whether real humans can comfortably read the UI *and* whether it meets industry accessibility standards.
3. **Fixing mechanical failures automatically without nagging the AI — and yelling crisply only when creative judgment is needed.**
   - If a label uses a muted token that sits at `3.8:1` when the workspace already has an accessible sibling token at `5.4:1`, burning an AI round-trip (or human attention) just to swap tokens is pure friction. Paperclip should be able to heal mechanical accessibility gaps deterministically while staying faithful to the project's own design tokens.
   - Conversely, when text sits over a busy photograph or bright gradient corner where *no* single text color solves readability cleanly, automatic mutation would wreck the design. There, the verifier should **yell clearly at the AI/author** with exact visual proof and concrete creative remedies (add a protective scrim, subtle backdrop plate, or reposition the caption).
4. **Closing the loop between visual readability and core interactive accessibility.**
   - Readable pixels mean little if a keyboard user can't see focus, a screen reader hears an unlabeled icon button, or a mobile user can't tap a 24px target. Unifying visual readability with core interactive accessibility (accessible names, visible focus rings, touch targets, semantic controls, keyboard reachability, readable font sizes, and reflow under zoom) makes "passing `dotwork verify`" genuinely mean "this UI is accessible."

### Explicit Non-Goals (v1)
- **Not a full legal compliance certification suite (WCAG AAA / Section 508 / EN 301 549):** v1 targets practical, high-signal AA + perceptual readability + core interactive accessibility, not exhaustive legal auditing of cognitive reading level, captions/audio descriptions for video, or full-page multi-route user journeys.
- **Not an arbitrary host-app JavaScript or screen-reader flow simulator:** Dynamic application behavior written in React/Swift/Kotlin (e.g., complex roving-tabindex focus management, async announcement timing, form validation state machines) belongs to host app testing; Paperclip owns component- and screen-level declarative UI accessibility and rendered readability.
- **Not a silent brand-palette rewriter:** Auto-healing must never silently invent random off-brand colors or override deliberate visual aesthetics without preserving the design system's tokens/hue or respecting explicit opt-outs.
- **Not blocking live creative iteration on the Studio canvas:** Accessibility errors govern validation gates (`lint`, `verify`, `test`, CI, and agent completion), never preventing Studio from rendering a work-in-progress design.
- **Not pixel-rendered verification for native SwiftUI / Jetpack Compose in v1:** Web/HTML + mounted Dotwork visual surfaces get full pixel-level rendered readability in v1; SwiftUI and Compose continue to receive static token-contrast and platform-native accessibility guardrails (touch targets, labels, minimum font sizes) with a clear path to rendered native checks later.

---

## 2. Required User Affordances

Every capability below is phrased strictly in plain user-visible terms (for both human designers/developers and AI coding agents).

### Family A — Two-Speed Automatic Checking (Instant Static + Ground-Truth Rendered)
1. **Instant Static Accessibility Feedback (Zero Wait While Authoring):**
   - During rapid edits, linting, and IDE feedback, Paperclip immediately flags everything knowable without rendering: solid-on-solid contrast across all declared theme variants, missing accessible labels/alt text, clickable non-interactive elements, missing `:focus-visible` styling, nested interactive controls, tiny font sizes, undersized fixed interactive controls, and native iOS/Android accessibility rules.
   - When a text or UI element sits on a complex surface that static analysis cannot truthfully evaluate (gradient, translucent glass, background image, custom shader/engine canvas, inherited slot background), static analysis **does not silently pass it** — it marks it as requiring rendered visual verification.
2. **Ground-Truth Rendered Readability Verification (Actual Pixels Behind Every Element):**
   - During verification/testing across the component's theme, variant, and viewport matrix, Dotwork measures readability against what is **actually visible behind each element on screen** — automatically accounting for:
     - Solid backgrounds inherited across arbitrary component/slot compositions.
     - Linear, radial, and conic gradients.
     - Translucent surfaces, ancestor opacity, layered overlays, and blurred glass (`backdrop-filter`).
     - Background images, `<img>` layers beneath text, and mounted Dotwork custom engines / brushwork / shader canvases.
     - Pseudo-states and interactive variants (`:hover`, `:focus-visible`, active/selected states).
3. **Dual Readability Verdicts (WCAG 2.1 AA + APCA Perceptual Readability):**
   - Every text readability check understands **effective rendered font size and font weight** and evaluates readability with both:
     - **WCAG 2.1 AA** (`>= 4.5:1` normal text, `>= 3.0:1` large text) for universal compliance clarity.
     - **APCA perceptual lightness contrast** (polarity-aware, size/weight-aware) to catch thin/small dark-mode illegibility and avoid false alarms where WCAG disagrees with human vision.
   - Users and projects can choose their policy posture (e.g., standard WCAG AA, AA + APCA perceptual guard, or strict AAA) with one clear, unambiguous pass/fail outcome per element.
4. **Non-Text UI Readability Verification:**
   - Standalone icons (SVG / icon glyphs), interactive control boundaries (inputs, checkboxes, switches, buttons with outlines), and visible **keyboard focus rings** (`:focus-visible`) are checked for visual discernibility against their actual rendered surroundings (`>= 3:1` non-text contrast or equivalent perceptual threshold).
5. **Rendered Interactive Accessibility Audit:**
   - Alongside visual readability, rendered verification confirms real runtime accessibility properties:
     - Every interactive control has a non-empty **computed accessible name** (from visible text, label association, `aria-label`, or `aria-labelledby`).
     - Keyboard-focusable controls actually display a **visually distinct focus state** when focused (not merely having a CSS rule that happens to match the background color!).
     - Interactive controls meet **rendered touch/pointer target dimensions** across mobile and desktop viewports.
     - Text remains legible and unclipped under **dynamic text zoom / narrow viewports**.
     - Heading hierarchy and landmark roles inside page-level compositions are sane (no skipped heading jumps or unlabeled duplicate landmarks when authoring pages).

### Family B — Token-Preserving Self-Healing ("Accessibility Just Happens")
6. **One-Pass Deterministic Self-Healing (`--fix` / `heal`):**
   - When an accessibility failure has a clear, safe, design-faithful fix, Paperclip can fix it automatically without needing an AI turn:
     - **Existing Token Snap (First Choice):** If the workspace's own token set already contains an accessible token in the same semantic family / similar hue (e.g., swapping `theme.textMuted` → `theme.textSecondary` on a tinted surface), prefer snapping to that existing token.
     - **Root-Cause Token Fix:** When a token pair fails consistently across a theme (e.g., `theme.textMuted` on `theme.surface` in `light` mode), propose/apply a minimal lightness adjustment on the **token definition for that theme variant** — preserving hue and chroma — *only if* doing so introduces zero contrast regressions on any other component using that token.
     - **Minimal Local Lightness Nudge (When Untokenized / Relaxed Mode):** When a project does not enforce strict tokens (or a component uses a local literal), minimally nudge lightness along the same hue until readability passes.
     - **Mechanical Interactive Fixes:** Deterministically fill safe omissions (e.g., `type="button"` on non-submit `<button>`, applying the workspace's canonical focus-ring mixin/style when missing, expanding undersized interactive hit targets without distorting visual proportions).
7. **Smart Boundary Between Auto-Heal and Creative Judgment:**
   - Paperclip knows when **not** to touch colors automatically:
     - Text over a busy image, high-variance gradient, or animated shader/canvas (where the real design fix is a scrim, backdrop plate, shadow, or layout move).
     - Brand-locked accent buttons where changing the background or foreground would violate brand guidelines unless an approved token exists.
     - Ambiguous missing semantic copy (e.g., an image missing meaningful `alt` text, or an icon button whose accessible name requires human/AI understanding of its action).
   - In all creative-judgment cases, Paperclip leaves the visual styling untouched and emits a crisp, single-turn diagnostic telling the AI/author *why* it could not be auto-healed and listing concrete design options.
8. **Transparent Change Summary & One-Step Undo:**
   - Whenever auto-heal modifies anything, it reports a clear before/after summary for every change (element/token touched, old value → new value, old contrast → new contrast, affected themes) so humans can inspect or revert cleanly.

### Family C — Single-Turn Actionable Diagnostics & Visual Proof
9. **Pinpoint Source-Mapped Payloads (Built for AI Agents & Humans):**
   - Every accessibility finding maps straight back to the `.pc` source file, line, column, component, element, and active theme/variant/state — never dumping raw generated HTML/CSS selectors that the author has to reverse-engineer.
   - Each finding includes pre-joined single-turn fix context:
     - What failed (e.g., rendered text contrast, focus ring contrast, missing accessible name).
     - Measured readability (WCAG ratio + APCA score, required target, font size/weight, and — for complex backgrounds — worst-region vs. typical-region readability).
     - What sits behind the element (solid token, gradient range, translucent layer, image, or mounted custom engine name).
     - Ranked concrete remedies: top 1–3 existing passing workspace tokens (with their resulting readability scores and perceptual closeness), or exact creative recommendations (e.g., "add a dark scrim behind text — background spans luminance from dark to bright").
10. **Visual Failure Callouts & Studio Inspection:**
    - On verification contact sheets and in Studio's accessibility view, failing elements are visually outlined with their measured readability badge and worst-contrast spot highlighted (e.g., the bright cloud behind white headline text), so humans and multimodal agents immediately *see* the problem without guessing.
    - Humans in Studio can toggle an accessibility inspection lens (contrast badges, focus-order preview, color-vision deficiency preview) and apply a suggested token fix with one click.

### Family D — Design Intent, Exemptions, Policy Knobs & Report Card
11. **WCAG-Faithful Automatic Exemptions:**
    - Disabled controls (`disabled`, `aria-disabled="true"`, `variant disabled`), purely decorative / `aria-hidden="true"` elements, visually hidden screen-reader-only text (`sr-only`), and explicitly marked brand logotypes do not trigger bogus readability errors.
12. **Graduated Policy Knobs & Audited Escape Hatches:**
    - Projects can dial accessibility posture (`relaxed`, `recommended`, `strict`), choose their contrast target (`wcag-aa`, `wcag-aa+apca`, `wcag-aaa`), and mark specific brand tokens as protected (prefer adjusting foreground rather than mutating a brand surface).
    - Intentional exceptions use Paperclip's existing explicit allowance syntax (`// pc-allow(a11y-contrast): <reason>`), requiring a human-readable justification, surfacing in the project report card, and automatically flagging stale allowances once the element actually passes.
13. **Accessibility Section in the Design System Report Card:**
    - Every lint/verify run can summarize project-wide accessibility health: pass rate per theme (`dark`, `light`, etc.), worst remaining readability pairs, static vs. rendered verification coverage, auto-healed fixes applied, and active `pc-allow` exceptions.

### Family E — Zero-Issues "AI Standards & Taste Knobs" UI (Human Steering Wheel for the AI)
14. **Calm Toggles for the AI — Never an Error Inbox for the Human:**
    - Dotwork Studio does **not** clutter the creative canvas with red `FAIL` badges, violation lists, `Off / Warn / Error` compiler jargon, or manual `Auto-Fix` chore buttons. Accessibility and craft failures are handled silently by the AI and deterministic healer *before* presenting results to the user.
    - Every Paperclip/Dotwork capability — static or rendered visual (`Readability: Off | AA | AA+ | AAA`, `Media & Shader Scrims`, `Focus & Tap Ergonomics`, `Reduced Motion`, `Concentric Border Radii`, `Typography Measure & Leading`, `Tokens & Mixins Only`, `No Emoji Icons · Real Copy`, `Long-Text & RTL Stress`) — appears in **one calm AI Standards panel** with high-level postures (`Freeform` / `Crafted` / `Strict`) and tactile On/Off switches & dials.
15. **Single Source of Truth Across Studio, AI, CLI & CI:**
    - Flipping a switch or dial in Studio immediately persists only the minimal non-default override into `dotwork.toml` and **automatically flows into every connected AI loop** (Studio's AI designer, `dotwork verify`, MCP tools, CLI, LSP, and CI) — zero duplicate config, zero manual prompt reminders.
    - When a user's explicit creative prompt conflicts with an active dial (e.g., *"make this caption super faint gray on white"* while `AA+` is active), there is still no red error UI — the AI resolves it naturally in **one conversational sentence** (*"I kept the caption readable for your AA+ setting — want me to soften it anyway?"*) and respects the user's answer.

### Family F — Purely Positive Creative Designer Aids (Zero Scolding)
16. **Quiet "Safe-Contrast Curve" Inside the Color Picker:**
    - When a designer chooses to adjust a color manually in Studio's color picker, a subtle dashed `AA+` safe-zone curve gently appears across the 2D color field against the actual background behind the element — with a soft **"Snap to Curve"** action and harmonious passing workspace token pills. Never fights the user's hand or pops up red alarms while dragging.
17. **Invisible Scrim & Glass Balancing (Plus Optional Visual Preview Lenses):**
    - When text sits over a busy photograph, gradient, or live Dotwork shader/brushwork canvas, the AI automatically balances a subtle protective scrim or pill backing behind the scenes so the design simply reads well.
    - From the Stage toolbar, designers can optionally toggle purely visual preview lenses — **Vision Simulation** (`Normal`, `Protanopia`, `Deuteranopia`, `Low-Vision Blur`) and **Focus Path** (`1 → 2 → 3` tab-order preview) — to eyeball ergonomics creatively without red warning overlays.

---

## 3. End-to-End User Flows

### Flow 1 — First-Time AI Authoring ("The Magic Moment")
1. A developer asks an AI coding agent to design a pricing section with a dark/light theme, frosted-glass cards over a subtle aurora gradient, and a primary CTA button.
2. The agent writes `pricing.pc` and runs `dotwork verify --fix` (or the equivalent MCP verify tool).
3. **Instant static pass** checks token usage, semantic HTML (`<button type="button">`, `aria-label` on icon buttons, `:focus-visible`), and solid-color pairs — auto-fixing safe mechanical omissions (`type="button"`, missing focus-ring mixin).
4. **Rendered verification pass** renders `pricing.pc` across `base (dark)`, `light`, mobile, and desktop tiles, plus interactive `:hover` / `:focus-visible` states:
   - Finds a muted footnote inside the light-mode frosted card sitting at `3.4:1` against the blurred aurora behind it. Because `theme.textSecondary` (`5.8:1`) is an existing sibling token in `tokens.pc` that passes in both dark and light modes, Paperclip **automatically heals** that reference to `theme.textSecondary` and re-verifies.
   - Finds a white badge label floating directly over a bright highlight in the aurora gradient where no text color alone can pass cleanly. Paperclip leaves it untouched and returns a pinpoint diagnostic pointing to line 84 of `pricing.pc` with the rendered visual callout and remedy: *"Background varies strongly behind `PopularBadge` (worst contrast 2.1:1); add a subtle surface backing or protective scrim."*
5. On the next turn, the agent adds a translucent dark backing plate to `PopularBadge`, re-runs verify, and gets a clean green pass across every theme and viewport. The human never had to mention accessibility once.

### Flow 2 — Root-Cause Token Fix vs. Per-Element Whack-a-Mole
1. A designer adds a new `light` theme variant to `tokens.pc`, picking a light gray for `textMuted` (`#9CA3AF`) against `surface` (`#FFFFFF`).
2. `textMuted` is used in 18 components across 6 `.pc` files.
3. Running `dotwork lint` / `dotwork verify` does **not** spam 18 identical errors; it groups them under **one root-cause finding** pointing at `tokens.pc` (`textMuted` in `light` theme on `surface`: `2.5:1 < 4.5:1`, affecting 18 usages across 6 files).
4. It computes the minimal lightness adjustment in `light` mode (`#6B7280` → `4.8:1` AA / passing APCA) and checks every *other* surface where `textMuted` is used in the workspace to confirm zero regressions.
5. With `--fix` (or one click in Studio), that single token line in `tokens.pc` is updated, and all 18 usages pass immediately.

### Flow 3 — Text Over a Mounted Dotwork Engine / Shader / Hero Image
1. An author builds a hero screen mounting a live brushwork / WebGL shader canvas (or hero photo) behind a large headline and two action buttons.
2. During fast static lint, Paperclip sees that the headline sits above a non-solid visual layer and reports static contrast as *"deferred to rendered verification"* (not falsely "passed").
3. During rendered verification, Dotwork renders the actual mounted canvas/image behind the headline and buttons, samples the rendered background behind each text box across its span (and representative animation keyframes if time-varying), and checks worst-region legibility.
4. The headline passes over the upper dark sky (`9.2:1`), while the secondary button near the bright lower-left highlight fails (`1.9:1`).
5. Verification flags the exact secondary button in `hero.pc`, highlights the bright lower-left corner on the visual sheet, and recommends a scrim/glass pill or moving the control — never silently mutating the button into an ugly solid neon box.

### Flow 4 — Interactive States & Non-Text UI Readability
1. A component defines a clean primary button and text input that both look great at rest.
2. Rendered verification exercises interactive states (`:hover`, `:focus-visible`, `:disabled`) and non-text UI elements:
   - Catches that `:hover` lightens the button background enough that white label text drops to `3.6:1`.
   - Catches that `:focus-visible` uses a dark blue outline that only achieves `1.4:1` contrast against the dark card background — making keyboard focus practically invisible!
   - Catches that the text input's subtle `1px` border achieves only `1.6:1` against the page background, making the input boundary hard to locate.
   - Confirms that `:disabled` is properly exempted from contrast failure while still visually distinct.
3. Paperclip auto-heals the focus ring to the workspace's high-contrast focus token (`theme.focusRing`) and surfaces exact suggestions for the hover fill and input border.

### Flow 5 — Cross-Component Composition & Slot Context
1. `Badge.pc` defines a reusable badge with `color: theme.textPrimary` and `background: transparent` (designed to inherit its parent's surface).
2. In `Dashboard.pc`, `Badge` is slotted inside `CardSurface` (passes at `11.2:1`) AND slotted inside `AccentBanner` (fails at `2.3:1` because `AccentBanner` has a saturated cyan surface).
3. Verification does **not** falsely condemn `Badge.pc` in isolation. Instead, it reports the failure **at the `AccentBanner` composition site** (with a secondary link to `Badge.pc`'s text color), noting whether the fix belongs on the banner's ambient slot color or a badge variant (`variant onAccent`).

### Flow 6 — Intentional Override, Reversal & Stale-Allowance Cleanup
1. A designer intentionally styles a subtle decorative background watermark or low-contrast legal caption.
2. Case A (Undo auto-heal): If `--fix` adjusted a caption token and the designer feels it became too visually heavy, they undo the single reported change (via git/editor undo or Studio undo) and add `// pc-allow(a11y-contrast): subtle decorative watermark`.
3. Case B (Stale allowance): Two weeks later, the background changes and the watermark now passes contrast naturally. Paperclip flags the stale `pc-allow` comment so dead exceptions don't accumulate.

### Flow 7 — Offline / Headless / Native-Only Degradation
1. A developer runs `dotwork lint` in a fast pre-commit hook or an environment without a browser, or edits a SwiftUI/Compose `.pc` file.
2. Static contrast (across all theme variants), HTML/native touch targets, accessible labels, focus-visible presence, and minimum font sizes execute instantaneously.
3. The report honestly distinguishes **verified statically** vs. **skipped / pending rendered visual check** (e.g., 3 elements over gradients/images) rather than reporting a misleading "100% accessible."

### Flow 8 — Designer Steering the AI via the Studio Rules Panel
1. A designer opens the **Guardrails / Rules** panel in Dotwork Studio while polishing a new landing page.
2. They see the project is on `Recommended`, with `Accessibility & Readability` showing `4 warnings (3 auto-fixable)`.
3. They flip **Rendered Contrast** and **Visible Focus Rings** from `Warn` → `Error` (and toggle the **Readability Overlay** on the Stage).
4. `dotwork.toml` updates cleanly with just those two overrides; failing badges immediately illuminate on the Stage, and clicking **Auto-Fix** heals the 3 mechanical token/focus misses on the spot.
5. For the remaining headline over a bright shader patch, the designer either nudges the scrim using the Scrim Sweet-Spot suggestion right in the Inspector — or asks the AI *"polish the hero spacing"*, and the AI **automatically picks up the active `Error` rule from `dotwork.toml`** and resolves the hero contrast on the same turn without being asked.

### Flow 9 — Designing with the Live Color-Picker Contrast Zone & Token Matrix
1. A designer selects a secondary button label in Studio and opens the Color Picker.
2. A subtle dashed AA/APCA curve divides the color field into readable vs. unreadable regions against the button's actual rendered background (even if it's a gradient or tinted glass).
3. As the designer explores hues, the live badge updates in real time (`4.1` → `4.8 AA · Lc 64`), or they click **"Nearest Passing Token"** to lock straight onto `theme.textOnAccent`.
4. Switching to `tokens.pc`, the designer opens the **Palette Contrast Matrix**, sees every ink-on-surface combination across `dark` and `light` themes at a glance, and tunes one muted gray until the entire grid is green.

---

## 4. Adversarial & Edge Scenarios

These are the real-world failure modes that break naive screenshot or CSS accessibility checkers. Any eventual design must handle every single one explicitly:

1. **Anti-Aliased Glyph Pixels & Subpixel Fringing:**
   - Naively cropping a text element's bounding box from a screenshot and computing min/max luminance measures *anti-aliased text stroke edges blended with the background*, producing garbage contrast scores (often falsely claiming 1.5:1 on crisp 12:1 text, or falsely claiming 15:1 because it sampled black glyph pixels against white glyph neighbors).
   - **Required truth:** Readability must compare the *intended/rendered foreground* against the *true unobstructed background behind the text* (including any protective `text-shadow`, outline halo, or inline pill highlight that genuinely aids legibility).
2. **Busy / High-Variance Backgrounds (Photos, Meshes, Gradients, Shaders):**
   - Averaging the entire bounding box of a headline over a split light/dark photo can report a comfortable `6.0:1` average while the right half of the word is completely invisible (`1.1:1`).
   - Conversely, failing an entire headline because a single 1-pixel sparkle behind a descender dipped below threshold causes infuriating false positives.
   - **Required truth:** Background readability must evaluate local spatial regions (e.g., worst legible patch / high-percentile failure band across the text's actual glyph area) AND distinguish "uniformly low contrast" (fixable by changing text color) from "high-variance background" (requires a scrim, plate, or layout change).
3. **Animated / Time-Varying Backgrounds (Shaders, Brushwork, Transitions):**
   - A mounted Dotwork shader or CSS animation might start dark at `t = 0` (passing) and sweep bright across the text at `t = 1.5s` (failing), OR a component with a fade-in entrance animation might be at `opacity: 0` at `t = 0` (falsely failing everything!).
   - **Required truth:** Entrance/mount animations must settle before auditing, and animated backgrounds must either sample representative states or clearly flag dynamic-background risk.
4. **Layered Translucency, `backdrop-filter: blur(...)`, `opacity`, and `mix-blend-mode`:**
   - A `rgba(255, 255, 255, 0.12)` glass card over a blurred colorful hero cannot be computed by looking only at the parent element's CSS background.
   - An element with `opacity: 0.4` on an ancestor reduces the *effective* foreground-to-background contrast even if the element's own `color` and `background` tokens look fine in isolation.
   - `mix-blend-mode` (`difference`, `screen`, `multiply`) changes the final rendered foreground color dynamically based on what lies underneath.
5. **Non-Solid Foregrounds (Gradient Text, Multi-Color Icons, Variable Fonts):**
   - Text styled with `background-clip: text` + `color: transparent` has no meaningful solid CSS `color`; a naive DOM checker reading `color: rgba(0, 0, 0, 0)` would falsely scream `1.0:1`!
   - SVG icons use `fill` / `stroke` / `currentColor`, sometimes with multiple paths (some decorative, some structural).
   - Thin font weights (`100`–`300`) at small sizes (`12px`–`14px`) are dramatically less readable than medium/bold weights at the exact same color pair.
6. **WCAG 2.1 vs. APCA Disagreement (The Orange/Blue Button & Dark-Mode Trap):**
   - Classic real-world clash: `#FFFFFF` text on `#F97316` (vivid orange) or `#2563EB` (royal blue). WCAG 2.1 often scores white-on-orange around `2.8:1` (FAIL) while scoring black-on-orange around `7.5:1` (PASS), even though APCA and most human readers find white-on-orange cleaner at large/bold button sizes — and in dark mode, WCAG 2.1 often passes dim blue-on-black pairs that humans can barely read.
   - If the tool emits both numbers without a clear precedence rule, an AI will bounce back and forth between black and white text endlessly.
7. **Token Ripple & Cross-Surface Regressions During Self-Heal:**
   - Suppose `theme.textMuted` fails on `theme.surfaceCard` in `light` mode, so auto-heal darkens `theme.textMuted`. If `theme.textMuted` is *also* used inside a dark footer or tinted badge in `light` mode, darkening it fixes one screen and silently breaks another!
   - **Required truth:** Healing a shared token must verify all known usages in the workspace graph; if a global token edit would cause a regression elsewhere, fall back to a local token swap or escalate with an explanation.
8. **Auto-Heal vs. Strict Lint Oscillation (Infinite Loop Trap):**
   - In a `strict` workspace that forbids raw hex literals (`no-magic-color`), if accessibility auto-heal replaces a failing token with a newly computed raw hex literal `#525866`, the very next lint pass rejects the raw hex and snaps it back to the nearest existing token — creating an infinite oscillation loop!
9. **Visually Hidden (`sr-only`), Zero-Size, Offscreen, and Decorative Elements:**
   - Screen-reader-only text (`width: 1px; height: 1px; clip: rect(0,0,0,0)`) has readable DOM text for assistive tech and intentionally invisible pixels; checking its rendered contrast or clipping would fire false alarms on *properly accessible* components!
   - `disabled` controls, `aria-hidden="true"` decorative ornaments, background watermarks, and empty/whitespace text nodes must not trigger false contrast or target-size failures.
10. **Placeholders, Inline Links, Badges Inside Paragraphs, and Multi-Line Wraps:**
    - Input placeholder text (`::placeholder`) is a notorious real-world accessibility blind spot (commonly `#9CA3AF` on `#FFFFFF` = `2.5:1`) that doesn't appear as a regular DOM text node.
    - A multi-line paragraph may wrap across a horizontal band boundary (line 1 over dark header, line 2 over light body).
    - Inline links inside body prose need both text contrast against the background *and* visual distinguishability from surrounding body text (underline or `>= 3:1` contrast delta if not underlined).
11. **Empty Slots & Dynamic Prop Content in Isolated Component Previews:**
    - A component like `Button(label: string)` or `Card { <slot /> }` might render empty in isolation unless preview defaults or realistic fixture copy populate it. Measuring an empty element would silently miss contrast and target-size bugs.
12. **Scale & Inner-Loop Latency:**
    - A realistic design system file with 20 components × 5 variants × 2 themes × 2 viewports = 400 combinations. If visual readability auditing takes 30 seconds per edit, developers and agents will turn it off.
    - Auditing must prioritize fast static checks + bounded, high-signal rendered matrices (deduplicating identical token pairs and skipping redundant checks) so verification stays snappy.
13. **False Focus-Visible Compliance:**
    - Static linting sees `style ":focus-visible" { outline: 2px solid theme.accent }` and marks it "passing." At runtime, either `overflow: hidden` on a parent clips the outline completely off-screen, or `theme.accent` matches the button's own `theme.accent` background (`1.0:1` invisible focus ring!).

---

## 5. Behavioral Quirks & Hard Invariants

These are subtle human-expectation traps and "must never happen" laws that govern how the feature behaves:

1. **Invariant — Zero Lint/Heal Oscillation:**
   - An auto-healed accessibility change must **always** remain valid under the project's active lint rules (especially `no-magic-color` and token-placement rules). Healing must converge in one bounded pass and never ping-pong with another lint rule.
2. **Invariant — Preserve Design Identity First:**
   - Auto-healing follows a strict hierarchy: **(1) swap to an existing passing design token in the same semantic family**, **(2) adjust a broken token's lightness minimally within its hue/chroma if workspace-safe**, **(3) nudge a local literal only when the project permits literals**, **(4) escalate to the AI/human when creative judgment is needed (scrims, brand surfaces, copy)**. It must never silently swap hues (e.g., turning a warm amber into green) or inject unrequested boxes/scrims behind the user's back.
3. **Invariant — One Unambiguous Pass/Fail Verdict (No Contradictory Standards):**
   - Pairing WCAG 2.1 AA and APCA must never produce conflicting instructions. One clear project policy defines what passes vs. warns vs. fails, and when WCAG and APCA disagree on a color pair, the diagnostic explicitly explains *both* scores and gives one coherent recommendation.
4. **Invariant — Root-Cause Grouping Over Error Spam:**
   - When one misconfigured token causes 20 elements to fail, report **one root-cause diagnostic** (listing the affected count and sample call sites), never 20 duplicate failures that flood an AI agent's context window.
5. **Invariant — Whole-Workspace Safety on Shared Token Fixes:**
   - Auto-healing a shared token must never introduce a new accessibility failure on any other component or theme variant in the workspace graph.
6. **Invariant — Zero False Positives from Rendering & A11y Idioms:**
   - Anti-aliased font edges, `sr-only` visually-hidden accessible labels, `disabled` controls, `aria-hidden` decorations, `opacity: 0` / hidden elements, and un-settled entrance animations must **never** cause spurious readability failures.
7. **Invariant — Honest Verification Coverage (Never Lie About Unchecked Surfaces):**
   - If an element sits over a gradient, translucent glass, image, or custom engine canvas and only static analysis ran, never mark it "contrast passed." Clearly report static-only coverage vs. rendered-pixel coverage.
8. **Invariant — Clipping & Visibility Truth for Focus Rings:**
   - A focus indicator only passes rendered verification if it is **actually visible** (not clipped by ancestor `overflow: hidden` and achieving sufficient contrast against its adjacent rendered pixels).
9. **Invariant — Determinism Across Runs:**
   - Running verification twice on the same `.pc` source and assets must produce identical verdicts and identical auto-heals (no flakiness from webfont loading races, blinking carets, hover timing, or arbitrary animation frames).
10. **Invariant — Full Transparency & Reversibility:**
    - Every automatic fix logs what changed (location, before → after value, before → after readability score) and leaves clean, idiomatic, human-readable `.pc` code that can be reviewed or undone in a single step.
11. **Invariant — Never Break Live Preview:**
    - Accessibility failures never block live rendering in Studio or preview outputs; the author must always be able to *see* the broken UI in order to fix it.

12. **Invariant — Zero Config Drift Between Studio UI & `dotwork.toml`:**
    - Any rule toggled in Studio immediately persists as a minimal delta in `dotwork.toml` (never duplicating defaults or clobbering unrelated config/comments), and editing `dotwork.toml` externally immediately reflects in the Studio Rules panel.

---

## Resolved Design Decisions

1. **Full Loop + Studio Integration:** Core engine powers CLI/MCP/LSP (`lint` + `verify` + `test` + `heal`) AND surfaces in Dotwork Studio via the unified Guardrails/Rules panel and designer visual lenses.
2. **WCAG 2.1 AA + APCA Default Policy:** Default to `wcag-aa+apca` (WCAG 2.1 AA as the standard baseline, with APCA flagging thin/small dark-mode legibility traps WCAG misses — and configurable right in the Rules panel to `wcag-aa`, `apca`, or `wcag-aaa`).
3. **Brand Surface Protection:** Auto-heal defaults to adjusting foreground text first (existing sibling token → safe root-cause foreground token nudge) and only proposes surface edits or scrims when no foreground alone can pass cleanly.
