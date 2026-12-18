# Guarantee Inventory — Honest Assurance Ledger (Wave 3.6)

> **Date:** 2026-12-18 (Rev 4 — synced after Wave 3.6 hardening & GPT-6.3 Astra re-review)
> **Purpose:** Distinguish **implemented component**, **verified integration**, and **deployment guarantee** across **Airlock**, **Air Rail**, **Tinker Tank**, and **Paperclip / Dotwork** with exact file citations.
>
> **Status Legend:**
> - `RUNTIME_ENFORCED` — Enforced outside the untrusted process within the verified contract & stated deployment assumptions.
> - `STATICALLY_CHECKED` — Deterministically verified at compile / CI time for supplied/discovered inputs.
> - `BOUNDED_TESTED` — Verified over bounded/integration suites (real OS processes, SQLite, fault injection), not unbounded formal proof.
> - `EXTERNALLY_ASSUMED` — Relies on host code, OS kernel, external DB, or third-party provider behavior.
> - `UNSUPPORTED` — Not yet enforced end-to-end (must emit `INCOMPLETE` where required in closed mode).

---

## 1. Airlock (`airlock`)

| Guarantee | Current Status | Source Evidence | Scope, Assumptions & Remaining Gaps |
| :--- | :--- | :--- | :--- |
| **Manifest fail-closed signature & ratchet (`trust.toml` vs `trust.lock`)** | `RUNTIME_ENFORCED` | `airlock/crates/airlock-gate/src/lib.rs#L1050-L1057` | Refuses boot if `trust.toml` widens beyond Ed25519-signed `trust.lock` or `protected_files` hashes change. |
| **Blind API-key wire injection & child env stripping** | `RUNTIME_ENFORCED` | `airlock/crates/airlock-fence/src/proxy.rs#L127-L140`, `#L1182-L1250` | Strips env vars from child, forces `Accept-Encoding: identity`, injects `Secret<String>` on TLS wire, scrubs raw & Base64 echoes. *Assumes* Seatbelt fence prevents reading host secret store. |
| **DNS-pinning SSRF block & domain allowlist** | `RUNTIME_ENFORCED` | `airlock/crates/airlock-gate/src/ssrf.rs`, `airlock-fence/src/proxy.rs#L1135-L1165` | Blocks private/LAN/metadata IPs, non-443 CONNECT, blind-route CONNECT bypass, and `local_only` egress. |
| **Durable v2 bound approvals (`SignedApproval::sign_bound`)** | `RUNTIME_ENFORCED` *(verified gate contract)* / `EXTERNALLY_ASSUMED` *(WYSIWYS UI)* | `airlock/crates/airlock-gate/src/crypto.rs`, `ledger.rs` | Injective length-prefixed Ed25519 framing binds `(approver, tenant_id, op_id, capability, payload_sha256, policy_digest, expires_at_unix_ms, nonce)`. Nonces persist durably across `SIGKILL`. **Remaining gap:** Airlock-owned WYSIWYS approval UI surface. |
| **Atomic daily transfer ceilings (`DurableGate`)** | `BOUNDED_TESTED` + `RUNTIME_ENFORCED` *(within `DurableGate`)* | `airlock/crates/airlock-gate/src/ledger.rs`, `airlock-fence/tests/wave2_transfer_crash_recovery.rs` | Per-`(tenant_id, day_bucket)` atomic reservations under `flock(LOCK_EX)` + `fsync` + dir-`fsync`; survives `SIGKILL` and concurrent multi-process races. |
| **Proxy LLM spend accounting (`ProxySpendLedger`)** | `BOUNDED_TESTED` *(durable estimated metering — NOT a pre-dispatch hard token ceiling)* | `airlock/crates/airlock-fence/src/proxy.rs`, `airlock-gate/src/ledger.rs` | Uses PID-free `<workflow>.spend.json` partitioned by UTC `day_bucket` with transactional proxy audit outbox (`settle_with_audit` / `mark_outcome_unknown_with_audit` drained on startup). Denied `402` calls, reservations, held `OutcomeUnknown` reserves, and settlement errors record `0` micro-USD in metered receipts (amounts recorded in `detail`), so settled metered totals never inflate or double-count. Enforces HTTP `Content-Length` & strict `Transfer-Encoding: chunked` (`0\r\n\r\n`) completion before settlement. **Explicit product limit:** metered LLM calls promise durable estimated metering + overrun logging (`llm_call_overrun`), not a pre-dispatch hard token cost ceiling (use `DurableGate` for hard pre-dispatch ceilings). |
| **Crash-safe at-most-once execution & ownership-aware recovery** | `BOUNDED_TESTED` + `EXTERNALLY_ASSUMED` *(provider finality)* | `airlock/crates/airlock-gate/src/ledger.rs`, `wave2_transfer_crash_recovery.rs` | Tracks `(attempt_id, owner_pid, lease_expires_at_unix_ms)`; `recover_in_flight` skips live workers while their lease is unexpired (long-running workers extend via `renew_dispatch_lease`), runs lookups outside `flock`, treats non-final `NotFound` conservatively as `OutcomeUnknown`, and binds operator adjudication via `resolve_outcome_unknown(..., expected_attempt_id, ...)`. |
| **Transactional execution state + hash-chained audit trail** | `BOUNDED_TESTED` + `RUNTIME_ENFORCED` *(within `DurableGate` & `ProxySpendLedger`)* | `airlock/crates/airlock-gate/src/ledger.rs`, `audit.rs` | State transitions and `pending_audit` outbox entries commit in one atomic `fsync`+`rename`+dir-`fsync` and drain idempotently into single-write `fsync`'d `audit.jsonl`. `AuditLedger::open` operates on raw bytes to recover torn trailing JSON, partial UTF-8 bytes at EOF, and missing trailing `\n` on complete final entries while failing closed on non-final corruption/tampering. |
| **Multi-tenant identity isolation (`TenantAuthenticator` + `VerifiedTenant`)** | `RUNTIME_ENFORCED` *(primitive)* / `EXTERNALLY_ASSUMED` *(HTTP ingress integration)* | `airlock/crates/airlock-gate/src/auth.rs`, `ledger.rs`, `store.rs` | Ed25519-signed expiring session tokens (NUL-rejected, length-prefixed) mint unforgeable `VerifiedTenant` handles consumed by `DurableGate` and `StoreBroker`. **Remaining gap:** wiring inbound HTTP session termination inside a live server deployment. |
| **Brokered SQLite storage (`StoreBroker`)** | `RUNTIME_ENFORCED` *(within broker ops)* / `EXTERNALLY_ASSUMED` *(sandbox file isolation & schema compatibility)* | `airlock/crates/airlock-gate/src/store.rs`, `wave2_transfer_crash_recovery.rs` | Enforces `StorePolicy` (`owner_column`, `cas_column`, `allow_delete`), pipes SQL over `stdin`, encodes values via NUL-rejected hex literals (`CAST(X'...' AS TEXT)`), serializes CAS under `flock(LOCK_EX)`. *Assumes* untrusted app lacks direct filesystem permission on the `.sqlite` file and schema matches `StorePolicy`. |
| **Build-time supply-chain containment (`build.rs` / `postinstall`)** | `EXTERNALLY_ASSUMED` | — | Seatbelt fence wraps `airlock run`, not yet enforced uniformly on `cargo build` / `pnpm install`. |

---

## 2. Air Rail (`airail`)

| Guarantee | Current Status | Source Evidence | Scope, Assumptions & Remaining Gaps |
| :--- | :--- | :--- | :--- |
| **Module layers & organ dependency walls** | `STATICALLY_CHECKED` | `airail/crates/airail-core/src/checker.rs`, `workspace.rs` | Checks acyclic layers, organ `allow` lists, and shrinking `rail.baseline.json`. **Gaps:** handwritten workspace scanner (not yet `cargo metadata`/`oxc`); `dotwork` still runs `scripts/check-walls.mjs`. |
| **Fail-closed semantic diff ratchet (`rail diff --git-base`)** | `STATICALLY_CHECKED` | `airail/crates/airail-core/src/diff.rs` | Rejects widened capabilities, spend rates, HTTP domains, `read -> rw`, or dropped command allowlists. |
| **Closed-mode completeness & live freshness (`PASS` / `FAIL` / `INCOMPLETE`)** | `STATICALLY_CHECKED` *(for declared `provenance.inputs[]`)* | `airail/crates/airail-core/src/checker.rs`, `sha256.rs` | Exits `3` (`INCOMPLETE`) on missing manifests, `..` provenance traversal, or stale/edited source files (`RAIL-PROVENANCE-STALE`). *Note:* proves freshness of declared inputs (including shared `types.machine` + kernels), not extractor completeness; absent `provenance` remains dual-read optional for legacy manifests. |
| **Taint, `classify secret` & wildcard-privileged checks (`binding.evidence.v1`)** | `STATICALLY_CHECKED` *(frozen contract in `docs/binding-evidence-v1.md`)* | `airail/crates/airail-core/src/checker.rs`, `rail_tests.rs`, `dotwork/docs/binding-evidence-v1.md` | Enforces `RAIL-SECRET-UI`, `RAIL-TAINT-UI-SINK` (`raw_html`/`inner_html`/`unsafe_html`/`eval`/`url_href`/`log`/`error`/`telemetry` unless `declassified: true`), `RAIL-WILDCARD-PRIVILEGED`, and `RAIL-BINDING-INCOMPLETE` (closed mode requires `complete: true`, non-empty `provenance.inputs`, and `edges` with non-empty `from`/`to`). **Remaining gap:** multi-hop inter-procedural transformation graph beyond represented edges. |
| **`store` policy compilation (`rail build` → `store_policy.json`)** | `STATICALLY_CHECKED` + `BOUNDED_TESTED` *(cross-stack bridge)* | `airail/crates/airail-core/src/emit.rs`, `airail-cli/src/main.rs`, `wave2_transfer_crash_recovery.rs` | Validates SQL identifiers, rejects duplicate table declarations (`RAIL-STORE-DUPLICATE`), writes `trust.toml`, `topology.v1.json`, and `store_policy.json` atomically (`tmp -> fsync -> rename`), and fails loudly if removing a stale `store_policy.json` errors (ignoring only `NotFound`). |
| **Durable domain routes (`routes (mode: durable)`)** | `UNSUPPORTED` *(declaration only)* | `airail/README.md#L132` | Checked statically for names/taint; no runtime durable outbox execution enforced by Air Rail. |
| **Cross-stack conformance suites** | `BOUNDED_TESTED` | `airail/tests/conformance.mjs` (17/17 mocked persistence), `wave2_transfer_crash_recovery.rs` (real SQLite Rust bridge; enforce via `AIRLOCK_REQUIRE_CROSS_STACK=1`) | JS suite exercises 17 cross-tool workflows with simulated persistence; Rust Wave 3 bridge exercises real `machine inspect` → `rail build` → real SQLite `StoreBroker` + stale-file exit `3`. *Note:* standalone `airlock` repo CI skips the bridge unless sibling binaries are built and `AIRLOCK_REQUIRE_CROSS_STACK=1` is set; authenticated ingress, brokered SQLite, and `SIGKILL` crash recovery are verified in dedicated scenarios within `wave2_transfer_crash_recovery.rs` rather than one combined HTTP-proxied deployment. |

---

## 3. Tinker Tank (`tinkertank`)

| Guarantee | Current Status | Source Evidence | Scope, Assumptions & Remaining Gaps |
| :--- | :--- | :--- | :--- |
| **Statechart compilation (zero-`any` TS & `#![forbid(unsafe_code)]` Rust)** | `STATICALLY_CHECKED` | `tinkertank/libs/compiler/src/emit/{ts,rust}.rs` | Proven across 58 real `.machine` files in `dotwork`, `mothership`, and `omono`. |
| **Scoped timers & local async cancellation** | `RUNTIME_ENFORCED` *(local only)* | `tinkertank/libs/runtime/` | Auto-cancels timers and stale local callbacks on state exit / `stateEpoch` bump; skips `AbortController.abort()` for already-settled effects; remote commit recovery handled via Airlock `DurableGate`. |
| **Pure kernel side-effect ban (`*.pure.ts` / `*.pure.rs`)** | `STATICALLY_CHECKED` *(blacklist TS)* | `tinkertank/libs/compiler/src/ts_guard.rs` | Bans `any`, `as`, `fetch`, `Date.now`, timers, globals in `*.pure.ts`. **Gap:** allowlist AST or zero-I/O Rust/WASM needed for adversarial pure-kernel isolation. |
| **Behavioral verification (`bfs_verify` & `autoVerifyContext`)** | `BOUNDED_TESTED` | `tinkertank/libs/compiler/src/emit/rust.rs#L2041` | Explores finite representative domains (`0, 1`, `""`, `"s0"`, empty collections) + mutation-kill fuzzing. |
| **Property predicate change tracking (`machine diff`)** | `STATICALLY_CHECKED` *(for discovered or supplied kernel files)* | `tinkertank/libs/compiler/src/diff.rs`, `main.rs`, `sha256.rs` | Symmetrically discovers pure kernels for base & head (two-file and `--git-base` including deleted base kernels), keys by normalized relative path (rejecting duplicate kernel identities), compares exact raw SHA-256 digests, and reports `CHANGED — REVIEW REQUIRED` whenever any byte changes behind a `property "..."` law. *Note:* hashes supplied/discovered kernel files, not an arbitrary external import graph. |
| **Complete manifest provenance (`machine inspect`)** | `STATICALLY_CHECKED` | `tinkertank/libs/compiler/src/main.rs`, `inspect.rs` | Reads each `.machine` file once (hashing exact parsed bytes) and emits `provenance.inputs[]` covering context `.machine`, **all** shared `types.machine` inputs, and discovered `*.pure.{ts,rs}` kernels (verified live on Dotwork's `session.machine` + `types.machine` + `session.pure.ts`). |
| **Persisted state migration compatibility** | `UNSUPPORTED` | — | No `machine diff` check yet for breaking persisted-state schema changes. |

---

## 4. Paperclip / Dotwork (`dotwork`)

| Guarantee | Current Status | Source Evidence | Scope, Assumptions & Remaining Gaps |
| :--- | :--- | :--- | :--- |
| **Token, layout & visual contract verification (`dotwork verify --visual`)** | `STATICALLY_CHECKED` + `BOUNDED_TESTED` | `dotwork/libs/rust/paperclip`, `paperclip-html` | Enforces tokens, variants, port types, overflow/clipping, and `<44px` hit targets via headless contact sheets. |
| **Multi-target UI codegen (`html`, `swiftui`, `compose`)** | `STATICALLY_CHECKED` | `paperclip-html`, `paperclip-native` | Emits React/DOM, SwiftUI, Compose from dumb `.pc` components. Per-target kernel/adapter conformance (`PASS`/`BLOCKED`/`UNVERIFIED`) planned in Wave 5. |
| **Leaf `.pc` `script(src, target)` isolation** | `EXTERNALLY_ASSUMED` | `dotwork/examples/paperclip/widgets/interactive-map.pc#L10` | Conventionally dormant in Design mode and UI-only; not yet statically enforced by Air Rail. |
| **Portable GPU rendering (`portable-gpu` / `brushwork`)** | `STATICALLY_CHECKED` | `dotwork/libs/rust/dotwork-compiler`, `docs/ENGINE_SPEC.md` | Validated via `naga` (`portable-gpu` profile) across WebGPU/WebGL2 and Apple Metal (`DotworkPlayer`). |
