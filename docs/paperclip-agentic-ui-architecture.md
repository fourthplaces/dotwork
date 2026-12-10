# Architecture — Making Paperclip Effortless & #1 for Agentic Coding (T62)

> **Homework Doc:** [paperclip-agentic-ui-homework.md](./paperclip-agentic-ui-homework.md)
> **Architectural Walls Preserved:** `paperclip` stays pure (zero `dotwork-*`, zero HTML/CSS); native linters live in `paperclip-native`; HTML linter stays in `paperclip-html`; shared multi-target orchestration (`verify`, `kit`, `agent_context`) lives in `dotwork-paperclip` and is consumed uniformly by `dotwork-cli` and `dotwork-server`.

---

## 1. Smallest Set of Primitives

Every affordance, flow, and behavioral invariant in [paperclip-agentic-ui-homework.md](./paperclip-agentic-ui-homework.md) reduces to **five minimal, wall-clean primitives**:

```mermaid
flowchart LR
    PC[".pc Workspace + dotwork.toml + engines/*/schema.json"] --> ASSIST["paperclip::agent_assist + spec\n(LLM normalizer, surgical parse hints, clean card)"]
    PC --> LINT["paperclip::lint + HtmlLinter\n+ SwiftUiLinter + ComposeLinter"]
    ASSIST --> VERIFY["dotwork_paperclip::verify\n(workspace verify + autoFix + Report Card + Host Call-Sites)"]
    LINT --> VERIFY
    PC --> CTX["dotwork_paperclip::agent_context\n(compressed 40-line token/component briefing + hooks/pointers)"]
    KIT["dotwork_paperclip::kit\n(11 strict-lint primitives, 1 token system, progressive contracts)"] --> CLI["dotwork-cli\n(verify, add, init --agent, agent sync, focused MCP)"]
    VERIFY --> CLI
    CTX --> CLI
    VERIFY --> SRV["dotwork-server\n(live MCP paperclip_verify + visual capture + staging)"]
    CTX --> SRV
    KIT --> SRV
    CLI --> EVAL["benchmarks/agent-ui-eval/\n(Track 1 Web Parity + Track 2 Universal Multi-Target)"]
```

### Primitive 1 — `paperclip::agent_assist` & Clean `pc-spec` Language Card
- **Pure, target-agnostic module in `libs/rust/paperclip/src/agent_assist.rs`:**
  - `normalize_llm_pc_draft(source: &str) -> NormalizedDraft`: Safe, deterministic pre-pass (strictly skipping strings and comments) that canonicalizes harmless mechanical LLM slips:
    - Top-level `export component|token|style|type|variant|font|trigger|transition|namespace` → `public ...`
    - `render { <Tag> ... }` → `render <Tag> ...`
    - Unquoted CSS pseudo-triggers in `trigger { :hover }` → `trigger { hover }` (for portable triggers) or `trigger { ":focus-visible" }`
    - `Tag(prop="val")` (`=` inside element/component call args) → `Tag(prop: "val")`
  - `diagnose_parse_error_hint(source: &str, err: &ParseError) -> String`: Recognizes the top cross-language LLM mistakes (JSX `<div className=...>`, raw CSS `.class { ... }`, Tailwind `class=`, SwiftUI `.padding()` modifier chains, bare declarations outside `style { ... }`, unquoted `:hover`, `export` keyword, `=` vs `:`) and emits an exact 1-line *"Write this instead:"* recovery hint.
- **`paperclip::spec` (`docs/paperclip-llms.txt`) refresh:**
  - Teaches bare portable triggers (`style variant hover { ... }`, `style variant focus { ... }`) instead of verbose `variant hovered trigger { ":hover" }`.
  - Adds a compact **"LLM Pitfalls → Write This Instead"** section while staying well under `LANGUAGE_CARD_MAX_TOKENS` (1,500 tokens).

### Primitive 2 — Native Platform Linters (`paperclip-native/src/lint.rs`)
- Two first-party `paperclip::TargetLinter` implementations registered alongside `HtmlLinter` in `dotwork_paperclip::dotwork_linter_registry()`:
  - **`SwiftUiLinter` (`target swiftui`):**
    - `native-target-size`: interactive controls (`Button`, `Toggle`, `Slider`, `Picker`, `Link`) with explicit width/height `< 44px`/`44pt`.
    - `native-a11y-label`: icon-only `Button` / `Image` missing accessible label (`label`, `accessibilityLabel`, or child `Text`).
    - `native-min-font-size`: explicit `fontSize < 11px`/`11pt`.
  - **`ComposeLinter` (`target compose`):**
    - `native-target-size`: interactive controls (`Button`, `IconButton`, `Switch`, `Checkbox`, `Slider`) with explicit width/height `< 48px`/`48dp`.
    - `native-a11y-label`: `Image` / `Icon` / `IconButton` missing `contentDescription` / `label` / child `Text`.
    - `native-min-font-size`: explicit `fontSize < 11px`/`11sp`.
- Core rule IDs (`native-target-size`, `native-a11y-label`, `native-min-font-size`) registered in `paperclip::lint::ALL_RULES` so presets (`relaxed`/`recommended`/`strict`), `dotwork.toml` overrides, and `// pc-allow(...)` work identically across Web, iOS, and Android.

### Primitive 3 — Shared `dotwork_paperclip::verify` Engine
- Pure, zero-I/O verification engine shared by `dotwork-cli` (`dotwork verify`), standalone `dotwork mcp`, and `dotwork-server` (`paperclip_verify`):
  1. Accepts entry `path`, `source`, full workspace `files` map (allowing downstream caller verification across the whole workspace!), `LintConfig` (loaded from project `dotwork.toml`), `extra_schemas` (loaded from workspace `engines/*/schema.json`), `auto_fix: bool`, and optional `variants`.
  2. Runs optional `normalize_llm_pc_draft` (when `auto_fix: true`), parses with surgical `diagnose_parse_error_hint`, builds merged workspace `PcGraph` (entry + any sibling files importing it so breaking a shared prop/variant surfaces immediately), validates with `dotwork_schema_registry()` + `extra_schemas` + `dotwork_linter_registry()` + project `LintConfig`, and executes one bounded `apply_safe_fixes()` pass + re-validate.
  3. Lowers for `effective_target()` (`html`, `swiftui`, `compose`, `dotwork/skin`, `dotwork/brushwork`, or validated `custom/*` schema).
  4. Emits **Host Call-Site Snippets** (`host_usage: Vec<HostCallSite>`) for every `public component` in the verified file (exact React JSX import + usage, SwiftUI initializer, or Compose `@Composable` call), plus `DesignSystemReport` (`report_card`) and full `lint_findings` (`related`, `fix`, `fix_context`).

### Primitive 4 — Zero-Fragmentation Starter Kits (`dotwork_paperclip::kit`)
- Declarative registry of **11 core primitives**: `button`, `badge`, `card`, `input`, `select`, `tabs`, `dialog`, `popover`, `menu`, `toast`, `sheet`.
- **Single-token-system binding (zero competing token files):**
  - Inspects any existing `TokenFile` in the workspace (`tokens.pc`/`theme.pc`) and semantically maps each needed role (`surface`, `surfaceAlt`, `ink`, `inkMuted`, `border`, `accent`, `accentInk`, `danger`, `dangerInk`, `scrim`, `spaceXs`/`Sm`/`Md`/`Lg`, `radiusSm`/`Md`/`Pill`) to the repo's real tokens (e.g., `bgCanvas`/`ground`/`surface`, `textPrimary`/`text`/`ink`, `accentPrimary`/`accent`, `s2`/`s4`/`spaceMd`).
  - If the repo has no `TokenFile`, creates one clean WCAG-AA light/dark `tokens.pc`.
  - If an existing `TokenFile` is missing a few semantic roles (e.g., `scrim` or `danger`), appends *only* those missing tokens into a cleanly marked section of the existing token file (or reports them cleanly in `--dry-run`) — **always 1 canonical token file**.
- **Progressive multi-target layout:**
  - Single-target install (`html`, `swiftui`, or `compose`): writes clean `<dir>/<name>.pc` (+ zero-dep native HTML/ARIA `<name>.controller.tsx` for interactive Web primitives) with zero extra contract files.
  - Multi-target install (`--target all` or multiple targets): writes shared `<dir>/contracts.pc` (`public type <Name>Props`) + `<dir>/<target>/<name>.pc` implementing `api.<Name>Props`.
- **Strict-lint CI gate:** Rust unit tests verify every primitive × target (`html`, `swiftui`, `compose`) passes `LintPreset::Strict` with **0 errors and 0 warnings**.

### Primitive 5 — Compressed Agent Context, 15ms Post-Edit Hook, Focused MCP & Two-Track Eval
- **`dotwork_paperclip::agent_context`:**
  - Compresses any workspace (even 3,798-line `tokens.pc`!) into a compact `.dotwork/AGENT.md`: compiler language card + **role-grouped semantic token summary** (deduplicated base tokens + list of theme modes/variants, never raw variant deltas) + `public style` mixins + `public type` contracts + `public component` interfaces + configured targets & discovered `engines/*/schema.json` + active lint rules.
  - Non-destructive, byte-idempotent repo wiring via `dotwork init --agent` / `dotwork agent sync`:
    - `.dotwork/AGENT.md` (canonical briefing)
    - `.claude/skills/paperclip/SKILL.md` (thin pointer)
    - `.claude/settings.json` (non-destructively merged `PostToolUse` hook running `dotwork verify --fix --json` on edited `.pc` files)
    - `.cursor/rules/paperclip.mdc` (thin pointer)
    - `AGENTS.md` (fenced `<!-- dotwork:agent:start --> ... <!-- dotwork:agent:end -->` block)
    - `.mcp.json` (non-destructively merged `"dotwork": { "command": "dotwork", "args": ["mcp"] }`)
- **Focused Coding-Agent MCP Profile (`dotwork mcp`):**
  - Default `coding` profile exposes a crisp ~10-tool surface (`paperclip_verify`, `dotwork_agent_context`, `dotwork_kit_list`, `dotwork_kit_add`, `dotwork_pc_inspect`, `dotwork_check`, `dotwork_project_config`, `dotwork_compile`, `dotwork_render`, `dotwork_commands`) plus resources `dotwork://paperclip/spec` and `dotwork://paperclip/project-context` — working 100% standalone with no Studio daemon, and seamlessly delegating live visual capture/staging when connected to `dotwork-server`. Passing `--profile studio` exposes the full 94-tool Studio/canvas/room suite.
- **Two-Track Eval Suite (`benchmarks/agent-ui-eval/`):**
  - **Track 1 (Web Parity):** Paperclip HTML vs. Tailwind vs. StyleX across 3 realistic UI tasks (`settings-card`, `command-dialog`, `pricing-filter-bar`).
  - **Track 2 (Universal Multi-Target):** Shared contracts + tokens verified across Web + SwiftUI 6 + Jetpack Compose via the real `dotwork verify --json`.
  - Offline `--self-test` (< 2s, CI-safe) + `--live --agent claude|gemini|codex` scorecard runner.

---

## 2. Homework Invariant Traceability

| Homework Invariant / Edge Scenario | Exact Mechanism |
|---|---|
| 3,798-line `tokens.pc` context explosion (#1) | `agent_context::summarize_tokens` groups unique base tokens by semantic role and lists variant/mode names only, capping output cleanly under budget. |
| 94-tool MCP bloat (#3) | `dotwork mcp` defaults to `--profile coding` (~10 focused tools); `--profile studio` opts into the full 94-tool Studio surface. |
| Headless & live parity (#3) | Shared `dotwork_paperclip::verify` + `kit` + `agent_context` power `dotwork verify`, standalone `dotwork mcp`, and `dotwork-server` identically. |
| Forgiving LLM edits without grammar rot (Aff #5) | `normalize_llm_pc_draft` + `apply_safe_fixes` canonicalize mechanical slips on `--fix`/`autoFix: true` while keeping on-disk `.pc` strictly canonical. |
| Instant feedback without MCP memory (Aff #6) | `dotwork init --agent` installs a non-destructive Claude `PostToolUse` hook running `dotwork verify --fix --json` in ~15ms on `*.pc` edits. |
| Single canonical token system (Inv #2) | `kit::resolve_token_binding` maps onto the repo's existing `TokenFile` and only appends missing semantic roles cleanly instead of creating a rival file. |
| Progressive multi-target complexity (Inv #3) | Single-target `dotwork add` emits direct `.pc` files; multi-target installs emit shared `contracts.pc` + `implements api.<Name>Props`. |
| Cross-file breakage catch (#5) | `verify_pc_workspace` validates the candidate file together with workspace siblings importing it. |
| Strict-lint purity across all targets (Inv #7) | `HtmlLinter` + `SwiftUiLinter` + `ComposeLinter` run under `LintPreset::Strict` in `kit.rs` unit tests asserting 0 errors & 0 warnings. |
| Safe `.mcp.json` / `AGENTS.md` / `.claude/settings.json` (#4) | Fenced comment replacement + JSON object merge refusing malformed JSON without truncating; byte-idempotent on repeat runs. |
