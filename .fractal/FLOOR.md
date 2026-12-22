# Living Floor & Rulings — Dotwork

> Single authoritative home for settled cross-organ truth in `fourthplaces/dotwork`. Status is a runnable command, never a stale prose sentence.

## Current Baseline
- **Milestone:** `M0 — Fractal Setup Baseline` · **HEAD:** `fd0892a9` (`main`; 36 dirty local WIP files)
- **Conservative Grade:** `UNVERIFIED`
- **Verify command:** `node scripts/check-walls.mjs && pnpm test:walls && pnpm machine:check`
- **Reconstruction status:** `UNVERIFIED`

## 1. Settled Rulings & Chesterton's Fences
| Date / SHA | Ruling or Fence | Why (What Breaks If Undone) | State |
|---|---|---|---|
| `2026-12-13` | **Direct + Dial Litmus Test** | Only add Studio UI that helps humans point spatially, direct AI faster, judge live, or dial the last 15% of taste (`docs/dotwork-product-blueprint.md`). | `SETTLED` |
| `2026-12-18` | **Zero `dotwork-*` deps in `paperclip` / `paperclip-html` / `paperclip-lsp`; zero `std::fs`/`wgpu`/`naga` in `dotwork-runtime`** | Preserves Double-Deletion & `<1 MB` WASM player (`scripts/check-walls.mjs` Walls 1–27). | `SETTLED` |
| `2026-12-22 @ 82ef3a5e` | **Live Bar runs on `pc-dom` (off React) + 4-platform golden `portable-gpu` parity** | Eliminates React runtime overhead in embedded Live Bar and pins cross-platform GPU output. | `SETTLED` |
| `2026-12-22` | **Tinkertank `.machine` owns all Studio/Designer shell state** | Zero `useState`/`useReducer` in `designers/*` shells or `libs/studio/src/containers/` (`AGENTS.md` Rule 6). | `SETTLED` |

## 2. Retired Terms
- Legacy dual chat mirror *(retired `0e430a4d`)*
- React Live Bar *(ported to `pc-dom` at `82ef3a5e`)*

## 3. Known Cracks & `ALIGNMENT_DRIFT` Ledger
| ID | Severity | Location (`file:line`) | Honest Description of Crack / Drift | State |
|---|---|---|---|---|
| `CRK-1` | `P1` (`ALIGNMENT_DRIFT`) | `docs/dotwork-product-blueprint.md:44-95` | Contains 9 prose `"Gap today:"` status claims and dead plan links instead of command-backed verification; audit which Tier 1–2 items already shipped and retire stale lines. | `OPEN` |
| `CRK-2` | `P2` (WIP tree) | `git status` (36 dirty files) | Active local cleanup deleting `channel.rs`, `sessions/designer.rs`, `paperclip/src/{graph_mutate,inspect,mutate}.rs`, `compose/emit.rs`, `swift/emit.rs` — run `pnpm check:all` before landing. | `OPEN` |
