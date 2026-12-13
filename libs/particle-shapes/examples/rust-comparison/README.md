# Brushwork A/B comparison

Two synthetic works, each painted side by side by two builds of the Rust Brushwork engine. The JavaScript painter is an optional reference for the JavaScript work. It is the repeatable comparison for stage 0 of the [architecture plan](../../../../docs/brushwork-architecture.md#consolidation-sequence). It uses no private artwork.

## Run it

You need this repository with its history, `pnpm`, `rustup`, `wasm-pack` and a browser with WebGPU. The toolchain in [rust-toolchain.toml](../../../../rust-toolchain.toml) builds both engines and needs its `wasm32-unknown-unknown` target.

From the repository root:

```sh
pnpm install
bash libs/particle-shapes/examples/rust-comparison/build.sh
node libs/particle-shapes/examples/rust-comparison/serve.mjs
```

Open `http://127.0.0.1:59160/`. Pass another port to `serve.mjs` if that one is taken. The server listens on loopback only and serves a fixed list of files.

The server bundles the player and reads `fixtures.js` once, at startup. Restart it after changing either. Run `build.sh` again after changing Rust or the shaders.

## Edit layers in Hillside

Choose Hillside and **Edit layers**, or open [the layer editor](http://127.0.0.1:59160/layers). This study loads the original single-scene Hillside book into the revised Rust player. The comparison keeps its original input.

1. Click the cottage roof or select **cottage** from the list. The group includes the structure, window and smoke. Select **window** in the list to edit the light alone.
2. Set **Size** to 1.15×. Watch the base of the house and the mouth of the chimney. Drag the selection or use the arrow keys to move it. Press Enter to apply or Escape to cancel.
3. Duplicate the cottage group and move the copy. Its members have new keys and share the original paintings. Switch density while it plays to check the selection.
4. Reload the page and undo an edit. Accepted changes and history are stored in this browser for this exact source book. Use **Download book** to keep a separate JSON copy. The editor never writes to the source project.

Rust resolves a click against visible paint in the last frame. The list also reaches layers that are behind other paint. Group transforms use the root hold's position as their pivot. The editor targets the top-level holds of this one scene. It does not split paintings, edit Paperclip source or infer missing groups.

## Edit layers across the Voyage scenes

Open one scene of Voyage in the same editor.

- [Boat](http://127.0.0.1:59160/layers?work=voyage&scene=0) at `?work=voyage&scene=0`
- [Seagull](http://127.0.0.1:59160/layers?work=voyage&scene=1) at `?work=voyage&scene=1`
- [Galaxy](http://127.0.0.1:59160/layers?work=voyage&scene=2) at `?work=voyage&scene=2`

### Preview transitions

The **Transition** panel previews how the next scene arrives. It never changes the book or the edit history. **Replay** plays from the last scene you left, or from the previous scene if you have not moved. Scene 0 replays from scene 1. Replays keep the same random seed. **New gust** picks a new one. Original and Dissolve ignore strength, fade and seed. Example: [Seagull with a strong swirl](http://127.0.0.1:59160/layers?work=voyage&scene=1&transition=swirl&duration=4&strength=1.5&fade=0.45&preview=1). The link keeps the current settings. `preview=1` plays once on load unless reduced motion is on, then leaves the URL. For manual styles the duration is 1 to 10 s per turn. Paperclip timing follows the author. Strength ranges from 0 to 2 and fade from 0 to 1. A build without `setTransition` shows only **Replay** and a rebuild hint.

Choosing a scene plays one direct pair from the page you left to the page you picked, so Boat can go straight to Galaxy. Rust runs `stepBetween` from page A to page B with progress moving linearly from 0 to 1, whatever the distance between them. Scrubbing uses a separate ordered storyboard. A pair matches instances by key alone and keeps no persistent state. Instances only in A exit, and instances only in B enter. Choosing a third scene during a turn first steers to the nearer endpoint, then heads to the final scene.

The **Paperclip** style plays the transitions the book declares, for example [Boat to Galaxy](http://127.0.0.1:59160/layers?work=voyage&from=0&scene=2&transition=paperclip&preview=1). A per-instance phase wins, then its component's phase, then the destination scene's `change`, then `book.change`, each through a named preset with per-phase hold settings. Any other style picked in the panel overrides them. [passage.pc](../../../../examples/paperclip/boat-voyage/pc/passage.pc) sets the book and Galaxy changes.

```pc
render Book(title: "The passage", change: ocean.motion.wind) {
  Scene galaxy(name: "Galaxy", change: ocean.motion.loops) {
```

A component in [cast.pc](../../../../examples/paperclip/boat-voyage/pc/cast.pc) adds its own enter and exit.

```pc
transition * -> enter extends theme.motion.starlight { delay: 200ms }
transition * -> exit { kind: fade; duration: 2.6s }
```

The Rust presets cover the names the book uses. They do not yet match every JavaScript preset.

With a new build, authored Voyage opens in **Paperclip** by default. For manual controls, Wind is the fallback. The manual list starts with **Fluid wind**, the six historical wind modes: Starry Wind (`starry`), Vortices (`vortices`), Tide & Mist (`tide`), Trade Winds (`trade`), Gust & Gather (`gather`) and Still Wind (`still`). **Other styles** keeps Wind, Swirl, Loops, Dissolve and Original. The fluid modes use the same sliders, **Replay**, **New gust** and `transition` parameter, for example [Seagull in Trade Winds](http://127.0.0.1:59160/layers?work=voyage&scene=1&transition=trade&duration=4&strength=1&fade=0.45&preview=1). To compare styles fairly, leave **New gust** alone and pick each style in turn. A new pick replays at once with the same seed, unless reduced motion is on. If the engine in your build lacks a style, the note under **Replay** says so and the engine keeps its previous style. Run `build.sh` again once the runtime has it.

### Preview swirls

The collapsible **Swirls** panel, under **Transition**, lists each swirl arrow in the shown scene that the engine can retune live. It reads the compiled book: every hold, then `entities[hold.of ?? key].forms[hold.as ?? 'main'].arrows`. An arrow is listed only if it has a `swirl`, no `path`, a finite numeric `speed`, and an outer dab width: `arrow.size` must be a one-item array holding a positive finite multiplier (Paperclip `Arrow(size: [w])`). That is the only width the live runtime reads. The nested `swirl.size` is the swirl's radius, never a width, so an unsized swirl (such as the Galaxy's) gets no controls. Each row names the layer, where the swirl sits (`left`, `upper right`, `lower right`, …) and the arrow's zero-based index in the form's `arrows`. It has two sliders, each with its own accessible label. **Speed** is signed, from −0.03 to 0.03. **Width** is the dab-width multiplier, from 0.2 to 1.5. Both start at the arrow's source values. The swirl keeps its phase when you change either value, and a paused painting repaints.

These are previews only. They never touch the book, the edit history or the saved edits. A preview is kept per hold id, definition, form and arrow index: two holds of one definition are separate runtime instances and keep separate previews, while the same hold id in several scenes shares one. **Reset to source** restores each arrow's source speed and width without resetting the clock. Applying an edit, undo, redo, a density change and a reload all rebuild the engine and clear every preview. A build without `setSwirl` hides the panel.

To keep a value, edit the numeric tokens in `public namespace skyPaint` in [brushwork.pc](../../../../examples/paperclip/boat-voyage/pc/brushwork.pc). `TheSky` reads them:

```pc
public namespace skyPaint {
  public token leftSpeed = 0.005
  public token leftWidth = 0.64
  public token upperRightSpeed = 0.004
  public token upperRightWidth = 0.60
  public token lowerRightSpeed = 0.0035
  public token lowerRightWidth = 0.66
}

Arrow(reach: 0.05, size: [skyPaint.leftWidth], speed: skyPaint.leftSpeed, swirl: { at: [-0.11, -0.1275], size: 0.2, turns: 1.75 })
```

Lower speed is slower, lower width is thinner, and a negative speed turns the swirl the other way. Leave `swirl.size` (the radius) alone. Then rebuild the book and restart the server:

```sh
RUSTC_WRAPPER='' cargo run --quiet --release --manifest-path libs/rust/Cargo.toml \
  -p dotwork-paperclip --example voyage_layers > dist/brushwork-comparison/voyage.json
node libs/particle-shapes/examples/rust-comparison/serve.mjs
```

`build.sh` runs the same example and also writes the file atomically. Reload the page afterwards.

An unknown work opens the default and a bad scene number opens scene 0. The editor reads the compiled book from `dist/brushwork-comparison/voyage.json`. It says so if that file is missing. Restart `serve.mjs` after rebuilding it.

The source is [passage.pc](../../../../examples/paperclip/boat-voyage/pc/passage.pc). Its three scenes show the boat at sea, two gulls in Seagull and the galaxy above the boat. Each scene's instances are independent, and each name is unique within its scene. Every scene writes the gull as `cast.Gull her(...)`. Because the name `her` repeats, Brushwork matches those instances across scene transitions. That is the only effect of the shared name. No hero `id` token is involved.

`Gull` is a shared definition. The companion gull in Seagull is `mate`, built from the same `Gull` and kept separate from `her`. Brushwork never matches by component or display label. Older books may still set an explicit `id`, and it wins when present.

Position, size, depth and palette are local to each instance. The companion's palette is one such local override. Any state a game wants to carry across scenes belongs in its own host logic. This demo adds none.

1. Select the gull in one scene. An edit changes that appearance only.
2. Tick **All appearances** to widen the edit to every scene that holds the same name. This is an opt-in demo control. Each appearance scales and moves about its own place and size. A scene change returns the selection to the current scene alone.
3. Duplicate a hold. The copy stays in its scene with a fresh name and the shared definition.

Editing the shared `Gull` component is a separate action from editing one appearance. The editor targets top-level holds. It keeps no global actor record and saves nothing automatically to the project. Accepted edits and their history are stored in this browser for this exact source book. They do not carry over to another book. **Download book** writes the edited Book JSON. Edit `passage.pc` in Studio to change the source itself.

The demo plays the compiled book in the revised Rust player. It runs no custom scene scripts and makes no claim about other targets.

The Voyage cases are in `libs/particle-shapes/test/brushwork-layers.test.mjs`. They cover named scenes, scene-scoped edits, all appearances, per-scene groups, duplicates, capacity across transitions, history across scenes, scene location and refusal of stale identity.

## Links and run details

A link can open one moment of a comparison. For example, on the default port:

```text
http://127.0.0.1:59160/?mode=live&ref=1&budget=export&t=12.5#w=tide
```

| Part | Meaning |
|---|---|
| `#w=tide` | The work: `tide` or `native-hillside` |
| `mode` | `same` (Same book, the default), `live` (Live poses) or `control` (Parity check) |
| `ref=1` | Show the JavaScript reference |
| `budget=export` | Load both Rust views at the export limit instead of full density |
| `t=12.5` | Open paused at 12.5 s, from 0 to 36 |

Hillside is always a parity check without the reference.

**Copy comparison link** copies the current work, mode, reference, budget, time, speed and paint controls. A link restores a paused pose from those settings and the time. It does not restore the paint history built up while playing. It also does not name a build or a Git baseline, so the same link may look different against another baseline or after a rebuild.

Open **Run details** to read the work, baseline, build and book hashes, pose source, time, controls, budget and emitted marks.

## What is compared

| Side | Source |
|---|---|
| Original Rust | `libs/rust` as committed at `30f00d1dfad293b0d531dcc6e348d3057bf10094` |
| Revised Rust | `libs/rust` in your working tree, uncommitted edits included, with the `stroke-motion` feature |

`build.sh` writes them to `dist/brushwork-comparison/rust-before` and `rust-after`, each with its own shaders. Its Cargo caches are in `dist/brushwork-comparison/.cargo-target`. All of `dist/` is ignored by Git.

The works are Tide, a JavaScript scene, and Hillside, a native Rust book. Both are defined in `fixtures.js`.

### The Git baseline and a private baseline

The standalone page compares against Git `30f00d1`. A private gallery that reuses these page sources compares against its own saved original build, and labels it "Saved original". The two baselines are different builds. A result from one says nothing about the other.

## What parity means here

- **Parity check** gives both engines the same book with no authored strokes, and compares their raw instance bytes and params at the current frame. A native book is always compared this way.
- It does not compare pixels. Each side draws with the shaders of its own build.
- **Same book** and **Live poses** are visual comparisons. Revised Rust receives stroke data that Original Rust does not read.
- The JavaScript reference is a visual guide with its own brush. It is not a pixel target.

The baseline and the working tree are different code. Nothing here promises that they match. Investigate a difference before calling it a regression or an intended change.

## Budgets

The player can load both engines two ways: with room for every mark in the work, or at the export limit set in `budget.js`. Compare both. The JavaScript reference stays at full density. A work with fewer marks than the limit does not test it. Changing the limit loads the engines again, so stroke history restarts.

The page does not measure frame time. A passing comparison here is not evidence about performance.

When you record a result, note the Git revision of the working tree and whether it has edits, the work, the mode, the time, the budget and any changed paint controls. Hover an engine's name to read the start of its WASM SHA-256.

## Checks

The same two builds feed the [comparison script](../../checks/compare-rust.mjs), which runs in Node on synthetic books. For the standalone builds from `build.sh`, run:

```sh
node libs/particle-shapes/checks/compare-rust.mjs --git-30f00d1 \
  dist/brushwork-comparison/rust-before dist/brushwork-comparison/rust-after
```

Git `30f00d1` does not read a painting's per-dot `s` (scale) or `o` (opacity). With `--git-30f00d1`, which must come first:

- Both engines get the synthetic books without `s` and `o`, and their instance bytes and params must still match.
- A separate one-mark book with `s` 0.5 and `o` 0.25 must show the expected difference and no other: half the radius, and alpha 58 where the baseline writes 232.
- The authored stroke checks are unchanged.
- Book files you name after the two folders are not altered. One that uses `s` or `o` may differ.

Without the flag the check is strict: both engines get the same books with `s` and `o` included. Use that for two builds that both support them. Against the Git baseline it reports differences.

The page's **Parity check** has no such mode. It stays strict, so with the Git baseline it may show differences for a work that uses `s` or `o`.

The particle package tests are in `libs/particle-shapes/test`:

```sh
pnpm --filter @dotwork/particle-shapes test
```

To run only the comparison's JavaScript tests:

```sh
node --test libs/particle-shapes/test/rust-comparison.test.mjs \
  libs/particle-shapes/test/brushwork-layers.test.mjs \
  libs/particle-shapes/test/brushwork-comparison.test.mjs
```

Some older tests, such as `asked.test.mjs`, read pages and demos that are no longer in the tree. [with-history.sh](../../checks/with-history.sh) takes those fixtures from commit `a2b98bc`, puts them beside a copy of the current engine in a temporary folder and runs the tests there. It does not alter the project or fetch anything, so that commit must already be in your clone.

```sh
bash libs/particle-shapes/checks/with-history.sh
bash libs/particle-shapes/checks/with-history.sh asked.test.mjs
```

The first command runs all the tests, and the second runs one. The fixtures do not fix everything: the remaining older behavioral and blueprint failures are still reported.

The Rust tests and the build commands are described in the [motion API](../../../../docs/brushwork-motion-api.md#build-and-check).
