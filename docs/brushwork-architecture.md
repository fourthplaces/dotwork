# Brushwork architecture and consolidation plan

Design decision · 13 December 2026 · Baseline 30f00d1 and the local comparison builds

**One editable book, one evaluation of each moment, several ways to paint it.** Keep the existing gallery as the visual reference. Migrate one behavior at a time. Switch a playback path only after it preserves the work the artist can do there.

The simplest proof is a house on a hill. Make it bigger. Its foundation stays planted, the window light follows it, grass still passes in front of it, and the river keeps flowing. Undo restores the original house at the same playback time. A renderer that produces a beautiful still but loses any of those facts fails the test.

Start with [the migration sequence](#consolidation-sequence). The first engineering change is a repeatable comparison at real playback limits. The first artist-facing change is the house resize.

**Stage 0 is available for review.** Run the [standalone comparison](../libs/particle-shapes/examples/rust-comparison/README.md) with the synthetic Tide and Hillside studies. Switch between full density and the compiler's export limit, then copy a link to a paused moment. Run details identify the builds and book. The standalone baseline comes from Git 30f00d1. The private gallery retains the later, saved pre-port build. The two originals differ in support for per-mark size and opacity.

The comparison exposes the sampling problem. Tide requests 81,920 marks and currently emits 40,960 at a limit of 65,536. The limit is an input to the existing engine. Changing the sampling algorithm belongs to the later budget work.

**Stage 1 tests layer selection in Hillside.** The standalone book is the editable source for this study. Its ten layers include a cottage, window and smoke with separate keys and a common foundation pivot. The original comparison stays on the initial book. The layer editor uses the revised Rust build.

**The same editor opens the three Voyage scenes.** Use [Boat](http://127.0.0.1:59160/layers?work=voyage&scene=0), [Seagull](http://127.0.0.1:59160/layers?work=voyage&scene=1) and [Galaxy](http://127.0.0.1:59160/layers?work=voyage&scene=2). The book compiles from [passage.pc](../examples/paperclip/boat-voyage/pc/passage.pc). Seagull shows two gulls. Each scene's instances are independent, and each name is unique within its scene. Every scene writes the gull as `cast.Gull her(...)`. The repeated name lets Brushwork match those instances across transitions, and that is its only effect. The companion gull is `mate`, built from the same `Gull` definition and kept separate. Nothing matches by component or display label. This demo adds no custom logic or cross-scene state. Each instance keeps local position, size, depth and palette.

An edit changes one appearance in the current scene by default. **All appearances** is an opt-in demo control that widens it to every scene holding the same name, each about its own place and size. The editor keeps no global actor record and never writes to the project. It saves history in this browser for the exact source book, with nothing carried to another book, and downloads the edited Book JSON. Source edits happen in Studio. The demo plays the compiled book without custom scene scripts and covers only this web comparison. The [comparison guide](../libs/particle-shapes/examples/rust-comparison/README.md#edit-layers-across-the-voyage-scenes) lists the steps and the tests in `brushwork-layers.test.mjs`.

**Any Voyage scene can follow any other.** Choosing a scene runs one Rust `stepBetween` pair from page A to page B at linear progress 0 to 1, whatever the distance, so [Boat to Galaxy](http://127.0.0.1:59160/layers?work=voyage&from=0&scene=2&transition=paperclip&preview=1) is a single step. Scrubbing keeps a separate ordered storyboard. Pairs match by instance key only and hold no persistent state. Source-only instances exit and destination-only instances enter. In the gallery's Paperclip style, a per-instance phase wins, then its component's phase (such as the enter and exit in [cast.pc](../examples/paperclip/boat-voyage/pc/cast.pc)), then the destination scene's `change`, then `book.change`, each through named presets with per-phase hold settings. A style picked in the panel overrides them. The [preview guide](../libs/particle-shapes/examples/rust-comparison/README.md#preview-transitions) shows the DSL.

**Studio writes a selected resize back to Paperclip.** It uses the existing language with no new syntax. A matching scene hold wins over a Book backplate with the same id. An explicit `editGroup` carries its attached members about the root. A drag only previews, and release sends one `brushwork.entity.transform` command that edits the `.pc` AST. Source and Book undo and redo together and survive save and reopen. Export lowers the active authored `.pc` with its original art and sampled assets, then packs it through the canonical `bundle_for_book`. The checks are [brushwork_shared.rs](../libs/rust/dotwork-server/tests/brushwork_shared.rs), [brushwork_layers.rs](../libs/rust/dotwork-server/tests/brushwork_layers.rs), [brushwork_export.rs](../libs/rust/dotwork-server/tests/brushwork_export.rs) and [brushworkBackplate.test.ts](../libs/studio/test/brushworkBackplate.test.ts).

**Limits remain.** A local instance of an imported component is editable. A hold inherited through `Scene extends` without a local call site cannot be resized in the derived scene. Standalone gallery overrides stay local to the browser and never reach a project. Native players carry no guarantee of image backplate rendering parity. This covers one resize path and is not a full migration.

This is the decision record for consolidation. It describes a target and its acceptance gates. [Motion and paint](brushwork-motion-and-paint.md) defines the visual intent, [forces and transitions](brushwork-forces-and-transitions.md) defines ownership during turns, and the [motion API](brushwork-motion-api.md) documents what callers can use today. The [Paperclip catalog](brushwork-paperclip-catalog.md) shows which `.pc` forms reach the Book and which are drawn.

## What is already real

| Path | Current behavior | What that proves |
|---|---|---|
| Studio and the [web player](../libs/player/src/engines/brushwork.ts) | The particle host runs JavaScript scene logic, wind and paint. Trusted scenes can supply new behavior. | The reference look and interaction model. |
| [Rust runtime](../libs/rust/dotwork-runtime/src/brushwork.rs) | Steps a book, evaluates holds, layer motion and articulated parts, emits stroke instances and bounds. Authored stroke rows add direction and living pigment. | A shared CPU implementation is viable. The existing Rust path handles only part of the JavaScript behavior. |
| [Gallery adapter](../libs/particle-shapes/examples/rust-comparison/adapter.js) | Reduces a frame to one painting, one entity and one scene. Live poses come from JavaScript. The revised WASM build adds pose and paint controls. | A useful comparison of stroke finishes. It cannot prove selective editing, native scene behavior or transitions. |
| [Metal player](../libs/swift/Sources/DotworkPlayer/DotworkBrushworkMetalEngine.swift) | Calls Rust through the player C interface. Portable shaders come from the compiler. Web scenery can be a backplate while Metal receives sampled paint. | A shared core and shader source. The optional live WASM setters have no equivalent C calls today. Visual parity needs device captures. |

## Where decisions belong

    Artist, Studio and AI
        │  choose a revision, target and permitted change
        ▼
    Authored source and assets  ── candidate preview ── accept or discard
        │  existing Paperclip lowering and book compilation
        ▼
    BookDocument  ── load once ──►  prepared scene data
                                      │  time, inputs, turn progress, seed
                                      ▼
                               evaluated scene
                                ├─► selection and inspection
                                └─► strokes ──► paint and presentation

The authored source owns edits. When a project uses Paperclip, the book is its compiled playback representation. A standalone book can itself be the source. Never let an editable source, generated book and gallery pose array become three independently writable copies.

| Concept | Owns | Existing home |
|---|---|---|
| Scene | Cast, holds, camera, timing, cues and transition choices | [BookDocument](../libs/rust/dotwork-runtime/src/schema/book.rs) and existing scene records |
| Entity | Shared definition identity, forms, local geometry, pivot, parts, attachments and paint membership. A hold key identifies an appearance within one scene, and state that outlives a scene belongs to application logic. | Book entity and its assets. A hold places that entity in a scene. |
| Behavior | How a subject responds to its guides, neighbors and time | Start in a trusted recipe. Promote a proven portable operation into the Rust evaluator. |
| Particle | A mark's identity, owner and current pose, including direction, visibility and depth | Prepared data and reusable frame buffers. A particle need not be a separate object or physics body. |
| Paint | How a pose becomes a dab, curved stroke or trail, then pigment and light | Shared stroke evaluation, compiler-owned shaders and host presentation |

These are responsibilities. They need no new crates, mandatory base classes, entity registry or second document format. Keep the GPU layout private to rendering. Preserve the existing 32-byte instance path for simple marks. A richer curve may lower to several instances while retaining one logical owner and pick target.

### Paperclip and Brushwork ownership

Studio and AI edit the same Paperclip source. Add a feature to the language core only when its meaning carries across targets. Keep painting and motion semantics in the Brushwork target.

| Layer | Owns |
|---|---|
| Paperclip | Generic authoring with imports, tokens, variants, transitions and source edits. Syntax stays target-agnostic with no Brushwork-specific core types. |
| Dotwork target adapter | Painting references, validation and lowering to portable book data |
| Host | Resolving files and preparing art |
| Brushwork runtime | Pure Rust evaluation of portable behavior |
| Paint | Presenting the evaluated scene |
| Application logic | Live events and state that persists across scenes |

**Goals.** In a Paperclip project the authored `.pc` files and original art are authoritative, including samples that cannot be regenerated. A generated sample is a cache only when the sources reproduce it. Hand-maintained parallel JSON and large token arrays are never the default. Use the existing `asset()`, tokens and imports. For mutually exclusive poses prefer an exclusive variant group with an explicit choice per instance. Boolean variants and legacy books stay supported. The standalone Book workflow stays as it is.

**Current gaps.** Trigger calls such as `cue("lift")` parse. Variant triggers switch no pose, so each instance selects its pose explicitly. `asset()` resolves a key only. `book_to_pc` drops the painting payload. Thread draws in JS only. The [catalog](brushwork-paperclip-catalog.md) records each gap.

**Acceptance gates.**

- Save, close and reopen a project. Sources, art, poses and painting data return unchanged.
- Edit `her` in one scene. `mate` and other appearances stay put. Edit the shared `Gull` across imports. Both gulls follow, and one undo restores both.
- Step directly from Boat to Galaxy. Matched keys continue and the rest enter or exit.
- A missing or colliding asset produces a diagnostic. An unrelated supplied painting map cannot erase inline painting data.
- In Take Care, compare JS and Rust at the same times. Each orb moves and the thread passes through every moving anchor. Keep the JS path available until Rust passes this check.

### Three kinds of identity

1. **Which edit?** A candidate and revision identify an immutable base. A new variation branches from that exact base. An accepted edit uses the existing promotion and undo path.
2. **Which object?** The scene hold key identifies the subject within its scene. Resolve the stage's scoped [NodeRef](../libs/rust/dotwork-designer-core/src/identity.rs) to its scene, instance, entity and optional part. A region, lasso or spoken label helps find it. The key survives reordering, asset changes and rig rebuilds. The name is the default match key, so renaming an instance changes its continuity unless an existing explicit `id` pins it. A generated layer number, display name or screen position is insufficient. A duplicate in the same scene gets a fresh key. A copy into another scene keeps its name when that name is free there. Each scene's instances are independent, and a name is unique within its scene. Reusing a name such as `her` in several scenes lets Brushwork match those instances for transitions only. A shared definition chosen by `of`, such as `Gull`, can serve different subjects like `her` and `mate`. Brushwork never matches by component or display label. An explicit `id` remains optional for existing books and wins when present. There is no registry or global actor state. Any state that persists across scenes belongs to host game logic. Replacing the same house can retain its key while changing its asset.
3. **Which mark?** Use stable local mark IDs within an owner. Keep a separate mapping from sampled or sorted buffer rows to those IDs. A seed can vary a brush, but it cannot establish correspondence. When regeneration destroys correspondence, explicitly match or release marks.

Selection and edits are scoped to one appearance by default. Editing the shared component is a separate action. The **All appearances** control in the study is an opt-in demo. A form edit can affect every hold using it. An edit to one instance of a shared form first gives that instance its own override or asset. Show the affected scope before applying a broader change.

### Selecting a layer

The durable address for a layer in the study is its key in the scene's holds. The runtime can reorder or sample the marks when it draws. For each frame, it remembers which entity emitted each contiguous run. A click searches those runs front to back for paint under the pointer. The layer list gives access to a covered subject. Only the key survives into a saved edit. An instance index, a pixel rectangle or an English description can go stale as soon as the scene moves.

An optional `editGroup` on a hold names a root hold in the same scene. The root names itself. Group membership changes which holds an edit touches. Each member still owns its depth, paint and motion. Scaling the group multiplies each size and scales each position relative to the root's authored position. Moving the group adds the same offset to every member. A single-layer edit can still move just the window. Duplicating a group requires new entity keys, a new root reference and matching motion records. The copies can share the same painting.

The peel pipeline already pairs some light overlays to a structural layer for parallax. Keep that relationship on both book scenes and in the layer manifest. That pairing alone says nothing about where the foundation is in a full-page image. Hillside has an authored pivot. Automatically locating a pivot, extracting an object from fused paint, and writing an accepted edit back into a Paperclip project are separate capabilities. Treat a flattened painting as one layer until it has actually been separated.

## One moment of playback

**Prepare once.** Resolve references, validate capabilities and dimensions, normalize units, assign owners, prepare paths and rig weights, and reserve working storage. Keep original contours, labels, masks, arrows and swirl direction with the source. Convert between page coordinates, entity space and pixels at named boundaries. Reject unsupported required behavior before playback or offer an explicit reduced preview.

**Evaluate in this order.** This is an order of work inside the existing player. The evaluated scene can be borrowed views of the existing buffers.

1. Sample the scene clock, story progress, camera, recorded input and active cues. Prepare shared signals before posing any mark. A gust reaches grass and a tree at the same time. Each decides what to do with it.
2. Resolve entity transforms, rigs, attachments and local responses. One owner supplies a mark's base pose. Ordered modifiers may influence it. Apply constraints last. Derive cross-entity reactions from a common snapshot so draw order cannot change the outcome.
3. During a turn, evaluate both moving scenes. Match continuing owners first. Choose pairings and a seed once per turn. Only a permitted handoff changes ownership. Carry direction and speed through arrival, and fade eligible traveling paint. A held turn can keep ambient motion alive. An explicit pause freezes both clocks.
4. Evaluate living pigment once. Move both ends of attached strokes through the same transform. Orient a travel trail along its path. Preserve curves where their bend is visible. A pinned thread follows its moving anchors without extra drift. A quiet wall can have living pigment while its silhouette stays fixed.
5. Resolve effective depth and visibility after motion. Allocate the mark budget among visible owners. Keep a stable subset as density changes. Produce the same evaluated transforms, ordering and ownership for drawing and picking. Hit testing must respect transparent holes and foreground occlusion.
6. Apply the chosen paint treatment. A style change preserves the pose, turn seed and simulation time. Reset incompatible paint history on discontinuities. Keep history for continuous playback where the chosen style calls for it.

Prefer behavior sampled directly from time. When a proven interaction needs accumulated state, use bounded fixed steps and a replayable input history with seek checkpoints. The host owns the clock. A fresh navigation may choose a new seed. Scrubbing and resuming that navigation reuse it. Replaying recorded inputs on the same build and budget should reproduce the same poses.

**Keep the boundary small.** The server handles inference, peeling, masks, asset recovery and candidate validation. The runtime stays pure and CPU-only. The compiler owns portable shader generation and [bundle export](../libs/rust/dotwork-compiler/src/export/build.rs). WASM and C expose the same supported operations through thin bindings. Hosts handle input, asset loading, buffer upload and presentation. Preserve existing Paperclip grammar, target independence and package walls.

## Art direction without a second editor

Reuse the [creative engine contract](creative-engine-pipeline-architecture.md), [selection and steering protocol](../libs/rust/dotwork-server/src/exploration/protocol.rs) and [variation tree proposal](taste-memory-and-portals-architecture.md). The exploration tree belongs to Dotwork. A selected house is a scoped change within a candidate. Avoid a second tree per object.

| Artist request | Smallest sufficient operation | What must survive |
|---|---|---|
| “Five directions, closer to my sketch.” | Branch from the source with adjustable reference pull and variation. Preserve the first result separately. Label generated alternatives and local filter previews accurately. | Recognizable shapes, negative space and any locked character. Rejecting a set leaves its parent intact. |
| “More like this, keep her face.” | Branch from the chosen revision. Lock the specified asset or part. | Identity, placement and approved features. If the face cannot be isolated, explain that limit. |
| “Make this house 15% bigger.” | Preview a local transform around the foundation. Commit the scoped source change on acceptance. | No image generation. Window light and chimney stay attached. The ground contact and river remain stable. |
| “Replace it with a cottage.” | Reuse an isolated asset or extract it on demand. Recover exposed background, generate only the replacement, align perspective, update its marks and verify attachments. | Preserve unrelated assets, motion and depth. Keep the original available. |
| “At this line, turn on the lights.” | Bind the existing story cue to an addressed property. | No repaint. Seeking across the cue in either direction restores the right state. |
| “Draw a current here.” | Save a local guide on the selected owner, with direction and reach. | Hiding the guide leaves its effect visible. Other owners keep their own responses. |

### What makes a local edit trustworthy

- Resolve the selection at the frame the artist pointed to. Capture its revision and map the gesture into local coordinates. If a moving subject or repeated instance is ambiguous, show the proposed target. A stale or unresolved selection must never silently widen to the whole scene.
- Before generation, distinguish what must change, what may follow it and what is locked. For example, the cottage can change, its reflection may respond and the traveler stays locked. A reflection belongs to the water even when the house supplies its light.
- Compare the candidate with its parent at matched times, seeds and camera poses. Check protected source values and asset hashes, bounds, anchors and movement. For visual comparison allow the union of old and new footprints plus declared dependencies, including revealed background. Check for seams, ghost silhouettes, missing layers and unexpected differences elsewhere.
- When an edit cannot meet its locks, retain the parent and explain why. Retry only the affected work. Keep live preview overrides temporary. Check the base revision again before promotion.

**Current gap.** Brushwork advertises selection scope in [its creative engine](../libs/rust/dotwork-server/src/exploration/engines/brushwork.rs) but does not consume the selection in generation. First make the capability truthful. Enable it for a working end-to-end operation only. A checkpoint that freezes an entire illustration is insufficient to lock one character.

## Consolidation sequence

Each step ends in a usable comparison. Keep the incumbent player available until the replacement passes for that work and host. An experiment can stop at any step.

| Step | Smallest change | Evidence required to advance |
|---|---|---|
| 0 · Preserve the reference | Retain original Rust, revised Rust and JS views. Put a reproducible comparison host and tiny synthetic fixtures under version control. Keep private artwork and generated builds local. | Run from a clean checkout. Record the book revision, build, pose source, seed, camera, time, budget and style. Compare at full density and the actual export limit. Restore missing legacy test inputs or replace them with equivalent portable fixtures. |
| 1 · Make one object editable | Use an existing book with a house, a window light and foreground grass. Preserve IDs through lowering and export. Pick, preview, accept, reopen and undo the resize. | The same visible house is selected in two poses and at both budgets. Bounds follow it. The light stays attached. A duplicate and the original remain independently editable. This needs no generative editing system. |
| 2 · Follow one current | Port local path sampling and attached stroke transforms into Rust. Start with The Bend. | Forward and reversed arrows give opposite travel through the bend. An out-of-reach bank is unchanged. A rigid 90° turn rotates both ends about the pivot. Check a wing, a rooted blade and a moving cloud. |
| 3 · Preserve relationships and turns | Evaluate visible depth and budgets after motion. Port matching, release and travel using the existing [JavaScript playback](../libs/particle-shapes/src/motion/playback.js) as the reference. | Pass Take Care, the gull story and the numerical probes below. Scrub, reverse, hold, redirect mid-turn and replay. A new roll may vary the wind. The same recorded roll repeats. |
| 4 · Preserve the finish | Compare Dots first, then the authored treatment. Transfer the proven paint controls one at a time. Test a richer curve only where it improves the image. | Review moving Sea Glass, Take Care and Gallery Oil. Match direction, pigment, subtle motion, layering and silhouettes. No extra shadows, ghosting, detached streaks or flicker. Verify a saved book on Web and Metal. |
| 5 · Try one generative edit | Replace the resized house in a private candidate. Exercise a region, an attached light, one lock and a deliberate failure. | The preservation checks pass. One promotion and undo work. A rejected or stale edit leaves the live document untouched. Expand variation UI only if this is useful. |

### Acceptance scenes to keep

| Study | What to watch |
|---|---|
| The Bend and September Wheat | Hide the arrows and lock the camera. The water follows the channel, banks stay planted, grass flexes in patches and clouds reveal the sky behind them. Reject a moving veil over stationary paint. |
| Maple, boat and gull | Trunk and hull keep their structure. Leaf clusters respond locally. Released leaves travel behind nearer actors. The hull rides the water. A hinged wing carries its paint through depth. |
| Take Care and the atom | The thread stays thin, loops through every floating orb and follows their motion. Overlapping clusters can produce simultaneous faint outward ripples. Rings turn about their own axes. Scheduled movement remains acceptable where it serves the picture. |
| Sea Glass and the waterfall | Preserve the wave silhouette while the current rises, curls, lightens and fades. Follow the tube's direction. Long falling strokes resolve into small mist and foam at impact. |
| The gull story and Wind | Preserve the [reference pairing rules](brushwork-forces-and-transitions.md). Studio Wind keeps owners separate. River may transfer eligible marks. Continuing forms retain their pigment. Traveling marks can fade. Verify story cues and per-entity overrides. |
| Butterfly and sketch studies | Protect the recognizable contours of finished art. Allow more interpretation of rough sketches. Judge the [first render](brushwork-first-render.md) separately from hand-guided studies, corrections and later rolls. |

### Affordances that cross scenes

Before switching a host, record each action as supported, dependent on the existing host, or unavailable. Preserve the current route for a supported action until the new route passes. A proposed feature stays a design test until implemented.

| Action | Check |
|---|---|
| Combine a flat sprite, a backplate, painted particles and a rigged 3D actor | Move the camera. Check parallax, occlusion and selection of each subject. A second representation of the same subject must never draw underneath it. |
| Move a soft light through depth | Highlights follow the evaluated surface and switch sides as the light moves. A rigid sphere keeps its form. Paint remains attached and the shadow is applied once. |
| Drag through paint, trigger a cue by scrolling or narrate a change to a selected part | Pointer response settles, story events replay, and the edit stays bound to the intended part. An authored gesture is distinct from temporary touch input. |
| Change a brush, scrub a knob or switch a filter during a turn | Compare trajectory, owner and arrival before and after. Preserve the current phase. Changes to the actual flow or particle membership must be explicit. |
| Reroll a single variation, cancel, branch, return to a parent or promote | Unrelated branches and the live project survive cancellation and late results. Remember a style preference only at the scope the artist chose. |
| Author an unfamiliar interaction, such as a seed leaving a pod in a gust | Run the experiment as a recipe. Verify which host can replay it and whether existing operations can express it before adding any runtime concept. |

### Small probes that catch large regressions

These are observations from the local comparison build, not an assertion that every host has the same defect.

| Probe | Observed | Required result |
|---|---|---|
| Reverse a path or move it out of reach | The Rust wave approximation produced the same trajectory. | Direction and reach change only the intended response. |
| Rotate a 40 px attached stroke about its tail by 90° | The head rotated and the stroke remained horizontal. | The pivot stays fixed and the stroke becomes vertical. |
| Switch forms at progress 0.49999 and 0.50001 | A fully visible sample jumped 280 px. | No hard midpoint swap. Match continuing paint or fade unmatched paint. |
| Swap two overlapping depths at 75% | The farther actor drew last. | Evaluate effective depth before ordering. A pick at the overlap agrees with the visible front actor. |
| Two 40,000-mark scenes, limit 65,536 | First endpoint emitted 20,000 marks with an invisible destination. | Each endpoint matches its standalone 40,000 marks. Membership changes during the turn are stable. |
| Sea Glass at the same limit | An integer stride reduced 85,077 marks to 42,539. | Use available capacity deliberately, with a stable subset that retains essential detail. Check near the capacity boundary. |

## Release and retirement

- **Compatibility.** Old books without new data still play. Version any new portable data and test missing, malformed and unsupported values. A required capability that a player lacks must be reported. Keep the last working path selectable while a feature is experimental.
- **Evidence.** Separately compare legacy instance bytes, evaluated motion and ownership, then rendered sequences. Passing a count check cannot establish visual quality. Record which implementation supplied the pose. Test exported playback without the JS scene before claiming a Rust port.
- **Performance.** Measure preparation, stepping, packing, upload, GPU and memory separately. Report median and slow frames on named devices for steady playback, a turn and a scrub. At 60 fps the whole frame gets 16.7 ms. The local Sea Glass comparison took about 22 ms before GPU work, mostly JS scene evaluation and pose packing. Start by eliminating repeated work across the boundary. Avoid sending a full pose every frame once Rust can derive it from compact inputs.
- **Verification.** Run the [comparison script](../libs/particle-shapes/checks/compare-rust.mjs) using the [build instructions](brushwork-motion-api.md#build-and-check), the focused motion and transition suites, architecture walls and repository gates in [AGENTS.md](../AGENTS.md). Keep the full particle package suite explicit. The fast gate covers a subset. A clean gate and reviewed captures are prerequisites to retiring an implementation.
- **Rollback.** Switch one capability at a time. Keep the prior reader, source revision, reference artwork and recorded inputs during evaluation. If a comparison fails, route that work back to the last supported path without rewriting the book. Retain a frozen reference after migration.

## What can wait

Leave new subjects in trusted recipes until several independent works need the same behavior and a shared implementation makes them simpler. A one-off idea can supply poses through the existing authoring path. Identify any host dependency explicitly. Preserve the option to author custom behavior without executing generated source inside a portable book.

Defer a general physics solver, universal component system, new scripting language, new Paperclip grammar, per-entity variation databases and a wholesale renderer rewrite. The first useful milestone is a single house that can be edited, replayed and undone faithfully.
