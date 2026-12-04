# LayerThing for macOS

LayerThing opens a board of live Metal and web canvases. Use the native Dials pane to edit a look while another client works on the same board through the CLI or MCP. The [designer help](docs/HELP.md) lists gestures, menus and shortcuts. The [rebuild blueprint](../../blueprint/layerthing/) contains the pinned contracts and compatibility fixtures. The canvas list and Dials inspector share section typography, inset separators, and rounded surfaces. The blueprint records the four files used for this visual update and the two earlier compatibility patches. [UI changes and original checksums](../../blueprint/layerthing/README.md#documented-patches-to-preserved-files).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/designer-dark.webp">
  <img src="docs/images/designer-light.webp" alt="Currents open in LayerThing, with canvas navigation on the left and the Dials inspector on the right.">
</picture>

## Build and test

Run these commands in this directory on macOS 26 with Xcode and XcodeGen installed.

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
export AGENT_NAME=dotwork
make agent-verify
/System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc -m Bridge/states.test.js
/System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc -m Bridge/trigger.test.js
python3 scripts/check_end_to_end.py --agent-name dotwork
```

The debug app is at `build/DerivedData/dotwork/Build/Products/Debug/LayerThing.app`. The release CLI is at `Engine/.build/release/layerthing`. The end-to-end check drives that app through a private socket using a temporary copy of the example board. It exercises live reload, captures Metal and web frames, saves and reopens the board, and calls the MCP tools.

## Try the example board

Open [examples.layerthing](examples/examples.layerthing) in the app. The first page contains Pop, Specks, Tide, Screen and Poster. The second page shows six configurations of Screen. To experiment and retain the supplied board, copy the entire `examples` directory before opening it. Board edits autosave, and the relative paths point to the look folders next to the board.

Open the [Currents demo board](demos/currents/currents.layerthing) to try the animated study of Tame Impala’s album cover. The three canvases show Currents Classic, Cyan Wake and Amber Dusk, drawn natively in Metal by Dotwork’s compiled `currents-wgsl` shader, and the water drifts continuously. The look keeps its web output for older boards that ask for it and for browser export. Use **Stir / Calm** in the States pane to change the wake, or adjust the camera, flow and palette in Dials.

```sh
Engine/.build/release/layerthing check examples/tide
Engine/.build/release/layerthing commands --json
```

The [format and command contract](docs/CONTRACT.md) describes existing board files, the web bridge and the control socket. The [export guide](docs/EXPORT.md) covers offline renders and self-contained web and Metal exports.

The Currents shader comes from Dotwork's pinned Naga outputs in `packages/render-host/assets/compiled/currents-wgsl`. Run `python3 scripts/sync_currents_shader.py` to check that the native Metal spice and the exported web GLSL still match those outputs. The check makes no changes. Run it with `--write` to regenerate both files. The Metal copy has only a few mechanical changes: helper address spaces, removal of the generated entry points, and one negated `dfdy` for parity with WebGL. The script fails if the compiler output's shape changes. Swift currently owns the state and the uniform packing (`look.metal` maps `LTFrame` and `LTDials` into the generated structs), and the native app only consumes Naga's outputs. LayerThing has no runtime FFI to the Rust engine until that engine is published separately.

## Run Currents on iPhone or iPad

Run `xcodegen generate` in this directory, open `LayerThing.xcodeproj`, select the **LayerThingPlayer** scheme and run it on an iOS 26 simulator or device. For physical hardware, select your development team for the player target in Xcode.

The player embeds Currents in an `MTKView` and shares its Metal pipeline with the Mac designer. Adjust **Flow angle**, **Wake**, **Lines**, or **Ball size** with the rotary controls. Tap the artwork to switch between stirred and calm water. Choose **Run benchmark** to measure frame submission intervals and drawable resolution after a one-second warm-up and a five-second sample. Simulator measurements reflect the host Mac’s GPU.
