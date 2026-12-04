# LayerThing Help

## The window

Each board (a `.layerthing` file) opens as a tab of one window; Window ▸ Move Tab to New Window pulls one out, and Settings can open boards in separate windows. A board groups its canvases into pages; one page shows at a time, and only its canvases are drawn. A board saves itself a moment after each change, and it keeps where you were looking, so panning and zooming change the file too.

| Pane | Where | What it does |
|---|---|---|
| Sidebar | Left | Pages on top: click one to show it, double-click to rename, drag to reorder, + for a new one. Under them, the canvases on the showing page: click one to select it and bring it into view, double-click to zoom to it, drag to change which draws on top. |
| Board | Middle | The canvases, each a live web page or Metal renderer at its own size. Drag to move a canvas; scroll or Space-drag to pan; pinch, or scroll with ⌘ or ⌃ held, to zoom. Control-click a canvas for its menu. |
| Drawer | Under the board | Two tabs: Activity (who changed what; Revert puts it back), Log (page and load messages; show All or only Errors). |
| Dials | Right | The selected canvas's dials, inputs and states. Roll, Reset, lock a dial, or type a value. Drag a number dial's name sideways to change it (⇧ coarse, ⌥ fine). |

Add canvases from Canvas ▸ Add Look… (a folder with a `look.json`; one canvas per output) or Canvas ▸ Add Web Page… (a web address, a dev server such as `localhost:5173`, or an HTML file).

## Shortcuts

| Keys | Does |
|---|---|
| ⌃⌘S | Show or hide the sidebar |
| ⌃⌘I | Show or hide the dials |
| ⇧⌘Y | Show or hide the drawer |
| ⌥⌘G | Show the selected canvas's graph in place of the board (its dials as nodes, from the look's graph.json or its dial groups); again shows the board |
| ⌥⌘A, ⌥⌘L | Open the drawer on Activity or Log; again closes it |
| ⇧⌘N | New page |
| ⌥⌘↑, ⌥⌘↓ | Show the previous or next page |
| ⌘D | Duplicate the selected canvas |
| ⌘E | Save the selected canvas as a PNG |
| ⌘P | Print the selected canvas, fitted to one sheet |
| ⇧⌘L | Lock every dial of the selected canvas, or unlock them all |
| ⌘, | Settings |
| ⌘+, ⌘− | Zoom in, zoom out |
| ⌘1 | Zoom to fit every canvas on the page |
| ⌘2 | Zoom to the selected canvas |
| ⌘0 | Actual size (100%) |
| ⌘R | Reload the selected canvas |
| ⇧⌘R | Roll the selected canvas's dials |
| ⌥⌘R | Reset the selected canvas's dials |
| Tab, ⇧Tab | Select the next or previous canvas (board focused) |
| Arrow keys | Move the selected canvas 1 pixel; with ⇧, 10 (board focused) |
| Delete | Close the selected canvas (board or sidebar focused); ⌘Z brings it back |
| Esc | Cancel a canvas drag, else clear the selection |
| ⌘? | Open this help |

## How Claude connects

LayerThing listens on a socket at `~/Library/Application Support/LayerThing/control.sock`. Claude talks to it through the `layerthing` command-line tool: `layerthing mcp` is the MCP server named in the repo's `.mcp.json`, and `layerthing call <command> '<json>'` sends one command. If LayerThing isn't running, the tool opens it in the background.

Only one LayerThing can hold the socket. When this one can't, the window's subtitle says why and what to do; LayerThing keeps trying and connects once the socket is free.

Claude's changes show in Activity, marked as Claude's, and undo like your own. A dial you're dragging is never changed under you: Claude's value waits until you let go.

The full command list is in `docs/CONTRACT.md`.
