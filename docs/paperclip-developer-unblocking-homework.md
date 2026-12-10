# Design Homework — Unblocking Everyday Developers with Paperclip

> **Status:** Design Homework (Aligned & Pressure-Tested Across Studio UI, Web, iOS, and Android).
> **Architecture Spec:** See [paperclip-developer-unblocking-architecture.md](./paperclip-developer-unblocking-architecture.md).
> **Scope:** Closing the practical day-to-day gaps that make web, iOS, and Android engineers hesitate to adopt Paperclip or drop out into ad-hoc raw CSS / Tailwind / StyleX — while preserving Paperclip's zero-cascade guarantee, visual Studio round-tripping, whole-graph linting, and multi-target borrowability.

---

## 1. Problem & Non-Goals

### The Real User Job
When an engineering team adopts Paperclip alongside an existing React, SwiftUI, or Jetpack Compose codebase, they hit five recurring walls:

1. **Reusable styles trapped inside `.pc`:** Engineers define `public style` blocks (`cardSurface`, `focusRing`, `menuItem`) and reuse them across `.pc` files, then hit a wall the moment they need to style a headless primitive (Radix, React Aria, TanStack Table/Virtual), a custom native SwiftUI `View`, or a custom Compose `@Composable` in app code. Original Paperclip exported `public style` to app code; Dotwork ported `public token` exports but left `public style` unexported (and omitted both tokens and styles from `.pc.d.ts`).
2. **Everyday UI states, entry animations, and modern CSS missing or awkward:** Engineers need portable states (`open`, `focusWithin`, `disabled`, `checked`), declarative entry transitions (lowering to `@starting-style` on Web, `.transition(...)` on SwiftUI, `AnimatedVisibility` on Compose), smoothly animatable typed tokens (`@property` on Web), ordered fallback values (`100vh` → `100dvh`), and modern CSS triggers/pseudo-elements without hitting compiler walls.
3. **Daily React boilerplate and type friction:** SwiftUI and Compose already give callers native modifiers and typed views, whereas React callers face generic `HTMLElement` refs, forced `root={{ onClick, aria-*, disabled }}` wrappers, and unpredictable `className` override precedence.
4. **No explicit, auditable way to poke a hole into unowned slotted/third-party content:** Every real app hosts unowned content inside a slot or third-party widget (Markdown/MDX, TipTap/ProseMirror, CodeMirror on Web; third-party controls inside SwiftUI `.buttonStyle` / Compose `CompositionLocalProvider` subtrees). Without an explicit, host-anchored, lint-auditable language construct, developers silently scatter untracked global CSS outside Paperclip's visibility.
5. **CSS payload growth at large web app scale:** On large web apps, repeating `display: flex; align-items: center; gap: 8px;` across hundreds of scoped rules inflates stylesheet size linearly compared to StyleX's atomic plateau.

### Explicit Non-Goals (v1)
- **Not turning `.tsx` into a CSS-in-JS authoring language:** Visual styles remain authored in `.pc` so the Studio canvas, Lego Inspector, multi-target compilers, and whole-graph linter stay the single source of truth.
- **Not bringing back ambient global CSS cascade:** Top-level unscoped global selectors remain disallowed in `.pc` (app-wide resets stay in `dotwork.toml`'s `global_styles`).
- **Not breaking `.pc` grammar or non-HTML targets:** Every existing `.pc` file must compile identically; HTML-only escapes must never leak into `target any`, `swiftui`, or `compose`.

---

## 2. Required User Affordances

### Family A — Importable, Composable `public style`s Across All Targets (`.pc` ↔ `.pc` and `.pc` → App Code)
1. **Cross-`.pc` and app-code style reuse:** Any `public style` (including nested state styles) can be extended in other `.pc` files *and* imported directly in TypeScript/React, SwiftUI, and Jetpack Compose with complete `.d.ts` / Swift / Kotlin types.
2. **Deterministic last-composed-wins merging in app code:** Composing multiple imported `.pc` styles conditionally in app code always resolves conflicts in call-site order (including shorthand vs. longhand on Web), regardless of CSS import order.
3. **Studio Shared Styles UI:** `public style`s map 1:1 to Shared Styles in Studio's Assets panel, editable with the exact same Lego Inspector and Variant Picker, and applied via provenance-tracked Style Mixin chips.
4. **Complete `.d.ts` parity:** Both `public token` and `public style` exports appear accurately in `.pc.d.ts`.

### Family B — Portable States, Entry Motion & Modern Platform CSS
5. **Triggers instead of raw selector sprawl (original Paperclip model):** State and structural selectors (`:nth-child(2n)`, `:popover-open`, `:has(:focus-visible)`) live in named `variant` + `trigger` blocks so Studio's Variant Picker can name and force-preview every state visually.
6. **Portable semantic triggers & `enter` transitions:** Bare triggers (`hover`, `press`, `focus`, `focusWithin`, `disabled`, `checked`, `open`, `dark`, `light`, `compact`, `expanded`) and lifecycle `enter` transitions work identically in `.pc` and Studio's Variant/Motion UI while compiling natively to Web (`@starting-style` + `:popover-open`), SwiftUI (`.transition` + `isPresented`), and Compose (`AnimatedVisibility` + `expanded`).
7. **Animatable typed tokens & ordered fallbacks:** Explicitly typed tokens (`color`, `length`, `angle`, `percent`, `number`) animate smoothly natively (emitting `@property` on Web). Ordered fallback values (`100vh` → `100dvh`) emit in order on Web without silent loss and resolve cleanly on native targets.
8. **Modern pseudo-element coverage:** Native sub-part pseudo-elements (`::details-content`, `::view-transition-*`, `::part(...)`, `::highlight(...)`) are accepted on `target html`.

### Family C — Zero-Friction React / TypeScript Ergonomics (Parity with SwiftUI & Compose)
9. **Exact element `ref` typing:** Components forward exact DOM element refs (`HTMLButtonElement`, `HTMLInputElement`, `HTMLDialogElement`, `HTMLAnchorElement`, `SVGSVGElement`, etc.) with zero casts.
10. **Direct root HTML, ARIA, `data-*`, and event prop forwarding:** Standard root attributes work directly at component top level without mandatory `root={{ ... }}` wrapping, while component-declared `.pc` props/variants take clean precedence (never creating `never` intersections).
11. **Deterministic caller style overrides from `.tsx`:** Callers can pass imported `.pc` styles directly onto any `.pc` component to apply outer layout adjustments deterministically.

### Family D — Ambient Slot Styling & Explicit `style global` Hole-Poking
12. **Portable ambient slot styling:** Plain `style { ... }` inside a `slot` sets default inherited typography/color/tint for slotted content across Web, SwiftUI, and Compose, and maps directly to selecting the `slot` node in Studio's Layers panel.
13. **Explicit, host-anchored, lint-auditable `style global "<target>"`:** Poking a hole into unowned descendants (Markdown/MDX/TipTap/CodeMirror on Web; descendant style protocols on SwiftUI; subtree text styles on Compose) requires the explicit `global` keyword outside the string, is validated per target, is anchored strictly to its host (`@layer pc.inner` + `:where(...)` on Web so it never clobbers nested Paperclip components), is audited by the linter, and displays with a distinct amber escape badge in Studio's Inspector.

### Family E — Scale-Ready Atomic CSS Output
14. **Opt-in atomic CSS build mode:** Large web apps can enable deduplicated atomic CSS emission with zero `.pc` or `.tsx` source edits, identical visual/override/variant precedence, and readable DevTools markers in dev/Studio.

---

## 3. End-to-End User Flows

1. **Headless React / Native Custom View Styling:** Engineer creates `styles.pc` with `public style menuItem` (including `style variant hover`, `style variant t.light`) and imports it into Radix `<DropdownMenu.Item>` (React), a custom `Text` (SwiftUI), or a custom composable (Compose) with deterministic last-wins composition and live HMR.
2. **Zero-Boilerplate React Primitive:** Engineer uses `<PrimaryButton ref={btnRef} type="submit" disabled={saving} aria-busy={saving} onClick={save} pcStyle={[mt4, alignEnd]}>Save</PrimaryButton>` directly from `.pc` with exact `HTMLButtonElement` ref and no wrapper HOC.
3. **Cross-Platform Popover & Entry Motion:** Designer adds `variant open trigger { open }` and `transition enter -> open { duration: 0.18s }`, tweaks the `Enter` pose in Studio's Variant Picker, and ships native `@starting-style` on Web, `.transition(...)` on SwiftUI, and `AnimatedVisibility` on Compose.
4. **Markdown / Third-Party Widget Hole-Poke:** Engineer styles `slot content { style { color: t.ink } style global "blockquote" { borderLeft: ... } }` (or `public style codeEditor { style global ".cm-scroller" { ... } }`). Nested Paperclip `<CalloutCard>` components inside MDX keep their own styles intact, and the linter audits every `style global` site.
5. **Production Atomic Web Build:** Team enables `css_mode = "atomic"` in `dotwork.toml` (or `pc-react --atomic`) and sees stylesheet size plateau with zero visual diffs.

---

## 4. Adversarial & Edge Scenarios

1. **Import-order conflict between composed `public style`s:** Composing `(padLg, padSm)` vs. `(padSm, padLg)` across files must always honor call-site order, never CSS file order.
2. **Shorthand vs. longhand collision across composed styles:** Composing `(padding: 16px)` then `(paddingTop: 4px)` yields `4px 16px 16px 16px`; reversing yields `16px` on all four sides.
3. **Transitive `public style` inheritance:** `style extends` and app imports of `public style b extends a` preserve both base declarations and nested variant/global blocks from `a`.
4. **HTML attribute vs. `.pc` prop collision:** `prop size: "sm" | "md" | "lg"` on `<input>` or `variant disabled` on `<button>` must produce clean TypeScript types (never `never`), with `.pc` winning at top level and `root={{ ... }}` available as fallback.
5. **Prop/class/style merging:** Passing `className`, `pcStyle`, `style`, and `root={{ className, style }}` must never drop component base classes, variant classes, `$$scopeClassName`, or dynamic `--pc-*` CSS vars.
6. **`@starting-style` emission ordering:** `@starting-style` must always emit *after* the active/open rule so browser entry animations actually trigger.
7. **Shadow DOM & `@property`:** Only explicitly typed animatable tokens (`color`, `length`, `angle`, `percent`, `number`) emit `@property` rules; untyped/string/shadow tokens never emit invalid `@property` descriptors.
8. **Nested Paperclip component inside a `style global` slot:** `<CalloutCard>` rendered inside an MDX `ArticleBody` slot must never be clobbered by `ArticleBody`'s `style global "a"` or `style global "button"` rules.
9. **Misuse of `style global`:** Bare top-level `style global` is disallowed; `style global` on regular non-slot elements is flagged by the linter; CSS selectors inside `style global` on `target swiftui`/`compose` fail target validation cleanly.
10. **Atomic mode precedence parity:** Base rules, DNF variants, `style global` (`pc.inner`), and instance `override a.b` must maintain identical precedence in `standard` and `atomic` modes.

---

## 5. Behavioral Quirks & Invariants

1. **Zero silent declaration loss** (including preferred-first `prefer(..., fallback: ...)` progressive declarations).
2. **Last-composed-wins is sacred** in app-code style composition across all platforms.
3. **Never drop internal classes or `--pc-*` vars** when merging caller `className`, `pcStyle`, `style`, or root attributes.
4. **No `never` prop types** from HTML attribute forwarding.
5. **Exact DOM ref types** per root tag (`HTMLButtonElement`, `HTMLInputElement`, etc.).
6. **Zero ambient cascade by default** — every hole-poke requires explicit `style global`, is host-anchored, sits in `@layer pc.inner` + `:where(...)` on Web, and is lint-auditable.
7. **Complete `.d.ts` parity** for components, types, tokens, `public style`s, and `pcStyle`.
8. **Deterministic, diff-friendly output** (no random class hashes).
9. **Studio & Inspector compatibility preserved** (live DOM/CSS diffing, variant preview, provenance, non-HTML targets).
10. **Visual parity between standard and atomic CSS modes.**
11. **Strict 1-level style nesting (flat Inspector parity):** Nested `style variant` / `style "::..."` / `style global` blocks are permitted only 1 level deep inside named top-level styles — elements always use flat sibling blocks (`pc.nested_style_only_in_named_style`, `pc.nested_style_max_depth`).
12. **Ambient-only `slot { style }` discipline:** Ambient `slot { style { ... } }` carries inherited properties (`color`, typography, `accentColor`); box/layout properties on ambient slots are flagged by `slot-non-ambient-style` rather than silently mutating the parent container on Web and doing nothing on native targets.
13. **Preferred-first progressive fallbacks (T53 alignment):** `prefer(preferred, fallback: fb)` mirrors `glass(fallback: t.overlay)` so every fallback construct in `.pc` puts the preferred value first and explicit `fallback:` second.
14. **Invisible runtime calculation vs. `.pc` syntax (T55 alignment):** Undeclared platform/UA defaults (`Times New Roman`, `box-sizing`, bullet lists, SwiftUI Dynamic Type / `VStack` spacing, embedded React defaults) and upstream cascade attribution belong to each engine's live `ComputedNodeState` layer + linter smells — never by warping `.pc` syntax to fight CSS/platform reality.

---

## 6. Acceptance Criteria & Verification Matrix

Every use case below must remain green as Paperclip evolves:

| # | Use Case / Criterion | Status | Enforced By / Next Ticket |
|---|---|---|---|
| AC-1 | Exported `public style` → React `PcStyle` + `pcStyle(...)` + `.pc.d.ts` (including nested states, shorthand expansion, transitive `extends`, caller-wins ordering) | `[x] Landed` | `paperclip-html/tests/developer_unblocking.rs` (incl. strict `tsc --noEmit`) |
| AC-2 | Exported `public style` → SwiftUI (`<Name>Styles` + `View.paperclipStyle`) & Compose (`<Name>Styles` + `Modifier.paperclipStyle`) | `[x] Landed (base patches)` | `paperclip-native/tests/developer_unblocking.rs` (incl. macOS `swiftc -typecheck`); nested variant patches on native = follow-up |
| AC-3 | Portable triggers (`open`, `focusWithin`, `disabled`, `checked`), `enter` → `@starting-style` + `allow-discrete` + `prefers-reduced-motion` (Web), `.transition(_pcReduceMotion ? ...)` (SwiftUI), and `AnimatedVisibility` + `ANIMATOR_DURATION_SCALE` (Compose), `@property` typed tokens, `@position-try`, modern pseudo-elements | `[x] Landed (Web + SwiftUI + Compose)` | `paperclip-html` & `paperclip-native` `developer_unblocking.rs` (**T57** landed) |
| AC-4 | Preferred-first `prefer(100dvh, fallback: 100vh)` across HTML, SwiftUI, Compose, and LSP | `[x] Landed` | `paperclip-html` & `paperclip-native` `developer_unblocking.rs` |
| AC-5 | Exact React DOM `ref`s (`ref={ref}` on specialized tags), direct root HTML/ARIA/`data-*`/event props (`Omit<..., ownKeys>`), `pcStyle` prop | `[x] Landed` | `paperclip-html/tests/developer_unblocking.rs` + Studio `pnpm check:fast` (`tsc`) |
| AC-6 | Ambient `slot { style }` & explicit `style global "<target>"` (`@layer pc.inner { :where(...) }` on Web; 7 SwiftUI targets; 2 Compose targets) | `[x] Landed` | `paperclip-html` & `paperclip-native` `developer_unblocking.rs`, `paperclip/tests/lint_core.rs` |
| AC-7 | Whole-graph linter & validator guardrails (`pc.top_level_global_style`, `pc.invalid_global_style_target`, `pc.unsupported_global_style_target`, `pc.nested_style_*`, `style-global-escape`, `slot-non-ambient-style`, motion `enter`/`exit` validation, nested/slot dead-code & variant tracking, CSS/XSS breakout hardening) | `[x] Landed` | `paperclip/tests/lint_core.rs`, `paperclip-html/tests/developer_unblocking.rs`, `paperclip-html/tests/developer_unblocking_fuzz.rs` |
| AC-8 | Opt-in `css_mode = "atomic"` (`dotwork.toml` + `pc-react --atomic`) with cascade-tier shorthand→longhand ordering, readable marker classes, and preserved `@keyframes`/`@starting-style` | `[x] Landed` | `paperclip-html/tests/developer_unblocking.rs`, `paperclip-html/tests/developer_unblocking_fuzz.rs` |
| AC-9 | LSP completions, hover docs (`style global`, portable triggers, `enter`, `prefer`), and quick-fixes (`slot-non-ambient-style`, `style-global-escape`) + fresh `docs/paperclip-llms.txt` within budget | `[x] Landed` | `paperclip-lsp/tests/lsp_integration.rs`, `paperclip/tests/ai_dx.rs` |
| AC-10 | Studio visual authoring (`inspect.rs`, strictly invertible `mutate.rs` with index-preserving undo, Right Inspector for `slot` ambient & amber `Global Targets`, LSP quick-fixes for `slot-non-ambient-style` & `style-global-escape`) | `[x] Landed (Core + Slot/Global Inspector + LSP)` | `paperclip/tests/core.rs`, `paperclip-html/tests/developer_unblocking_fuzz.rs`, `paperclip-lsp/tests/lsp_integration.rs`, `pnpm check:fast`; standalone `public style` Assets Inspector tab = follow-up in **[T56](./outstanding-tickets.md)** |
| AC-11 | Cross-engine live computed defaults & Webflow-style upstream cascade attribution (`ComputedNodeState` across HTML, SwiftUI, Compose, embedded React) | `[ ] Planned` | Tracked in **[T55](./outstanding-tickets.md)** |
| AC-12 | Universal motion & reduced-motion parity across Web (`prefers-reduced-motion`), SwiftUI (`accessibilityReduceMotion` + `.transition` / `.keyframeAnimator`), and Compose (`ANIMATOR_DURATION_SCALE` + `animate*AsState` / `AnimatedVisibility` / `rememberInfiniteTransition` + `lerp`) | `[x] Landed (Web + SwiftUI + Compose)` | `paperclip-html` & `paperclip-native` `developer_unblocking.rs` (**T57** landed) |
