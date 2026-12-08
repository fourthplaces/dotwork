# Dotwork Multiplayer Studio & Headless Designer Blueprint

> **Status:** Locked Architecture Specification (v1.0 — Implemented & Verified via `L1–L14`)
> **Scope:** Central Workspace Hub (`dotworkd`), `Principal → Session → Channel` Identity, Two-Lane `WorkspaceChannel`, Consistency & Causality Model, Localhost Threat Model, `source_id` / Disk-Participant Stability, Unified Participant Messaging (Stage Comments + Chat), Server-TTL Ephemeral Presence, Coarse MCP Participant Adapter, and Litmus Tests `L1–L14`.
> **Companion Roadmap & Design Homework:** [agentic-canvas-capabilities-homework.md](agentic-canvas-capabilities-homework.md) — Expressive spatial communication (Doodle + Motion-Arrow overlay), boolean capability negotiation across Dotwork/Mothership/Omono, typed interactive `MessageBlock`s, and multi-stage engine pipelines.

---

## 1. Core Design Philosophy

### 1.1 Participant-Neutral Studio Core

The Dotwork Workspace Hub (`dotwork-server`) and Visual Designers (`@dotwork/studio`, `@dotwork/ui`, native SwiftUI/desktop clients) **have zero concept of an "agent"**.

Every client — a Web/Tauri Designer, a mobile browser tab, a read-only Metal/Web Preview Renderer, an MCP adapter, a Mothership dot, a CLI script, or the local filesystem watcher (`p:filesystem`) — is a **`Participant`** connecting through the exact same front door.

- **Visual Designers** render documents, live presence, cursors, Follow Mode, and one shared `<ThreadView />` across stage pins and Chat.
- **Live Renderers** connect as `viewer` participants subscribed only to `["docs"]`.
- **Headless Designers** (MCP adapters, Mothership sidecars, automation scripts, optional local LLM sidecars) connect strictly *outside* the Hub core, turning the exact same typed knobs.
- **Honest framing of work-queue affordances:** Primitives like `thread.claim`, `requestCancel`, `step` timeline entries, `streaming`, and `txGroupId` form an **automation-friendly collaboration surface that humans may also use** (e.g., claiming a review comment, running a batch refactor script, or streaming live notes). Naming that honestly keeps its design pressure visible without polluting the core with `if isAgent` branches.

---

## 2. System Topology & Internal Organs

```text
                    OUTSIDE THE HUB (All Symmetric Participants)
  ┌─────────────────┐  ┌─────────────────┐  ┌────────────────┐  ┌──────────────────────┐
  │ Visual Designer │  │ Visual Designer │  │ Live Renderer  │  │ Headless Designers   │
  │ (Desktop / Web) │  │ (Collab/Mobile) │  │ (Metal / Web)  │  │ • MCP Adapter (~8    │
  │ topics: all     │  │ topics: all     │  │ topics: [docs] │  │   coarse tools)      │
  └────────┬────────┘  └────────┬────────┘  └───────┬────────┘  │ • Mothership Dot     │
           │                    │                   │           │ • Local LLM Sidecar  │
           └────────────────────┴─────────┬─────────┴───────────┴──────────┬───────────┘
                                          │                                │
                    ══════════════════════▼════════════════════════════════▼═══
                       THE ONE FRONT DOOR: WorkspaceChannel (WS / In-Process)
                       • Origin/Host/Bearer Gate + Handshake (Hello → Welcome)
                       • Two Lanes: [Durable Sequenced] + [Volatile Latest-Wins]
                    ══════════════════════╤════════════════════════════════════
                                          ▼
  ┌───────────────────────────────────────────────────────────────────────────────────┐
  │                        CENTRAL WORKSPACE HUB (dotworkd)                           │
  │                                                                                   │
  │  1. IDENTITY & SESSION GATEKEEPER                                                 │
  │     Principal (who, optional `onBehalfOf`) → Session (resumable, owns leases +    │
  │     undo) → Channel (transient socket/transport)                                  │
  │                                                                                   │
  │  2. WORKSPACE SEQUENCER & MULTI-DOC GRAPH                                         │
  │     Single writer per workspace; monotonic `(epoch, rev)`; multi-file atomic      │
  │     `StateOp` batches (`txGroupId`); Paperclip import graph (`affectedFiles`)     │
  │                                                                                   │
  │  3. RECONCILER, LEASES & PER-SESSION GROUP UNDO                                   │
  │     Stable `#source_id` FieldPaths; binary `Committed | Rejected{context}` ONLY   │
  │     (no Deferred); per-Session undo/redo checking `base_rev = target.rev`         │
  │                                                                                   │
  │  4. UNIFIED ROOM (Chat "main" + Anchored Stage Pins)                              │
  │     `RoomThread` + `RoomEntry` (`message | step` client; `revision | system`      │
  │     strictly server-minted); atomic fenced `thread.claim` (`FieldLease`)          │
  │                                                                                   │
  │  5. VOLATILE PRESENCE SWITCHBOARD                                                 │
  │     Per-Session `activeDocument`, `viewport`, `cursor`, `selection[]`, `activity` │
  │     • Derived IMPLICITLY from document commands (explicit overrides optional)     │
  │     • Coalesced ~20–30Hz frames tagged `(epoch, baseRev)` + `ghostTxId`           │
  │                                                                                   │
  │  6. INTERNAL PARTICIPANTS & CONTENT-ADDRESSED STORES                              │
  │     • Disk Participant (`p:filesystem`): watches VS Code / `git`, AST diff-lowers │
  │       edits, reassigns duplicate IDs (`idRemap`), bumps `epoch` on gross rewrites │
  │     • Asset & Avatar Store: raster-only server re-encode (max 128×128) → hash     │
  └───────────────────────────────────────────────────────────────────────────────────┘
```

---

## 3. Normative Spec 1 — Consistency & Causality Model

1. **Single Sequencer per Workspace:** All durable mutations to a workspace serialize through one authoritative sequencer advancing a strictly monotonic pair **`(epoch: u64, rev: u64)`**.
   - `rev` increments by 1 on every committed document transaction (`WorkspaceTransaction`).
   - `epoch` increments on server restart, gross external rewrite (`git checkout` / branch switch / stash), or unrecoverable workspace reload. Any cursor, lease, or undo stack from an older `epoch` is immediately invalidated; durable `live-view` subscribers receive a clean snapshot replace.
2. **Atomic Multi-File Transactions & `txGroupId`:**
   - Every document command submits an ordered batch of addressable, algebraically invertible `StateOp`s across 1..N workspace files, carrying `baseRev`, optional `txGroupId` (to group a multi-step turn into one user-undoable unit), and optional explicit `threadId` (for deterministic server-side step/revision mirroring).
   - **Runtime/Playback isolation:** Playback and runtime preview actions (`selectTrigger`, `fireCue`, timeline seek, play/pause) live on a separate **Runtime** command/state surface — they MUST NOT bump `rev` or enter document undo history.
3. **Binary Outcome (No Server-Side `Deferred`):**
   - `SessionReconciler` evaluates every batch against hard `FieldLock`s, active `FieldLease`s held by other sessions, and intervening commits (`entry.rev > baseRev` by other sessions).
   - Outcomes are strictly binary:
     - **`Committed { epoch, rev, txId, txGroupId?, idRemap, changedFiles, affectedFiles }`** — disjoint paths auto-merge cleanly; `affectedFiles` is computed from Paperclip's import graph so dependent files recompile and re-resolve pin anchors.
     - **`Rejected { conflicts: [{ path, reason: locked | leased | concurrentWrite, holderSessionId?, holderName?, conflictingRev?, currentValue? }] }`** — nothing mutated; the caller re-reads and resubmits if desired.
   - **No `Deferred` state:** Server-held deferred batches executing later against unseen state are banned.
   - **Semantic coupling acknowledgment:** Disjoint `FieldPath`s (e.g., Session A edits token `--gap` while Session B edits a component referencing `--gap`) commit via LWW; field-path disjointness guarantees structural, not semantic, independence.
4. **Per-Session Undo, Redo & Delete-Resurrection:**
   - Undo/Redo stacks are owned by the **`Session`** (not shared across unrelated browser tabs, and never lost on a transient socket drop).
   - `history.undoSelf` reverts the session's latest `txGroupId` (or single `txId`) **all-or-nothing** across all files touched by submitting its algebraic `inverse_ops` with **`baseRev = Some(target.rev)`** and `RejectOnConflict`.
     - Intervening edits by peers on *disjoint* paths auto-merge cleanly (`L5`).
     - Intervening edits by peers on *overlapping* paths return `Rejected { concurrentWrite }` instead of silently clobbering (`L8`); the UI may offer an explicit confirmed force-revert (`history.revertTx`).
   - `history.redoSelf` applies the exact same conflict check against `baseRev = Some(undo_entry.rev)`.
   - **Delete-vs-Edit & Resurrection Rule:** Editing a node deleted by a peer is `Rejected` (no zombie resurrection); anchored comment pins transition to `orphaned: true` at `worldFallback`. If the deleter subsequently undoes the delete, the node is restored with its original `source_id` and any matching orphaned pins automatically **re-attach** (`orphaned: false`), while previously rejected peer edits remain rejected (documented, never silently resurrected).
   - **Deterministic Sibling Insertion (`M-22`):** `InsertChild` / `MoveNode` use anchor-relative placement (`Before(sourceId) | After(sourceId) | First | Last`). If anchor `X` was concurrently deleted, placement deterministically falls back to the nearest surviving prior sibling, else `Last`; concurrent `After(X)` inserts order deterministically by sequencer arrival.
5. **Client Optimistic Queue (`M-47`):**
   - Visual Designers maintain a local pending-op queue (keyed by `clientOpId`) and replay unacknowledged local ops over incoming server snapshots/splices so concurrent disjoint peer edits never cause visual flicker or dropped local changes. Rejected ops roll back cleanly with an inline conflict notice.
6. **Two-Lane Channel & Causality Contract:**
   - **Durable Lane (`fourthplaces/shared` `live-view`):** Carries `docs`, `threads`, `entries`, `roster` — ordered, lossless, cursor-resumable (`(epoch, hmacCursor)`).
   - **Volatile Lane (Best-Effort WS Push):** Carries `cursor`, `viewport`, `selection`, `activity`, and future `ephemeralPreview` — coalesced latest-wins per `sessionId` (~20–30Hz), drop-on-slow-consumer, zero `rev` bumps.
   - **Causality Rules:**
     1. Every volatile frame carries **`(epoch, baseRev)`** (and optional `ghostTxId` for in-flight drags).
     2. Observers ignore frames with `epoch != currentEpoch`, briefly buffer volatile frames whose `baseRev > appliedRev` (up to ~250ms) so selection of a just-inserted node isn't dropped, and **immediately clear any ghost preview whose `ghostTxId` matches a committed `txId`**.
     3. Whenever a durable commit produces an `idRemap`, the server applies `idRemap` to in-memory `ParticipantPresence` selections and active `FieldLease` paths atomically before broadcasting.

---

## 4. Normative Spec 2 — Identity, Delegation & Permission Model

### 4.1 Three-Tier Hierarchy: `Principal → Session → Channel`

Separating identity, resumable work state, and transport socket eliminates the disconnect-vs-mobile-reconnect contradiction:

```ts
export interface Principal {
  /** Accountable identity derived strictly from transport/auth (e.g. "p:craig", "p:filesystem"). */
  id: string;
  /** Transport-derived permission tier — never trusted from client payload. */
  policy: 'owner' | 'editor' | 'commenter' | 'viewer';
  /**
   * Optional server-attested delegation principal (e.g. an MCP client or cron script acting
   * on behalf of "p:craig"). Enables accurate audit trails and bulk revocation ("revoke all
   * delegated sessions for Craig") without teaching the core what an "agent" is.
   */
  onBehalfOf?: string | null;
  /** Server-attested provenance badge (e.g. "local", "delegated", "guest", "disk"). */
  badge: 'local' | 'delegated' | 'guest' | 'disk';
}

export interface ParticipantSession {
  sessionId: string;
  principal: Principal;
  /** Sanitized display name (Unicode bidi controls stripped; server disambiguates collisions e.g. "Craig (2)"). */
  name: string;
  /** Content hash of server-re-encoded raster avatar (max 128×128 PNG/WebP), or null. */
  avatarHash?: string | null;
  /** Server-assigned non-colliding palette accent color. */
  color: string;
  /** Functional client capabilities (e.g. "ui", "render-capture", "followable"). */
  capabilities: string[];
  state: 'connected' | 'suspended';
  /** Active transient transport binding, if connected. */
  channelId?: string | null;
  joinedAtMs: number;
}
```

- **Session Lifecycle (`Connected → Suspended → Evicted`):**
  - On `Hello`, the server returns `{ sessionId, resumeToken, channelId, epoch, rev, roster, workspaceManifest }`.
  - On socket EOF (e.g. laptop sleep or mobile `WKWebView` backgrounding), the `Session` transitions to **`Suspended`** for a **15-second grace period** (presence dims to `away`; `FieldLease`s stay held but non-renewable; undo stack is preserved).
  - Reconnecting within the grace window with `resumeToken` attaches a new `channelId` to the exact same `Session` and resumes `live-view` cursors losslessly.
  - On explicit `Bye`, grace timeout expiry, or stateless HTTP MCP idle timeout (30s `idle` decay → 90s eviction), the `Session` is **`Evicted`**: immediately removed from Roster, all `Session`-bound `FieldLease`s are released, and `participant_left` broadcasts.
- **Handshake Versioning & Schema Generation:**
  - `Hello` carries `protocolVersion: u32` (starting at `1`) and negotiated capabilities.
  - Channel, Command, Thread, and Presence types are defined in **one canonical schema** (Rust structs + generated JSON Schema / TS / Swift bindings, mirroring `scripts/generate-engine-spec.mjs`) rather than hand-mirrored across three languages.

### 4.2 Complete Command × Policy Permission Matrix

| Command / Surface | `owner` | `editor` | `commenter` | `viewer` | Notes |
|---|:---:|:---:|:---:|:---:|---|
| Subscribe `docs` | ✓ | ✓ | ✓ | ✓ | Read-only Renderers use `viewer` + `topics: ["docs"]`. |
| Subscribe `threads` / `presence` | ✓ | ✓ | ✓ | Configurable | Shared-link viewers default to roster/threads read; cursor visibility can be masked on public viewer links. |
| `presence.set*` (cursor/viewport/selection/activity) | ✓ | ✓ | ✓ | Self only (optional) | Scoped to caller's own `Session`; rate-limited server-side. |
| `doc.mutatePc` / `doc.setParams` / `doc.setRoles` | ✓ | ✓ | ✗ | ✗ | Must obey locks, leases, and `baseRev`. |
| `doc.createFile` / `doc.deleteFile` | ✓ | ✓ | ✗ | ✗ | Audited in `WorkspaceTransaction`. |
| `history.undoSelf` / `history.redoSelf` | ✓ | ✓ | ✗ | ✗ | Operates strictly on caller's own `Session` stack. |
| `history.revertTx(txId)` (other's tx) | ✓ | ✓ (confirmed) | ✗ | ✗ | Server checks policy & emits new audited tx; UI displays what is being reverted. |
| `lease.acquire` / `renew` / `release` | ✓ | ✓ | Thread-only | ✗ | Max breadth enforced (no lease on `/` or whole workspace). |
| `lease.steal` (override stuck lease) | ✓ | ✗ | ✗ | ✗ | Owner can always break a stuck lease held by any session. |
| `lock.set` / `lock.clear` | ✓ (any) | Own locks only | ✗ | ✗ | Delegated/editor sessions cannot lock out the `owner`; owner can clear any lock. |
| `thread.create` / `thread.postEntry(message \| step)` | ✓ | ✓ | ✓ | ✗ | `revision` and `system` entry kinds are **strictly server-minted** (never accepted from clients). |
| `thread.claim` / `thread.releaseClaim` | ✓ | ✓ | ✓ (own) | ✗ | Atomic fenced `FieldLease` on `FieldPath::room_thread(id)`. |
| `thread.resolve` / reopen | ✓ | ✓ | Own threads only | ✗ | CAS on `expectedVersion` + `leaseToken` guard. |
| `thread.requestCancel` | ✓ | ✓ | Own threads / active claim | ✗ | Cooperative cancel signal broadcast to claim holder. |
| `runtime.selectTrigger` / `runtime.fireCue` | ✓ | ✓ | ✗ | Local only | Never bumps `rev` or enters undo. |

---

## 5. Normative Spec 3 — Localhost Threat Model & Abuse Guards

1. **Cross-Origin WebSocket Hijack & DNS Rebinding Protection (P0):**
   - Because browsers do not enforce CORS on WebSockets, `dotwork-server` MUST validate on **every** HTTP and WS upgrade request:
     - Strict `Host` allowlist (`127.0.0.1:<port>`, `localhost:<port>`, `[::1]:<port>`, or explicitly configured remote host).
     - Strict `Origin` allowlist on WS upgrades (same-origin Studio URLs + configured Tauri/Mothership origins; reject arbitrary web origins with `403`).
     - **Per-launch bearer token** written to a `0600` runtime file (or passed via env/keychain) required for non-browser clients (MCP, CLI, sidecars) and injected into the local Studio bootstrap. Localhost connection alone NEVER implicitly grants `owner`.
2. **Safe Content-Addressed Raster Avatars (No SVG XSS / No Tracking Pixels):**
   - `svg+xml` and client-fetched remote `https://` avatar URLs are **prohibited**.
   - Clients upload raw raster bytes (`PNG | JPEG | WebP`, bounded upload limit) to the server's asset endpoint; the server validates dimensions (rejecting decompression bombs), re-encodes to max `128×128` PNG/WebP, stores by SHA-256 hash, and presence carries ONLY `avatarHash` (keeping roster snapshots tiny and fast).
3. **Confused-Deputy & XSS Defenses in `<ThreadView />`:**
   - `revision` and `system` entries are **server-minted only** — a commenter can never forge an Undo chip targeting someone else's transaction.
   - `quickReplies` carry **plain text only** (never executable commands).
   - Thread markdown/text rendering uses a strict sanitizer (no raw HTML, only `https://` / safe workspace anchors; `javascript:` and `file:` links blocked; deep links navigate/focus only and never auto-execute mutations).
4. **Rate Budgets, Lease Caps & Mention Loop Breaker:**
   - Server enforces per-principal token buckets per command class (e.g., max doc mutations/sec, max thread entries/min, max volatile presence Hz).
   - Leases are capped in breadth (no lease on root `/`; max concurrent active leases per session) and are always breakable by `owner`.
   - **Automated-mention loop breaker (`L9`):** A mention originating from a delegated (`onBehalfOf != null`) session does **not** automatically wake another delegated session unless a human principal explicitly opted in or within a bounded per-thread reply budget (default max 2 consecutive delegated replies without human input).

---

## 6. Normative Spec 4 — `source_id`, Disk Participant & Persistence Contract

Dotwork workspaces are real `.pc` text files on disk edited in VS Code, formatted, and switched via `git checkout` / `rebase` / `stash`.

1. **Clean `.pc` Files + Stable In-Memory/AST `source_id`:**
   - `.pc` syntax remains clean and human-readable (no mandatory UUID noise on every element). Explicit names/IDs are always preferred; unnamed nodes receive deterministic structural IDs managed by Paperclip's AST.
2. **Disk Watcher as First-Class Participant (`p:filesystem` / "Disk"):**
   - External filesystem edits flow through an internal `p:filesystem` participant rather than bypassing the sequencer.
   - **AST Tree-Diff Lowering:** When `p:filesystem` (or an internal `replaceFile`) reads a modified `.pc` file, it parses old & new ASTs and runs a structural tree matcher (matching by explicit name/ID, component, tag, and neighborhood) to lower changes into **minimal fine-grained `MutationOp`s** whenever possible — preserving concurrent edits on disjoint components!
   - **Duplicate-ID Resolution:** If copy-paste or a git merge creates duplicate IDs, the parser deterministically keeps the first in document order, reassigns subsequent duplicates, and emits **`idRemap`** (applied atomically to presence selections, active leases, comment anchors, and undo stacks).
   - **Gross External Rewrites (`git checkout` / branch switch / unparseable rewrite):** When diff ratio exceeds threshold or multiple files swap simultaneously, `p:filesystem` bumps the workspace **`epoch`**: revoking active leases, invalidating stale undo stacks, forcing durable cursors to snapshot replace, and re-resolving all comment anchors (`orphaned: true` if target vanished).
   - **Write-Back Atomicity:** Server writes back to disk using content-hash CAS (`expected_disk_sha256` + atomic temp-file rename) so server writes and VS Code saves never silently corrupt each other.
3. **Where Runtime State Persists:**
   - **Exploded git repos:** Ephemeral runtime state (`room/`, `locks/`, `assets/`) persists under the gitignored `.dotwork/` workspace directory (never dirtying `git status` or causing merge conflicts).
   - **Portable `.dotproj` bundles:** Packaged cleanly inside the `.dotproj` archive for self-contained export/sharing.

---

## 7. Implicit Presence, Typed Activity Scope & Coarse MCP Surface

### 7.1 Implicit Presence Derived Server-Side
Headless participants should **not** have to orchestrate 8 explicit presence/lease calls per edit:
- Executing `doc.mutatePc(file, ops, { threadId?, txGroupId? })` **implicitly** updates the session's Volatile presence (`activeDocument = file`, `selection = [touchedSourceIds]`, `activity = { status: 'editing', label, scope }`) and decays smoothly back to `idle` after a short dwell.
- Explicit presence knobs (`presence.setDocument`, `presence.moveCursor`, `presence.select`, `presence.setViewport`, `presence.setActivity`) remain available for Visual Designers and optional headless overrides.
- **Typed `ActivityScope` Union** (never an overloaded string):
  ```ts
  export type ActivityScope =
    | { kind: 'thread'; threadId: string }
    | { kind: 'node'; document: string; sourceId: string }
    | { kind: 'document'; document: string };
  ```
- **Explicit `threadId` + `txGroupId` on Commands:** When a mutation carries `threadId` and `txGroupId`, the server deterministically mirrors compact `step` entries and mints a `revision` entry for that `txGroupId` on `threadId` (zero ambiguity even if a session holds multiple claims).

### 7.2 Coarse MCP Participant Adapter (~8 Tools)
The MCP server (`/mcp` or `dotwork mcp`) is a thin external adapter that joins `WorkspaceChannel` as a delegated `Session` (`onBehalfOf: p:local-owner`) and exposes **~8 coarse, context-safe tools** (NOT a 30-tool 1:1 knob mirror and NOT a full-workspace document firehose):
1. `workspace_brief` — compact manifest (files, roster, open threads summary, active selection).
2. `doc_read` — scoped pull-read of one file / component outline / node interface.
3. `doc_mutate` — atomic `MutationOp[]` batch with `baseRev`, `txGroupId`, optional `threadId` (implicitly updates presence + mirrors steps/revision).
4. `doc_undo_group` — all-or-nothing conflict-checked undo of a `txGroupId`.
5. `thread_list_or_read` — scoped read of open threads or one thread's entries.
6. `thread_reply_or_create` — create anchored comment or post `message` / `step` entry (idempotent via `clientMsgId`).
7. `thread_claim_or_resolve` — atomic fenced `FieldLease` claim/release or CAS resolve/reopen.
8. `workspace_wait` — short-timeout (≤ 25s, safe under 60s host timeouts) cursor wait returning a compact **change digest** (new threads, replies, doc revs since cursor).

- **Dual-Mode MCP Liveness:** Persistent stdio / WS / open-SSE MCP sessions evict on EOF (+ grace period); request-only HTTP MCP sessions decay to `idle` at 30s and auto-evict + release leases at 90s.

---

## 8. Visual Designer UX (Thin Client Over the Channel)

1. **Presence Bar & Follow Mode:**
   - Renders every live `Session` (`avatarHash` or initials, non-colliding `color`, attested badge, active file + activity tooltip, dim state when `suspended`).
   - Clicking a participant toggles **Follow Mode**:
     - Debounces rapid `activeDocument` switches (~500ms dwell) so fast headless file-hopping never ping-pongs the follower's screen.
     - Frames `viewport` (or `selection` bounding box capped to a readable zoom / `cursor` when headless).
     - Exits Follow Mode only on **canvas pan, zoom, or canvas element selection** (clicking a pin or the presence bar does not accidentally kick you out).
   - Includes a quiet **presence density / mute toggle** so 5 busy participants never clutter the canvas.
2. **Inline Lease Affordance:**
   - When another session holds a `FieldLease` on a control/text node, the inspector control or canvas node displays the lease holder's colored pill **before** you type/drag (proactive affordance, not just a post-submit rejection toast).
3. **One Shared `<ThreadView />` Everywhere (Authored in `chat-room.pc`):**
   - **Collapsed Stage Pin Marker:** Numbered badge with pulsing ring in the active session's `color` + floating 1-line activity pill (`● <Name> · <label>`) + unread dot.
   - **Anchored Stage Pin Popover (`CanvasPinComposer`):** Viewport-clamped floating popover right beside the pin rendering `<ThreadView variant="popover" />` — original comment, live collapsible `step` group (expanded while running with **Stop**, folded to `"✓ 3 steps · Edited Card.pc ›"` when done), replies with avatars & server-minted **Undo turn** chips (`txGroupId`), inline reply box (broadcasting `typing` on the Volatile lane), and `Resolve / Reopen`.
   - **Right Panel Chat Tab (`"main"`):** Renders the exact same `<ThreadView variant="panel" />` + compact Thread Switcher (`Chat · N open pins`).

---

## 9. Scope Matrix: V1 Core vs. Deferred Post-V1

### V1 Core (`Phase 1–3` — Locked Acceptance Scope)
- **Identity & Security:** `Principal → Session → Channel`, `onBehalfOf`, `Suspended` 15s grace + `resumeToken`, WS `Origin`/`Host`/per-launch bearer token, raster-only re-encoded `avatarHash`, server-minted `revision`/`system`, rate budgets, lease breadth cap + owner steal, mention loop breaker, `protocolVersion` + single-schema bindings.
- **Consistency & Disk:** `(epoch, rev)` sequencer, binary `Committed | Rejected`, stable `#source_id` FieldPaths, anchor-relative sibling insertion, per-session `txGroupId` all-or-nothing undo/redo (`baseRev = target.rev`), delete-resurrection + pin re-attach, client optimistic queue, Two-Lane causality (`(epoch, baseRev)`, server `idRemap` on presence, `ghostTxId` wire reservation), Disk Participant (`p:filesystem`) with AST tree-diff lowering + duplicate-ID remap + `epoch` bump + write-back CAS, cross-file `affectedFiles` cascade.
- **Presence & Follow:** Live world-space cursors (20–30Hz), multi-node peer selection outlines filtered strictly by `activeDocument` + Layers tree dots, implicit presence from commands, typed `ActivityScope`, Follow Mode (with 500ms doc dwell, headless framing, scoped exit triggers, mute/density toggle), passive read-only capture isolation (`PT-05`).
- **Unified Room & Coarse MCP:** Anchored pins + `"main"` Chat on one `<ThreadView />`, pulsing pin rings + floating activity pills, anchored stage pin popover, live typing indicators, atomic fenced `thread.claim`, collapsible `step` cards, server-minted `revision` Undo chips, cooperative `requestCancel` & steering, CAS resolve/reopen, coarse ~8-tool MCP participant adapter, read-only `docs`-only live Renderer channels.

### Explicitly Deferred to Post-V1 (Keep Phase 1 Razor-Sharp)
- `M-10` Live ephemeral ghost-drag rendering *(reserve `ghostTxId` on the volatile wire contract now; implement visual ghost interpolation later)*.
- `M-12` Ephemeral cursor chat (`/`).
- `M-16` Spotlight ("Follow Me" presentation invite).
- `M-28` Parallel named checkpoints *(git is already the version system)*.
- `M-39` / `M-40` Non-destructive staging tray & before/after visual scrub *(build after rebase/undo is battle-tested)*.
- `M-49` Offline edit draft queue.
- Extracting protocol crates into `fourthplaces/shared` *(prove in Dotwork first; extract once battle-tested)*.

---

## 10. The Golden Litmus Test Suite (`L1–L9`)

Every scenario below MUST pass as an automated integration test against a live `dotwork-server`:

| # | Scenario | Required Outcome |
|---|---|---|
| **L1** | **Disjoint files concurrently:** Session A edits `Header.pc` while Session B edits `Footer.pc` at the same `baseRev`. | Both `Committed` with zero conflict; both channels receive live `docs` updates; selections stay isolated. |
| **L2** | **Same file, disjoint properties concurrently:** A edits `Card.padding` while B edits `Card.background` at the same `baseRev`. | `FieldPath` commutative merge commits both cleanly; final `.pc` contains both edits. |
| **L3** | **Same node & property collision:** A holds a `FieldLease` (or commits first) on `Card.padding`; B submits `Card.padding` on stale `baseRev`. | B receives `Rejected { path, reason, holderSessionId, currentValue }`; zero silent overwrite. |
| **L4** | **Same stage comment pin race:** A and B race to `thread.claim("pin-1")`. | Exactly one winner gets monotonic `leaseToken`; loser receives clean rejection naming the winner and sees winner's live pin activity. |
| **L5** | **Independent per-session undo:** A edits `Card.padding`, B edits `Footer.gap`, A invokes `undoSelf`. | Only A's `Card.padding` reverts; B's `Footer.gap` stays untouched. |
| **L6** | **Transient drop vs. eviction:** B drops WS mid-lease → reconnects within 15s grace with `resumeToken` (keeps lease + undo); then C drops WS and exceeds grace (evicted, lease released, `participant_left` broadcast). | Mobile/sleep resume is lossless; dead sessions never leave ghost cursors or stuck leases. |
| **L7** | **External VS Code edit + `git checkout` during live session:** Disk modifies `Header.pc` (including a copy-pasted duplicate ID), then switches git branch. | `p:filesystem` lowers fine-grained edit + emits `idRemap` for duplicate ID; branch switch bumps `epoch`, revokes leases, forces cursor snapshot replace, and orphans vanished pin anchors cleanly. |
| **L8** | **Multi-file group undo with partial conflict:** Session A commits `txGroupId: G1` across `tokens.pc` + `Card.pc`; Session B edits `Card.pc` same field; A runs `undoSelf`. | All-or-nothing `Rejected { concurrentWrite }` — neither `tokens.pc` nor `Card.pc` is partially reverted. |
| **L9** | **Two delegated participants + human in one thread + localhost security:** Two delegated MCP sessions + human interact on `"pin-1"`, plus an untrusted cross-origin WS upgrade and a commenter attempting to post a forged `revision` entry. | Zero bot-to-bot ping-pong loop (loop breaker enforced); cross-origin WS rejected `403`; forged `revision` entry rejected `403`. |

---

## 11. Implementation Sequence

1. **Phase 1a — Executable Spec Harness:**
   - Generate canonical channel/command/presence schema bindings (Rust + TS).
   - Write automated integration tests **`L1–L9`** first (red specs covering consistency, session resume/eviction, disk/git epoch bump, multi-file group undo conflict, forged revision rejection, and cross-origin WS block).
2. **Phase 1b — Hub Core (`dotwork-server` + `paperclip`):**
   - Implement `Principal → Session → Channel` gatekeeper (`Origin`/`Host`/per-launch bearer token, 15s `Suspended` grace, raster-only `avatarHash` store, rate budgets).
   - Implement Two-Lane `WorkspaceChannel` (`/api/dotwork/workspaces/{id}/channel`), `(epoch, rev)` sequencer, binary `Committed | Rejected` (removing `Deferred`), stable `#source_id` FieldPaths + anchor-relative sibling ops, `txGroupId` all-or-nothing undo/redo (`baseRev = target.rev`), implicit presence, and `p:filesystem` Disk Participant.
   - Green all of `L1–L3`, `L5–L8`.
3. **Phase 2 — Unified Room & Coarse MCP Participant Adapter (`dotwork-server`):**
   - Upgrade `RoomThread` (projected `activeParticipants`, `activeClaim`, `entryCount`, `lastEntryPreview`) and `RoomMessage` (`kind: message | step | revision | system`, `clientMsgId`, `streaming`, server-minted `revision`/`system` enforcement, typed `ActivityScope`, mention loop breaker).
   - Wire the coarse ~8-tool MCP participant adapter (`onBehalfOf`, implicit presence, short-timeout digest `workspace_wait`).
   - Green `L4` and `L9`.
4. **Phase 3 — Thin Visual Studio UI (`@dotwork/ui` + `@dotwork/studio`):**
   - Connect Studio over `WorkspaceChannel` as a standard `Session` (with optimistic pending-op queue and `resumeToken` reconnect).
   - Render Presence Bar (`avatarHash` + Follow Mode with dwell/headless framing/scoped exit + density toggle), live world-space cursors, `activeDocument`-filtered peer selection outlines + Layers tree dots, and inline lease indicators.
   - Build one shared **`<ThreadView />`** (in `chat-room.pc`) rendered in both the **anchored stage pin popover** (pulsing active pin rings + floating activity pills + collapsible steps + Undo turn chips + typing indicator) and the **Right Panel Chat tab** (with Thread Switcher).
   - Decouple the optional local built-in Designer sidecar onto `WorkspaceChannel` and verify end-to-end across multi-tab Studio + MCP on `http://127.0.0.1:18651/studio/`.
