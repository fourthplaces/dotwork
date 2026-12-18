# Trustworthy AI-Authored Software Stack — Architecture & Pressure-Tested Blueprint

> **Date:** 2026-12-18 (Rev 4 — Wave 1–3.6 hardened; aligned with [`guarantee-inventory.md`](./guarantee-inventory.md) and [`binding-evidence-v1.md`](./binding-evidence-v1.md))
> **Scope:** Cross-pillar architecture across **Airlock**, **Air Rail (`.rail`)**, **Tinker Tank (`.machine`)**, and **Paperclip / Dotwork (`.pc` + `.pcm` / `paperclip-mount`)**, benchmarked against `anthropics/rattle` and `verus-lang/verus`.

---

## 1. Strategic Thesis & External Landscape

Both **`anthropics/rattle`** and **`verus-lang/verus`** validate the same premise: **trustworthy AI-written software requires deterministic, machine-checked boundaries—not better prompting or human review of 40,000 lines of code.** They attack the opposite end of the stack from ours:

| Tier | Tools | Primary Failure Modes Targeted | Practicality |
| :--- | :--- | :--- | :--- |
| **Tier 1 — Seams, Authority, State & UI** | **Airlock + Air Rail + Tinker Tank + Paperclip** | Privilege/capability creep, secret exfiltration, runaway spend, tenant spoofing, taint/PII leaks, async/timer races, dead UI↔state wiring, visual/layout rot | Milliseconds, zero-dep compilers, polyglot (Rust/TS/Swift/Compose), human-auditable specs |
| **Tier 2 — Critical Rust TCB Kernels** | **Verus** (`verus-lang/verus`) + property/fuzz suites | Unbounded functional invariants, overflow/panic freedom, accounting & policy soundness inside ~1.5k LOC of critical Rust | Real `rustc`/LLVM + Z3 SMT; usable *today* selectively on our tiny TCB (must ban `assume`/`admit`/`external_body`) |
| **Tier 3 — Silicon & Verified Compilers** | **Rattle + AnTT + x86-model** (`anthropics/rattle`) | Memory safety & functional equivalence of `unsafe`/AVX-512 down to x86-64 Linux ELF bytes | Research preview, unmaintained, Linux x86-64 only; directional reference only |

---

## 2. Honest Code-Level Audit (Workspace Reality & GPT-6.3 Astra Review)

### Current Footprint & Adoption
- **Lean codebase (~25k LOC total):** `airail-core` (~6.6k LOC), `tinkertank` compiler (~10.8k LOC), `airlock` (~8.4k LOC).
- **Real usage split across `dotwork`, `mothership`, `omono`:**
  - **Tinker Tank (`.machine`)**: heavily proven (**58 `.machine` files** across Rust & TS).
  - **Air Rail (`.rail`)**: light adoption (**5 `.rail` files**); `dotwork`'s real architecture walls still live in `scripts/check-walls.mjs`.

### Assurance Baseline & Remediation Status (Waves 1–3.5)
Initial cross-model audit verdict: **"Far enough on languages. Nowhere near finished on assurance."** Waves 1–3.5 directly addressed those gaps; the live, evidence-backed status of every guarantee is tracked in [`docs/guarantee-inventory.md`](./guarantee-inventory.md):

| Claim | Pre-Wave-2 Baseline | Current Status (Post-Wave 3.5) |
| :--- | :--- | :--- |
| **Hard spend caps** | In-memory session counter in `proxy.rs`; fixed estimates only. | **Upgraded:** `DurableGate` enforces hard pre-dispatch daily ceilings for known-cost transfers (`flock` + `tmp -> fsync -> rename -> dir-fsync`); `ProxySpendLedger` provides durable PID-free daily **estimated metering** + transactional audit outbox + strict HTTP framing (overruns logged as `llm_call_overrun`; not a hard pre-dispatch token ceiling). |
| **Store ownership & CAS** | `airail` checked `store` declarations but did not emit Airlock policy. | **Implemented:** `rail build` atomically emits `store_policy.json` (and propagates errors when removing stale policy files); Airlock `StoreBroker` enforces owner-scoped CRUD + `rev` CAS backed by real SQLite (`RUNTIME_ENFORCED`). |
| **Exhaustive `bfs_verify`** | Bounded representative domains (`0, 1`, `""`, `"s0"`, empty collections). | **Honest label:** Explicitly classified as bounded representative exploration (`BOUNDED_TESTED`), not unbounded formal proof. |
| **Property preservation (`machine diff`)** | Compared property description strings only. | **Upgraded:** `machine diff` symmetrically discovers pure kernels for base & head (keyed by relative path, rejecting collisions), hashes exact `*.pure.{ts,rs}` kernel bytes, and flags changes as `CHANGED — REVIEW REQUIRED` (`STATICALLY_CHECKED` for discovered/supplied kernels; not an arbitrary import graph). |
| **Crash-safe external dispatch** | Forwarded upstream and logged afterward. | **Upgraded:** Schema v2 durable execution ledger (`reserved -> dispatching [owner_pid + renewable lease] -> settled | outcome_unknown -> reconciled`) with attempt-bound `resolve_outcome_unknown`, transactional audit outbox, and byte-level torn-tail/UTF-8/missing-newline audit recovery (`BOUNDED_TESTED`). |
| **Cross-stack conformance** | `conformance.mjs` tested pieces separately. | **Upgraded:** End-to-end Rust integration test runs real `machine inspect -> rail check -> rail build -> Airlock StoreBroker + TrustManifest` (enforce via `AIRLOCK_REQUIRE_CROSS_STACK=1`), plus dedicated `SIGKILL` crash recovery, `VerifiedTenant`, and stale provenance scenarios (`BOUNDED_TESTED`). |

---

## 3. Razor-Sharp First-Principles Architecture (Zero-Overlap SRP)

Designing every pillar **in isolation**—while keeping **Paperclip intentionally dumb**—gives a one-way dependency DAG and four standalone tools:

```mermaid
flowchart LR
  PC[".pc + .mount (Dotwork / Paperclip)<br/>Dumb UI, leaf scripts, cross-target view binding"]
  M[".machine + *.pure.* (Tinker Tank)<br/>Statecharts, timers, recoverable effects, pure presenters"]
  WS["Workspace Code (Rust / TS / Swift)<br/>Pure kernels & disposable host controllers"]

  PC -->|"ui.manifest.v1 +<br/>binding.evidence.v1"| RAIL
  M -->|"machine.manifest.v1<br/>(required deps)"| RAIL
  WS -->|"workspace.evidence.v1<br/>(cargo metadata / oxc)"| RAIL

  RAIL["app.rail (Air Rail)<br/>Architecture, Capability (required ⊆ granted), Taint & Ratchet"]
  RAIL -->|"signed trust.toml +<br/>broker store policy + Trust Card"| LOCK["Airlock<br/>Inbound Identity, Sandbox, Blind Proxy, Durable Reservations, Brokered DB, WYSIWYS HITL, Audit"]
```

### Pure Standalone Identity of Each Pillar

| Pillar | One-Sentence SRP | Owns | Explicitly Banned |
| :--- | :--- | :--- | :--- |
| **Paperclip / Dotwork** (`.pc` + `.mount`) | **Look & cross-target view binding.** | Dumb `.pc` components (tokens, layout, variants, ports); leaf visual `script(src, target)`; **`.mount`** bindings (moved *out* of Air Rail into Dotwork) emitting Direct-DOM/React/SwiftUI + full flow `binding.evidence.v1` | Authoritative app state, business/security rules, I/O, spend caps, repo walls |
| **Tinker Tank** (`.machine` + `*.pure.*`) | **Discrete behavior, timing, effects & pure presenters.** | Hierarchical states, timers, cancellation, idempotent/reconcilable effects, cross-context `pub fact`s, **required** external dependencies (`effect ... uses: [...]`), pure domain reducers + pure `pub view` presenters, `bfs_verify`, transitive predicate change tracking | **Granted** repo policy (`layer` / `allow` — Air Rail owns those), DOM/React refs, `emit*` scratch fields |
| **Air Rail** (`app.rail`) | **Architecture, granted authority & information-flow constitution.** | `layers`, `organ` walls (replaces `scripts/check-walls.mjs`), **granted** `cap` (`fs`, `http`, `llm`, `shell`, `store`), checks `required ⊆ granted` and `taint`/`classify` across *all* boundaries (including logs, errors, URL params, and expanded `.mount` flows), `rail diff`, `rail.baseline.json` → emits `trust.toml` + broker store policy | DOM slots, `each (key: id)`, UI prop-forwarding syntax, statechart transitions, unenforced declarations |
| **Airlock** (`trust.toml`) | **Unbypassable runtime physics.** | **Inbound tenant identity termination**, OS/build sandbox, blind secret proxy, **Airlock-owned WYSIWYS approval UI**, durable atomic spend reservations + reconciliation, crash-safe execution ledger (`approved → reserved → dispatching → settled \| outcome_unknown → reconciled`), **broker-owned authoritative DB**, hash-chained audit log | Business logic, UI layouts, static source parsing |

### Core Design Corrections Locked In

1. **Required vs. Granted Authority (`required ⊆ granted`):**
   - **Tinker Tank** declares what external dependencies a behavior **requires** (`effect ... uses: [...]` → generates ports so Tinker Tank works standalone).
   - **Air Rail** declares what authority an organ is **granted** and checks `required ⊆ granted`.
   - **Airlock** enforces whether the specific operation can execute right now.
2. **State Ownership by Subsystem (4 Explicit Owners, 1 Epoch Coordinator):**
   - **Engine** → continuous 60fps simulation state (Mario physics, Brushwork particles)
   - **Machine** → discrete workflow/lifecycle state + **single epoch coordinator**
   - **Host Controller / Leaf Script** → **disposable platform-local state only** (pointer capture, window handle, animation frame, IME composition, GPU resource — *no authoritative application state*)
   - **Durable Store** → committed records
   - Any Engine holding authoritative simulation state implements a 3-method contract (`snapshot() -> Bytes`, `restore(Bytes)`, `applyCommand(epoch, cmd) -> Events[]`) so Undo/Redo, Save/Resume, and Multiplayer never tear across Engine + Machine + Store.
3. **Wildcard `.mount` Safety:**
   - `binding.evidence.v1` must capture full dataflow edges (source fields → dest ports, signal→command args, transformations, extern escape hatches, and **expanded wildcards**).
   - Any `bind ui.*` or `on * -> *` expansion emits an explicit reviewable semantic diff; **privileged commands cannot be wildcard-bound**.
4. **Honest Labels for Hashes & Portability:**
   - **Predicate hashes** (for supplied/discovered `*.pure.{ts,rs}` kernel files — not an arbitrary external import graph) report `CHANGED — REVIEW REQUIRED`, never `PRESERVED`.
   - **Provenance hashes** establish *freshness*, not extractor completeness (closed mode requires trusted evidence producers + artifact binding).
   - **Portability** is computed **per target** across the real dependency graph (`PASS` | `BLOCKED` | `UNVERIFIED`), not as marketing promises.

---

## 4. Exoskeleton vs. Muscle Sockets (Generalization & Portability)

To avoid boxing out Mario, interactive stories, Prism UI (StyleX), or multi-platform export, the exoskeleton surrounds **four typed muscle sockets** sharing one common contract (`inputs`, `outputs`, `capabilities`, `lifecycle`, `state_ownership`, `target_availability`):

1. **Custom Engines** (`engines/<name>/schema.json` + runtime) — 60fps games (Mario), Brushwork, 3D, shaders.
2. **Pure Kernels** (`*.pure.rs` / `*.pure.ts`) — algorithms, search, story queries, presenters (allowlist-only AST purity; `*.pure.rs` for strong isolation & universal WASM/FFI).
3. **Typed `extern` UI Adapters** (`platform-adapter`) — third-party libraries like **Prism UI / StyleX** or native UIKit/Compose widgets, with explicit per-target coverage diagnostics.
4. **Leaf `.pc` `script(src, target)` & Thin Host Controllers (`*.controller.{ts,swift}`)** — ephemeral visual/pointer physics and disposable OS host handles (zero authoritative app state, zero direct I/O).

### Edge-Case Stress Tests

| Scenario | Fit | Hard Boundary |
| :--- | :--- | :--- |
| **Mario (60fps platformer)** | `custom/platformer` engine owns 60Hz physics/rendering (`snapshot`/`restore` for save/resume); `.pc` authors levels; `mario.machine` owns discrete lifecycle/HUD/highscores; `app.rail` grants zero network/FS. | Never put 60Hz physics ticks in `.machine`. |
| **Interactive Stories** | `dotwork/brushwork` + `skin` `.pc` scenes; `story.machine` owns branching/timers/flags (`bfs_verify` finds dead ends). | Keep large prose/dialogue in immutable data assets (`chapters.json`), not `.machine`. |
| **Prism UI (StyleX)** | Registered as typed `extern` / `platform-adapter`; live-rendered in Studio, typechecked by Paperclip, bound in `.mount`. | Per-target check explicitly reports `SwiftUI: BLOCKED (missing Prism adapter)` unless mapped. |
| **Export Anywhere (React, Bare JS, SwiftUI, Compose)** | `.pc`, `.mount`, `.machine` cross-compile; per-target graph check reports `PASS` / `BLOCKED` / `UNVERIFIED` across kernels (`*.pure.rs` WASM/XCFramework/JNI vs. `*.pure.ts` JSC/QuickJS) and adapters. | Never claim universal parity without per-target conformance evidence. |

---

## 5. Eight-Point Adversarial Red-Team Pressure Test

Even after fixing Astra's initial gaps, **eight deeper attack vectors** can still break the stack unless designed out explicitly:

| # | Attack Vector | How It Breaks a Naive Design | Required Architectural Defense |
| :--- | :--- | :--- | :--- |
| **1** | **WYSIWYS Approval Spoofing (Confused Deputy)** | Vibe-coded `projectUi` displays *"Send \$30 to Mom"* in `.pc` while sending `{ to: "attacker", amount: 300 }` to Airlock HITL; or replays a stale approval hours later after context changed. | HITL approvals render the canonical payload inside an **Airlock-owned approval surface** (never trusted to app UI), cryptographically binding `(tenant_id, op_id, canonical_payload_hash, policy_hash, expires_at)`. |
| **2** | **Inbound Tenant-Identity Spoofing** | Untrusted app asserts `tenant_id: "alice"` in a header to `airlock-store` while actually serving Bob's request. | In the strong profile, **Airlock terminates/verifies the inbound user session/JWT/mTLS** and injects the cryptographically verified `authenticated_tenant_id` into the request & store broker. Otherwise Guarantee Inventory marks tenant isolation `depends_on: app-auth`. |
| **3** | **Financial Ceiling vs. Metered LLM Metering** | Concurrent LLM calls can exceed a daily cap before actual token usage returns; financial transfers need exact atomic ceilings. | Separate the two contracts explicitly: **hard pre-dispatch atomic ceilings** (`DurableGate`) for known-cost transfers vs. **durable estimated metering + post-settlement reconciliation** (`ProxySpendLedger` with `llm_call_overrun` auditing; not a hard pre-dispatch token ceiling) for metered LLM calls. |
| **4** | **Crash-Window Ambiguity (`outcome_unknown`)** | Upstream provider commits transfer, `SIGKILL` kills Airlock before local write; naive retry duplicates payment, naive drop loses reservation. | Execution ledger models `approved → reserved → dispatching → settled \| outcome_unknown → reconciled`, with explicit provider contract (`idempotent_reconcilable` vs. `at_most_once_no_retry` where unresolved ops hold reserved budget until human/provider reconciliation). |
| **5** | **Bypassing In-Process DB & Build-Time Supply Chain** | Sandboxed app opens the `.db` file directly around an in-process SQLite wrapper; or a malicious `build.rs` / `npm postinstall` exfiltrates `~/.ssh` *before* runtime. | **Two storage profiles:** (1) `airlock-brokered` DB physically outside the app sandbox for authoritative/tenant/financial data; (2) `sandbox-scoped` in-process SQLite explicitly labeled lower-assurance. Plus **Airlock wraps the build/agent loop** (offline/proxy-gated registries, zero `$HOME` access). |
| **6** | **AST Purity Evasion & Allowed-Channel Exfiltration** | `globalThis['fe'+'tch']`, `Function(...)`, or `node_modules` bypass naive TS AST blacklists; secrets leak via error strings, telemetry labels, or allowed-domain URL query params. | `*.pure.ts` uses **strict allowlist AST rules** (or runs in zero-I/O Rust/WASM for strong profiles). Air Rail treats **logs, errors, telemetry, and URL params on allowed domains** as sinks requiring explicit `declassify(...)` markers flagged by `rail diff`. |
| **7** | **Handwritten Evidence Scanner Drift & Schema Evolution** | Handwritten TS/Rust import scanners miss `tsconfig` aliases, barrels, `cfg(...)`, or proc-macros; upgrading `.machine` v1→v2 strands in-flight `outcome_unknown` records. | Produce `workspace.evidence.v1` from **real toolchains** (`cargo metadata` / `rustc --emit=dep-info`, `oxc` already in `dotwork-compiler`). Keep Airlock's execution ledger schema **frozen and independent** of app `.machine` structs; fail `machine diff` on incompatible persisted-state migrations. |
| **8** | **DX & Controller Bloat Under AI Churn** | 5 manual CLI steps or stale hashes during dev cause humans/agents to route around the stack; lazy agents dump business logic into `*.controller` or `engine.ts`. | Single `<200ms` dev watcher handles `.pc`/`.mount`/`.machine`/manifests atomically (closed-mode provenance runs at commit/PR/build); one uniform JSON diagnostic schema across all 4 tools; Trust Card tracks controller/engine LOC & capability deltas. |

---

## 6. Revised 5-Wave Execution Plan (Prove Runtime Reality Before Freezing v2 DSLs)

Avoid a synchronized 4-repo flag day (use dual-read schemas and shared golden fixtures). **Discover hard distributed/security semantics first, then generalize into v2 contracts:**

| Wave | Deliverable | Status | Exit Criterion |
| :--- | :--- | :--- | :--- |
| **1. Establish Truth** | Complete **Guarantee Inventory** ([`guarantee-inventory.md`](./guarantee-inventory.md)), threat model, and human-owned acceptance spec. | **Done** | Zero unverified marketing claims; unsupported enforcement emits `INCOMPLETE`. |
| **2. Break & Repair One Real Slice** | Executable **\$500/day multi-tenant transfer + `SIGKILL` crash-recovery harness** (`wave2_transfer_crash_recovery.rs`) with dedicated scenarios covering real SQLite `StoreBroker`, Airlock proxy spend, inbound Alice/Bob `VerifiedTenant`, durable reservations, and idempotent + non-idempotent `SIGKILL` recovery. | **Done (bounded scenarios)** | Concurrent, replayed, cross-tenant, and `SIGKILL`-interrupted transfers pass ordered audit assertions (combined single-deployment HTTP-proxied + brokered transaction remains future integration work). |
| **3. Generalize Proven Contracts (+ Wave 3.5–3.6 Assurance Pass)** | `required ⊆ granted` (`tinkertank` → `airail`), atomic `store_policy.json` emission + checked stale removal, complete `provenance` freshness hashes, symmetric two-file `machine diff` with relative kernel IDs, attempt-bound `resolve_outcome_unknown` + `renew_dispatch_lease`, byte-level torn-tail/UTF-8/newline audit recovery, proxy transactional outbox + strict HTTP framing + zero-inflated denied receipts, and frozen [`binding-evidence-v1.md`](./binding-evidence-v1.md) contract. | **Under verification** | All 3 repos + conformance + live Dotwork checks pass and GPT-6.3 Astra signs off. |
| **4. Clean Authoring Experience** | Add sibling crate `paperclip-mount` (`.pcm`) in `dotwork` emitting Direct-DOM/React/SwiftUI bindings + `binding.evidence.v1` (with explicit wildcard diffs), direct `emit pub` payloads, migrate `dotwork` walls (`scripts/check-walls.mjs` → `dotwork.rail`) and `filesNav` (`LeftPanel.tsx`). Coordinate with **DW Metal** branch first. | **Next** | Measurable reduction in handwritten glue with verified visibility-gating, cancellation, and perf parity. |
| **5. Expand Assurance & Portability** | Per-target portability conformance (`React`, `Bare JS`, `SwiftUI`, `Compose`), `extern` UI adapters (Prism/StyleX), selective Verus proofs on ~1.5k LOC TCB (`ssrf.rs`, durable reservation accounting, `diff.rs` ratchet), and public adversarial red-team gauntlet. | **Planned** | Independent, reproducible evidence backs every portability and security claim. |

---

## 7. Next Phase Boundary (Wave 4 Handoff to Dotwork / DW Metal + Omono Empirical Findings)

Before editing any Rust or TypeScript source files inside `dotwork`:
- **Frozen evidence contract:** [`docs/binding-evidence-v1.md`](./binding-evidence-v1.md) freezes `binding.evidence.v1` (`schema`, `producer`, `component`, `target`, `complete: true`, `provenance.inputs[]`, `edges[]` with `from`, `to`, `kind`, `transforms`, `extern_adapter`, `wildcard`, `wildcard_pattern`, `privileged`, `sink`, `declassified`). `airail-core` enforces `RAIL-BINDING-INCOMPLETE`, `RAIL-TAINT-UI-SINK`, `RAIL-SECRET-UI`, `RAIL-WILDCARD-PRIVILEGED`, and `RAIL-PROVENANCE-STALE`.
- **Clean crate boundary:** `paperclip-mount` lives as a sibling crate in `dotwork` (never inside `paperclip` core and never inside `airail`), keeping `paperclip` target-agnostic and `airail` UI-agnostic.
- **Empirical inputs from Omono Workbench (8 `.machine` + 7 `.pc` over `@fourthplaces/prism-ui` + 6 `.rail` mounts) & `fourthplaces/dotwork#64`:**
  1. **Prism UI `extern` adapter baseline (`dotwork#64`):** `scripts/prism-catalog-to-pc.mjs` (312 typed Portable Core `signal` ports across 461 Prism parts), `paperclip-html` `on <event> -> <signal>` forwarding on external `script(target: "react")`, and `dotwork rail-mounts --target react` feed directly into Wave 4/5.
  2. **Synthesized `*Disabled` gate deduplication bug (`rail_adapter.rs` & `.pcm`):** When a `.pc` component declares both `prop approveDisabled: bool` and `signal approve`, React mount codegen must merge explicit `*Disabled` bindings with `!canAccept(...)` via logical OR (`Boolean(view.approveDisabled) || !canAccept(...)`) instead of emitting duplicate JS object literal keys.
  3. **Editorial/nested collection ergonomics in `.pcm`:** Flat mounts without nested `each` or inline formatting forced 19 micro-components for a single Settings Auth section (~6.7k LOC generated across 6 screens). Wave 4 `.pcm` must support wildcard bindings (`bind ui.*`, `on * -> *`), composed child mounts, and explicit typed escape-hatch slots for pure React/Prism subtrees so rich editorial/data screens (`Front`, `Rollup`, `Research`, `Wallets`) do not fragment into dozens of tiny `.pc` wrappers.
  4. **Typed `map<string, T>` value type in `.machine` (Wave 5):** Adding a native typed map/record primitive for `.machine` `data` fields will eliminate JSON-string encoding (`viewerJson`, `invitesJson`, `capDraftsJson`) inside `*.pure.ts` while staying bounded for `bfs_verify`.
