# LayerThing for macOS

LayerThing opens a board of live Metal and web canvases. Use the native Dials pane to edit a look while another client works on the same board through the CLI or MCP. The [designer help](docs/HELP.md) lists gestures, menus and shortcuts. The [rebuild blueprint](../../blueprint/layerthing/) contains the pinned contracts and compatibility fixtures.

## Build and test

Run these commands in this directory on macOS 26 with Xcode and XcodeGen installed.

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
export AGENT_NAME=dotwork
make agent-verify
/System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc -m Bridge/states.test.js
python3 scripts/check_end_to_end.py --agent-name dotwork
```

The debug app is at `build/DerivedData/dotwork/Build/Products/Debug/LayerThing.app`. The release CLI is at `Engine/.build/release/layerthing`. The end-to-end check drives that app through a private socket using a temporary copy of the example board. It exercises live reload, captures Metal and web frames, saves and reopens the board, and calls the MCP tools.

## Try the example board

Open [examples.layerthing](examples/examples.layerthing) in the app. The first page contains Pop, Specks, Tide, Screen and Poster. The second page shows six configurations of Screen. To experiment and retain the supplied board, copy the entire `examples` directory before opening it. Board edits autosave, and the relative paths point to the look folders next to the board.

Open the [Currents demo board](demos/currents/currents.layerthing) to try the animated study of Tame Impala’s album cover. The three canvases show Currents Classic, Cyan Wake and Amber Dusk. Use **Stir / Calm** in the States pane to change the wake, or adjust the camera, flow and palette in Dials.

```sh
Engine/.build/release/layerthing check examples/tide
Engine/.build/release/layerthing commands --json
```

The [format and command contract](docs/CONTRACT.md) describes existing board files, the web bridge and the control socket. The [export guide](docs/EXPORT.md) covers offline renders and self-contained web and Metal exports.
