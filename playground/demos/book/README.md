# The gull's book

**`the-gull.json` is the book.** It is the one source. Edit it by
hand, or have an AI or a tool write it. Nothing else writes it.

It lists its paintings (`paintings`: for each group, the file it is in
and the name its script leaves). `read.js`, beside it, reads it and
those files, in a page or in node, and hands the engine the rest of
the book and its paintings by name. The engine holds the book to its
list of words (`packages/particle-engine/src/said.js`): a word it does
not know is refused by name, with where it was said.

`index.html` shows the book.

## Where it came from

It was first written by a script from the book made for the older
engine (`playground/demos/spread/book.js`, `spread/cast.js`, and the painted
places in `playground/demos/layers/`). The script was
`from-the-older-book.mjs`. It ran again over the file each time, so a
change made by hand was lost.

It was retired on 25 November 2026, so that a change to the
illustration is one edit to one file. It is in the history, last at
commit `98d9741`, for anyone who wants to see where a word came from.

## What that script decided, which the file now simply says

Four things in the file's numbers are not the older book's. Each was
decided on 25 November 2026, and each is in
`docs/particle-ledger.md`.

| In the file | What was decided | Why |
|---|---|---|
| Every `speed`, and the clouds' `slide` | Each is the older book's, divided by how far back its layer stood, to four figures | The older engine ran far paint slower, as a camera would. The new one has no camera, so the book says the pace that is seen |
| The first point of each leaf's line | It is before all of the leaf's paint, back along the way the line first goes | Paint before the start of a line stays where it was painted. With the line begun at the leaf's middle, two of a leaf's three dots never fell |
| The last point of each leaf's line | It is where the line leaves the bottom of the page | The older line ran a dozen leaf-heights down, so a leaf was out of sight a third of the time |
| `"dots": 60` on each leaf | A leaf has a dot count of its own | By its size alone a leaf was three dots among thousands |

## How to change it, and know what changed

1. Edit `the-gull.json`.
2. From `packages/particle-engine/`, run the tests:

```bash
node --test test/*.test.mjs
```

3. One test holds the book as it was, dot for dot
   (`test/said.test.mjs`). If you meant to move a dot, it will say
   no. Take the record afresh, and say in that test what moved:

```bash
node test/as-it-was.mjs
```

## The water's brush (25 November)

The river and the three waves say `"brush": 0.3`: their paint leaves
a streak three tenths of a second long. Everything else says none,
and has a tenth. Craig: "all water". To change it, change that one
number on each of the four, then retake the record as above.

## The clouds go round (28 November)

The clouds say `"runs": { "by": [-1.18182, 0], "speed": 0.00564015,
"round": true }`. The run is a stretch about their middle, 1.18 of
their own width, going left; `speed` is so much of their width a
second; and with `round` every dot begins where it was painted, so
the clouds go round whole. They say `"brush": 0`: their dots are
their own now, and would otherwise leave a streak. (Before, a word of its own, `slide`,
which is gone.)

## The waves go to and fro (25 November)

On the two sea pages each wave says a motion of its own:
`"effects": [{ "move": [far, 0], "duration": 6, "returns": true }]`
(first said with `"yoyo": true`, and each wave's `at` set half its
move to the left by hand; since 28 November a motion goes about where
the thing stands, so each `at` is the middle again),
with `far` 0.15, 0.3 and 0.5 for the far, middle and near wave
(first 0.03, 0.06 and 0.1; Craig: "can you increase to and fro", then
"More"). Each wave's `at` is set half its move to the left, so that it
goes as far to one side of the middle as to the other and its edge
stays out of sight. One
duration, so they turn together; the near one goes farthest. Craig:
"just change the speed of it so it has the effect of near and far."
To change it, change those numbers on both pages, then retake the
record as above.

