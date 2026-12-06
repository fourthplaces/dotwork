# Dotwork — Outstanding Engineering Tickets

Captured at commit `8756286` (after shipping bidirectional AST ↔ Virtual DOM provenance, hardened single-parse live streaming, 22-op cross-file `graph_mutate` + `doc_diff` + 8-invariant fuzz suite, and unified gRPC / WebSocket / MCP / `dispatch_command` transport).

---

## T1 — Studio UI Wiring for Cross-File Refactoring & `RefactorSuggestion` Toasts
**Priority:** P0  
**Scope:** `libs/studio`, `libs/ui`

### Goal
Connect the already-shipped `SessionClient.refactorPc` (`pc.refactor`) and `refactorSuggestions` responses to Studio UI flows so designers get safe, impact-previewed cross-file refactors without touching raw `.pc` code.

### Requirements
- **Pages panel (`renameFile` / `deleteFile`):**
  - Inline rename triggers dry-run `refactorPc({ op: 'renameFile', ... }, { dryRun: true })`, shows affected import count, and commits atomically on confirm.
  - Delete opens a compact policy picker (`RefuseIfUsed`, `DetachAndInline`, `LeaveBrokenRef`, `CascadeDelete`) populated from dry-run `impact.sites`.
- **Components / Tokens / Props / Slots rename & delete:**
  - Trigger `renameComponent`, `deleteComponent`, `renameToken`, `deleteToken`, `renameProp`, `renameSlot`, `renameVariant`, `renameMixin` through `SessionClient.refactorPc` with dry-run impact counts and 1-step `Cmd+Z` (`undo.actor`) rollback.
- **Raw-edit / AI `RefactorSuggestion` quick-fix toast:**
  - Whenever a raw `.pc` save or AI stream commit returns non-empty `refactorSuggestions`, display a non-blocking Studio toast (e.g., *"Renamed `Badge` → `Pill` — update 3 references across 2 files?"*) with a 1-click **Apply Refactor** button.

---

## T2 — Wire `pc-lsp` & VS Code Extension to gRPC `StreamPc` and `RefactorPc`
**Priority:** P0  
**Scope:** `libs/rust/paperclip-lsp` (or `pc-lsp`), VS Code extension, `libs/rust/dotwork-server`

### Goal
Close the loop between external code editors and the live Dotwork Studio canvas using the newly added gRPC RPCs in `libs/rust/dotwork-server/proto/dotwork_session.proto`.

### Requirements
- Connect the editor extension to `DotworkSessionService.StreamPc` (bidirectional HTTP/2 gRPC stream) on `didChange` for `.pc` buffers so keystrokes patch the live Shadow DOM canvas sub-millisecond with zero disk churn, committing on save and auto-aborting on buffer close.
- Back LSP `textDocument/rename` and `workspace/willRenameFiles` with `DotworkSessionService.RefactorPc` (dry-run validation + atomic multi-file commit) so IDE refactors and Studio refactors share one AST engine.

---

## T3 — Wire `watch.rs` Disk Watcher to `SessionStore::ingest_external_pc_change`
**Priority:** P1  
**Scope:** `libs/rust/dotwork-server/src/watch.rs`, `libs/rust/dotwork-server/src/sessions.rs`

### Goal
Route external filesystem changes to `.pc` files (e.g. `git checkout`, external editors saving directly to disk) through `SessionStore::ingest_external_pc_change`.

### Requirements
- Replace any raw disk reload path for `.pc` files in `watch.rs` with `ingest_external_pc_change` so SHA-256 self-echo suppression prevents feedback loops when Studio writes to disk.
- Emit `refactorSuggestions` over the session event stream (`SubscribeEvents` / WebSocket) when an external disk edit renames or removes a referenced symbol.

---

## T4 — 60fps Canvas Feel Pass (Design-Tool Architecture Takeaways)
**Priority:** P1  
**Scope:** `libs/studio`, `libs/html-host`, `libs/stage-protocol`

### Goal
Adopt the highest-leverage interaction primitives identified from analyzing 17 open-source design tools (`webstudio`, `tldraw`, `utopia`, `onlook`, `penpot`, `grida`).

### Requirements
- **Ephemeral CSS-var style scrubbing:** during continuous drags (spacing, radius, color, size), update ephemeral CSS custom properties / inline overrides at 60fps with zero AST round-trips, committing a single `pc.mutate` on `pointerup`.
- **Empty-box inflation on drag:** temporarily give empty container elements a visible minimum drop-zone padding/outline while dragging a component or layer into the canvas.
- **Declarative `StateNode` tool statechart:** consolidate pointer interaction modes (`idle`, `selecting`, `dragging`, `resizing`, `marquee`, `panning`, `textEditing`) into a single typed state machine so gesture transitions never conflict.

---

## T5 — Complete Studio UI Self-Hosting & Collapsible Panel Consistency
**Priority:** P1  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/`, `libs/ui/src/views/`, `libs/studio`

### Goal
Ensure every Studio sidebar and inspector panel uses one consistent, Paperclip-authored collapsible panel shell.

### Requirements
- Move the `Pages` panel component into Paperclip (`.pc`) alongside `Layers` and `Components` so all left-sidebar sections share identical collapsible headers, spacing tokens, and hover/active states.
- Audit right-sidebar inspector sections (`PcPropertiesPanel`, layout, tokens, variants, `Used by`) so every section uses the same collapsible panel header primitive.

---

## T6 — Graph Refactoring Edge-Case & Deep-Hierarchy Hardening
**Priority:** P2  
**Scope:** `libs/rust/paperclip/src/graph_mutate.rs`, `libs/rust/paperclip/tests/graph_fuzz.rs`

### Goal
Expand fuzzing and static guarantees for complex multi-hop component hierarchies.

### Requirements
- Add fuzz generators for 3+ hop nested component wrapper chains with chained `override a.b.c` paths and cross-file `MoveComponent` + `DeleteComponent(DetachAndInline)` sequences.
- Add an invariant test verifying that `MoveComponent` automatically prunes now-unused imports in the source file and preserves visibility (`public`) when callers remain in the source file.
- Add `pc-react` / codegen impact warnings when `external_api_impacts` flags a renamed `public` component or prop consumed by generated TypeScript files.

---

## T7 — `.dotproj` Fixture Runtime-State Hygiene
**Priority:** P2  
**Scope:** `.gitignore`, `designers/dotwork-desktop`, `libs/rust/dotwork-server/src/dotproj.rs`

### Goal
Prevent opening repo fixture projects (like `libs/ui/src/studio-ui.dotproj`) in Dotwork Desktop from leaving noisy untracked runtime files in `git status`.

### Requirements
- Either add `.dotproj` runtime subdirectories (`conversations/`, `room/`, `preview.png`) to `.gitignore` or store ephemeral session state for repo fixtures outside the `.dotproj` source folder, and avoid mutating `project.json` `active` flags on read-only preview switches unless explicitly saved.
