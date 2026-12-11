# Universal Creative Editing & Multi-Engine Architecture

> **Status:** Architecture Specification (Step 4 — minimal Occam's-razor design derived directly from [universal-creative-editing-homework.md](universal-creative-editing-homework.md) and live pressure-test findings).
> **Design Principle:** Zero rival abstractions, zero core engine hacks, zero exposed "engine plumbing" in user-facing UX. Extend the 4 existing Dotwork seams cleanly so every built-in and future third-party engine participates automatically across Web, iOS, and Android.

---

## 1. The 4 Minimal Primitives

Everything in the Homework Doc (18 affordances, 11 flows, 16 adversarial scenarios, 12 hard invariants) and all 9 live pressure-test cracks reduce to **4 sharp primitives**:

### Primitive 1 — Declarative Engine Craft Card (`EnginePipelineSpec` / `schema.json`)
Extend the existing `EnginePipelineSpec` (`libs/rust/dotwork-server/src/synthesis/mod.rs`) and `EngineTargetSchema` (`libs/code-runtime/src/schemaKit.ts`) with **4 optional fields**:

```json
{
  "pipeline": {
    "platforms": ["web", "ios", "android"],
    "intentTags": ["painterly", "watercolor", "storybook", "illustration", "brushwork"],
    "doodleSemantics": "Freehand strokes define painted subject silhouettes and regions; directional arrows drive wind/drift motion matching the drawn pacing and easing.",
    "clarifiers": [
      {
        "id": "painterly-style",
        "when": "ambiguous",
        "question": "What painterly feel fits best?",
        "options": [
          { "id": "watercolor", "label": "Soft Watercolor", "detail": "Translucent washes & paper grain" },
          { "id": "gouache", "label": "Gouache Storybook", "detail": "Rich opaque pigment & warm contrast" },
          { "id": "ink-wash", "label": "Ink & Paper Wash", "detail": "Minimal calligraphic strokes" },
          { "id": "nocturne", "label": "Nocturne Oil", "detail": "Deep twilight palette & lantern glow" }
        ]
      }
    ]
  }
}
```

- **`platforms`**: Explicit runtime truth (`web`, `ios`, `android`). Eliminates silent degradation when a user on SwiftUI/Compose asks for a browser-only WebGL2 effect.
- **`intentTags`**: Compact routing signals so the agent selects the best medium deterministically across built-in, installed, and off-the-shelf catalog engines.
- **`doodleSemantics`**: Tells the agent how *this* engine interprets strokes, motion arrows (`DoodleMotionProfile`), and callout boxes — zero hardcoded engine rules in core prompts.
- **`clarifiers`**: Optional creative nuance prompts (`when: "ambiguous" | "never"`), rendered directly via existing `ask_prompt` quick-reply chips inside the pinned comment thread — capped at **1 question max** and skipped entirely when the user's words/doodle/reference are already clear.

---

### Primitive 2 — Compact Engine Catalog + 2 Canonical Agent Tools (on `mcp::dispatch_session_tool`)
Shared identically by Studio inline comments, Studio Chat, and external MCP coding agents (Claude Code, Cursor, Codex):

1. **Compact `engineCatalog` in `brief_session`:**
   - A compact 1-line-per-engine summary (`targetId`, `label`, `platforms`, `intentTags`, `installed: bool`) covering:
     - Built-ins: `html`, `swiftui`, `compose`, `dotwork/brushwork`, `dotwork/skin`
     - Off-the-shelf vetted templates: `custom/scene-3d` (interactive PBR/GLTF 3D viewer & turntable), `custom/meridian-globe`, `custom/liquid-glass`, `custom/lottie`, `custom/watercolor`
     - Project-local custom engines under `engines/*/schema.json`
   - Full `elements`, `clarifiers`, and `doodleSemantics` are included only for the active engine + matched candidate engines (keeping prompts lean even with 20+ engines).

2. **`dotwork_craft_medium` tool:**
   - Engine-agnostic entry point to run any engine's multi-stage craft flywheel (e.g., `BrushworkSynthesizer`'s `illustrate → slice-layers → interpret-scene → private-polish`, or `SkinSynthesizer`, or a custom engine's staged flow).
   - Accepts `{ targetId, styleId?, direction, mountInto?: { file, component, targetNodeId? }, threadId? }`.
   - Streams `SynthesisProgress` directly onto `threadId` as calm human-readable craft steps, stages privately off-screen, and commits atomically into the target component/slot with 1-click Undo.

3. **`dotwork_provision_engine` tool (policy-gated via `ToolPolicy`):**
   - Mode A (**Catalog install**): Copies a vetted off-the-shelf catalog engine (e.g., `custom/scene-3d`, `custom/liquid-glass`) into `engines/<name>/` and mounts its starter `.pc` in one atomic transaction.
   - Mode B (**Custom invention**): Authors a new `engines/<name>/{schema.json,engine.ts,scene.pc}` when the user asks for something unprecedented, validates `schema.json` + in-process `oxc` bundling before commit, and hot-reloads the engine into the live Studio session.
   - Enforces `ToolPolicy`: `Owner`/`Editor` allowed; review-only `Commenter` blocked from writing executable engine code.

---

### Primitive 3 — Thread-Scoped Atomic Craft Transaction (Tightening Existing `RoomThread` + `WorkspaceStore`)
1. **Strict Thread Locality:** `run_chat_agent_loop` accepts `thread_id: &str` (default `MAIN_THREAD_ID`, or `pin-<id>` for pinned element comments). All `RoomStepMeta` progress steps, `SynthesisProgress` events, `ask_prompt` clarifiers, and final `RoomEntryKind::Revision` cards post strictly to `thread_id` — never leaking to main chat or hijacking viewport focus.
2. **Anchor Survival Across Medium Swaps:** When an element `<img id="hero" />` is replaced by `<Scene3D hero />` during a thread turn, `ThreadAnchor` re-resolves by `source_id_hint` / element slot position so the comment pin stays locked to the new 3D element for immediate follow-up replies.
3. **1-Action Multi-File Atomic Undo:** Provisioning `engines/<name>/`, derived assets, sibling `.pc`, and parent `.pc` edits commit under a single `WorkspaceStore` transaction group (`tx_group_id`). Pressing `Cmd+Z` once cleanly reverses all of them; any mid-stage failure aborts privately with zero dirty canvas state.
4. **Concurrent Edit & Lock Safety:** Existing `FieldLease` on `FieldPath::room_thread(id)` serializes competing turns on the same node; surgical component-scoped commits preserve concurrent user edits on sibling components and honor `focus.lockedParams`.

---

### Primitive 4 — Unified Cross-Platform Stage & Editing Fixes (Closing All Live Pressure-Test Cracks)
Fixes the 8 concrete cracks proven during our live Web + iOS + Android + CLI pressure tests:

1. **Deterministic Page ↔ Stage Engine Sync (`Crack #1`):**
   - Opening `?open=.../app.pc` and clicking any page in `Pages` binds the active stage engine strictly to that `.pc` file's `effective_target()` (`html`, `swiftui`, `compose`, `dotwork/brushwork`, or `custom/<name>`). A project having `engines/*` never hijacks an `html` page onto a standalone custom engine stage.
2. **iOS SwiftUI Preview Compile Parity (`Crack #2`):**
   - `native_preview.rs` includes the `DotworkStreamHost` stub/preamble whenever compiling SwiftUI previews with companion `.swift` controllers, eliminating the HTTP 422 `cannot find 'DotworkStreamHost' in scope` failure across iPhone/iPad/macOS frames.
3. **Nested Child `HostProp` Isolation in React Codegen (`Crack #3`):**
   - In `libs/rust/paperclip-html/src/css.rs`, only emit `BindingSource::HostProp` when `self.instance_stack.is_empty()`. Expanded child component instances (e.g., `MetricTile` inside `MeridianApp`) emit resolved `BindingSource::Literal` values so generated `.pc.tsx` passes consumer `tsc` cleanly.
4. **Honest `--visual` CLI Root Resolution & Error Propagation (`Crack #4`):**
   - In `libs/rust/dotwork-cli/src/agent_cmd.rs`, `run_verify_cli` resolves `--visual` against `anchor.parent()` when no `dotwork.toml` exists, and surfaces visual-matrix failures explicitly (`ok: false`, exit code `1`) instead of silently omitting `visualMatrix` in `--json` mode.
5. **Viewport-Safe Comment Popover Positioning (`Crack #5`):**
   - Clamp/flip open `Comment #N` popovers cleanly above the bottom `Direct with AI` stage bar with bounded scroll height so reactions, quick-reply chips, and `Reply…` are never occluded.
6. **Range-Slider `Cmd+Z` Undo Passthrough (`Crack #6`):**
   - Studio's global Undo/Redo shortcut handler ignores `<input type="range">` (and checkboxes/buttons) as text inputs, so dragging an Inspector slider and immediately pressing `Cmd+Z` undoes cleanly without clicking away first.
7. **Human-Readable CSS Formatting in Inspector `Style` Panel (`Crack #7`):**
   - Format compound/list Paperclip style expressions (`border`, `fontFamily`, `padding`, `boxShadow`) into canonical CSS strings before displaying in Inspector fields — zero raw JSON AST tuples.
8. **Universal Doodle Parity (iOS SwiftUI Fix + Motion Arrow Tool + Doodle-Only Send) (`Crack #8`):**
   - Ensure the stage Doodle overlay sits above SwiftUI multi-frame surfaces during active Doodle mode so drawing works identically on Web, iOS SwiftUI, and Android Compose.
   - Add an **Arrow** (`DoodleStrokeKind::Arrow`) mode toggle right beside freehand Sketch in the Doodle bar (unlocking the server's existing `DoodleMotionProfile` pacing/easing inference), allow submitting a doodle with empty text, and auto-dim strokes bound to a completed craft turn.

---

## 2. Full Traceability Matrix (Homework → Exact Mechanism)

| Homework Flow / Scenario / Invariant | Exact Mechanism | Status After Delivery |
|---|---|---|
| Flow 1 (Direct fast-path edit, 0 questions) | Existing Fast Lane `@edit` + `clarifiers` skipped when unambiguous | Delivered |
| Flow 2 (Open-ended "change to 3D model") | `engineCatalog` (`custom/scene-3d`) + 1 `clarifier` via `ask_prompt` + `dotwork_provision_engine` | Delivered |
| Flow 3 (Multi-stage Brushwork painting) | `BrushworkSynthesizer` invoked via `dotwork_craft_medium` + thread `SynthesisProgress` | Delivered |
| Flow 4 (Wrap real interactive UI in shader) | Existing `EmbedMode::Wrapper` + 3-layer DOM sandwich + `SharedWebGl2Pool` | Already Live |
| Flow 5A–D (Doodles + motion arrows) | `doodleSemantics` + Studio Arrow toggle + empty-text doodle submit + auto-dim | Delivered |
| Flow 6 (Web + iOS SwiftUI + Android Compose) | `HtmlStageHost` + fixed `native_preview.rs` (SwiftUI) + live `compose` runner + SwiftUI doodle fix | Delivered |
| Flow 7 (Platform capability mismatch) | `platforms` field on `EnginePipelineSpec` + prompt rule for honest native alternatives | Delivered |
| Flow 8 (Mid-flight steer & cancel) | Existing `steer_designer_turn` / `cancel_designer_turn` wired to thread-scoped `dotwork_craft_medium` | Delivered |
| Flow 9 (Invent unprecedented visual medium) | `dotwork_provision_engine` custom mode + `oxc` bundle & shader validation | Delivered |
| Flow 10 (Multiplayer & external MCP agents) | Shared `mcp::dispatch_session_tool` + `FieldLease` + `ToolPolicy` | Delivered |
| Flow 11 (Future 3rd-party engine) | `engines/<name>/schema.json` `pipeline` block (`platforms`, `intentTags`, `clarifiers`, `doodleSemantics`) | Delivered |
| Scenario 1 (Nested wrapper vs. inner child) | `brief` includes both selected child & enclosing mounted wrapper context | Delivered |
| Scenario 2 (Anchor survival after medium swap) | `ThreadAnchor` re-bind on node replacement in same AST slot | Delivered |
| Scenario 3 (Partial pipeline failure) | Off-screen private staging + atomic commit + clear retry/fallback in thread | Delivered |
| Scenario 4 (Doodle coordinate drift) | Canvas-space coordinate transform verified on Web, Android Compose, and SwiftUI | Delivered |
| Scenarios 5 & 6 (Concurrent edits & locks) | `FieldLease` + component-scoped surgical edits + `lockedParams` | Delivered |
| Scenarios 7 & 8 (Pivot / doodle answer) | Stateless `ask_prompt` — any text/doodle/image reply supersedes pending chips naturally | Delivered |
| Scenario 11 (1-step multi-file Undo) | Single `WorkspaceStore` `tx_group_id` spanning `engines/`, assets, and `.pc` | Delivered |
| Scenario 15 (Security & trust boundaries) | `ToolPolicy` gating `dotwork_provision_engine` + guarded crash/origin isolation | Delivered |
| Scenario 16 (Scale — 15+ engines, 40+ pages) | Compact 1-line `engineCatalog` directory + lazy full schema hydration | Delivered |
| **Deliberate v1 Boundary:** Native child wrapping (`EmbedMode::Wrapper` inside SwiftUI/Compose) | Native screens mount portable Metal/Vulkan/Brushwork via `ZStack`/`Box` in v1; automatic `Wrapper` codegen in `paperclip-native` deferred to v2 | Documented v2 |

---

## 3. Recommended Delivery Order (2 Focused Waves)

- **Wave A — Make the Current Platform Bulletproof Gold (Primitive 4 — Cracks #1–#8):**
  Fix Page↔Engine stickiness, SwiftUI `DotworkStreamHost` preview compile, React `HostProp` child leak, `--visual` CLI root/error handling, comment popover z-index/clamping, slider `Cmd+Z`, Inspector CSS formatting, SwiftUI doodle capture, and the Doodle Motion Arrow toggle.
- **Wave B — Universal Invisible Multi-Engine Coordination (Primitives 1–3 — Crack #9):**
  Add `platforms`/`intentTags`/`clarifiers`/`doodleSemantics` to `EnginePipelineSpec` & `schemaKit`, ship the built-in Engine Catalog (including off-the-shelf `custom/scene-3d` interactive PBR/GLTF viewer), wire `dotwork_craft_medium` + `dotwork_provision_engine` into `mcp::dispatch_session_tool` + `run_chat_agent_loop`, bind turns strictly to `thread_id` with anchor survival, and verify end-to-end across Web, iOS, and Android.
