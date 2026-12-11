# Architecture — Dotwork AI Connection & Vibe-Coding Seams (11/10 Pressure-Tested)

> **Homework Doc:** [ai-vibe-coding-seams-homework.md](./ai-vibe-coding-seams-homework.md)
> **Branch:** `feat/ai-vibe-coding-seams` (rebased onto `origin/main` `5b158da` as Phase 0 Step 0)
> **Pressure-Tested By:** Clean-Room Blind Architect pass + Adversarial Staff+ Red-Team review against `scripts/check-walls.mjs`, Cargo crate DAG, `origin/main`, and live runtime code.
> **Architectural Walls Preserved:** All 24 walls in `scripts/check-walls.mjs` hold. `paperclip` stays pure (zero `dotwork-*`, zero HTML/CSS); HTML/Tailwind lens stays strictly isolated inside `paperclip-html` / `dotwork-paperclip::slice`; `dotwork-cli` stays 100% synchronous (zero `tokio`); Studio stays 100% engine-blind (Wall 20); `libs/ui` stays `useEffect`-free (Wall 21); generated outputs stay 1-way disposable.

---

## 1. Smallest Set of Primitives (Occam's Razor)

Every affordance (`A1–A24`), end-to-end flow (`Flows 1–5`), adversarial edge case (`S1–S12`), and non-negotiable invariant (`I1–I12`) in [ai-vibe-coding-seams-homework.md](./ai-vibe-coding-seams-homework.md) reduces to **five minimal, wall-clean primitives**:

```mermaid
flowchart LR
  subgraph Surfaces["All 4 Human/AI Surfaces"]
    Ext["External Coding Agent\n(Claude / Cursor / Codex / Agy)"]
    Studio["Dotwork Studio\n(Canvas + Doodle + Chat + Reel)"]
    LiveBar["Live Design Bar\n(Running Vite / Native App)"]
    Remote["Embedded / Remote Host\n(Mothership / .dotproj)"]
  end

  subgraph P1["Primitive 1: Shared Pure MCP Schema + 13 Flat Tools"]
    McpCore["dotwork-mcp-schema (pure, zero-I/O)\n13 flat permission-aligned tools (~3.1k tok)\n+ clean-room cut + single allowlist"]
  end

  subgraph P2["Primitive 2: Unified Truth, TakeOverlay & Warm Isolated Eyes"]
    Take["TakeOverlayStore\n(Candidate Shadow + Live Draft + Parallel Slices)"]
    Reconciler["SessionReconciler +\nSafe 3-Way Disk Ancestor Merge + Write-Back"]
    Verify["dotwork_paperclip::verify +\nDiagnostic.fix + VerificationReceipt"]
    Chrome["Loopback Warm CDP Pool\n(Isolated BrowserContext + Fail-Closed Sentinel)"]
  end

  subgraph P3["Primitive 3: Zero-Cliff Real-App & Runtime Seam"]
    AppSeam["Stateless WASM/Batch vite build + Script .d.ts +\nMulti-Slot Native + Plain-Vite LiveDraft (oxc) +\nRuntime Error/Console Collector"]
  end

  subgraph P4["Primitive 4: Push-Capable Cockpit & Security Boundary"]
    Inbox["Single Room Inbox + Explicit Responder +\n4-Tier WakeUp (SSE/Channels, _meta.inbox, Hook, HostBridge)\n+ Hardened Vite Proxy & ScopedAgent Allowlist"]
  end

  subgraph P5["Primitive 5: Phase-0 Eval Gate & Minute-0 Onboarding"]
    Eval["Tool-in-the-Loop Visual/Token Eval (Phase 0 Baseline)\n+ Default --agent Sync + Clean Engine/Spec Truth"]
  end

  Ext --> McpCore
  Remote --> McpCore
  Studio <--> Inbox
  LiveBar <--> AppSeam
  LiveBar <--> Inbox
  McpCore --> Take
  McpCore --> Verify
  Take --> Reconciler
  Verify --> Take
  Verify --> Chrome
  Reconciler --> AppSeam
  Inbox --> McpCore
  Eval -.->|"Gates Phases 2, 3, 4a, 4b"| McpCore
```

---

### Primitive 1 — Shared Pure MCP Contract (`dotwork-mcp-schema`) & 13 Flat, Permission-Aligned Tools

**Why 13 flat tools instead of 90 bloated tools OR 4–10 overloaded union mega-tools:**
- Dropping from 90 tools (~16.2k tokens/turn) to **13 flat-schema tools (~3.1k tokens/turn)** cuts schema overhead by **81%** while avoiding the 15–30% LLM parameter-error penalty of polymorphic `oneOf` mega-tools (`dotwork_show` mixing camera pointing + chat replies + destructive branch discard).
- Every single tool maps cleanly to **one** MCP safety annotation (`readOnlyHint` / `destructiveHint` / `idempotentHint`) and **one** pure tool-name capability in `ToolPolicy::allows_tool` (zero sub-argument permission hacks).
- **Crate boundary hygiene:** Tool definitions, `ToolProfile`, `ToolPolicy::allows_tool`, and serde request/response DTOs live in a tiny pure, zero-I/O, zero-`tokio` crate (`libs/rust/dotwork-mcp-schema`) consumed by both synchronous `dotwork-cli` and async `dotwork-server`. Name collisions (`dotwork_engine_scaffold`, `paperclip_verify`) become structurally impossible.
- **Clean-room cut (zero legacy baggage):** Nothing is shipped externally yet, so we do **not** carry hidden legacy alias tables or deprecation shims. `designer.rs`, Studio, CLI, server, and tests migrate directly to the canonical 13-tool coding core (plus explicit `--profile studio` tools), deleting dead legacy `dotwork_commands`, duplicate server tools (`project_apply_style`, `project_conversation_append`, `session_export_dotwork`), dead `/api/designer/*`, and dead `synthesizeAiManifest` cleanly.

#### The 13 Default Coding Tools (`dotwork mcp` defaults to `--profile coding`)

| # | Tool | Annotations | Capability | Crisp Single Responsibility |
|---|---|---|---|---|
| 1 | **`dotwork_context`** | `readOnly` | `read` | Bounded 1-shot brief: role-grouped tokens, Zoom-0 `LiveAstMap` dependency graph, **target-filtered workspace custom engines** (elements, args, defaults), live human focus/selection/doodles/unread pins, and **recent runtime console/HMR errors**. |
| 2 | **`dotwork_inspect`** | `readOnly` | `read` | Progressive `outline_graph(focus)` + Tier-2 `inspect_node` (`PropertyStack` provenance) + source slice (for filesystem-less remote hosts) + live diagnostics; works identically offline and online. |
| 3 | **`dotwork_verify`** | `readOnly`, `idempotent` | `read` | Strictly **read-only** verification on committed rev, `takeId`, OR inline uncommitted `candidate` (rendered via disposable shadow take—never stale pre-edit pixels!). Runs compile + sibling callers + `check_multi_target_parity` + `script(src)` check + 83-rule lint + optional visual matrix/sentinel + optional `computeHeal: true` (returns `fixedSource`/`healedSource` patches without mutating). Emits content-hashed **`VerificationReceipt`** + server-side **2-strike stall circuit breaker** signal. |
| 4 | **`dotwork_apply_slices`** | `idempotent` | `edit-ui` | Universal zero-LLM atomic writer for 1..N components/slices (`UiSliceSource::Pc` across all 8 targets OR isolated `UiSliceSource::Html` fast-lane lens with token snapping & zero-attrition) + `baseRev` 3-way AST merge + `target: "commit" \| { takeId }`. Serves local repos, Live Design Bar drafts, AND remote/filesystem-less hosts. (`ScopedAgent` restricted strictly to `.pc` paths.) |
| 5 | **`dotwork_project_html`** | `readOnly` | `read` | Isolated HTML+Tailwind forward projection (`data-pc-id` + `.dotwork/lens-bases/<hash>.pc` 3-way anchor) for fast-model web layout edits. |
| 6 | **`dotwork_shotgun`** | `idempotent` | `edit-ui` | Dual-tier pipelined NDJSON parallel multi-screen/mixed-media fan-out (30fps ghost artboards + field-scoped `EnsureImport` + non-overlapping placement). |
| 7 | **`dotwork_refactor`** | `destructive` | `edit-ui` | Strictly typed `GraphMutationOp` atomic cross-file `.pc` refactor (offline + online via `SessionReconciler`), returning exact impacted `.tsx`/`.swift`/`.kt` host call sites; valid `ConflictPolicy` (`rejectOnConflict \| deferOnLease \| lastWriteWins`, removing phantom `mergeIfDisjoint`). |
| 8 | **`dotwork_take`** | `destructive` | `edit-ui` | Unified Merkle DAG Take & Live Draft control (`create \| compare \| inspect_impact \| commit \| discard`), keeping destructive discards explicitly annotated and policy-gated. |
| 9 | **`dotwork_kit`** | `idempotent` | `edit-ui` | List or install strict-lint, canonical-token-bound starter primitives (`button`, `dialog`, `tabs`, `sheet`, etc.) across configured targets. |
| 10 | **`dotwork_scaffold_engine`** | `idempotent` | `edit-code` | Unified modern custom-engine generator (`defineShaderEngine`, WebGL2/WebGPU/2D/DOM, wrapper `.pc`, bleed) for both disk and live Studio workspaces. |
| 11 | **`dotwork_import_html`** | `idempotent` | `edit-ui` | One-way HTML/Tailwind/CSS/URL → canonical `.pc` importer with token snapping & auto-DRY mixin matching. |
| 12 | **`dotwork_point`** | `idempotent` | `comment` | AI→Human spatial camera attention & multi-stop guided tours (`NodeAnchor`, respecting human `Auto-Follow ON/OFF`). |
| 13 | **`dotwork_reply`** | `non-idempotent` | `comment` | Read/reply on Room & pin threads (never auto-resolves pins; optional chunked `waitMs <= 18_000`). |

*(Explicit `--profile studio` opts into the full Studio/media/session suite: `sessions_list`, `session_open`, `paint`, `filmstrip`, `sweep_driver`, `simulate_input`, `vision`, `export`, etc. Dead `dotwork_commands` is removed from MCP.)*

- **Wire-surface & response hygiene:**
  - Static turn-start `tools/list` (never mutated mid-turn → KV-cache hot); committed sorted lockfile (`dotwork mcp --dump-schema`) + CI wall validating docs/prompts against live schema.
  - Every tool response includes a compact 1-line **`_meta.inbox`** header when unread human pins/messages exist (zero-cost wake-up visibility for pull-only hosts!).
  - Default `includeSnapshot: false` across all mutating calls; media exports write to local file paths/URLs (8–16 KB response cap—zero megabyte base64 JSON blobs).
  - Strict transport-derived `ctx.actor` everywhere (zero `actorId`/`author` from request bodies) + single `ToolPolicy::allows_tool` allowlist (closing `ScopedAgent` RCE bypasses via `dotwork_workspace_tx`, `dotwork_take_commit`, `dotwork_engine_scaffold`, and `feedback_submit`).

---

### Primitive 2 — Unified `TakeOverlay`, Safe 3-Way Disk Merge & Warm Isolated Headless Eyes

- **One `TakeOverlay` Abstraction for Three Hard Problems:**
  1. **Candidate visual verification (`S2`, `I3`):** `CapturePlan` gains `pc_overrides: BTreeMap<String, String>` (backed by a disposable shadow take). When `candidate_source` differs from committed session state, stale `cached-preview` fallback is **strictly forbidden**—returning `visualAvailable: false` honestly if neither candidate overlay nor headless fallback renders.
  2. **Live Design Bar drafts (`Flow 3`, `I10`):** Named take (`take/live-bar/default`) served via Vite virtual-module HMR without dirtying git.
  3. **Parallel worker slices (`Flow 2`, `S1`):** Isolated child takes merged atomically via `SessionReconciler` and dropped cleanly on human **Stop**.
- **Safe 3-Way Disk ↔ Studio Coherence (Solving Auto-Flush S1 Without Breaking `git checkout` / Litmus L7):**
  - Because Studio auto-flushes commits to disk (`reconcile.rs:552`, `coordination.rs:388`), tracking only `last_flushed_disk_rev` fails whenever Studio flushed a human drag *after* Claude read the file, and a blind 3-way merge breaks `git checkout -- file.pc` (Litmus L7).
  - **Exact mechanism in `disk.rs` + `sessions/mod.rs`:**
    1. Keep a pinned `(last_flushed_rev, sha256, source)` record per file (never evicted by the 32-rev `pc_rev_history` ring buffer) plus a bounded recent-ancestor map.
    2. **Litmus L7 guard first:** Detect `.git/HEAD` changes OR gross structural rewrite (`lower_component_upserts_to_ops == None`) → immediate `epoch_bumped` with zero merge.
    3. **Intentional revert guard:** If `disk_incoming` byte-matches an earlier snapshot in `pc_rev_history` (e.g., `git checkout -- app.pc`), treat it as an intentional user revert (no merge).
    4. **True S1 concurrent-edit merge:** When an active `FieldLease` or recent (<15s) human Studio commit `V_k → V_head` exists AND `disk_incoming` contains new edits relative to `V_k` while accidentally dropping `V_k → V_head`, run `merge_pc_documents(V_k, V_head, disk_incoming)` (human wins exact property ties) **and write `merged_doc` back to disk** (pushing `sha256(merged_doc)` into `recent_studio_pc_hashes` first so the file watcher suppresses self-echo and disk stays 100% converged with Studio).
- **Isolated Warm Single-Spawn Headless Chrome CDP Fallback (`dotwork-server` + `dotwork-cli`):**
  - Replace sequential double-spawn Chrome (`--dump-dom` + `--screenshot`) and unsafe `file://` + `--allow-file-access-from-files` with a single-launch Chrome CDP runner serving matrix HTML over an **ephemeral loopback URL**, isolating every capture inside a fresh disposable **`Target.createBrowserContext`** (hard 8s timeout + max-N-captures/RSS recycle).
  - Wire this runner into `dotwork-server`'s `SessionStore.fallback_renderer` so headless MCP has full visual eyes when Studio is closed.
  - **Fail-closed layout & mixed-media sentinel (`visual_matrix.rs`, `matrixMounts.ts`):** Fix `visual_matrix.rs:416-421` so missing `layout_report` fails closed (`dom_layout_passed = false`); add `t = 0.0s` vs `t = 1.2s` `animation_frozen` check, `prefers-reduced-motion: reduce`, opaque-overlay legibility check, and fail-closed `auditCanvasPixels`.
- **Machine-Actionable Self-Healing (`paperclip` + `verify.rs`):**
  - Add byte-span `TextEdit` (`PartialEq, Eq`) and optional `fix: Option<TextEdit>` onto `paperclip::Diagnostic` (populated directly by `suggest.rs`).
  - Expand `LintFix` coverage (starting with `SwiftUiLinter`/`ComposeLinter` and top a11y rules).
  - Upgrade `verify.rs` to multi-pass fix convergence guarded by **`visited_source_hashes` + `max_passes = 3`** (zero oscillation loops), wire `check_multi_target_parity` + `script(src)` existence validation into `verify.rs`, fix `normalize_kebab_style_prop` to only rewrite inside `style { ... }` blocks, and fix multiline `normalize_call_arg_equals`.

---

### Primitive 3 — Zero-Cliff Real Application Seam, Runtime Error Feedback & Universal Live Design Bar

- **Stateless Production `@dotwork/vite` (`vite build`, T60):**
  - `vite build` MUST NOT spawn a `dotwork-serve` daemon in CI/Vercel/Docker. Add Rollup `load`/`transform` compilation using the pure stateless **WASM compiler** (`paperclip` + `paperclip-html`, or stateless `dotwork pc-compile --batch-json` with content-hash cache), reserving `dotwork-serve` strictly for `apply: 'serve'` (Live Design Bar + Draft Takes).
  - Standardize `host_call_sites_for_document`, `kit.rs`, and `types/paperclip.d.ts` on `.pc` imports and emit accurate slots, controller props, and named-element prop bags.
- **React `.d.ts` & Native Multi-Slot Parity:**
  - Fix `emit_react_dts` (`css.rs:7770-7781`) to preserve `script(target: "react")` controller-wrapped prop types (`React.ComponentProps<typeof ...>`); emit a compiler warning when `prune_shadowed_named_nodes` drops a colliding node name; add `RefAttributes` to named-element prop bags.
  - Upgrade `paperclip-native` (`swift.rs` & `compose.rs`) to emit one `@ViewBuilder` / `@Composable () -> Unit` parameter per declared named `slot` (zero DSL change).
- **Dev-Only Runtime Error & Console Collector (Real-App Feedback Loop):**
  - Capture bounded (last 20) `window.onerror`, `unhandledrejection`, `console.error`, `vite:error` HMR transform failures, and WebGL/canvas link errors in `LiveDesignBarApp` + `@dotwork/vite`, stream them to the active session, and surface them automatically in `dotwork_context` & `dotwork_inspect`.
- **Universal & Hardened Live Design Bar (`.pc` + Plain React/Vite `.tsx`):**
  - Allow `SessionStore::open_session` to attach to plain React/Vite directories (implicit workspace mode, zero `project.json` required).
  - Fix `live_draft.rs` path security & save coherence: strictly confine host `.tsx` reads/writes inside canonical `allowed_roots` (fixing `root.parent().join(file_rel)` traversal/mismatch), pre-flight parse `.tsx`/`.jsx` patches with `dotwork-compiler`'s in-process **`oxc` parser** (red-screen immunity), enforce **SHA-256 optimistic concurrency** on `live_draft_save` (never clobbering concurrent editor writes to `App.tsx`), and derive `author` strictly from `CallContext`.
  - Stream diff/patch edits for host `.tsx` files (never non-streaming whole-file JSON); bridge Vite's `import.meta.hot.on('dotwork:hmr-settled')` → `window` so `<style data-dw-flight>` clears immediately on HMR; render persistent pin markers + live agent replies + attach element screenshots; replace regex `jsxSourceStamp.ts` with `oxc`.

---

### Primitive 4 — Push-Capable Human↔AI Cockpit, Transport Bridges & Security Hardening

- **Universal Daemon Discovery & Threaded Push Transport:**
  - Both `dotwork-serve` and `dotwork-desktop` write `~/.dotwork/daemons/<canonicalRootHash>.json` (including `serverVersion` + `capabilitiesHash` for immediate honest `VERSION_MISMATCH` reporting).
  - Upgrade `mcp_cmd.rs` from a single-threaded blocking stdin loop with a 30s raw-TCP timeout to per-operation timeouts + a **dedicated background `GET /mcp` SSE reader thread** sharing `Arc<Mutex<Stdout>>` so unsolicited server push notifications stream cleanly over stdio MCP.
  - Fix `libs/vite/src/index.ts:316-393`: (1) enforce strict **`Host`/`Origin` + `Content-Type: application/json`** CSRF protection before injecting `Authorization: Bearer` on `/__dotwork/*` (closing cross-origin Owner RCE), and (2) stream `text/event-stream` on `/__dotwork/mcp` (removing `await upstream.arrayBuffer()` buffering).
  - Fix `shotgun_cmd.rs` port (`8651`), daemon discovery, and Bearer auth.
- **Unified Room Inbox, Explicit Responder & 4-Tier Wake-Up:**
  - Replace the silent `collaborators.length > 0` / TTL split-brain with a visible Studio composer Responder selector (`Built-in Fast` | `External Agent` | `Room Thread`, showing honest transport state `live-push` vs `queued-on-next-turn`). Filter idle agents identically in `channelEngine.ts` and `wsSessionSync.ts`. Always persist human messages to `Room`.
  - **4-Tier Wake-Up:** (1) `GET /mcp` SSE + Claude Code `--channels` for push-capable hosts; (2) `_meta.inbox` piggyback + `UserPromptSubmit` hook for pull-only hosts (Cursor/Codex/Antigravity) + chunked `waitMs <= 18_000`; (3) rich same-origin `EmbedStudioView` `hostBridgeEngine` (`sessionId`, `rev`, `sourceFile`, `sourceId`, `componentName`, `doodles`, `previewArtifactRef`) for Mothership; (4) built-in server-dispatched CLI/API runner (`claude-cli` 4-slot warm pool / `codex-cli` / API).
- **Studio Latency, Wall-Clean UX & Polling Removal:**
  - Check `host.capabilities.supportsFrameCapture` (Wall 20 compliant—never branch on target name!) to skip `captureMotionFrames` cleanly on hosts that don't support it (killing the 4s stall on Skin/Surface/Native) and on zero-vision `FastEdit` turns.
  - Forward `{ sourceId, sourceFile, entityName, targetBox, pcTree }` in `Stage.tsx:1709`; add pure-props Auto-Follow ON/OFF toggle (Wall 21); fix `chatDeltaReceived` `threadId` routing & Shotgun `agentSteps` schema; move debounced variation preview into `domains/*/engine.ts` (Walls 7 & 9) + support structural `pcOps` preview; expose Take create/delete/A-B compare in `useHistoryReel.ts`; replace 4× 8s `watchLiveView` HTTP polls & `feedback-ear.mjs` 450ms file poll with push; retire dead `/api/designer/*` and migrate `libs/studio/test/engines.test.ts` cleanly (Wall 11).

---

### Primitive 5 — Phase-0 Real Eval Gate, Minute-0 Onboarding & Clean Engine/Spec Truth

- **Real Tool-in-the-Loop Benchmark FIRST (Phase 0):**
  - Upgrade `benchmarks/agent-ui-eval/` *before* refactoring MCP/runtimes: compile Tailwind & StyleX with real `tsc` + Tailwind + headless Chrome visual oracle, run Track 2 (Web + SwiftUI + Compose) live, add tool-enabled multi-turn Day-1, Day-2 brownfield edit, real interactive app wiring, and mixed-media shader tracks with tokens/turns/wall-clock/visual telemetry, commit a **`v0` baseline scorecard**, and wire `--self-test` into `pnpm check:fast`. Re-measure after Phases 2, 3, and 4b (`v1`, `v2`, `v3`).
- **Minute-0 Zero-Config Onboarding:**
  - Default `--agent` ON in `dotwork init` and `dotwork new`; emit `.cursor/mcp.json` + broaden `.cursor/rules/paperclip.mdc`; dogfood `dotwork agent sync` on Dotwork itself; harden Claude's `PostToolUse` hook against escaped JSON paths; update VS Code extension default Studio URL to `:8651/studio/`.
- **Single Truth for Language & Custom Engines:**
  - Sync `spec.rs` / `docs/paperclip-llms.txt` (`icon()`, `// pc-allow`, block tokens, full `override`, arrays/tuples/`where`); fix `scaffold.rs` camelCase; reject the 15 unvalidated pseudo-types in `typecheck.rs`; load workspace `engines/*/schema.json` in `dotwork_target_schemas` and `dotwork lint`; update `scripts/generate-engine-spec.mjs` (`docs/ENGINE_SPEC.md`) for `defineShaderEngine`/`frame.ui`/`<DotworkSurface />`; fix `engine_catalog.rs` uniforms (`@dotwork/engine-kit`, camelCase); delete write-only dead `synthesizeAiManifest`.

---

## 2. Homework Traceability Matrix

| Homework Requirement / Edge Scenario | Exact Mechanism |
|---|---|
| **A1–A3** Minute-0 discovery, auto-attach, version honesty | Primitive 5 default `--agent` + `.cursor/mcp.json` + Primitive 4 `~/.dotwork/daemons/<hash>.json` (`serverVersion`, `capabilitiesHash`) |
| **A4–A6, S5, I6** Lean context, zero bloat, KV-cache safe | Primitive 1 `dotwork-mcp-schema` 13 flat tools (~3.1k tok), static `tools/list`, `--dump-schema` CI wall, `includeSnapshot: false`, file-path media exports |
| **A7–A10, I8** Universal `.pc` + fast HTML/Tailwind lens + Shotgun + zero-LLM slices | Primitive 1 `dotwork_apply_slices` (`Pc` + isolated `Html`) + `dotwork_project_html` + `dotwork_shotgun` + `dotwork_refactor` |
| **A11–A13, S7–S8, I9** Zero-cliff React/Vite/SwiftUI/Compose, runtime errors, universal Live Bar | Primitive 3 stateless WASM/batch `vite build`, fixed `emit_react_dts`, multi-slot `swift.rs`/`compose.rs`, Runtime Error Collector, plain-Vite `open_session`, `oxc` pre-flight `.tsx` diff + SHA-256 save guard + `import.meta.hot` bridge |
| **A14–A17, S2, S9–S10, I3, I7** True candidate visuals, isolated headless eyes, self-healing, mixed-media sentinel | Primitive 2 shadow-take `CapturePlan.pc_overrides` (stale fallback forbidden) + loopback isolated-`BrowserContext` warm Chrome CDP + fail-closed `dom_layout_passed` & `matrixMounts.ts` (`t0/t1`, reduced-motion, occlusion) + `Diagnostic.fix` + `visited_hashes` multi-pass `verify.rs` + `VerificationReceipt` |
| **A18–A22, S1, S3–S4, S6, I1–I2, I4–I5, I10** Unified Room, safe 3-way disk merge + L7, 4-tier wake-up, Studio agency | Primitive 2 pinned ancestor 3-way merge + write-back + L7/revert guards + Primitive 4 explicit Responder, 4-tier wake-up (`_meta.inbox`, threaded stdio SSE, Vite SSE proxy, hooks, rich `EmbedStudioView`), capability-gated `captureMotionFrames` skip, full pin anchors, pure-props Auto-Follow ON toggle, Take compare |
| **A23, S11, I11** Identity, scope & origin security | Primitive 1 transport-derived `ctx.actor` + single `ToolPolicy::allows_tool` allowlist + Primitive 3 `allowed_roots` enforcement + Primitive 4 Vite `/__dotwork/*` Host/Origin CSRF guard & same-origin embed bridge |
| **A24, S12, I12** Empirical proof, anti-cheat & stall circuit breaking | Primitive 5 Phase-0 real compiled + visual tool-in-the-loop `benchmarks/agent-ui-eval/` (`v0→v3` scorecards) + Primitive 1 `VerificationReceipt` & 2-strike stall breaker |

*Deliberate v1 deferrals (honestly flagged):* `@dotwork/webpack` / `@dotwork/next` wrappers, native SwiftUI/Android `DotworkDevBar` overlays, and `.pc` `each` syntax (`T65` stays P3 `[experiment]`) remain deferred until Phases 0–4b are verified green.

---

## 3. Multi-Phase Execution Plan (6 Tight, Independently Verifiable Slices)

Every phase is its own clean commit/PR slice on `feat/ai-vibe-coding-seams` and **must exit 0 on `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all`** before advancing.

| Phase | Scope | Key Files | Verification Gate |
|---|---|---|---|
| **Phase 0 — Rebase & Phase-0 Eval Baseline** | Rebase `feat/ai-vibe-coding-seams` cleanly onto `origin/main` (`5b158da`, preserving `54a1180`/`5b158da` Shotgun & `EnsureImport` work). Upgrade `benchmarks/agent-ui-eval/` to real compiled Tailwind/StyleX (`tsc` + Tailwind) + headless Chrome visual oracle + tool-enabled Day-1/Day-2/Multi-Target/Mixed-Media tracks with tokens/turns/latency telemetry; commit **`v0` baseline scorecard**; wire `--self-test` into `pnpm check:fast`. | `benchmarks/agent-ui-eval/*`, `package.json` | `pnpm test:agent-eval` in `check:fast` + committed `v0` baseline + `pnpm check:all` |
| **Phase 1 — Zero-Regret Correctness, Security & Studio Latency Wins** | Fix Vite `/__dotwork/*` Host/Origin CSRF injection (`libs/vite/src/index.ts`); fix `live_draft.rs` `root.parent()` path traversal + transport-derived `author`; switch `ScopedAgent` to explicit allowlist (`room.rs`); fix `dotwork_engine_scaffold` shadowing & `mergeIfDisjoint`; register `~/.dotwork/daemons/*.json` in `dotwork-serve`/`dotwork-desktop` & remove 30s raw-TCP timeout; fix `shotgun_cmd.rs` port/auth; fix `emit_react_dts` controller props, `prune_shadowed_named_nodes` warning, `normalize_kebab_style_prop` style-block scoping, `scaffold.rs` camelCase, `engine_catalog.rs` uniforms; fix Studio 4s stall via `capabilities.supportsFrameCapture` (Wall 20), `Stage.tsx` pin anchor fields, pure-props Auto-Follow ON toggle (Wall 21), `channelEngine` idle filter, `chatDeltaReceived` `threadId`, Shotgun step schema, and retire `/api/designer/*` (migrating `engines.test.ts`, Wall 11). | `libs/vite/src/index.ts`, `live_draft.rs`, `room.rs`, `mcp_cmd.rs`, `mcp.rs`, `dotwork-serve.rs`, `shotgun_cmd.rs`, `css.rs`, `agent_assist.rs`, `scaffold.rs`, `engine_catalog.rs`, `domains/designer/engine.ts`, `Stage.tsx`, `SessionOverlays.tsx`, `channelEngine.ts`, `domains/notes/reducer.ts`, `engines.test.ts` | Security + unit/integration tests for every fix + `pnpm check:all` |
| **Phase 2 — Shared `dotwork-mcp-schema` (13 Flat Tools), Safe 3-Way Disk Merge & Warm Isolated Eyes** | Extract pure zero-I/O `libs/rust/dotwork-mcp-schema` with 13 flat `--profile coding` tools (default, clean-room cut updating `designer.rs` & tests directly — zero legacy alias crust) + `--dump-schema` lockfile CI wall + `_meta.inbox` piggyback + `includeSnapshot: false` + spill paths + `VerificationReceipt` + 2-strike stall breaker; implement `CapturePlan.pc_overrides` shadow-take candidate visual capture (forbidding stale fallback); build loopback isolated-`BrowserContext` warm Chrome CDP `fallback_renderer` + fail-closed `dom_layout_passed` & full `matrixMounts.ts` sentinel; add pinned-ancestor 3-way disk merge + write-back + Litmus L7/revert guards in `disk.rs`; add `Diagnostic.fix` (`TextEdit`) + `visited_hashes` multi-pass `verify.rs` + `check_multi_target_parity` + `script(src)` check. | `libs/rust/dotwork-mcp-schema/`, `dotwork-cli/src/{mcp_cmd.rs,visual_matrix.rs}`, `dotwork-server/src/{mcp.rs,observe.rs,routes.rs,sessions/channel_ops/disk.rs}`, `paperclip/src/schema.rs`, `dotwork-paperclip/src/verify.rs`, `libs/code-runtime/src/matrixMounts.ts` | Schema lockfile CI test, headless server verify test, 3-way disk+drag & L7 tests, **`v1` eval scorecard** + `pnpm check:all` |
| **Phase 3 — Real Interactive Apps, Runtime Error Collector & Universal Live Design Bar** | Add stateless WASM/batch `vite build` `.pc` loader to `@dotwork/vite` + unified `.pc` import convention + fixed `host_call_sites_for_document`; implement multi-named `slot` codegen in `paperclip-native` (`swift.rs`, `compose.rs`) + child `RefAttributes` in React; add dev-only Runtime Error & Console Collector (`LiveDesignBarApp` + `@dotwork/vite` → session → `dotwork_context`); upgrade Live Design Bar for plain React/Vite (`open_session` implicit mode, `oxc` pre-flight `.tsx` streamed diff/patch + SHA-256 save check, `import.meta.hot` flight-CSS clear bridge, persistent pin markers + replies + screenshots, `oxc` JSX stamper). | `libs/vite/src/index.ts`, `libs/live-bar/src/LiveDesignBarApp.tsx`, `libs/bundler-core/src/jsxSourceStamp.ts`, `paperclip-native/src/{swift.rs,compose.rs}`, `dotwork-server/src/sessions/{mod.rs,live_draft.rs}`, `paperclip-html/src/css.rs` | `vite build` E2E test, Swift 6 + Compose multi-slot compile tests, plain-React Live Bar & runtime-error E2E test, **`v2` eval scorecard** + `pnpm check:all` |
| **Phase 4a — Push-Capable Human↔AI Cockpit** | Explicit Studio Responder selector + unified Room persistence; `GET /mcp` SSE + threaded stdio SSE reader in `mcp_cmd.rs` + streaming `/__dotwork/mcp` SSE proxy in `@dotwork/vite` + Claude Code `--channels` / `UserPromptSubmit` hook + rich same-origin `EmbedStudioView` `hostBridgeEngine`; replace 4× 8s `watchLiveView` HTTP polls & `feedback-ear.mjs` 450ms file poll with push; Studio Take UI + A/B compare + engine-side debounced `pcOps` variation previews (Walls 7 & 9). | `session_routes.rs`, `mcp_cmd.rs`, `libs/vite/src/index.ts`, `libs/studio/src/{containers/,domains/,session/}`, `scripts/feedback-ear.mjs`, `EmbedStudioView.tsx` | Multi-host wake-up, threaded stdio SSE, & Studio E2E tests + `pnpm check:all` |
| **Phase 4b — Engine Clarity, Minute-0 Onboarding & Final Eval Gate** | Load workspace `engines/*/schema.json` in `dotwork_target_schemas` & `lint_cmd.rs`; update `scripts/generate-engine-spec.mjs` (`docs/ENGINE_SPEC.md`) for `defineShaderEngine`/`frame.ui`/`<DotworkSurface />`; delete write-only dead `synthesizeAiManifest`; default `--agent` ON in `dotwork init` & `dotwork new` + emit `.cursor/mcp.json` + broaden `.cursor/rules/paperclip.mdc` + dogfood Dotwork repo + harden Claude `PostToolUse` hook; sync `spec.rs` / `docs/paperclip-llms.txt` & reject the 15 pseudo-types in `typecheck.rs`; update stale `docs/outstanding-tickets.md` checkboxes. | `agent_context.rs`, `scaffold_cmd.rs`, `spec.rs`, `typecheck.rs`, `lint_cmd.rs`, `schemaKit.ts`, `scripts/generate-engine-spec.mjs`, `docs/outstanding-tickets.md` | Clean `dotwork init` smoke test, **`v3` final eval scorecard** + `pnpm check:all` |
