# Design Homework — Making Paperclip Effortless & #1 for Agentic Coding (T62)

> **Status:** Design Homework — Pressure-Tested & Approved.
> **Architecture Spec:** [paperclip-agentic-ui-architecture.md](./paperclip-agentic-ui-architecture.md)
> **Ticket:** [T62 in `docs/outstanding-tickets.md`](./outstanding-tickets.md)
> **Core Question:** In 2026→2027, when autonomous coding agents (Claude, Gemini, Codex, Cursor, Antigravity, CI agents) write and maintain most UI end-to-end across Web, iOS, Android, and visual engines, **what makes Paperclip genuinely *easier*, faster, and higher-quality for an agent to use than Tailwind, StyleX, or hand-written SwiftUI/Compose?**

---

## 1. Problem & Non-Goals

### The Real Agent Job (and Why Paperclip Is Still Harder Than It Should Be Today)
Frontier models have seen billions of lines of Tailwind, React CSS, and SwiftUI, and almost zero lines of Paperclip (`.pc`). For an agent to succeed on Turn 1—and actually produce *better* UI in Paperclip than in Tailwind or StyleX—Paperclip has to compensate for zero pretraining familiarity with **unmatched clarity, tiny context cost, instant self-healing feedback, and zero ceremony**.

Auditing the real experience of an agent dropped into a Paperclip repo today exposes **six root friction points**:

1. **Context explosion on real projects:**
   - Real token files can be thousands of lines long (e.g., `examples/prism-phone/pc/tokens.pc` is 3,798 lines across 12×12 OKLCH theme combinations). An agent opening `tokens.pc` to pick a color burns ~25,000 tokens of context window.
   - Connecting to `dotwork-server` dumps **94 MCP tool definitions** into the agent's prompt, drowning tool selection and burning thousands of tokens every turn.
2. **Headless coding agents are second-class citizens:**
   - Most agentic coding in 2026→2027 happens in terminals, IDE agent panels, or cloud sandboxes with **no Studio window running**.
   - Today, standalone `dotwork mcp` does not expose `paperclip_verify`, the compiler language card, or a project context summary. Even when Studio *is* running, `paperclip_verify` ignores the repo's `dotwork.toml` lint config, drops structured auto-fix & single-turn remedy payloads (`fix`, `fixContext`), cannot auto-apply safe fixes in-turn, omits the Design System Report Card, and does not know workspace custom engines (`engines/*/schema.json`).
3. **Syntax & host-wiring guesswork burns repair turns:**
   - Agents instinctively bring CSS/JSX/SwiftUI habits into `.pc` (writing `<div className="...">`, `justify-content:` instead of camelCase, unquoted `:hover`, forgetting `style { ... }`, or forgetting `public`). Generic parser errors (*"expected `{`, found `=`"*) force 2–4 blind guessing turns.
   - After writing a valid `.pc` component, agents still have to hunt for the generated host import path and exact React / SwiftUI / Jetpack Compose call-site signature (props, variants, slots, theme modifiers).
4. **Starting from a blank file vs. fragmenting the design system:**
   - Without idiomatic starter primitives, agents reinvent buttons, dialogs, inputs, tabs, menus, and sheets from scratch—creating inconsistent accessibility, keyboard handling, and styling.
   - Conversely, naive starter kits that inject a *second* token file or force multi-file enterprise ceremony on a simple repo make life *harder* for agents, causing token fragmentation and confusion over which tokens/files are canonical.
5. **Uneven universality across targets and engines:**
   - Web (`html`) has 40+ deep static checks (focus-visible, button types, 44px touch targets, sticky/stacking traps, inert CSS), while native iOS (`swiftui`), Android (`compose`), and custom engines (`dotwork/skin`, `dotwork/brushwork`, `custom/*`) lack equivalent platform accessibility/ergonomics checks and smooth verification.
   - Agent onboarding must work identically whether the repo is pure Web, pure SwiftUI, pure Compose, GPU/Lottie visual engines, or all of the above.
6. **No objective proof vs. Tailwind and StyleX:**
   - Without a fair, repeatable head-to-head eval measuring both **Web parity** (Paperclip vs. Tailwind vs. StyleX) and **Universal multi-target capability** (Web + iOS + Android from one system), we are guessing which friction points actually cost agents turns or degrade visual taste.

### Explicit Non-Goals (v1)
- **Not inventing extra ceremony or parallel token systems for agents to juggle:** Never introduce a second competing token file or mandatory multi-file boilerplate on simple single-target repos.
- **Not adding mandatory third-party UI runtime dependencies** (e.g., forcing Radix/MUI/Chakra peer deps) to default starter primitives; default interactive primitives must work zero-dep using platform-native capabilities while remaining composable with external headless libraries.
- **Not clobbering user-authored repo instructions or customized primitives:** Existing `AGENTS.md`, `CLAUDE.md`, `.mcp.json`, `tokens.pc`, and modified `.pc` files must never be silently overwritten.
- **Not running paid live LLM calls during CI:** Automated CI verifies the eval harness offline and deterministically; live frontier model comparisons are explicit on-demand runs.
- **Not duplicating T61's full headless browser visual-matrix runner:** T62 focuses on making authoring, orientation, scaffolding, single-turn verify/fix, native lint parity, and evaluation effortless, with clean hooks to consume T61's visual matrix once available.

---

## 2. Required User (Agent & Human) Affordances

### Family A — Ultra-Compact, Always-Accurate Agent Orientation ("Zero-Hunt Onboarding")
1. **Tiny, budgeted Project Briefing (never a 4,000-line dump):**
   - Regardless of whether `tokens.pc` is 20 lines or 20,000 lines, an agent can obtain a **compact, token-budgeted briefing** (both on disk and live via CLI/MCP) containing:
     - The compiler-synced Paperclip v2 language card (target-agnostic core + only the target/engine idioms active in *this* repo).
     - A **deduplicated semantic token summary** (token names, categories/types, base values, and list of declared theme/mode variants — *without* dumping hundreds of repetitive `token variant` override blocks).
     - Existing `public style` mixins, `public type` contracts, `public component` signatures (props, variants, slots), and any custom workspace engines (`engines/*`).
     - Active lint preset, locked rules, and the exact verify command/tool.
2. **One-command repo setup for every 2026→2027 agent harness:**
   - Running one setup command wires Paperclip cleanly into the repo for all major coding agents (universal `AGENTS.md`, Claude Code skill, Cursor rule, MCP server config) via thin, idempotent pointers to a single canonical briefing file—zero duplicate prose, zero clobbering of existing team instructions or other MCP servers.
3. **Curated, low-noise agent tool surface:**
   - A headless coding agent connecting via MCP should see a **small, high-signal, task-focused tool set** (orient, inspect, scaffold, verify/fix, build/check) rather than getting drowned in 94 Studio/canvas/room/paint tools when it just wants to author and verify UI code.

### Family B — 1-Turn Closed Verify + Self-Heal Loop (Universal Across Every Target & Engine)
4. **Identical verify experience headless and Studio-connected:**
   - Whether running in a terminal, CI sandbox, standalone MCP, or attached to a live Studio session, an agent invokes **one** verify action and gets the complete pipeline: syntax → dependency graph → target schema (including workspace custom engines) → project-configured lint (`dotwork.toml`) → target lowering → Design System Report Card → optional visual capture / non-destructive staging when a live Studio session is attached.
5. **Agent-friendly syntax recovery & forgiving canonicalization ("Postel's Law for LLMs"):**
   - Safe mechanical slips from CSS/JSX/TS muscle memory (`export` instead of `public`, kebab-case CSS keys, unquoted CSS pseudo triggers like `:hover`, `arg="val"` instead of `arg: "val"`, `render { <Tag> ... }`, legacy `var(t.x)`) are automatically normalized into 100% canonical `.pc` when auto-fix is enabled.
   - Non-trivial cross-language mistakes (JSX `<tag className=...>`, raw CSS `.card { ... }`, Tailwind `class=`, SwiftUI `.padding()` chains, bare style declarations outside `style { ... }`) produce **actionable, example-backed "Write this instead:" recovery hints** so the agent fixes them in 1 turn.
6. **Automatic post-edit feedback loop (< 15ms Rust guardrail):**
   - Repo agent setup optionally wires a lightweight post-edit hook on `*.pc` files so agents editing `.pc` directly via standard file tools immediately receive auto-formatted/auto-fixed source, diagnostics, nearest tokens, and generated host call-sites without needing to remember to invoke a separate MCP tool.
7. **Bounded 1-turn safe auto-fix & workspace caller verification:**
   - Requesting auto-fix applies all deterministic, behavior-preserving fixes in a single bounded pass, re-validates immediately (including downstream `.pc` callers in the workspace graph), and returns the cleaned source plus only the remaining judgment issues (each with exact span, related spans, nearest workspace token + perceptual distance, and concrete remedy).
8. **Host call-site signature right in the verify verdict:**
   - When verification succeeds, the agent immediately sees the exact host API generated for the verified component(s) (React/TSX props/variants/slots, SwiftUI view initializer/modifiers, or Compose `@Composable` signature) so wiring the component into app code succeeds on the first try with zero extra file reads.
9. **Universal platform accessibility & ergonomics guardrails:**
   - Native targets (`swiftui`, `compose`) receive first-party platform lints comparable in spirit to HTML's guardrails (44pt iOS / 48dp Android interactive touch targets, missing accessibility labels / `contentDescription` on icon controls and images, tiny unreadable font sizes, unguarded heavy motion without reduced-motion awareness, and cross-target contract checks).
   - Custom engines (`dotwork/skin`, `dotwork/brushwork`, and workspace `engines/*/schema.json`) are validated seamlessly by the exact same verify loop.

### Family C — Frictionless, Zero-Fragmentation Starter Primitives
9. **Discoverable, multi-target primitive catalog:**
   - Agents and humans can list available starter primitives (`button`, `badge`, `card`, `input`, `select`, `tabs`, `dialog`, `popover`, `menu`, `toast`, `sheet`) with descriptions, supported targets, and props/variants.
10. **Single-token-system installation (never creating competing token files):**
    - When installing primitives into a repo that **has no token file**, install one clean, WCAG-AA light/dark `tokens.pc`.
    - When installing into a repo that **already has a token file** (regardless of naming convention: `bgCanvas`/`textPrimary`, `ground`/`text`, `surface`/`ink`, `glass`/`ink`, etc.), map/bind the installed primitives cleanly to the repo's existing tokens (by semantic match or explicit mapping, falling back only for genuinely missing roles with clear reporting) so there is **always one canonical token system**, never two competing ones.
11. **Progressive multi-target structure (zero unnecessary ceremony):**
    - In a single-target repo (e.g., pure Web or pure SwiftUI), installing `button` writes only what that target needs (clean `.pc` + minimal zero-dep behavior controller if interactive on Web)—no unnecessary `contracts.pc` boilerplate.
    - In a multi-target repo (or when explicitly requesting multiple targets), installing `button` automatically creates/updates the shared target-agnostic contract (`public type ButtonProps`) and platform-idiomatic implementations implementing it so Web, iOS, and Android stay in lockstep.
12. **Strict-lint purity guarantee:**
    - Every installed primitive compiles cleanly and passes the strictest lint preset with **0 errors and 0 warnings** on every supported target on day 1.

### Family D — Fair, Two-Track Agentic UI Eval Suite
13. **Two benchmark tracks reflecting real 2026→2027 agentic coding:**
    - **Track 1 — Web Parity (Paperclip HTML vs. Tailwind vs. StyleX):** Identical realistic UI tasks (settings/form card, accessible modal/command dialog, responsive filter + pricing view) with light/dark themes, accessibility, and responsive requirements.
    - **Track 2 — Universal Multi-Target (Web + iOS SwiftUI 6 + Android Compose):** Shared tokens + shared component contracts compiled and verified across all three platforms (plus custom visual engine mounting), where web-only styling tools cannot follow.
14. **Fair, deterministic multi-axis grading + reproducible live runs:**
    - Credits valid semantic tokens equally across stacks (Paperclip `t.*`, Tailwind semantic theme tokens / CSS vars, StyleX `defineVars`).
    - Measures: first-try & post-repair compile validity, token adherence %, WCAG contrast & platform accessibility, dark/responsive/reduced-motion completeness, cascade/specificity hygiene, and agent turn/context efficiency.
    - Runs offline in seconds against golden & intentionally-flawed fixtures for CI, and supports on-demand live runs against real coding agents (`claude`, `gemini`, `codex`) outputting JSON + Markdown scorecards.

---

## 3. End-to-End User Flows

### Flow 1 — Cold-Start Agent Enters an Existing Complex Repo (e.g., Prism UI with 3,798-line `tokens.pc`)
1. Repo owner previously ran setup once (or agent runs it on entry).
2. Agent reads the compact canonical briefing (or calls the live briefing tool).
3. Instead of reading 3,798 lines of OKLCH variant overrides, the agent immediately sees:
   - Paperclip syntax + the repo's exact targets (`html`, `swiftui`) and custom engines (`agent-thinking`)
   - ~40 semantic token names grouped by role (`ground`, `blockBg`, `text`, `accent`, `s2`–`s4`, `radiusMd`) + declared theme modes (`dark`, `block`, 12 page × 12 accent variants)
   - Existing shared contracts (`FeedStoryCardProps`, `FilterChipProps`, etc.) and components.
4. Agent writes a new component using the repo's real tokens on Turn 1.

### Flow 2 — Agent Writes `.pc` With Subtle LLM Mistakes → 1-Turn Self-Heal
1. Agent writes a `.pc` card in a headless coding session (no Studio open), accidentally using a raw hex `#141820`, kebab-case `border-radius`, a `<button>` missing `type: "button"`, and an unquoted `:hover` trigger.
2. Agent calls verify with auto-fix enabled.
3. On parse error (unquoted `:hover`), verify immediately tells the agent: *"Quote CSS pseudo-class triggers: `variant hovered trigger { \":hover\" }` (or use bare portable `hover`)."*
4. Agent fixes that line and re-verifies with auto-fix: safe fixes (`border-radius` → `borderRadius`, `button` → `button(type: "button")`) apply automatically in-turn; the only remaining finding (`no-magic-color`) tells the agent exact nearest token `t.surface` (ΔE 0.0) and `import "./tokens.pc" as t`.
5. Agent swaps `#141820` → `t.surface`, re-verifies → `valid: true`, Design System Report Card shows `100% tokenized`, and the response includes the exact React / SwiftUI host signature so the agent wires it into the host app with zero guesswork.

### Flow 3 — Agent Scaffolds Core UI Primitives in a Greenfield or Existing Repo
1. Agent checks available starter primitives and installs `button`, `dialog`, `input`, `tabs`.
2. If the repo has no tokens yet, a clean WCAG-AA light/dark `tokens.pc` is created.
3. If the repo *already* has `tokens.pc` (say `bgCanvas`, `bgCard`, `textPrimary`, `accentPrimary`), the installer maps/binds the primitives to the repo's existing tokens (reporting exact mappings and any missing semantic roles clearly) instead of creating a conflicting second token file.
4. If the repo is single-target (`html` only), only clean HTML `.pc` + minimal zero-dep `.controller.tsx` files are added; if multi-target (`html` + `swiftui` + `compose`), shared `contracts.pc` + all target implementations are installed in lockstep.
5. Re-running install later skips customized files safely unless overwrite is explicitly requested.

### Flow 4 — Agent Builds Native iOS / Android or Custom Engine UI
1. Agent works in a SwiftUI-only or SwiftUI + Compose + Lottie repo.
2. Briefing omits irrelevant HTML/React boilerplate and surfaces SwiftUI/Compose idioms + discovered `engines/*/schema.json` element/trigger schemas.
3. Agent writes a SwiftUI screen with a `32px` tap target and an unlabeled icon button; verify flags the native accessibility issues immediately before Xcode or Gradle is even invoked.

### Flow 5 — Benchmarking Paperclip vs. Tailwind vs. StyleX
1. CI runs the eval harness offline (`--self-test`) in < 2 seconds to verify grading invariants across golden and broken fixtures in both Track 1 (Web Parity) and Track 2 (Multi-Target).
2. Team runs `--live --agent claude` (or `gemini` / `codex`) on demand, gets a structured Markdown + JSON scorecard showing exact wins and failure modes, and feeds any real Paperclip agent stumble back into compiler hints, starter kits, or the language card.

---

## 4. Adversarial & Edge Scenarios

1. **Huge token files (1,000–10,000 lines, e.g., multi-axis OKLCH themes):**
   - Briefing must summarize unique semantic tokens and variant axes cleanly within a strict size cap instead of dumping raw variant override lines and blowing up the agent's context window.
2. **Existing repo with idiosyncratic token names (`bg0`, `fgMuted`, `brand500`, `sp2`) when running starter primitive install:**
   - What happens when semantic auto-matching cannot confidently match every role (e.g., repo has no `danger` or `scrim` token)? Must never silently emit broken unresolved token references OR silently create a rival token file — must handle missing roles cleanly and transparently (e.g., appending only the genuinely missing tokens to the existing token file in a clearly marked block, or failing/reporting cleanly in `--dry-run`).
3. **No Studio daemon running vs. Studio daemon running (with or without active session):**
   - Standalone MCP must serve the full authoring & verification loop locally with zero HTTP failures. When connected to `dotwork-server`, live visual capture and non-destructive staging work seamlessly, and tool exposure stays focused rather than flooding the agent with 94 unrelated tools.
4. **Malformed `.mcp.json` or customized `AGENTS.md` / `CLAUDE.md`:**
   - Repo onboarding must never corrupt, truncate, or overwrite non-Dotwork content. Malformed JSON fails loudly without modifying disk; repeated runs on valid files are byte-for-byte idempotent.
5. **Cross-file breakage during single-file edit:**
   - Agent renames a prop or removes a variant in `card.pc` while `dashboard.pc` uses `ActionCard(tone: "accent")`. Verifying `card.pc` must still surface broken downstream callers in the workspace graph, not falsely report `valid: true` in isolation.
6. **Auto-fix oscillation or unexpected disk mutation:**
   - Auto-fix must be strictly bounded (never looping indefinitely), must never mutate files on disk unless the caller explicitly requests write-back, and must only apply 100% behavior-preserving rewrites.
7. **Path traversal or out-of-workspace reads/writes from untrusted agent arguments:**
   - Every CLI/MCP path argument (`path`, `files`, `dir`, `tokens`) must reject `..` escapes, null bytes, and paths outside the workspace root.
8. **Partial multi-target repo (e.g., Web + SwiftUI configured, Compose not configured):**
   - Onboarding, starter kits, and contract checks must adapt to the repo's configured targets rather than generating unwanted Android files or failing on unconfigured platforms.
9. **Custom workspace engine with invalid or evolving `schema.json`:**
   - If `engines/my-engine/schema.json` is malformed, verify must report a clear diagnostic pointing to that schema file rather than silently ignoring it or crashing the server.
10. **Biased or gameable eval benchmark:**
    - Eval tasks must not hand-hold Paperclip while starving Tailwind/StyleX, nor penalize valid Tailwind/StyleX token patterns. Every stack gets equivalent prompt clarity and equivalent token/a11y/dark-mode/responsive grading criteria.

---

## 5. Behavioral Quirks & Invariants

1. **Net reduction in agent cognitive load (The "Easier for Agents" Litmus Test):**
   - Every proposed feature must **reduce** total turns, total context tokens, or total failure rate for an agent. If a mechanism adds extra files, extra indirection layers, or extra tools an agent must remember, cut or simplify it.
2. **One canonical token system per repo:**
   - Starter kits must never leave a repo with two competing token files.
3. **Progressive complexity:**
   - Single-target repos stay single-target simple; multi-target shared contracts appear when a repo actually targets multiple platforms.
4. **Zero-drift single source of truth:**
   - Language card, compiler diagnostics, lint rules, and starter kits must all be verified by automated tests against the live compiler—never hand-maintained prose that drifts behind grammar changes.
5. **Strict architectural wall purity:**
   - `paperclip` core remains pure and target-agnostic (zero `dotwork-*`, zero HTML/CSS); native linters live in `paperclip-native`; HTML linter stays in `paperclip-html`; shared multi-target orchestration lives in `dotwork-paperclip`.
6. **Idempotent & non-destructive repo tooling:**
   - Re-running onboarding or starter installation twice produces zero unexpected diffs and never destroys user edits.
7. **Strict-lint purity of all shipped artifacts:**
   - Every generated starter primitive and scaffolded file must pass the strictest lint preset with 0 errors and 0 warnings across every supported target.
8. **Honest offline vs. live eval separation:**
   - CI tests are 100% offline, deterministic, and fast (< 2s); live frontier agent evals are explicitly opt-in and record exact model, prompt version, and raw outputs.
