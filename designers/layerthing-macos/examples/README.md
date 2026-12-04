# Examples

Five small looks that show what the app does. Open `examples.layerthing` to see
them all on one board. The tests load, check and export every one, so keep them
small.

| Look | Draws with | Shows |
|---|---|---|
| `pop/` | WebGL2 in a web canvas | The bridge: dials, states run in a browser, a tap, spices through `lt.spice` |
| `specks/` | Metal | The Metal calling convention at its smallest: every dial type a shader reads, one spice |
| `tide/` | Metal | Motion from states: a loop that never ends, a tap, and a scroll input, on three layers at once. A node view in `graph.json` |
| `screen/` | Metal | A print built from spices: halftone screens, paper, inks as films. Sized in paper pixels, so it prints the same at any canvas size |
| `poster/` | HTML and CSS in a web canvas | A web canvas is a whole web page, not only a shader. Dials drive layout and type; a tap swaps the words |

## The board

`examples.layerthing` has two pages.

- **Looks:** all five, side by side.
- **One look, six rolls:** Screen six times, each canvas with its own dial values
  and size, one with two dials locked. A board stores those per canvas; the look
  itself is not copied.

## Things to try

- Turn a dial, or drag a number dial's name sideways.
- Press Roll. Dials land inside their sweet spots; locked ones stay.
- Click Tide, or press Trigger beside Tap in the Dials pane, then move Scroll.
- Press Option-Command-G on Tide or Screen to see the node view.
- Edit `tide/outputs/metal/look.metal` and save. The canvas reloads by itself.
- From a terminal: `layerthing render examples/screen --out screen.png`, or
  `layerthing export examples/poster --output web --to /tmp/poster`.
- Ask Claude, with the MCP connected, to roll Screen until it likes one.
