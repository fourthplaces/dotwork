# Architecture — Unblocking Everyday Developers with Paperclip

> **Homework Doc:** [paperclip-developer-unblocking-homework.md](./paperclip-developer-unblocking-homework.md)
> **Constraint:** Zero breaking `.pc` grammar changes; Wall-clean across `paperclip`, `paperclip-html`, and `paperclip-native` (`node scripts/check-walls.mjs && pnpm test:walls`).

---

## 1. Minimal AST & Grammar Additions (`libs/rust/paperclip`)

Only **3 small, 100% additive extensions** to `paperclip::ast`:

1. **`StyleBlock` (`libs/rust/paperclip/src/ast.rs`):**
   - `#[serde(default, skip_serializing_if = "Option::is_none")] pub global_target: Option<String>` — parsed from `style global "<target>"` (composable with `variant` in either order: `style variant t.light global "blockquote"` or `style global "blockquote" variant t.light`). Distinct from `pseudo: Option<String>` (`"::placeholder"`).
   - `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub nested_styles: Vec<StyleBlock>` — parsed inside top-level `public style name { ... style variant hover { ... } style global ".cm-scroller" { ... } }`.
2. **`ChildNode::Slot` (`libs/rust/paperclip/src/ast.rs`):**
   - `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub styles: Vec<StyleBlock>` — parsed inside `slot name { style { ... } style global "blockquote" { ... } ...fallbackChildren }`.
3. **Validation, Triggers, & Linting (`ast.rs`, `schema.rs`, `lint/`):**
   - Expand `validate_style_pseudo` for modern pseudo-elements (`::details-content`, `::view-transition-*`, `::part(...)`, `::highlight(...)`).
   - Add target validation for `style global "<target>"`:
     - Disallowed at bare document root (must be anchored to a `slot`, `public style`, or element).
     - Validated per `TargetSchema`: `html` accepts non-empty CSS selectors; `swiftui` accepts `Button`, `TextField`, `Toggle`, `Label`, `Picker`, `List`, `ProgressView`; `compose` accepts `Text`, `Link`; other targets reject with clear diagnostic.
   - Add `style-global-escape` and `slot-non-ambient-style` lint rules in `paperclip/src/lint/` (default `warn`, configurable `off`/`warn`/`error` + `global_style_allowed_in: Vec<String>` in `dotwork.toml`), with full recursion across `nested_styles` and `slot.styles` for style rules, variant tracking, and dead-code analysis.
   - Treat `public style` as exported API (never flagged as unused private style).
   - Add `css_mode: CssMode` (`Standard` | `Atomic`) to `PaperclipProjectConfig` in `config.rs`.
   - Add target-aware `style global "..."`, portable trigger, `enter`, and `prefer()` completions + hover docs in `paperclip-lsp`.

---

## 2. HTML / CSS / React Compiler (`libs/rust/paperclip-html`)

1. **Exported `public style` + Atomic `PcStyle` Composition (`css.rs`):**
   - Every top-level `public style` in `graph.entry` compiles into deterministic atomic CSS rules (`pc-s-<hash8>`) in `@layer pc.base` (and `@layer pc.inner` for nested `style global`) covering base declarations, transitive `extends`, nested `style variant ...` (portable triggers + document variants), nested `style "::pseudo"`, and nested `style global "..."`.
   - Emits a tiny runtime helper `pcStyle(...inputs: PcStyleInput[]): string` (only when `public style` or `pcStyle` prop is used) that merges `Record<string, string>` maps left-to-right (expanding shorthands to canonical longhand keys so shorthand↔longhand overrides are exact) and returns a deterministic class string.
   - Emits `export const <styleName>: PcStyle = { ... };` in `.pc.tsx` and matching declarations in `.pc.d.ts` (alongside `export declare const <tokenName>: string;` for `public token`s and `export type PcStyle` / `export declare function pcStyle(...)`).
   - Component `style extends` also inherits nested variant/pseudo/global blocks from extended `public style`s.
2. **Modern CSS Lowering (`css.rs`):**
   - Portable triggers in `expand_trigger_atom`: add `open` (`:open`, `:popover-open`, `[open]`), `focusWithin` (`:focus-within`, `:has(:focus-visible)`), `disabled` (`:disabled`, `[aria-disabled="true"]`), `checked` (`:checked`, `[aria-checked="true"]`).
   - Add `starting_style: bool` on `CssRule` (supports `"@starting-style"` in `trigger { ... }` and automatic lowering of lifecycle `transition enter -> <state>` + `style variant enter`). Emit `@starting-style` rules strictly **after** active rules, and keep `enter` out of public boolean props (mirroring `blend_driven_variants`).
   - Support `"@position-try <name>"` in `CssRule` / `render_css`.
   - Emit `@property --<var>` rules for explicitly typed tokens (`color` → `<color>`, `length` → `<length>`, `angle` → `<angle>`, `percent` → `<percentage>`, `number` → `<number>`) in `lower_html_css_with_options`.
   - Support `prefer(preferred, ..., fallback: fb)` (matching T53's `glass(fallback: ...)` preferred-first convention) across HTML (emitting `fallback:` first and preferred value last in CSS) and SwiftUI/Compose (resolving cleanly to a native scalar).
   - Enforce strict 1-level nesting for `nested_styles` (only inside named top-level styles, never inside anonymous element styles or >1 level deep) so every named style maps 1:1 to a flat Studio Inspector state bar.
3. **Slot Ambient `style` & `style global` (`css.rs`):**
   - Plain `style { ... }` on `ChildNode::Slot` applies to the slot's enclosing host element rule (inheriting cleanly into slotted children).
   - `style global "<target>"` on a `slot`, `public style`, or element emits into `@layer pc.inner` with selector `.Host :where(<target>)` (0 specificity, below `@layer pc.base`), guaranteeing nested Paperclip components are never clobbered.
4. **React Host Ergonomics (`css.rs`):**
   - Add `html_element_type_for_tag(tag)` (`HTMLButtonElement`, `HTMLInputElement`, `HTMLDialogElement`, `HTMLAnchorElement`, `SVGSVGElement`, etc.) and emit `React.forwardRef<HTMLButtonElement, Base*Props>` + matching `.d.ts`.
   - Split `Base*Props` into own Paperclip props + `Omit<React.<Tag>HTMLAttributes<<El>>, keyof OwnProps | "className" | "style" | "children">` + `pcStyle?: PcStyleInput`.
   - Forward remaining root HTML/ARIA/`data-*`/event props onto the root JSX element via `_omit(props, OWN_PROP_KEYS)`, merging `rootClasses`, `pcStyle(props.pcStyle)`, `props.root?.className`, `props.className`, and `rootStyle` + `props.root?.style` + `props.style` deterministically.
5. **Opt-In Atomic CSS Mode (`css.rs`, `pc-react.rs`, `build_cmd.rs`):**
   - `HtmlLowerOptions.css_mode: CssMode` (`Standard` | `Atomic`).
   - In `Atomic` mode, plain single-class element rules expand shorthands to canonical longhands, deduplicate per `(media, container, supports, prop, value)` into `.p-<hash8>` classes, and sort stably by cascade tier (`0` broad shorthands → `1` directional shorthands → `2` longhands) before component variants and post-component `public style` rules, while retaining each element's readable marker class on DOM nodes.

---

## 3. Native Targets Parity (`libs/rust/paperclip-native`)

1. **SwiftUI (`swift.rs`):**
   - Emit exported `public style` blocks as `public enum <Name>Styles { public static let <name> = PaperclipStylePatch(...) }` (with `in_view_body = false` so hairlines/tokens emit static Swift 6 expressions and non-patchable `glass(...)` is cleanly skipped) + `View.paperclipStyle(_ styles: PaperclipStylePatch?...)` helper.
   - Lower `slot { style { ... } }` to `.foregroundStyle(...)` / `.font(.system(size:, weight:))` / `.tint(...)` on `content()`.
   - Validate and lower all 7 `swiftui_schema()` `style global` targets (`Button`, `TextField`, `Toggle`, `Label`, `Picker`, `List`, `ProgressView`) to native SwiftUI environment/control-style modifiers.
   - Resolve `prefer(preferred, fallback: fb)` natively (automatically using `fallback:` for web-only viewport units).
   - *(Follow-up)*: Native SwiftUI `enter` → `.transition(...)` and nested `style variant` inside exported `public style`s.
2. **Jetpack Compose (`compose.rs`):**
   - Emit exported `public style` blocks as `object <Name>Styles { val <name>: PaperclipStylePatch = ... }` + `Modifier.paperclipStyle(vararg styles: PaperclipStylePatch?)` helper.
   - Lower `slot { style { ... } }` and `style global "Text"` to `CompositionLocalProvider(LocalContentColor provides ..., LocalTextStyle provides ...) { content() }`, and `style global "Link"` to `MaterialTheme(colorScheme = MaterialTheme.colorScheme.copy(primary = ...))` + `TextDecoration.Underline`.
   - Resolve `prefer(preferred, fallback: fb)` natively to `Dp` / scalar expressions.
   - *(Follow-up)*: Native Compose `enter` → `AnimatedVisibility` and nested `style variant` inside exported `public style`s.

---

## 4. Homework Invariant Traceability

| Homework Invariant / Scenario | Architecture Mechanism |
|---|---|
| Import-order & shorthand/longhand collisions (#1, #2) | Exported `public style` compiles to atomic longhand-keyed `PcStyle` maps merged left-to-right by `pcStyle(...)` |
| Transitive `public style` extends (#3) | `flatten_style_for_css` + recursive nested-style flattening across `extends` |
| HTML prop collision / zero `never` (#4) | `OwnProps & Omit<React.<Tag>HTMLAttributes<El>, keyof OwnProps \| ...>` |
| Never drop internal classes / `--pc-*` vars (#5) | Fixed merge order: base/variant → `$$scopeClassName` → `pcStyle` → `root` → `className`; `--pc-*` vars spread before caller `style` |
| `@starting-style` order (#6) | Dedicated pass emitting `starting_style` rules after regular rules |
| `@property` safety (#7) | Emitted only for explicitly typed scalar primitives (`color`, `length`, `angle`, `percent`, `number`) |
| Nested `.pc` component inside `style global` slot (#8) | `@layer pc.inner` + `:where(<target>)` (strictly below `@layer pc.base`) |
| Misuse of `style global` (#9) | Parser bans bare root `style global`; `TargetSchema` validates targets; `style-global-escape` linter audits all usages |
| Atomic mode parity (#10) | Preserves layer/variant/override hierarchy; verified by dual-mode standard-vs-atomic test suite |
