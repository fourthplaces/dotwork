# Dotwork — Codebase Grade Sheet

> **Living document.** Update this scoreboard after major architectural waves, engine milestones, or independent adversarial audits. Re-run the verification commands below before changing any score. Never treat passing walls or self-assessment as proof of architectural quality — prefer independent cross-model adversarial audits with exact file/line citations.

- **Last audited:** 2026-12-14 (Independent dual-model adversarial re-audit: **Codex `gpt-5.6-sol`** + **Claude Opus**)
- **Audited commit:** `feat/brushwork-multiplane-peel` @ `9aba869` (baseline `30f00d1`; previous audit `798200b`)
- **Adversarial consensus score:** **6.0 / 11** *(Codex: **6.3 / 11**, Claude Opus: **5.7 / 11**; up from **5.5 / 11** at `798200b`)*
- **North star:** [docs/dotwork-product-blueprint.md](dotwork-product-blueprint.md) — an AI-directed, code-backed visual studio (`.pc` → Web / SwiftUI / Compose / GPU) where humans point, direct, judge, and dial the last 15% of taste, with **one source of truth** and **WYSIWYG Studio-to-export parity**.

---

## Independent Adversarial Scoreboard (`/ 11`)

Audited against committed `9aba869` (read-only code inspection by both Codex `gpt-5.6-sol` and Claude Opus, ignoring 11 concurrent DW PrismUI WIP files):

| Category | Prev (`798200b`) | Codex | Claude Opus | Consensus | Brutally Honest Rationale (Code-Verified at `9aba869`) |
|---|---:|---:|---:|---:|---|
| **Overall architecture** | 5.5 | 6.3 | 5.7 | **6.0 / 11** (+0.5) | Real `.pc` persistence, `book.json` resurrection fixed, fail-closed export, and FFI gating hold up; pulled down by write-only `.pc` style knobs, unenforced `brushwork-js` on native, and two simulation engines. |
| **Architectural simplicity** | 4.6 | 5.1 | 4.5 | **4.8 / 11** (+0.2) | Transform/hydration helpers consolidated, but `room_commands.rs` transform handler grew to ~450 LOC, a 5th unfenced hydrator (`onNeedsHydrate`) remains, and two engines/histories persist. |
| **Paperclip integration** | 6.9 | 8.3 | 7.4 | **7.9 / 11** (+1.0) | `Book(look:)`, root `style{}`, hold `visible:`, hold scalars, Backplate ops, and Scene ops are real AST mutations with undo; `visible:false` can be clobbered by `alpha:` and scene cloning can reuse AST IDs. |
| **Source-of-truth integrity** | 3.8 | 6.5 | 4.5 | **5.5 / 11** (+1.7) | `book.json` resurrection is fixed and routed edits write to `.pc`, **but `.pc` `Book { style {} }` knobs and hold `dots`/`brush` are currently write-only** (ignored by Rust loader and Studio reload/undo). |
| **Entity ownership** | 7.1 | 7.3 | 6.9 | **7.1 / 11** (0.0) | Stable hold/backplate source resolution holds, offset by count-derived scene clone AST ID collisions (`s3` reuse after delete) and `Scene extends` inherited holds lacking source IDs. |
| **Studio editing** | 4.7 | 6.0 | 5.2 | **5.6 / 11** (+0.9) | Page scene preservation and `.pc` `suggestedLook` hold, but undo recency is a 1-bit flag (skips interleaved edits), `onNeedsHydrate` bypasses the hydrator, and multi-board surfaces aren't rebound on host replacement. |
| **Rust consolidation** | 6.9 | 7.3 | 7.1 | **7.2 / 11** (+0.3) | Feature-gated FFI capabilities (`check:all` verified) and pure `dotwork-brushwork` hold; `dotwork-runtime` still retains `schema/book.rs` and `MotionTree::from_book`. |
| **Particle engine extensibility** | 4.8 | 5.3 | 4.8 | **5.1 / 11** (+0.3) | Multi-board BYOV containers and moving `StyleKnobs`/`RenderStyle` out of `stage-protocol` help; Studio reducer/engine still carry Brushwork branches and `stage-protocol` keeps `RenderedEntity`/`setBook`. |
| **AI authoring readiness** | 6.3 | 7.0 | 6.8 | **6.9 / 11** (+0.6) | More edits round-trip through `.pc`, undermined until `.pc` `style{}` knobs affect exported renders and JS/Rust preview parity tightens. |
| **Export reliability** | 4.4 | 5.8 | 5.2 | **5.5 / 11** (+1.1) | Fail-closed Rust validation and `brushwork-js` capability tagging work in compiler, **but Swift & Android ignore `brushwork-js`**, invisible holds count as plane coverage, and Android FBO failure throws uncaught. |
| **Cross-platform parity** | 3.9 | 4.3 | 4.5 | **4.4 / 11** (+0.5) | Zero-dt pause is aligned across Rust/Android/Swift; `earth` & `maple` in Rust are name-only proxies (`ball`/leaf vs JS continents/tree), `ball`/`torus` radii differ 2×, and parity test checks centroids only. |
| **Performance** | 6.6 | 6.8 | 6.8 | **6.8 / 11** (+0.2) | Paused Android/Rust no longer mutate/step; Studio remains main-thread JS and hidden holds still simulate at `alpha = 0`. |
| **Maintainability** | 4.9 | 5.7 | 5.1 | **5.4 / 11** (+0.5) | Stronger walls (19b/20e), docs/comments fixed, 0 TS errors across our packages; no WASM freshness gate, `surfaceRuntime.ts` still keys on `data-pc-id` instead of `data-pc-virt-id`, and `backplateId` allowlist omits scalar hold args. |

---

## Verified Adversarial Findings (Commit `798200b`)

### P0 — Critical Architectural Defects

1. **P0-1 · Four competing document-state authorities & 3 undo stacks** *(Claude Opus — **Substantially resolved** post-`f11750f`)*
   - **Fixed:** Broke the `assets/book.json` resurrection loop (`brushwork_assets.rs` never resurrects deleted `look`/`changes` and never overwrites `.pc`-authored `style { ... }` overrides); added `Book(look:)`, root `Book { style { ... } }` look-knob lowering, and hold `visible:` lowering in `dotwork-paperclip`; routed placement (`at`/`size`/`depth`), Layers-drawer depth, entity/backplate visibility & delete, hold scalars (`dots`, `brush`, `as`, `palette`), ALL root `Book` `style.*` knobs (`glow`, `grain`, `wideBy`, `ground`, `framed`, `accumulate`, etc. — bypassing `st.hasAuthoring` host-held style memory!), and Scene ops (`add`/`rename`/`remove`) straight to `.pc` via `brushwork.entity.transform` with **zero** local op-log entries and full algebraic session undo (`brushwork_layers.rs` + `brushworkTransform.test.ts`); replaced fixed-priority undo routing with chronological recency (`stage/engine.ts`).
   - **Remaining minor legacy edge:** Standalone/unrouted offline demo books and complex nested sub-controls (`entity.turn.*`, `entity.flow.*`, `entity.arrows.*`, `entity.swing.*`, `designer/patchProposed`) still fall back to `VariationBranch.history`.
2. **P0-2 · Studio preview and exported players Brushwork engine parity** *(Partially resolved post-`c28c6af`)*
   - **Fixed:** Expanded Rust `dotwork-brushwork/src/brushwork/fields.rs` to natively synthesize ALL 12 named 3D procedural shapes shared with JS `described.js` (`ball`, `ring`, `torus`, `torus knot`, `double helix`, `galaxy`, `whirlwind`, `atom`, `flock`, `shell`, `earth`, `maple`) while staying fail-closed on arbitrary JS math-expression formulas (`curve`, `surface`); rebuilt `pkg-brushwork` WASM (327 KB raw); added `dotwork_brushwork::uncovered_image_backplates` so `bundle_for_book` honestly declares `brushwork-js` (instead of `brushwork-gpu`) when visible image-only `Backplate`s lack a painted hold in every scene; added CI cross-engine parity suite (`libs/particle-host/test/brushworkParity.test.ts`) locking JS `particle-shapes` and Rust `pkg-brushwork` WASM onto identical screen-space centroids, all 12 shapes, bit-exact zero-dt pause, and fail-closed formula rejection.
   - **Remaining architectural choice:** Studio interactive authoring (`mainHost.ts`) still renders on JS `particle-shapes` while exported WebGPU/Metal/GLES3 bundles execute Rust `dotwork-brushwork` + Naga WGSL (replacing `mainHost.ts` with Rust WASM + `PortableGpu` awaits explicit user sign-off on retiring `particle-shapes` Roll/Sweep/2D-plane authoring).

### P1 — High-Severity Defects & Leaky Seams

3. ~~**P1-1 · Export accepts books that native Rust playback rejects or renders blank**~~ — **FIXED (post-`798200b` + Wave C):** `bundle_for_book` ([build.rs](../libs/rust/dotwork-compiler/src/export/build.rs)) validates packed `skin.book` + `.dwpt` assets through `dotwork_brushwork::BrushworkEngine::from_book_with_assets` AND checks `dotwork_brushwork::uncovered_image_backplates` (declaring `brushwork-js` honestly when visible image-only `Backplate`s lack painted holds, and `brushwork-gpu` when all visible planes are natively painted); Swift [DotworkView.swift](../libs/swift/Sources/DotworkPlayer/DotworkView.swift) replaces silent `try?` with `DotworkBrushworkMetalHostView` falling back to `DotworkPosterFallbackView` + error event.
4. ~~**P1-2 · Paused native Brushwork mutates state differently across Android and Apple**~~ — **FIXED (post-`798200b`):** [DotworkPortableGpuGlesRenderer.kt](../libs/android/src/main/kotlin/com/dotwork/player/DotworkPortableGpuGlesRenderer.kt) now forwards `dtSecs = dt` (`0.0` when paused), and [brushwork.rs](../libs/rust/dotwork-brushwork/src/brushwork.rs) strictly freezes pointer wake & non-authored navigation when `dt == 0.0` (`zero_dt_pause_freezes_pointer_wake_and_navigation`).
5. ~~**P1-3 · Page loading overwrites Studio Book adjustments and resets scene to `0`**~~ — **FIXED (post-`798200b`):** [enginePlugin.ts](../libs/particle-host/src/enginePlugin.ts) forwards `applyPayload` directly (preserving active scene), and [DotworkStudio.tsx](../libs/studio/src/DotworkStudio.tsx) / [pcActions.ts](../libs/studio/src/session/pcActions.ts) skip duplicate raw `applyPayload` when `describeCompiledPayload` routed through `catalog/bookLoaded` (`brushworkPageSwitch.test.ts`).
6. ~~**P1-4 · Studio ignores `.pc` `look` changes after the first local edit**~~ — **FIXED (post-`798200b`):** [reducer.ts](../libs/studio/src/domains/stage/reducer.ts) now applies `.pc` `suggestedLook` whenever the active branch has no explicit local look override (`reducer.test.ts`).
7. **P1-5 · PrismUI DOM bridge falsely acknowledges hot payload patches** *(Codex — open in concurrent PrismUI WIP)*
   - `libs/code-runtime/src/domCanvasBridge.ts:479, 552` advertises `supportsHotPatch: true` and returns `outcome: 'hot'` on `applyPayload` without applying the payload.
8. **P1-6 · Bring-Your-Own-View and `@dotwork/stage-protocol` decoupling** *(Mostly fixed post-`4ae0092`)*
   - **Fixed:** Multi-board `<CanvasBoardLayer>` migrated to container `<div>` surfaces + `attachSurfaceElement` (ZERO `<canvas>` tags and ZERO `attachCanvasElement` calls in `libs/studio/src/` & `CanvasBoardLayer.tsx`, enforced by Wall 20e); collapsed Studio's 4 separate compile/hydrate paths (`DotworkStudio.tsx` initial mount, `reloadRoutedBook`, `pcActions.ts`, `wsSessionSync.ts`) into ONE shared `createCompiledPayloadHydrator()` with one monotonic generation fence (`compiledPayload.test.ts`); moved Brushwork `StyleKnobs`, `DEFAULT_STYLE_KNOBS`, and `RenderStyle` out of `@dotwork/stage-protocol` into `@dotwork/particle-host` (enforced by Wall 19b) and made `InspectorAdapter<TBook, TStyle>` generic.
   - **Remaining:** `stage-protocol` still carries `RenderedEntity`, `setBook`, `transitionState`, `bindDriver`, `dotCount`, and `suggestedLook`; Studio `StageState` still owns `baseBook` + `projectBook.ts` for offline/unrouted books.

### P2 — Material Architecture & Hygiene Debt

9. **P2-1 · `dotwork-runtime` still carries Brushwork schema/motion semantics** *(Partially fixed post-`7d092e0`)* — `dotwork-player-ffi` now honors `#[cfg(feature = "brushwork")]` in `FFI_NATIVE_CAPABILITIES` (preflight + creation refuse `brushwork-gpu` honestly when built with `--no-default-features`, verified in `check:all`). *(Remaining: `schema/book.rs` and `eval/motion.rs:306` in `dotwork-runtime`.)*
10. ~~**P2-2 · Nested `<Mount>` snapshot key collision in isolated surface runtime**~~ — **FIXED (post-`798200b`):** [surfaceRuntime.ts](../libs/code-runtime/src/surfaceRuntime.ts) now keys mounted child snapshots by per-instance `data-pc-id` (or DOM ordinal fallback). *(PrismUI `webSurfaceHost.ts:548` still keeps `supportsChildMounts: false`.)*
11. ~~**P2-3 · Android RGBA8 FBO fallback is not completeness-checked**~~ — **FIXED (post-`798200b`):** [DotworkPortableGpuGlesRenderer.kt](../libs/android/src/main/kotlin/com/dotwork/player/DotworkPortableGpuGlesRenderer.kt) now verifies `GL_FRAMEBUFFER_COMPLETE` after RGBA8 fallback and frees resources on failure.
12. **P2-4 · Stale docs, comments & unbuilt CI checks** *(Mostly fixed post-`7d092e0`)* — Fixed 48-byte/24-float comments in `brushwork.rs` & `BrushworkAuthoringAdapter.swift`, updated `AGENTS.md` to 19 Rust crates, updated `particle-host/package.json` description, and added `dotwork-player-ffi --no-default-features` tests to `package.json` `check:all`. *(Still open: WASM freshness check in `check:all`.)*

---

## Verified Strengths (What Actually Holds Up)

- `dotwork-brushwork` is genuinely pure, zero-I/O, zero-GPU, owning simulation, `.dwpt`, and the 4 single-source Naga-compiled WGSL shaders (`BRUSHWORK_INSTANCE_STRIDE_BYTES = 48`, `BRUSHWORK_PARAMS_F32_COUNT = 24`, HDR `glow_mul` lift, per-dot 3D `z` JSON/DWPT round-trip, zero-alloc hot step).
- Paperclip AST nesting, source provenance, scene-local instance names, duplicate-name errors (`book.rs:601-645`), and shadow `editGroup` retirement are real and verified.
- Single-surface `onSurfaceMount` → `attachSurfaceElement('main', container)` works cleanly across HTML, DW PrismUI, Native SwiftUI/Compose, Skin, Brushwork, and Custom engines.
- Named pass samplers are wired on WebGPU, WebGL2, Apple Metal, and Android GLES3.
- 24 mechanical architecture walls check **1,524 files across 12 web packages** (`0 violations`, 25/25 wall self-tests).

---

## Verified Measurements (2026-12-14)

- **Architecture walls:** `node scripts/check-walls.mjs` → `1524 files checked across 12 web packages (walls 1–24), 0 violations` (`25/25` wall tests)
- **Rust workspace:** 19 crates under `libs/rust/` (~311k `src/` LOC; largest: `dotwork-server` 102,942, `paperclip` 62,264, `dotwork-runtime` 24,704, `paperclip-html` 23,551, `dotwork-cli` 17,791, `paperclip-native` 17,518, `dotwork-paperclip` 15,961, `dotwork-compiler` 14,452, `dotwork-brushwork` 8,978, `paperclip-lsp` 8,084)
- **TypeScript workspace:** 14 packages/designers (~141k `src/` LOC; largest: `libs/ui` 45,167, `libs/studio` 42,666, `libs/code-runtime` 14,025, `libs/html-host` 9,836, `libs/particle-host` 9,241)
- **Native SDKs:** Swift `libs/swift/Sources/` = 26,675 LOC (7 targets, 36/36 tests); Android `libs/android/src/` = 3,306 LOC (Kotlin + JNI C)
- **Open tickets:** 31 open entries in [outstanding-tickets.md](outstanding-tickets.md)

### How to Re-Audit

```bash
node scripts/check-walls.mjs && pnpm test:walls
RUSTC_WRAPPER='' pnpm check:fast
RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all
```

---

## Concrete Path from 5.5 / 11 → Defensible 11 / 11

### Immediate Quick Wins (Small, High-Impact Bug Fixes)
1. **Fail-closed export validation (`P1-1`):** Construct `dotwork_brushwork::BrushworkEngine::from_book_with_assets(...)` + check plane coverage inside `bundle_for_book` before emitting a `brushwork-gpu` bundle; replace `try?` in `DotworkView.swift:973` with explicit poster fallback + error surface.
2. **True pause semantics (`P1-2`) & Android FBO check (`P2-3`):** Stop converting `dt == 0` to `fixedStepSecs` in Android, let Rust `brushwork.rs` short-circuit state mutation when `dt == 0.0`, and verify GL FBO completeness after RGBA8 fallback.
3. **Fix page-switch scene reset (`P1-3`), `.pc` `look` drop (`P1-4`), and nested mount snapshot key (`P2-2`):** Preserve `sceneIndex` on `applyPayload`, apply `.pc` `look` updates even after edits, key `surfaceRuntime.ts` snapshots by `virtId`, and fix `domCanvasBridge.ts` hot-patch truthfulness (`P1-5`).
4. **Clean stale docs & CI gates (`P2-4`):** Fix 32-byte doc comments, update `AGENTS.md` to 19 crates, add `dotwork-player-ffi --no-default-features` + WASM freshness check to `check:all`.

### Structural Waves Required for True 11 / 11
5. **One Source of Truth (`P0-1`):** Retire Studio's unsaved op-log (`projectBook.ts` / `VariationBranch.history`) and host-held `style.*` for session-backed `.pc` documents; route all edit kinds (depth, hide/delete, scenes, style, AI patches) to `.pc` via server commands; collapse to **one undo stack**; stop feeding `assets/book.json` back into lowering.
6. **One Authoritative Brushwork Engine (`P0-2`):** Run `pkg-brushwork` WASM + `portable-gpu` in Studio (or explicitly constrain & CI pixel-test the JS fallback); unify JS/Rust procedural shapes or bake complex shapes to `.dwpt` at compile time.
7. **Finish Generic Studio & Runtime Boundaries (`P1-6`, `P2-1`):** Move `baseBook`/entity roster/Brushwork commands out of `libs/studio` & `@dotwork/stage-protocol` into `@dotwork/particle-host` (enforced by structural import wall, not name-matching); collapse the 4–6 compile/hydrate paths into one revisioned transaction; migrate multi-board `<CanvasBoardLayer>` to container surfaces and retire `attachCanvasElement`; move `schema/book.rs` + `MotionTree::from_book` out of `dotwork-runtime`.

---

## Revision History

| Date | Commit / Branch | Score | Notes |
| :--- | :--- | :---: | :--- |
| 2026-12-14 | `feat/brushwork-multiplane-peel` *(Post-re-audit 10-fix wave)* | **6.0 / 11** *(re-audit pending)* | Closed all 10 verified holes surfaced by the `9aba869` dual-model audit: (1) wired `.pc` `Book { style {} }` look overrides + hold `dots`/`brush` end-to-end into Rust `dotwork-brushwork` (`apply_book_look_params`, `dots_override`/`brush_override`) AND Studio reload/undo (`memoRenderStyle`, `mainHost.ts`), (2) Swift & Android now refuse native Metal/GLES3 playback when `capabilities` includes `brushwork-js` (explicit poster fallback + error event), (3) removed dishonest `earth`/`maple` Rust proxies (fail-closed until `.dwpt`, expanded `brushworkParity.test.ts` to verify extent + `book.look` + hold `dots`), (4) enforced `visible: false` after `alpha:` in `dotwork-paperclip`, (5) excluded invisible holds from `scene_covers_plate`, (6) deduplicated scene-clone AST IDs + scene names against the full doc, (7) replaced 1-bit undo flag with chronological `undoOrder`/`redoOrder` stacks skipping AI commits, (8) routed `onNeedsHydrate` through `payloadHydrator` + replayed `boardElsRef` on host replacement, (9) made Android `ensureOffscreenTarget` return nullable instead of throwing in `onDrawFrame`, (10) keyed `surfaceRuntime.ts` on `data-pc-virt-id` and added `dots`/`brush`/`as`/`palette` to `backplateId` rejection list. Rebuilt `pkg-brushwork` WASM (`331 KB`). Verified: 100% Rust tests, 36/36 Swift tests, 0 TS errors, 25/25 wall tests, 225/225 Studio tests, 27/27 `particle-host` tests, 125/125 `player` tests. |
| 2026-12-14 | `9aba869` (`feat/brushwork-multiplane-peel`, *Dual-model re-audit*) | **6.0 / 11** *(adversarial)* | Independent re-audit by Codex `gpt-5.6-sol` (**6.3 / 11**) + Claude Opus (**5.7 / 11**). Confirmed `.pc` persistence, `book.json` resurrection fix, fail-closed export, zero-dt pause, FFI gating, multi-board BYOV, and `StyleKnobs` removal from `stage-protocol`. Surfaced 10 concrete holes (write-only `.pc` `style{}` / hold scalars, unenforced `brushwork-js` on Swift/Android, name-only `earth`/`maple`, 1-bit undo flag, 5th unfenced `onNeedsHydrate`, scene clone ID reuse, invisible-hold plane coverage, multi-board host rebind, `data-pc-virt-id` mount key, Android FBO throw) — queued for immediate surgical fix wave. |
| 2026-12-14 | `9aba869` (`feat/brushwork-multiplane-peel`, *Wave D — stage-protocol & typecheck cleanup*) | **5.5 / 11** *(re-audited above)* | Moved Brushwork `StyleKnobs`, `DEFAULT_STYLE_KNOBS`, and `RenderStyle` out of `@dotwork/stage-protocol` into `@dotwork/particle-host` (enforced by Wall 19b), made `InspectorAdapter<TBook, TStyle>` generic, fixed `sessionHistoryCursor` recency tracking in `stage/engine.ts` and `hydrator.invalidate()` in `wsSessionSync.ts`, verified 0 TypeScript errors across all our packages + 36/36 Swift tests + 25/25 wall tests. |
| 2026-12-14 | `4ae0092` (`feat/brushwork-multiplane-peel`, *Wave C — P0-2 & P1-1*) | **5.5 / 11** *(re-audit pending)* | Brought Rust `dotwork-brushwork` to 12/12 named 3D procedural shape parity with JS `described.js` (`torus`, `torus knot`, `double helix`, `galaxy`, `whirlwind`, `atom`, `flock`, `shell`, `earth`, `maple` + `ball`, `ring`), rebuilt `pkg-brushwork` WASM (327 KB raw), added `uncovered_image_backplates` in Rust + honest `brushwork-js` vs `brushwork-gpu` capability selection in `bundle_for_book`, and added CI cross-engine parity suite (`brushworkParity.test.ts`, 27/27 PASS). |
| 2026-12-14 | `c28c6af` (`feat/brushwork-multiplane-peel`, *P0-1 Part 2*) | **5.5 / 11** *(re-audit pending)* | Lowered root `Book { style { ... } }` look knobs directly in `dotwork-paperclip`, merged `.pc`-authored look overrides ahead of `assets/book.json`, and routed ALL `style.*` knobs (retiring host-held `style.*` state for session docs), hold scalar inspector controls (`dots`, `brush`, `as`, `palette`), and Scene ops (`add`/`rename`/`remove`) directly to `.pc` AST mutations with zero local op-log entries (`brushwork_layers.rs` + `brushworkTransform.test.ts`). |
| 2026-12-14 | `f11750f` (`feat/brushwork-multiplane-peel`, *Wave A*) | **5.5 / 11** *(re-audit pending)* | Migrated multi-board `<CanvasBoardLayer>` to container `<div>` surfaces + `attachSurfaceElement` (zero `<canvas>` / `attachCanvasElement` in `libs/studio/src/` & `CanvasBoardLayer.tsx`, enforced by Wall 20e), collapsed Studio's 4 compile/hydrate paths into one `createCompiledPayloadHydrator()` with shared monotonic generation fencing (`compiledPayload.test.ts`), gated `dotwork-player-ffi` `FFI_NATIVE_CAPABILITIES` by `#[cfg(feature = "brushwork")]`, and added `--no-default-features` FFI tests to `check:all`. |
| 2026-12-14 | `7d092e0` (`feat/brushwork-multiplane-peel`, *P0-1 Part 1*) | **5.5 / 11** *(re-audit pending)* | Broke `assets/book.json` resurrection loop (`brushwork_assets.rs`), added `Book(look:)` & hold `visible:` `.pc` lowering (`dotwork-paperclip` + `builder.rs`), routed Layers-drawer depth, entity/backplate visibility & delete, and `style.look` straight to `.pc` via `brushwork.entity.transform` (0 local op-log entries), and replaced fixed-priority undo routing with chronological recency (`stage/engine.ts`). Score held at 5.5/11 until P0-1 Part 2, P0-2, and boundary cleanup complete + independent dual-model re-audit runs. |
| 2026-12-14 | `e67a9c2` (`feat/brushwork-multiplane-peel`, *P1/P2 wave*) | **5.5 / 11** *(re-audit pending)* | Landed fixes + regression tests for P1-1 (fail-closed Rust export validation + Swift poster fallback), P1-2 (true zero-dt pause on Rust & Android), P1-3 (page-switch scene preservation), P1-4 (`.pc` `look` sync after non-style edits), P2-2 (per-instance mount snapshot keys), P2-3 (Android RGBA8 FBO completeness check), and P2-4 (docs/comments). Score held at 5.5/11 until next independent dual-model re-audit (P0-1 & P0-2 remain open). |
| 2026-12-14 | `798200b` (`feat/brushwork-multiplane-peel`) | **5.5 / 11** *(adversarial)* | Replaced unchallenged 9.6/11 self-score with independent dual-model adversarial audit (Codex `gpt-5.6-sol`: 6.4/11, Claude Opus: 4.5/11); logged concrete P0/P1/P2 findings and exact path to 11/11. |
| 2026-12-14 | `798200b` (`feat/brushwork-multiplane-peel`) | ~~9.6 / 11~~ *(self-assessed)* | Initial baseline draft prior to independent adversarial cross-model audit. |
