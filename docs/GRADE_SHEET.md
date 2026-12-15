# Dotwork — Codebase Grade Sheet

> **Living document.** Update this scoreboard after major architectural waves, engine milestones, or independent adversarial audits. Re-run the verification commands below before changing any score. Never treat passing walls or self-assessment as proof of architectural quality — prefer independent cross-model adversarial audits with exact file/line citations.

- **Last audited:** 2026-12-14 (Independent dual-model adversarial re-audit: **Codex `gpt-5.6-sol`** + **Claude Opus**)
- **Audited commit:** `feat/brushwork-multiplane-peel` @ `4466179` (baseline `30f00d1`; previous audits: `798200b` → `9aba869`)
- **Adversarial consensus score:** **6.1 / 11** *(Codex: **6.3 / 11**, Claude Opus: **5.9 / 11**; up from **6.0 / 11** at `9aba869` and **5.5 / 11** at `798200b`)*
- **North star:** [docs/dotwork-product-blueprint.md](dotwork-product-blueprint.md) — an AI-directed, code-backed visual studio (`.pc` → Web / SwiftUI / Compose / GPU) where humans point, direct, judge, and dial the last 15% of taste, with **one source of truth** and **WYSIWYG Studio-to-export parity**.

---

## Independent Adversarial Scoreboard (`/ 11`)

Audited against committed `4466179` (read-only code inspection by both Codex `gpt-5.6-sol` and Claude Opus, ignoring 11 concurrent DW PrismUI WIP files):

| Category | `798200b` | `9aba869` | Codex | Claude Opus | Consensus | Brutally Honest Rationale (Code-Verified at `4466179`) |
|---|---:|---:|---:|---:|---:|---|
| **Overall architecture** | 5.5 | 6.0 | 6.3 | 5.9 | **6.1 / 11** (+0.1) | Real local fixes landed, but patching across two Brushwork engines & two undo stacks proved self-limiting; true jump requires collapsing to one runtime & one history. |
| **Architectural simplicity** | 4.6 | 4.8 | 5.0 | 4.5 | **4.8 / 11** (0.0) | Hydration is fenced, but heuristic `undoOrder` routing, `styleBySceneKey` memory, `VariationBranch.history`, and the ~424-LOC `room_commands.rs` transform handler remain. |
| **Paperclip integration** | 6.9 | 7.9 | 8.1 | 7.6 | **7.9 / 11** (0.0) | `visible:false` precedence and element/text clone dedupe work, but `merge_hold` breaks `visible` across `Scene extends`, `rename` allows duplicate scene names, and clone re-ID omits styles/overrides/slots/inserts. |
| **Source-of-truth integrity** | 3.8 | 5.5 | 6.0 | 5.3 | **5.7 / 11** (+0.2) | `.pc` look & hold scalars now reach Rust and Studio, but Rust's hand-written look presets/knobs disagree with JS `styles.js` (`grain`, `brush`, `dots`, `watercolour`) and `styleBySceneKey` goes stale on scene switch. |
| **Entity ownership** | 7.1 | 7.1 | 7.2 | 7.1 | **7.2 / 11** (+0.1) | Element/text clone IDs are deduped; style/override/slot/insert clone IDs, `rename` scene-name collisions, and `Scene extends` inherited hold source IDs remain open. |
| **Studio editing** | 4.7 | 5.6 | 6.0 | 5.4 | **5.7 / 11** (+0.1) | `onNeedsHydrate` fencing and initial board rebind are solid; heuristic `undoOrder`/`redoOrder` is broken (double-push on redo, history truncation, AI-skip mismatch, tick over-counting) and hot-reload loses multi-boards. |
| **Rust consolidation** | 6.9 | 7.2 | 7.2 | 7.1 | **7.2 / 11** (0.0) | Unchanged in `4466179`: `dotwork-runtime` still owns `schema/book.rs` and `MotionTree::from_book`. |
| **Particle engine extensibility** | 4.8 | 5.1 | 5.1 | 4.8 | **5.0 / 11** (-0.1) | Unchanged in `4466179`: `@dotwork/stage-protocol` still exposes `RenderedEntity`, `setBook`, `transitionState`, `dotCount`, and `libs/studio/` retains Brushwork branches. |
| **AI authoring readiness** | 6.3 | 6.9 | 7.1 | 7.0 | **7.1 / 11** (+0.2) | More `.pc` edits reach native renders, limited by JS/Rust look & `brush` semantic mismatch and server undo still popping AI commits. |
| **Export reliability** | 4.4 | 5.5 | 6.1 | 5.6 | **5.9 / 11** (+0.4) | Hidden-hold plane coverage & Swift `brushwork-js` poster/error refusal are solid; Android refuses silently (blank view, no poster/error API), FBO resize leaves stale map entries on failure, and `earth`/`maple` block export instead of declaring `brushwork-js`. |
| **Cross-platform parity** | 3.9 | 4.4 | 4.9 | 4.6 | **4.8 / 11** (+0.4) | Dishonest `earth`/`maple` proxies are gone; new JS/Rust look/`grain`/`brush`/`dots` divergences exposed why Studio must run Rust `pkg-brushwork` directly, and `brushworkParity.test.ts` needs real JS-vs-Rust extent & param assertions. |
| **Performance** | 6.6 | 6.8 | 6.9 | 6.8 | **6.9 / 11** (+0.1) | Native invisible holds no longer demand particles; Studio remains on main-thread JS and failed Android FBO retries every frame. |
| **Maintainability** | 4.9 | 5.4 | 5.6 | 5.2 | **5.4 / 11** (0.0) | `data-pc-virt-id` keying and backplate rejection hold; test coverage gaps on several fixes, overclaiming test names, and no `pkg-brushwork` WASM freshness gate in `check:all`. |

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
| 2026-12-14 | `feat/brushwork-multiplane-peel` *(Wave 1 — Paperclip/Server/Native hygiene)* | **6.1 / 11** *(re-audit pending)* | Added general-purpose `collect_document_ids`/`reid_element_subtree` across ALL ID-bearing AST nodes in `paperclip`, fixed `merge_hold` `visible` inheritance + `Scene extends` inherited hold materialization (`Remove` on delete, minimal `.pc` override on transform) + scene `rename` dedupe, moved `brushwork.entity.transform` (~430 LOC) out of `room_commands.rs` into `brushwork_transforms.rs` with strict mutually-exclusive target allowlists, added Android poster fallback + `onError` + engine-level `brushwork-js` gate + FBO stale-map fix, added Swift `DotworkBrushworkMetalEngine(bundle:)` refusal + test, replayed multi-board surfaces on hot reload (`wsSessionSync.ts`), fixed stale `brushwork_shared.rs` resurrection expectation, and added `scripts/check-brushwork-wasm.mjs` freshness gate to `check:fast`/`check:dotwork`. |
| 2026-12-14 | `4466179` (`feat/brushwork-multiplane-peel`, *Dual-model re-audit*) | **6.1 / 11** *(adversarial)* | Independent re-audit by Codex `gpt-5.6-sol` (**6.3 / 11**) + Claude Opus (**5.9 / 11**). Confirmed `scene_covers_plate` hidden-hold fix, Swift `brushwork-js` poster/error gate, `onNeedsHydrate` fencing, `data-pc-virt-id` keying, and backplate scalar rejection. Surfaced why patching across dual engines/histories hit diminishing returns: Rust hand-written look presets/knobs diverged from JS `styles.js` (`watercolour`, `grain`, `brush` radius vs stroke reach, `dots` cap vs count), `undoOrder`/`redoOrder` heuristic broke on redo/truncation/AI commits, Android `brushwork-js` refused silently without poster/error API + FBO resize left stale map entry on failure, `merge_hold` broke `visible` under `Scene extends`, `wsSessionSync.ts` hot-reload dropped non-main boards, and `rename` lacked scene-name dedupe. Confirms deletion-first path (#3 → #2 → #1: one Brushwork runtime, one undo stack, pure core seams). |
| 2026-12-14 | `4466179` (`feat/brushwork-multiplane-peel`, *Post-re-audit 10-fix wave*) | **6.0 / 11** *(re-audited above)* | Closed all 10 verified holes surfaced by the `9aba869` dual-model audit; rebuilt `pkg-brushwork` WASM (`331 KB`); verified 100% Rust, 36/36 Swift, 0 TS errors, 25/25 wall tests, 225/225 Studio tests, 27/27 `particle-host` tests, 125/125 `player` tests. |
| 2026-12-14 | `9aba869` (`feat/brushwork-multiplane-peel`, *Dual-model re-audit*) | **6.0 / 11** *(adversarial)* | Independent re-audit by Codex `gpt-5.6-sol` (**6.3 / 11**) + Claude Opus (**5.7 / 11**). Confirmed `.pc` persistence, `book.json` resurrection fix, fail-closed export, zero-dt pause, FFI gating, multi-board BYOV, and `StyleKnobs` removal from `stage-protocol`. Surfaced 10 concrete holes (write-only `.pc` `style{}` / hold scalars, unenforced `brushwork-js` on Swift/Android, name-only `earth`/`maple`, 1-bit undo flag, 5th unfenced `onNeedsHydrate`, scene clone ID reuse, invisible-hold plane coverage, multi-board host rebind, `data-pc-virt-id` mount key, Android FBO throw) — queued for immediate surgical fix wave. |
| 2026-12-14 | `9aba869` (`feat/brushwork-multiplane-peel`, *Wave D — stage-protocol & typecheck cleanup*) | **5.5 / 11** *(re-audited above)* | Moved Brushwork `StyleKnobs`, `DEFAULT_STYLE_KNOBS`, and `RenderStyle` out of `@dotwork/stage-protocol` into `@dotwork/particle-host` (enforced by Wall 19b), made `InspectorAdapter<TBook, TStyle>` generic, fixed `sessionHistoryCursor` recency tracking in `stage/engine.ts` and `hydrator.invalidate()` in `wsSessionSync.ts`, verified 0 TypeScript errors across all our packages + 36/36 Swift tests + 25/25 wall tests. |
| 2026-12-14 | `4ae0092` (`feat/brushwork-multiplane-peel`, *Wave C — P0-2 & P1-1*) | **5.5 / 11** *(re-audit pending)* | Brought Rust `dotwork-brushwork` to 12/12 named 3D procedural shape parity with JS `described.js` (`torus`, `torus knot`, `double helix`, `galaxy`, `whirlwind`, `atom`, `flock`, `shell`, `earth`, `maple` + `ball`, `ring`), rebuilt `pkg-brushwork` WASM (327 KB raw), added `uncovered_image_backplates` in Rust + honest `brushwork-js` vs `brushwork-gpu` capability selection in `bundle_for_book`, and added CI cross-engine parity suite (`brushworkParity.test.ts`, 27/27 PASS). |
| 2026-12-14 | `c28c6af` (`feat/brushwork-multiplane-peel`, *P0-1 Part 2*) | **5.5 / 11** *(re-audit pending)* | Lowered root `Book { style { ... } }` look knobs directly in `dotwork-paperclip`, merged `.pc`-authored look overrides ahead of `assets/book.json`, and routed ALL `style.*` knobs (retiring host-held `style.*` state for session docs), hold scalar inspector controls (`dots`, `brush`, `as`, `palette`), and Scene ops (`add`/`rename`/`remove`) directly to `.pc` AST mutations with zero local op-log entries (`brushwork_layers.rs` + `brushworkTransform.test.ts`). |
| 2026-12-14 | `f11750f` (`feat/brushwork-multiplane-peel`, *Wave A*) | **5.5 / 11** *(re-audit pending)* | Migrated multi-board `<CanvasBoardLayer>` to container `<div>` surfaces + `attachSurfaceElement` (zero `<canvas>` / `attachCanvasElement` in `libs/studio/src/` & `CanvasBoardLayer.tsx`, enforced by Wall 20e), collapsed Studio's 4 compile/hydrate paths into one `createCompiledPayloadHydrator()` with shared monotonic generation fencing (`compiledPayload.test.ts`), gated `dotwork-player-ffi` `FFI_NATIVE_CAPABILITIES` by `#[cfg(feature = "brushwork")]`, and added `--no-default-features` FFI tests to `check:all`. |
| 2026-12-14 | `7d092e0` (`feat/brushwork-multiplane-peel`, *P0-1 Part 1*) | **5.5 / 11** *(re-audit pending)* | Broke `assets/book.json` resurrection loop (`brushwork_assets.rs`), added `Book(look:)` & hold `visible:` `.pc` lowering (`dotwork-paperclip` + `builder.rs`), routed Layers-drawer depth, entity/backplate visibility & delete, and `style.look` straight to `.pc` via `brushwork.entity.transform` (0 local op-log entries), and replaced fixed-priority undo routing with chronological recency (`stage/engine.ts`). Score held at 5.5/11 until P0-1 Part 2, P0-2, and boundary cleanup complete + independent dual-model re-audit runs. |
| 2026-12-14 | `e67a9c2` (`feat/brushwork-multiplane-peel`, *P1/P2 wave*) | **5.5 / 11** *(re-audit pending)* | Landed fixes + regression tests for P1-1 (fail-closed Rust export validation + Swift poster fallback), P1-2 (true zero-dt pause on Rust & Android), P1-3 (page-switch scene preservation), P1-4 (`.pc` `look` sync after non-style edits), P2-2 (per-instance mount snapshot keys), P2-3 (Android RGBA8 FBO completeness check), and P2-4 (docs/comments). Score held at 5.5/11 until next independent dual-model re-audit (P0-1 & P0-2 remain open). |
| 2026-12-14 | `798200b` (`feat/brushwork-multiplane-peel`) | **5.5 / 11** *(adversarial)* | Replaced unchallenged 9.6/11 self-score with independent dual-model adversarial audit (Codex `gpt-5.6-sol`: 6.4/11, Claude Opus: 4.5/11); logged concrete P0/P1/P2 findings and exact path to 11/11. |
| 2026-12-14 | `798200b` (`feat/brushwork-multiplane-peel`) | ~~9.6 / 11~~ *(self-assessed)* | Initial baseline draft prior to independent adversarial cross-model audit. |
