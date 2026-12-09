# Architecture — Paperclip Multi-Altitude Static Analysis & Linter

> **Status:** Occam's-Razor Architecture (Tracing directly to [paperclip-linting-and-analysis-homework.md](./paperclip-linting-and-analysis-homework.md) & [paperclip-static-analysis-catalog.md](./paperclip-static-analysis-catalog.md)).  
> **Architectural Walls Preserved:** `paperclip` stays 100% target-agnostic (zero HTML/CSS/Dotwork deps); `paperclip-html` owns HTML/CSS rules (zero Dotwork deps); `paperclip-lsp` stays Dotwork-agnostic (host injects registries); `.pc` grammar stays 100% backwards-compatible.

---

## 1. Smallest Set of Primitives

Every affordance, scenario, and invariant in the homework and catalog reduces to **six minimal, composable primitives**:

```mermaid
flowchart LR
    PC[".pc Workspace + dotwork.toml"] --> PARSE["paperclip::parser\n(AST + // pc-allow round-trip)"]
    PARSE --> GRAPH["paperclip::PcGraph"]
    GRAPH --> CORE["paperclip::lint\n(Target-Agnostic Core + 6 Analysis Primitives)"]
    GRAPH --> HTML["paperclip-html::HtmlLinter\n(impl TargetLinter: CSS + HTML + A11y + Defensive CSS)"]
    HTML --> CORE
    CORE --> REPORT["LintReport\n(Diagnostics + Safe Fixes + Design System Report Card)"]
    REPORT --> CLI["dotwork check / pc-lint\n(--strict, --fix, --report)"]
    REPORT --> LSP["paperclip-lsp\n(Live Squiggles + Quick Fixes)"]
    REPORT --> AI["dotwork-server / MCP\n(brief.pcDiagnostics + dry_run gate + paperclip_verify)"]
```

### Primitive 1 — Round-Trip `// pc-allow(...)` Directives in `paperclip` AST
- **Syntax (zero grammar breakage):**
  ```pc
  // pc-allow(no-magic-spacing): optical icon alignment
  marginTop: -2px

  marginTop: -2px // pc-allow(no-magic-spacing): optical icon alignment
  ```
- **Model:**
  ```rust
  pub struct LintAllowDirective {
      pub rules: Vec<String>,   // empty -> flagged as pc.invalid_allow
      pub reason: String,       // empty -> flagged as pc.invalid_allow
      pub line: usize,          // 1-based comment line
      pub target_line: usize,   // same line (trailing) or next non-empty line (leading)
      pub span: Span,
  }
  ```
- **Round-Trip Guarantee:** `parse_document` captures `// pc-allow...` comments into `Document.lint_allows` *and* attaches them onto the target declaration/block/element/component (`Decl`, `StyleBlock`, `ElementNode`, `ComponentDecl`, `TokenDecl`) with `#[serde(default, skip_serializing_if = "Vec::is_empty")]`, so `serialize_document` / `pc-fmt` / Studio mutations preserve every `// pc-allow(...)` verbatim.
- **Self-Pruning & Guardrails:**
  - Only `DiagnosticAltitude::Lint` diagnostics can be suppressed (never `Syntax`, `Target`, `Graph`, `Component`, or hard `Style` errors).
  - Locked rules (`[paperclip.lint].locked_rules`) reject inline bypass.
  - Unused `// pc-allow(...)` directives emit `pc.unnecessary_allow` (with safe auto-fix to remove).
  - Missing rule name, wildcard `*`, or empty reason emits `pc.invalid_allow`.

### Primitive 2 — Single-Turn Rich `Diagnostic` Payload (`paperclip::schema`)
Backwards-compatible additions to `Diagnostic` (all `#[serde(default, skip_serializing_if = ...)]`):
- `related: Vec<DiagnosticSpan>` — secondary labeled locations (`file`, `line`, `col`, `label`) for multi-span bugs (e.g., ancestor `overflow: hidden` + child `position: sticky`, or both near-duplicate buttons).
- `fix: Option<LintFix>` — deterministic **safe** auto-fix (`title`, `file`, `span` / byte range, `replacement`) shared by CLI `--fix` and LSP `codeAction`.
- `fix_context: Option<serde_json::Value>` — structured single-turn AI remedy payload (`tokenHome`, `importAlias`, `nearestTokens`, `requiredVariants`, `candidateMixin`, `sharedDecls`, `diffDecls`) so agents resolve violations in **1 turn** instead of ping-ponging.

### Primitive 3 — Zero-Config + Configurable `[paperclip.lint]` (`paperclip::config` & `paperclip::lint`)
- **Presets:** `off` | `relaxed` | `recommended` (default) | `strict`.
- **Zero-Config Auto-Inference:** When not explicitly overridden:
  - Token home is inferred from workspace `PcFileKind::TokenFile` documents (e.g., `tokens.pc` / `theme.pc`).
  - Spacing & radius scales are inferred from existing spacing/radius tokens in those files.
  - Theme variants (`light`, `compact`) are inferred from declared `public variant` + `token variant` blocks.
  - Public style mixins & primitives are indexed automatically across the graph (including read-only mounted packages as *remedy providers* while never reporting errors inside read-only packages).
- **Knobs in `dotwork.toml`:**
  ```toml
  [paperclip.lint]
  preset = "strict" # off | relaxed | recommended | strict
  tokens_only_in = ["tokens.pc", "theme.pc"]
  mixins_only_in = ["styles.pc"]
  primitives_only_in = ["primitives.pc"]
  primitive_tags = ["button", "input", "select", "textarea", "dialog"]
  locked_rules = ["tokens-only-in", "css-no-important"]
  color_distance_threshold = 5.0
  overlap_min_props = 4
  overlap_min_ratio = 0.75
  require_logical_properties = false
  box_sizing_border_box_global = true

  [paperclip.lint.rules]
  no-magic-color = "error"
  no-magic-spacing = "error"
  prefer-mixin = "warn"

  [[paperclip.lint.overrides]]
  paths = ["explorations/**", "playground/**"]
  preset = "relaxed"

  [[paperclip.lint.layers]]
  name = "tokens"
  paths = ["tokens.pc", "theme.pc"]
  can_import = []
  ```

### Primitive 4 — Target-Agnostic Core Engine (`paperclip::lint`) + `TargetLinter` Trait
Six reusable analysis helpers run once over `PcGraph` (O(workspace) linear passes, sub-millisecond on typical projects):
1. **`TokenMatrixIndex`**: Indexes every local + imported token across `base` and all declared variants, classifies categories (`Color`, `Spacing`, `Radius`, `Typography`, `Shadow`, `ZIndex`, `Motion`, `Opacity`), parses CSS hex/`rgb`/`rgba`/`hsl` into sRGB + CIE Lab for perceptual ΔE distance and WCAG 2.1 luminance/contrast ratio!
2. **`ResolvedStyleView`**: Resolves token references, compound maps (`padding: { x, y }`, `border: { ... }`, `shadow: { ... }`, `font: { ... }`), `calc(...)` operands, and `style extends` mixin chains once per style block.
3. **`StyleAndComponentFingerprinter`**: Normalizes declaration maps (filtering trivial 2–3 prop flex-centering boilerplate for cluster overlap), matches elements against existing `public style` mixins (`prefer-mixin`), detects repeated clusters (`extract-mixin`), detects near-duplicate components (`duplicate-component`), repeated triggers/transitions, and repeated caller `override` abuse.
4. **`StateAndMotionAnalyzer`**: Checks contradictory exclusive variant combos (`sm + lg`), unstyled exclusive variant arms, duplicate/conflicting `style variant` blocks, redundant variant/mixin overrides, empty style blocks, unused/broken transitions, and Inspector `docco` bounds (`@min >= @max`, default out of range, missing slot fallbacks).
5. **`WorkspacePolicyEvaluator`**: Checks `tokens-only-in`, `mixins-only-in`, `layers` import boundaries, naming conventions, duplicate/colliding tokens (respecting semantic aliases & variant divergence), theme-variant completeness, off-scale token bloat, unused private (and optional public) symbols, and broken local asset paths.
6. **`TargetLinter` Extension Point**:
   ```rust
   pub trait TargetLinter: Send + Sync {
       fn target_id(&self) -> &str;
       fn lint(&self, ctx: &LintContext<'_>, out: &mut Vec<RawLintFinding>);
   }
   ```
   Central `lint_graph()` runs core passes + matching `TargetLinter`s, then uniformly applies:
   - path overrides & effective rule severities (`Off` / `Warn` / `Error`),
   - read-only external package filtering (remedies indexed, diagnostics skipped),
   - `// pc-allow(...)` matching + locked-rule validation + `pc.unnecessary_allow` pruning,
   - deterministic sorting (`file`, `line`, `col`, `code`),
   - **Design System Report Card** aggregation (`LintReport.summary`).

### Primitive 5 — `paperclip-html::HtmlLinter` (`impl TargetLinter` for `"html"`)
Cleanly encapsulates all HTML/CSS domain knowledge outside `paperclip` core:
- **CSS Correctness & Value Semantics**: `css-quoted-comma-list` (catches `fontSans = "Geist, -apple-system, sans-serif"` even through token indirection!), `css-unknown-property` (with "Did you mean?"), `css-invalid-value`, `css-no-important`, `css-shorthand-override`, `css-no-transition-all`, `css-layout-animation`, `css-legacy`, `css-canonical-shorthand`.
- **Self & Parent↔Child Layout Context Walk**: `css-inert-property` (`gap`/`alignItems` without flex/grid, `top`/`zIndex` on static, `width`/`marginTop` on inline, `objectFit` on `div`, broken `textOverflow: ellipsis`, inert `backdropFilter` on opaque fill), `css-inert-child-property` (`flex`/`alignSelf`/`order` in non-flex parent, `gridColumn` in non-grid parent, flex-row ellipsis missing `minWidth: 0`), `css-sticky-trap` (`position: sticky` missing inset or inside `overflow: hidden` ancestor — multi-span!), `css-stacking-context-trap` (`zIndex` inside ancestor `transform`/`filter`/`backdropFilter`/`opacity < 1` — multi-span!), `css-unanchored-absolute`, `css-no-fixed-in-component`, `css-absolute-spaghetti`, `css-overflow-clip-popover`.
- **Defensive CSS**: `css-overscroll-contain` (scrollable positioned overlays), `css-img-object-fit` (fixed `width`+`height` `<img>`), `css-background-repeat`, `css-viewport-unit` (`100vh` → `100dvh`), `css-box-model-overflow`, `css-negative-magic-margin`, optional `css-logical-properties`.
- **Strict HTML Semantics & A11y**: `html-clickable-non-interactive`, `html-button-type` (safe auto-fix), `html-img-alt`, `html-icon-button-label`, `html-anchor-href`, `html-unsafe-target-blank` (safe auto-fix), `html-nested-interactive` (cross-component!), `html-invalid-nesting` (HTML content model: block-in-`<p>`/`<span>`, `<li>` outside list), `html-focus-visible`, `html-outline-none`, `html-disabled-state`, `html-target-size`, `html-min-font-size`, `html-no-user-select-prose`, `html-primitive-ownership`, `html-wrapper-div-soup`, `html-max-depth`.

### Primitive 6 — Single-Source Plumbing Across Every Consumer
- **`validate_graph` stays 100% backwards-compatible** (runs structural/semantic checks + default core lints); new `validate_graph_with_lint(graph, schemas, linters, config) -> ValidationReport` runs everything through one funnel.
- **`dotwork-cli`**:
  - `dotwork check` gains `--strict`, `--fix`, `--report` (prints Design System Report Card), respects `dotwork.toml [paperclip.lint]`, surfaces `Error`, `Warning`, `Info`, `hint`, `related`, and active `pc-allow` counts.
  - Standalone `pc-lint` CLI binary in `paperclip-html` (or `dotwork lint` alias) for pure Paperclip repos.
- **`paperclip-lsp`**: Accepts `LinterRegistry` + `[paperclip.lint]`; surfaces exact severities, related span notes, and executes `Diagnostic.fix` directly as LSP quick fixes!
- **`dotwork-server`**:
  - `dry_run_verify_pc_text`, `verify_channel_draft`, `paperclip_verify` MCP, and `brief.pcDiagnostics` all run `validate_graph_with_lint` with `HtmlLinter` + project `[paperclip.lint]` — preserving `hint`, `related`, `fixContext`, and warnings so the AI cleans up in 1 turn!
  - Live Stage rendering (`pc_live.rs`) **never** blocks on lint errors.
- **`paperclip-native` 5-line companion fix**: Support `Expr::Comma` in `extract_primary_font_family` so valid `"Geist", -apple-system, sans-serif` compiles cleanly on SwiftUI & Jetpack Compose too.

---

## 2. Traceability Matrix (Homework Invariants → Mechanisms)

| Homework Invariant / Hard Scenario | Exact Mechanism |
|---|---|
| Live preview never bricks on lint | `pc_live.rs` compiles Stage output independently of lint `Error`s; only write/staging/CLI gates block on lint `Error`s. |
| Single-turn AI self-healing | `Diagnostic.fix_context` pre-joins `tokenHome`, `importAlias`, nearest tokens + ΔE, and active `requiredVariants`; `staging.rs` & `mcp.rs` pass full `Diagnostic` (including `hint`, `related`, `fixContext`) to AI. |
| Anti-token-bloat / AI gaming | `TokenMatrixIndex` combines `no-magic-*` with `duplicate-token`, `near-duplicate-token` (ΔE), `off-scale-token`, and reuse-first hints. |
| Justified escape hatch without rot | `// pc-allow(<rule>): <reason>` parsed & round-trip serialized; `pc.invalid_allow` rejects wildcards/missing reasons; `pc.unnecessary_allow` prunes stale ignores; `locked_rules` protects hard walls. |
| Zero false-positive storm | Property-aware structural exemptions (`0`, `1px`, `100%`, `auto`, `none`, `transparent`, `currentColor`, `inherit`, `±1px` optical nudges); semantic aliases & variant-divergent tokens exempt from duplicate-token; trivial 2–3 prop flex idioms filtered from cluster overlap. |
| Multi-target wall purity | `TargetLinter` trait in `paperclip`; `HtmlLinter` lives strictly in `paperclip-html`; HTML/CSS rules only run when `doc.effective_target() == "html"`. |
| Read-only external packages | `PcGraph` package metadata marks read-only mounts; `TokenMatrixIndex` & `StyleFingerprinter` index their exports as remedies while `lint_graph` suppresses emitting diagnostics against read-only files. |
| Zero cascading lint noise on syntax errors | Parser errors short-circuit before `lint_graph` runs on broken files. |
| Safe vs. guided auto-fixes | Only zero-ambiguity rewrites populate `Diagnostic.fix`; judgment refactors populate `hint` + `fix_context` only. |
| Holistic visibility | `LintReport.summary` computes Project-Wallace-style Design System Report Card (unique vs tokenized counts, adoption %, overlap clusters, theme coverage, active `pc-allow` count). |
