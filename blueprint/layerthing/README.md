# LayerThing rebuild blueprint

The compatibility target is the native macOS LayerThing application at [fourthplaces/layerthing, revision 7961c57](https://github.com/fourthplaces/layerthing/tree/7961c57ccecbf1014043a8b7dd79df0dfb255835). A designer and a connected client edit the same board. The designer operates the original AppKit window. The client uses the command socket, CLI or MCP. Both see the same selection, activity, dial values and rendered canvases.

## Reference material

| To find | Read |
| --- | --- |
| Board, look and graph formats, legacy aliases, wire protocol, Metal buffers and browser bridge | [Format and platform contract](reference/docs/CONTRACT.md) |
| Every command, required and optional parameters, result semantics and MCP annotations | [Contract table](reference/docs/CONTRACT.md#commands) and [28 command schemas captured from the reference CLI](commands.json) |
| Window layout, menus, gestures, keyboard shortcuts, printing, application settings and help | [Designer help](reference/docs/HELP.md) and [original UI file digests](preserved-ui.sha256) |
| Swift types and methods used at the presentation and runtime boundary | [Declaration inventory from the pinned revision](swift-interface.txt) |
| Standalone browser export's Dials panel, including its light and dark appearances and state controls | [Original panel styling, markup and interactions](standalone-panel.js.txt) |
| Simultaneous designer and client edits, focus, holds, locks, undo, revert and activity | [Collaboration](reference/docs/COLLABORATION.md) |
| Offline rendering, web and Metal export contents, output ownership | [Export contract](reference/docs/EXPORT.md) |
| Live reload, canvas clocks, freeze scheduling, graph and model observation | [Subsystem map](reference/docs/ARCHITECTURE.md) and [Dotwork integration plan, section 3](../../docs/unified-engine-and-designers-plan.md#3-layerthing-homework--complete-subsystem-reference--invariants) |
| Five example looks, two pages, eleven configured canvases, reusable shaders and browser helpers | [Example board and look descriptions](reference/examples/README.md) and [spice drawer](reference/Spices/README.md) |
| App icon, document badge, document type and bundle identity | [App resources](reference/App/Resources/) and [Info.plist](reference/App/Info.plist) |
| Product decisions, terminology, design requests and proposed features | [Scope](reference/docs/SCOPE.md), [terminology](reference/docs/NOUNS.md), [look development](reference/docs/LOOKDEV.md), [system](reference/docs/SYSTEM.md) and [roadmap](reference/ROADMAP.md) |

The reference directory keeps the original tests, fixtures, documentation and visual resources together. [SHA-256 digests](upstream-files.sha256) identify all 238 tracked upstream files. Paths in both digest files are relative to the LayerThing project root. In a preserved upstream checkout, run `shasum -a 256 -c /absolute/path/to/blueprint/layerthing/upstream-files.sha256`. In the rebuilt app directory, use `preserved-ui.sha256` to check the original Swift presentation files. The digests in both files are the originals and are never updated for rebuild patches.

### Documented patches to preserved files

Run the checksum check from the rebuilt app directory. It reports 37 of the 43 files as `OK`. Six files differ from upstream. Two contain the compatibility patches below, and four implement the sidebar and inspector redesign. [Rebuilt app directory](../../designers/layerthing-macos/)

```sh
shasum -a 256 -c ../../blueprint/layerthing/preserved-ui.sha256
```

**BoardViewController.swift** wraps `boardView.zoom` in `Double(...)` to resolve an ambiguous multiplication on Swift 6.2.4. Removing the conversion in the output stream reproduces the original digest `9cb7a649dc274a17e0ef804e4799012756673c4bfa9d3b8e456f1fa588caaaae`.

```sh
sed '334s/Double(boardView\.zoom)/boardView.zoom/' App/Sources/Board/BoardViewController.swift | shasum -a 256
```

**CanvasHosting.swift** adds `triggerDidFire(_:)` and its default implementation. After the model pushes the dial values, `WebCanvasHost` forwards each trigger to the page. The Metal host reads the last input time from the model and uses the empty default. Removing the two additions in the output stream reproduces the original digest `b4ea64b9902d575df8b5e8f6cee4b1cb6da80815ca2163fbe571dfab5cf312d9`.

```sh
sed -e '18,20d' -e '60,61d' App/Sources/Canvas/CanvasHosting.swift | shasum -a 256
```

### Sidebar and inspector

The original rebuild retained the upstream presentation. A subsequent design change updated four files to align the two sidebars. `Sidebar/CanvasSidebar.swift` controls the list headings, selected canvas name, and metadata at narrow widths. In `Panel/`, `DialsViewController.swift` lays out the inspector, `PanelControls.swift` defines the surface and section styles, and `PanelSections.swift` lays out the title, disclosure, and state controls.

Run this command from the rebuilt app directory to review the visual changes against the merged rebuild. All four files at `35c7365` match their original pinned digests.

```sh
git diff 35c7365 HEAD -- App/Sources/Sidebar/CanvasSidebar.swift App/Sources/Panel/DialsViewController.swift App/Sources/Panel/PanelControls.swift App/Sources/Panel/PanelSections.swift
```

## Acceptance checks

| Surface | What a compatible build must do | Evidence |
| --- | --- | --- |
| Documents and pages | Open an existing board, restore its selected page and viewports, edit and autosave, save elsewhere with usable relative look paths, and reopen with per-canvas overrides and unknown fields intact. | [App tests](reference/App/Tests/), [file-format tests](reference/Engine/Tests/LayerThingEngineTests/BoardFileTests.swift) |
| Native window | Preserve tabs, sidebar ordering and badges, graph toggle, two drawer tabs, Dials pane, shortcuts, accessibility actions and restoration. | [Original UI digests](preserved-ui.sha256), [shell and interaction tests](reference/App/Tests/) |
| Live editing | Add, move, resize, duplicate, select, reorder, close and undo canvases. Keep edits from stealing focus. Apply locks, held values, state-driven values, deferred sets, roll, reset and activity inverses to the correct canvas. | [Collaboration](reference/docs/COLLABORATION.md), [model and protocol tests](reference/App/Tests/) |
| Dial and state evaluation | Match canonical values for clamping, typed inputs, interrupted transitions, blends, easing and simultaneous layers in both native and browser hosts. | [Engine tests](reference/Engine/Tests/LayerThingEngineTests/), [JavaScriptCore vectors and runner](reference/Bridge/) |
| Canvas hosts | Render real Metal, WebGL and HTML outputs. Resolve look-local spices first. Preserve the last good picture after an error, bound live web views, restore frozen canvases, reload edited files, print and capture the canvas at its own pixel size. | [Host and scheduling tests](reference/App/Tests/), [Metal render goldens](reference/Engine/Tests/LayerThingEngineTests/RenderGolden/) |
| Control and export | Serve all 28 commands through the control socket, expose corresponding MCP tools, preserve CLI exit codes, validate look folders, render PNGs and export independently usable web and Metal folders. | [Command schemas](commands.json), [CLI, MCP, render and export tests](reference/Engine/Tests/LayerThingEngineTests/) |

The pinned revision passed 205 app tests in 37 suites, 127 Swift package tests and 8,926 JavaScriptCore vector checks on December 3, 2026, using Xcode 26.6 on Apple Silicon. The [end-to-end runner](../../designers/layerthing-macos/scripts/check_end_to_end.py) also passed its 24 sections on that revision, including real Metal and web frames, file watching, export, board reopening and an MCP screenshot.

For an end-to-end check, build with `AGENT_NAME=dotwork`, open a temporary copy of the example board in the agent app with its own socket, change a dial through the release CLI, capture Metal and web frames, then save and reopen the board. Compare the reopened values and PNG dimensions with the original inputs. A pass on the reference build records the baseline. Run the same checks against the replacement binary to establish rebuild parity.

## Rebuild verification

The [native project](../../designers/layerthing-macos/) builds the macOS app and release CLI. On December 3, 2026, its 205 AppKit tests and 128 engine tests passed. The engine suite includes a [native comparison](../../designers/layerthing-macos/Engine/Tests/LayerThingEngineTests/NativeVectorParityTests.swift) against the reference state vectors. JavaScriptCore passed all 8,926 bridge checks.

The live app passed all 24 end-to-end sections on three consecutive independent runs. Each run used a new board copy and a private socket. The Specks, Tide and Screen offline renders matched the reference PNGs byte for byte at 160 × 120 pixels and 0.5 seconds. In a browser, the exported Poster displayed its Dials panel, honored the three-column URL override, and changed its first word from LOOK to TURN on a tap. At the time of those runs, all 43 Swift presentation files matched their original digests. Subsequent changes are documented above.
