# Paperclip Static Analysis & Anti-Pattern Catalog

> **Status:** Scenario & Anti-Pattern Brainstorm (Companion to [paperclip-linting-and-analysis-homework.md](./paperclip-linting-and-analysis-homework.md)).  
> **Purpose:** Enumerate every mechanical static-analysis scenario we can catch across CSS, HTML, styling, design tokens, DRY components/mixins, theming, motion, accessibility, and project architecture — **before** designing the engine, so the architecture naturally supports all of them cleanly without one-off hacks.

---

## How to Read the Tags

Each scenario is tagged along three axes that directly inform how it should be built and tuned:

- **Scope:** `Decl` (single property/expression) · `Block` (single style block / element) · `Tree` (parent↔child render tree) · `Component` (variants/props/slots/motion) · `Graph` (multi-file workspace)
- **Target:** `Any` (target-agnostic Paperclip core) · `HTML/CSS` (`target html`) · `Native` (`swiftui`/`compose`/portable)
- **Signal:**
  - **Mechanical** — Near-zero false positives; safe as `error` out of the box or in `strict`.
  - **Policy** — Enforces a project design-system / organizational knob (`off` / `warn` / `error`).
  - **Heuristic** — Similarity/overlap/complexity analysis; great as `warn` with tunable thresholds (or `error` in strict mode).
- **Fix:** `Auto-fix` (deterministic rewrite) · `Guided` (machine-actionable hint for AI or human).

---

## 1. Design Token Discipline & Theming ("Zero Magic Values")

| # | Scenario / Anti-Pattern | Example / Trigger | Scope | Target | Signal | Fix | False-Positive Guardrail |
|---|---|---|---|---|---|---|---|
| 1.1 | **Magic color literal** | `background: #121216`, `color: rgba(96, 149, 255, 0.12)`, `border: { color: #333 }`, `shadow: { color: rgba(...) }`, `linear-gradient(#111, #222)` | Decl / Graph | Any | Policy | Auto-fix (exact match) / Guided (near-match or new token) | Exempt `transparent`, `currentColor`, `inherit`, `none`. Check inside compound maps (`border`, `shadow`) and functions (`rgba`, `tint`, `gradient`). |
| 1.2 | **Magic spacing literal** | `padding: { x: 7px, y: 2px }`, `gap: 10px`, `marginTop: 14px`, `top: calc(100% + 6px)` | Decl / Graph | Any | Policy | Auto-fix (exact) / Guided (nearest scale neighbors) | Exempt `0`, `0px`, `auto`, `100%`, `±1px` optical nudges (configurable). Inside `calc(...)`, inspect length operands only, not `%`. |
| 1.3 | **Magic border radius** | `radius: 6px` when system defines `radiusSm: 5px`, `radiusMd: 8px`, `radiusPill: 999px` | Decl / Graph | Any | Policy | Auto-fix / Guided | Exempt `0`, `50%`, `100%`. |
| 1.4 | **Magic typography values** | Raw `fontSize: 13px`, `fontWeight: 450`, `fontFamily: "Inter"`, `lineHeight: 1.37`, `letterSpacing: 0.03em` (flat or inside `font: { ... }`) | Decl / Graph | Any | Policy | Auto-fix / Guided | Exempt `inherit` and `normal`. |
| 1.5 | **Undeclared font family** | `fontFamily: "Clash Display"` when no `font ClashDisplay` declaration or project font config exists | Decl / Graph | Any | Mechanical | Guided | Exempt generic CSS families (`sans-serif`, `serif`, `monospace`, `system-ui`, `ui-sans-serif`, `ui-monospace`, `-apple-system`, `inherit`). |
| 1.6 | **Magic shadows & elevation** | Inline `shadow: { x: 0, y: 14px, blur: 36px, color: rgba(0, 0, 0, 0.62) }` instead of a shadow token or elevation mixin | Decl / Graph | Any | Policy | Guided | Exempt `none`. |
| 1.7 | **Magic `z-index` layer wars** | `zIndex: 60`, `zIndex: 120`, `zIndex: 9999` instead of semantic layer tokens (`zDropdown`, `zModal`, `zToast`) | Decl / Graph | HTML/CSS | Policy | Guided | Exempt `0`, `1`, `-1`, `auto`. |
| 1.8 | **Magic border widths** | `border: { width: 3px, ... }` or `borderWidth: 2px` outside token set | Decl / Graph | Any | Policy | Auto-fix / Guided | Exempt `0` and `1px` hairlines by default. |
| 1.9 | **Magic motion durations & curves** | `transition: background 90ms ease`, `cubic-bezier(0.22, 1, 0.36, 1)` instead of motion tokens or `public transition` presets | Decl / Graph | Any | Policy | Guided | Exempt `0s` / `0ms`. |
| 1.10 | **Magic opacity** | `opacity: 0.62` instead of an opacity token | Decl / Graph | Any | Policy | Guided | Exempt `0` and `1`. |
| 1.11 | **Perceptual near-match drift** | `#131317` when `theme.surface` is `#121216`, or `7px` when `theme.space03` is `8px` | Decl / Graph | Any | Heuristic / Policy | Guided | Compute perceptual color distance (Lab/ΔE) and numeric tolerance; always suggest the closest existing token *before* creating a new one. |
| 1.12 | **Token semantic-category mismatch ("Wrong token for the job")** | `fontSize: theme.space04`, `gap: theme.radiusSm`, or using a foreground `ink` token for `background` | Decl / Graph | Any | Heuristic / Policy | Guided | Only fire when token category is unambiguous (typed token, prefix convention, or declared namespace like `space.*` / `radius.*`). |
| 1.13 | **Duplicate & colliding tokens** | Two raw tokens with identical values across all variants (e.g., `space2: 8px` and `space03: 8px`) or perceptually indistinguishable colors in the token file | Graph | Any | Mechanical / Heuristic | Guided | **Never** flag explicit semantic aliases (`primaryBg: accent`) or tokens that share a base value but diverge in a variant (`light`, `compact`). |
| 1.14 | **Off-scale token bloat (anti-AI-gaming)** | AI "fixes" `no-magic-spacing` by adding `token pad13 = 13px` to `theme.pc` when the project enforces a 4px/2px scale, or adding single-use throwaway colors near an existing token | Graph | Any | Policy | Guided | Only applies when a scale policy (e.g., multiples of 4px + `{2px}`) or near-duplicate threshold is configured. |
| 1.15 | **Incomplete theme-variant coverage** | Base `token { warnBg: rgba(...) }` has no matching entry in `token variant light { ... }` | Graph | Any | Policy | Guided | Scoped to declared theme variants (e.g., `light`) and color tokens (not spacing/radius tokens unless density variant like `compact` opts in). |
| 1.16 | **Unthemed hardcoded contrast in multi-theme projects** | Component uses a raw dark/light literal (e.g., `rgba(0,0,0,0.62)` shadow or `#fff` text) without a `style variant light` counterpart | Component / Graph | Any | Policy | Guided | Only fires in workspaces that declare theme variants. |
| 1.17 | **Static WCAG contrast failure across themes** | Element declares `color: theme.muted` and `background: theme.surface` whose resolved contrast ratio drops below AA (`4.5:1` normal / `3:1` large) in base *or* `light` theme | Block / Graph | Any | Mechanical | Guided | Only evaluates when both foreground and effective background resolve statically to opaque (or composite-known) colors; skips gradient/image backgrounds. |

---

## 2. CSS Anti-Patterns, Traps & Bugs ("No Weird CSS")

| # | Scenario / Anti-Pattern | Example / Trigger | Scope | Target | Signal | Fix | False-Positive Guardrail |
|---|---|---|---|---|---|---|---|
| 2.1 | **Quoted comma-list trap** *(real-world bug!)* | `public token fontSans = "Geist, -apple-system, sans-serif"` (single `Expr::Str` with commas used in `fontFamily` instead of first-class `Expr::Comma` list `"Geist", -apple-system, sans-serif`); same for `transition`, `boxShadow` | Decl / Graph | HTML/CSS & Native | Mechanical | Auto-fix / Guided | Only fires on properties whose grammar expects comma-separated items (`fontFamily`, `transition`, `boxShadow`, `animation`), never on arbitrary text/content strings. |
| 2.2 | **Unknown or typoed CSS property** | `alignItem: center`, `backgound: theme.bg`, `pading: 8px`, `borderRaduis: 4px` | Decl | HTML/CSS | Mechanical | Guided ("Did you mean `alignItems`?") | Allow standard CSS properties, Paperclip shorthands (`radius`, `shadow`, `padding: {x,y}`, `font: {...}`, `border: {...}`, `transform: {...}`), and `--custom-vars`. |
| 2.3 | **Invalid CSS value or missing unit** | `padding: 8` (unitless nonzero length), `display: vertical`, `alignItems: middle`, `fontWeight: semibold`, `calc(100% + 4)` | Decl | HTML/CSS | Mechanical | Guided | Respect unitless properties (`opacity`, `lineHeight`, `fontWeight`, `zIndex`, `flex`, `flexGrow`, `flexShrink`, `order`, `aspectRatio`, `scale`) and `0`. |
| 2.4 | **Inert / no-op layout property (self)** | `gap`, `alignItems`, `justifyContent`, `flexDirection`, `flexWrap`, `gridTemplateColumns` on an element whose `display` is not `flex`/`inline-flex`/`grid`/`inline-grid` | Block | HTML/CSS | Mechanical | Guided | Must inspect merged `style extends` mixins and base `style` blocks before flagging so mixin-provided `display: flex` isn't missed! |
| 2.5 | **Inert / no-op child property (parent↔child)** | `flex: 1`, `flexShrink: 0`, `alignSelf: center`, `order: 2` on a child whose parent element in `render` is NOT flex/grid; `gridColumn`/`gridRow` when parent is NOT grid | Tree | HTML/CSS | Mechanical | Guided | Skip component root elements (their parent is determined by the caller) and direct children of `slot` unless parent context is known. |
| 2.6 | **Inert positioning / `z-index`** | `top`/`right`/`bottom`/`left`/`inset` on an element without `position: relative/absolute/fixed/sticky`; `zIndex` on `position: static` outside flex/grid parent | Block / Tree | HTML/CSS | Mechanical | Guided | Account for `position` inherited from `style extends` mixins and flex/grid parent creating stacking contexts for `zIndex`. |
| 2.7 | **Inert inline-element sizing** | `width`, `height`, `marginTop`, `marginBottom` on `span` / `a` / `strong` / `em` with default `display: inline` | Block | HTML/CSS | Mechanical | Guided | Only fires if `display` is unset or explicitly `inline` (not `inline-flex`/`inline-block`/`block`/`flex`). |
| 2.8 | **Broken text truncation** | `textOverflow: ellipsis` without both `overflow: hidden` and `whiteSpace: nowrap` (or `lineClamp` without overflow/box rules) | Block | HTML/CSS | Mechanical | Guided | Check across merged mixins on the element. |
| 2.9 | **Broken `position: sticky`** | `position: sticky` with no `top`/`bottom`/`left`/`right` inset, OR inside an ancestor with `overflow: hidden` / `overflow: clip` | Block / Tree | HTML/CSS | Mechanical | Guided | Check full ancestor chain inside the component render tree. |
| 2.10 | **Inert `objectFit` / `objectPosition`** | `objectFit: cover` applied to a `div` instead of `img`/`video`/`canvas` | Block | HTML/CSS | Mechanical | Guided | Exempt custom components or `as` polymorphic tags. |
| 2.11 | **`!important` ban** | Any declaration containing `!important` | Decl | HTML/CSS | Mechanical | Auto-fix (strip) / Guided | Paperclip is zero-cascade by construction; `!important` is almost never justified. |
| 2.12 | **Duplicate / shadowed declaration in same block** | Declaring `padding` twice in the same `style {}` block, or `paddingTop: 12px` followed by `padding: 8px` (shorthand clobbers longhand) | Block | Any | Mechanical | Auto-fix / Guided | Never flag intentional overrides in `style variant ...` blocks; only flag within the same block. |
| 2.13 | **`transition: all` & layout-thrashing animations** | `transition: all 200ms ease`, or animating `width`/`height`/`top`/`left`/`margin`/`padding` instead of `transform`/`opacity` | Decl | HTML/CSS | Mechanical / Policy | Guided | Allow explicit opt-in if a project intentionally animates size (e.g., accordion), default to `warn` for layout props and `error` for `transition: all` in strict. |
| 2.14 | **Viewport & mobile layout traps** | `height: 100vh` (breaks mobile address bar; suggest `100dvh`), fixed large pixel widths (`width: 960px` on non-artboard components; suggest `maxWidth` / fluid flex) | Decl / Block | HTML/CSS | Policy / Heuristic | Guided | Exempt top-level artboard preview frames (`@frame(...)`) where fixed dimensions represent the canvas artboard. |
| 2.15 | **Unanchored `position: absolute` & leaky `position: fixed`** | `position: absolute` child with no positioned ancestor (`relative`/`absolute`/`fixed`) inside the component; `position: fixed` inside a reusable leaf component (breaks canvas preview, transformed ancestors, and Shadow DOM) | Tree / Block | HTML/CSS | Mechanical / Policy | Guided | Allow `position: fixed` inside explicit overlay/modal/toast variants or designated overlay files. |
| 2.16 | **Absolute-positioning spaghetti ("Figma dump" anti-pattern)** | 3+ sibling elements positioned with `position: absolute` + hardcoded `top`/`left` pixel coordinates instead of flex/grid layout | Tree | HTML/CSS | Heuristic | Guided | Exempt explicit canvas/illustration/diagram containers or `dotwork/*` scene targets. |
| 2.17 | **Overflow clipping hazard on popovers** | Element with `overflow: hidden` containing a descendant with `position: absolute` + negative/outside offsets (`top: calc(100% + ...)`) | Tree | HTML/CSS | Heuristic | Guided | Warn rather than error unless strict. |
| 2.18 | **Negative magic margins** | `marginLeft: -12px`, `marginTop: -24px` used as layout hacks instead of gap/padding | Decl | HTML/CSS | Policy | Guided | Exempt `-1px` border-collapse / hairline overlap. |
| 2.19 | **Legacy / deprecated CSS** | `float: left/right` for layout, `clear: both`, obsolete vendor prefixes (`-webkit-border-radius`, `-moz-transition`), `zoom`, `clip:` | Decl | HTML/CSS | Mechanical | Guided | Exempt still-needed prefixes (`-webkit-line-clamp`, `-webkit-font-smoothing`, `-webkit-backdrop-filter` if emitted). |
| 2.20 | **Raw CSS / Non-canonical Paperclip style idioms** | Using raw `Expr::Raw` escape hatches unnecessarily, mixing `kebab-case` (`border-radius`) and `camelCase` (`borderRadius`) inconsistently, or writing 4 separate `paddingLeft/Right/Top/Bottom` when `padding: { x, y }` is cleaner | Decl / Block | HTML/CSS | Policy | Auto-fix | Configurable casing & shorthand preference (`camelCase` + Paperclip structured `padding`/`font`/`border`/`shadow`/`radius`). |
| 2.21 | **Flex/grid text truncation trap (`minWidth: 0`)** | Flex child with `textOverflow: ellipsis` or `overflow: hidden` missing `minWidth: 0` (flex items default to `min-width: auto`, silently preventing truncation!) | Block / Tree | HTML/CSS | Mechanical | Auto-fix / Guided | Only fires when parent is a horizontal flex container (`flexDirection: row` / default) and child uses `textOverflow: ellipsis` or `overflowX: hidden`. |
| 2.22 | **Inert `backdropFilter` on opaque surface** | `backdropFilter: blur(...)` declared alongside an opaque hex/rgb `background` (completely hides the blur!) | Block | HTML/CSS | Mechanical | Guided | Only fires when `background` resolves to alpha = 1.0 (opaque hex/rgb) on the same element. |
| 2.23 | **Stacking-context `z-index` trap** | Child with explicit `zIndex` inside an ancestor that has `transform`, `filter`, `backdropFilter`, or `opacity < 1` (silently traps popovers underneath sibling panels!) | Tree | HTML/CSS | Heuristic / Mechanical | Guided (multi-span!) | Points to both child `zIndex` and the ancestor property creating the stacking context. |
| 2.24 | **Stretched `<img>` distortion** | `<img>` with both fixed `width` and fixed `height` but no `objectFit` (`cover` / `contain` / `scale-down`) | Block | HTML/CSS | Mechanical | Guided | Exempt square/icon SVGs or explicit `aspectRatio`. |
| 2.25 | **Box-model overflow (`width: 100%` + padding/border)** | Combining `width: 100%` with horizontal `padding` or `border` without `boxSizing: border-box` | Block | HTML/CSS | Mechanical | Auto-fix / Guided | Exempt when project global stylesheet resets `box-sizing: border-box` (configurable). |
| 2.26 | **Defensive CSS scroll & wrap guards** | Scrollable popover/modal (`overflowY: auto` + `position: absolute/fixed`) missing `overscrollBehavior: contain`; `backgroundImage` missing `backgroundRepeat: no-repeat`; flex/grid sibling margin hacks instead of `gap`; optional RTL logical properties (`marginInline`/`paddingInline`) | Block / Tree | HTML/CSS | Policy | Auto-fix / Guided | High-signal defensive layout rules inspired by `stylelint-plugin-use-defensive-css` & Biome. |
| 2.27 | **Empty / no-op `style` block** | `style {}` or `style variant hovered {}` with zero declarations and zero `extends` | Block | Any | Mechanical | Auto-fix | Exempt intentional empty state markers referenced by `transition`/`blend`. |
| 2.28 | **Loaded font-weight synthesis mismatch** | Using `fontWeight: 500` when the referenced `font` declaration only loads weights `400` and `700` | Decl / Graph | Any | Mechanical | Guided | Only checks fonts with explicit static weights declared (skips variable font ranges like `"200 800"`). |

---

## 3. DRY Styling, Mixins & Component Overlap ("Why Are My Buttons Different?")

| # | Scenario / Anti-Pattern | Example / Trigger | Scope | Target | Signal | Fix | False-Positive Guardrail |
|---|---|---|---|---|---|---|---|
| 3.1 | **Use existing mixin (exact or high-subset match)** | A `style {}` block repeats all (or ≥ 80% / ≥ 4) declarations of an existing `public style cardSurface` | Block / Graph | Any | Policy / Heuristic | Auto-fix (exact) / Guided (subset) | Ignore tiny 1–2 property utility mixins unless explicitly opted into; always show the exact shared vs. differing declarations. |
| 3.2 | **Redundant override of extended mixin** | `style extends styles.cardSurface { background: theme.surface }` where `cardSurface` already sets `background: theme.surface` | Block / Graph | Any | Mechanical | Auto-fix (remove redundant decl) | Only fires when resolved values are identical. |
| 3.3 | **Repeated style cluster across elements (Extract Mixin)** | 3+ elements across files repeat the same ≥ 4 visual declarations (surface + border + radius + shadow, or identical focus ring) with no shared mixin | Graph | Any | Heuristic | Guided | Filter out ubiquitous trivial layout idioms (`display: flex; alignItems: center; gap: ...`) unless paired with distinctive visual properties. |
| 3.4 | **Unshared typography bundles (Typography Drift)** | Components repeatedly specifying `font: { size, weight } + lineHeight + letterSpacing` inline instead of extending typography mixins (`textTitle`, `textLabel`, `textMono`) | Block / Graph | Any | Policy / Heuristic | Guided | Particularly high value once a project defines typography mixins in `styles.pc`. |
| 3.5 | **Repeated trigger expressions (Extract `public trigger`)** | Writing `"@media (max-width: 640px)"`, `":hover"`, `":focus-visible"`, or `".dark &"` inline across 5+ files instead of importing shared named triggers | Graph | HTML/CSS | Policy | Auto-fix / Guided | Exempt simple `":hover"` if project only enforces shared triggers for media/container/ancestor breakpoints. |
| 3.6 | **Repeated transition/motion definitions (Extract `public transition`)** | Repeating `transition: background 90ms ease, color 90ms ease` or identical `spring(...)` parameters across multiple components | Graph | Any | Policy | Guided | Trigger when ≥ 2 identical multi-property transitions or when a matching `public transition` already exists. |
| 3.7 | **Near-duplicate components ("Why are my buttons different?")** | Two components (`ToolbarBtn`, `PanelActionBtn`) share the same root tag (`button`), similar child/slot structure, and ≥ 75% style overlap — differing only in drifted padding/radius/hover | Graph | Any | Heuristic | Guided | Compare normalized token-resolved style vectors + structural skeleton; never auto-merge — report side-by-side diff so human/AI consolidates intentionally. |
| 3.8 | **Near-duplicate variants inside a component** | Two variants (`active` and `selected`) producing identical or near-identical style overrides | Component | Any | Heuristic | Guided | Ignore intentionally empty state markers used purely as blend/transition stops. |
| 3.9 | **Hand-rolled primitive despite existing shared component** | Authoring a heavily styled raw `<button>`, `<input>`, or `<dialog>` directly when the project exports a canonical `Button`, `Input`, or `Modal` primitive | Block / Graph | HTML/CSS | Policy | Guided | Driven by explicit primitive-ownership map or auto-detected primitives directory so it never misfires inside the primitive definitions themselves. |
| 3.10 | **Override abuse (Broken component abstraction)** | Callers repeatedly `override root { style { ... } }` on the same component across ≥ 2 call sites, or chain deep brittle paths (`override a.b.c.d`) | Graph | Any | Heuristic / Policy | Guided | Suggest adding a `variant` or `prop` on the component instead of monkey-patching internal nodes from outside. |
| 3.11 | **Redundant `override` matching default** | `override title { text "Submit" }` or `override root { style { color: theme.ink } }` when the component already has that exact default | Component / Graph | Any | Mechanical | Auto-fix | Only when statically resolvable without dynamic props. |
| 3.12 | **Wrapper `div` soup** | Single-child `div` with zero styles, zero args, zero name, and no semantic role wrapping another block element | Tree | HTML/CSS | Heuristic | Auto-fix / Guided | Never remove named elements (`div wrapper`) that may be targeted by `override` or React refs/slots. |
| 3.13 | **God-component / excessive nesting** | Component render tree exceeds configurable max depth (e.g., > 8 levels) or element count (> 40 nodes) | Tree | Any | Heuristic | Guided | Advisory `warn` to nudge decomposition into reusable subcomponents. |
| 3.14 | **Inconsistent sibling rhythm** | Sibling items inside the same flex/grid bar or list mix mismatched spacing/radii/heights (e.g., 3 adjacent buttons with `radius: 6px`, `radius: 6px`, `radius: 8px`) | Tree | HTML/CSS | Heuristic | Guided | Only compares structurally similar siblings (same tag/component) inside the same container. |

---

## 4. Strict HTML Semantics & Accessibility

| # | Scenario / Anti-Pattern | Example / Trigger | Scope | Target | Signal | Fix | False-Positive Guardrail |
|---|---|---|---|---|---|---|---|
| 4.1 | **Clickable `div` / `span` anti-pattern** | `div` or `span` with `cursor: pointer`, `:hover`/`:active` interactive styles, or `onClick` handler instead of `<button>` or `<a>` | Block | HTML/CSS | Mechanical | Guided | Exempt elements with explicit `role: "button"` + keyboard handling or canvas/viewport containers (e.g., `cursor: grab`). |
| 4.2 | **`<button>` missing explicit `type`** | `render button root { ... }` without `type: "button"` / `"submit"` / `"reset"` | Block | HTML/CSS | Mechanical | Auto-fix (`type: "button"`) | None — always safer in HTML/React forms. |
| 4.3 | **`<img>` missing `alt`** | `img(src: ...)` without `alt` attribute | Block | HTML/CSS | Mechanical | Guided | Allow explicit `alt: ""` for decorative images. |
| 4.4 | **Icon-only interactive control without accessible label** | `<button>` or `<a>` containing no `text` node and no text-bearing `slot` without `aria-label` or `title` | Tree | HTML/CSS | Mechanical | Guided | Exempt if a `slot` is present (caller may supply label text) unless strict kit-a11y requires default aria-label. |
| 4.5 | **`<a>` without `href` or unsafe `target="_blank"`** | `a { ... }` with no `href` (should be `<button>`), or `a(target: "_blank")` without `rel: "noopener noreferrer"` | Block | HTML/CSS | Mechanical | Auto-fix (`rel`) / Guided | Check prop-bound `href` as valid. |
| 4.6 | **Nested interactive elements** | `<button>` inside `<button>` or `<a>`; `<a>` inside `<button>`; `<input>` inside `<button>` | Tree / Graph | HTML/CSS | Mechanical | Guided | Check across component composition boundaries too (`Card` with `<a root>` containing `ActionButton` with `<button root>`!). |
| 4.7 | **Invalid HTML block/inline nesting (hydration hazards)** | `div`/`section`/`p`/`h1` inside `<p>` or `<span>`; `<li>` outside `<ul>`/`<ol>`/`<menu>` | Tree | HTML/CSS | Mechanical | Guided | Prevents silent browser DOM repair that breaks React hydration & scoped CSS selectors. |
| 4.8 | **Heading hierarchy violations** | Skipped heading levels inside a component/page (`h1` → `h4`), or multiple `h1`s in one page frame | Tree | HTML/CSS | Heuristic / Policy | Guided | Evaluate within page/artboard frames rather than isolated card atoms. |
| 4.9 | **Missing `:focus-visible` on interactive controls** | `<button>` or `<a>` defines a `:hover` style variant without any `:focus-visible` (or `:focus`) styling | Component | HTML/CSS | Policy | Guided | Check whether a focus-ring mixin (`styles.focusRing`) is extended on the element! |
| 4.10 | **`outline: none` without replacement focus indicator** | `outline: none` or `outline: 0` on an interactive element with no `:focus-visible` `outline`/`boxShadow`/`borderColor` override | Component | HTML/CSS | Mechanical | Guided | Huge real-world accessibility win. |
| 4.11 | **Missing `disabled` visual feedback** | `<button>` accepts a `disabled` prop/variant with no `style variant disabled` (or `disabled` style omits `cursor: not-allowed` / visual dimming) | Component | HTML/CSS | Policy | Guided | Only fires when `disabled` prop/variant is declared on the component. |
| 4.12 | **Tiny touch/click target or illegible text** | Interactive `<button>`/`<a>` with fixed `width`/`height` below configurable floor (e.g. `< 24px` desktop / `< 44px` mobile), or `fontSize < 10px` | Block | HTML/CSS | Policy | Guided | Configurable floors per project (`desktop` vs `mobile` density). |
| 4.13 | **`userSelect: none` on prose / readable content** | `userSelect: none` on `<p>`, `<article>`, `<code>`, or diagnostic/error text | Block | HTML/CSS | Policy | Guided | Fine on buttons, tabs, chrome handles, and drag surfaces. |

---

## 5. Paperclip-Specific Semantic, Variant, Motion & Multi-Target Pitfalls

| # | Scenario / Anti-Pattern | Example / Trigger | Scope | Target | Signal | Fix | False-Positive Guardrail |
|---|---|---|---|---|---|---|---|
| 5.1 | **Contradictory / unreachable variant combo** | Exclusive `variant size = sm | md | lg` used in `style variant sm + lg { ... }` (mutually exclusive — can never match!) | Component | Any | Mechanical | Guided | 100% mathematically sound bug catch. |
| 5.2 | **Unstyled exclusive variant arm** | `variant tone = neutral | active | danger` where `danger` has zero `style variant` blocks, transitions, or overrides anywhere | Component | Any | Mechanical / Policy | Guided | Exempt the default (first) arm of an exclusive variant, which uses base `style {}`. |
| 5.3 | **Conflicting duplicate `style variant` blocks** | Two `style variant hovered` blocks on the same element setting different values for the same property | Block | Any | Mechanical | Guided | Catches copy-paste merge artifacts cleanly. |
| 5.4 | **Redundant `style variant` repeating base value** | `style { color: theme.ink }` and `style variant active { color: theme.ink }` | Block | Any | Mechanical | Auto-fix | Only when exact same value (not overriding another variant). |
| 5.5 | **Transitioning unchanged or non-animatable properties** | `transition idle <-> active` or CSS `transition: transform 200ms` when `transform` never changes in any variant on that element, or animating `display` | Component | Any | Mechanical | Guided | Check across all variants and blends on that element. |
| 5.6 | **Sluggish micro-interaction duration** | Hover/press/focus transition with `duration > 600ms` (feels broken/laggy) | Component | Any | Heuristic | Guided | Exempt explicit ambient/hero/page-enter transitions. |
| 5.7 | **Missing reduced-motion handling** | Large transform/translate/scale animations or looping `blend time` without a reduced-motion guard when strict motion a11y is enabled | Component | HTML/CSS | Policy | Guided | Opt-in policy for accessible motion systems. |
| 5.8 | **Legacy `var(theme.x)` syntax** | Using `var(theme.accent)` instead of modern bare `theme.accent` | Decl | Any | Mechanical | Auto-fix | Already partially hinted; make cleanly configurable + auto-fixable. |
| 5.9 | **Inline `style` / `className` escape hatch abuse** | Passing raw `style: "..."` or arbitrary ad-hoc `className: "..."` on elements inside `.pc` files, bypassing typed Paperclip styles | Block | HTML/CSS | Policy | Guided | Exempt component root prop forwarding if explicitly designed for host composition. |
| 5.10 | **Cross-target portability leak** | Using HTML-only CSS (`backdropFilter`, `gridTemplateAreas`, `mixBlendMode`, raw `calc()` with `vw`/`dvh`) inside a file/project configured to also compile to `swiftui` or `compose` | Decl / Block | Native | Policy | Guided | Only active when multi-target portability (`swiftui`/`compose`) is enabled in project config. |
| 5.11 | **Docco / Inspector metadata bugs** | `@control("slider")` without `@min`/`@max`, `@min >= @max`, default value outside `[min, max]`, or public design-kit component missing `@frame(...)` / empty `slot` fallback | Component | Any | Mechanical / Policy | Guided | Keeps Studio's Lego Inspector and Design Kit board always crisp and usable. |

---

## 6. User-Defined Architectural & Organizational Rules ("Project Knobs")

| # | Scenario / Anti-Pattern | Example / Trigger | Scope | Target | Signal | Fix | False-Positive Guardrail |
|---|---|---|---|---|---|---|---|
| 6.1 | **Token placement boundary** | *"All `token` declarations must live in `theme.pc` (or `tokens/*.pc`)"* — rejects ad-hoc `token foo = ...` inside `sidebar.pc` | Graph | Any | Policy | Guided | Always name the exact allowed target file(s) in the diagnostic hint so AI moves it in one turn. |
| 6.2 | **Mixin / trigger / transition placement boundary** | *"Public `style` mixins belong in `styles.pc`; shared `trigger`s in `triggers.pc`; `transition`s in `motion.pc`"* | Graph | Any | Policy | Guided | Allow private file-local helper mixins if configured, or require all mixins to be centralized. |
| 6.3 | **Primitive element ownership** | *"Raw `<button>`, `<input>`, `<select>`, `<dialog>`, `<a>` are only permitted in `primitives/*.pc`"* | Block / Graph | HTML/CSS | Policy | Guided | Diagnostic lists the available public primitive components from `primitives/*.pc`! |
| 6.4 | **UI layer / import boundaries (Atomic Design walls)** | Ordered layers (`tokens` → `styles` → `primitives` → `molecules` → `organisms` → `pages`); forbids lower layers importing higher layers or pages importing sibling pages | Graph | Any | Policy | Guided | Pure import-graph check — zero false positives once layers are declared. |
| 6.5 | **Naming conventions** | Components `PascalCase`, tokens/mixins `camelCase`, category prefixes (`space*`, `radius*`, `z*`, `text*`, `shadow*`) | Decl | Any | Policy | Guided | Configurable regex/prefix conventions per project. |
| 6.6 | **Forbidden CSS properties / values** | Project-defined denylist (e.g., forbid `backdropFilter` for low-end GPU budgets, forbid `boxShadow` in flat-design kits, forbid `position: fixed` outside `modals.pc`) | Decl | HTML/CSS | Policy | Guided | Simple per-path overrideable denylist. |
| 6.7 | **Scope-specific strictness profiles** | `strict` on `components/**` and `primitives/**`, `warn` on `screens/**`, `off` on `explorations/**` | Graph | Any | Policy | — | Prevents strictness from suffocating rapid sandbox/prototype boards. |

---

## 7. Graph Cleanliness & Dead Code

| # | Scenario / Anti-Pattern | Example / Trigger | Scope | Target | Signal | Fix | False-Positive Guardrail |
|---|---|---|---|---|---|---|---|
| 7.1 | **Unused private symbols** | Unused private `token`, `style` mixin, `trigger`, `transition`, `type`, `component`, `variant`, `prop`, `slot`, or `import` | Component / Graph | Any | Mechanical | Auto-fix (imports / simple decls) / Guided | Distinguish private vs `public` exports (external consumers may use `public` symbols). |
| 7.2 | **Unused public symbols (app-mode knob)** | In an application workspace (not a published design-kit library), `public` tokens, mixins, or components that are never referenced by any entry/frame or host code | Graph | Any | Policy | Guided | Off by default for reusable kit packages; opt-in for apps. |
| 7.3 | **Broken local asset references** | `img(src: "./missing.png")`, `font { src: "./fonts/foo.woff2" }`, or `url(...)` pointing to a nonexistent file | Decl / Graph | Any | Mechanical | Guided | Skip remote `https://`, `data:`, and dynamic prop-bound asset paths. |
| 7.4 | **Shadowed / confusingly duplicated names** | Local `token surface` shadowing imported `theme.surface`, or two imported files exporting components with the same name | Graph | Any | Mechanical | Guided | Warn on accidental shadowing. |
| 7.5 | **Stale, malformed, or blanket `// pc-allow(...)` comments** | A `// pc-allow(<rule>): <reason>` comment whose rule no longer triggers, is missing a reason, omits/wildcards the rule name, or tries to suppress a hard compiler/syntax error | Decl / Block | Any | Mechanical | Auto-fix (remove stale) / Guided | Keeps inline escape hatches crisp, intentional, round-trip preserved, and self-cleaning over time. |

---

## Key Observation: 50+ Scenarios Collapse Into Just 6 Clean Analysis Primitives

Looking across all 50+ scenarios above, almost none of them require ad-hoc special cases! Every single scenario naturally falls out of **6 reusable analysis primitives** over the already-loaded `PcGraph`:

1. **Resolved Style & Value Analyzer** *(Decl + Block)* — Resolves token refs, compound maps (`padding`/`border`/`shadow`/`font`), `calc(...)`, and merged `style extends` mixins once per element. Powers **all** magic-value rules, CSS property/value/unit validation, quoted-comma traps, no-op self properties, duplicate/redundant decls, `!important`, and static WCAG contrast!
2. **Render-Tree Context Analyzer** *(Parent↔Child Tree)* — Walks each component's render tree carrying parent layout mode (`flex`/`grid`/`block`/`position`/`overflow`) and HTML ancestry (`button`/`a`/`p`/`ul`). Powers **all** inert child properties (`flex`/`gridColumn`/`minWidth: 0`), `position: sticky` traps, unanchored `absolute`, absolute-spaghetti, wrapper-div soup, invalid HTML nesting, nested interactive elements, and sibling rhythm!
3. **Token & Theme Matrix Index** *(Workspace Tokens)* — Indexes every local + imported token across all declared variants (`base`, `light`, `compact`) by semantic category, resolved value, and perceptual color/numeric distance. Powers exact matches, perceptual near-matches, duplicate/colliding tokens, off-scale bloat, theme-variant completeness, and static cross-theme contrast!
4. **Style & Component Fingerprinter** *(Workspace Overlap & Reuse)* — Computes normalized declaration sets (excluding trivial flex boilerplate) for every `style` mixin, element, and component. Powers **"use existing mixin"**, **extract repeated style cluster**, **near-duplicate components ("why are my buttons different?")**, **repeated triggers/transitions**, and **override abuse**!
5. **Component State & Motion Analyzer** *(Component)* — Cross-checks `prop`s, `variant`s, DNF combos, `transition`s, `blend`s, `slot`s, and `docco` annotations. Powers contradictory exclusive combos, unstyled variant arms, missing `:focus-visible`/`disabled` states, unchanged transition props, and broken docco bounds!
6. **Workspace Policy & Graph Hygiene Evaluator** *(Project Knobs + Usage Graph)* — Evaluates user-defined file/glob rules (token placement, mixin placement, primitive ownership, layer import walls, naming, denylists, per-path strictness) plus full-graph dead-code/unused-symbol and broken-asset tracking.

---

## Natural Rollout Waves (For Prioritization Discussion)

- **Wave 1 — High-Signal Mechanical & Token Discipline (Zero Regret):**
  - Rule engine + config knobs (`off`/`warn`/`error`, presets `relaxed`/`recommended`/`strict`, per-path overrides, no-silent-suppress policy).
  - Token discipline (1.1–1.11, 1.13, 1.15), quoted-comma trap (2.1), unknown/invalid CSS (2.2–2.3), inert self/child CSS (2.4–2.8, 2.21), `!important` & dupes (2.11–2.12), core HTML/a11y (4.1–4.6, 4.9–4.10), placement knobs (`tokens-only-in`, `mixins-only-in`, `primitives-only-in`, 6.1–6.4), and dead code (7.1).
- **Wave 2 — DRY Reuse, Overlap & Drift Intelligence:**
  - Use existing mixin (3.1–3.2), repeated style clusters (3.3–3.6), near-duplicate components / "why are my buttons different?" (3.7), override abuse (3.10–3.11), static cross-theme WCAG contrast (1.17), variant/motion completeness (5.1–5.5).
- **Wave 3 — Deep Craft, Multi-Target Portability & Ratcheting:**
  - Off-scale token anti-gaming (1.14), layout/responsive heuristics (2.14–2.17, 3.12–3.14), native portability checks (5.10), docco/kit completeness (5.11), baseline/ratchet mode for gradual legacy adoption, and Studio Design Health + LSP quick-fix polish.
