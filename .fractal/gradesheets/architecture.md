# Grade Sheet — Dotwork Architecture (`architecture`)

> **Rubric Doctrine:** Models propose findings; truth comes only from verified code, Walls 1–27, multi-platform builds/golden tests, and human rulings.

## 1. Scope & Runbook
- **Target:** `fourthplaces/dotwork` (22 Rust crates, 15 TS packages, Swift Metal SDK, Android/Web/Metal golden parity)
- **Hard guardrails:** `$0` local walls & builds; prefix Cargo with `RUSTC_WRAPPER=''` and Swift with `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`.
- **Exact commands to run:**
  ```sh
  node scripts/check-walls.mjs && pnpm test:walls
  pnpm machine:check
  RUSTC_WRAPPER='' pnpm check:fast
  RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all
  ```

## 2. Baseline Wave (`M0 @ fd0892a9` + dirty WIP)
- `node scripts/check-walls.mjs`: **`PASS`** (`1623 files checked across 15 web packages (walls 1–27)`)
- `pnpm check:all` / Rust / Swift / Android golden parity / blind cross-model pass: **`UNVERIFIED`** (not run in Setup Mode).
- Confirmed `ALIGNMENT_DRIFT`: `CRK-1` in `docs/dotwork-product-blueprint.md` (9 stale prose `"Gap today:"` assertions).
