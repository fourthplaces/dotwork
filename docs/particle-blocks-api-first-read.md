# The API, read cold: what the first reader found

**Status: history.** A cold reader's report on `particle-blocks-
api.md`. What is true of the engine now: `particle-blueprint.md`.

**If you are a reviewer who has been asked to read
`particle-blocks-api.md` cold: stop here. Do not read this page until
your own report is written.** It is another reader's findings, kept
apart so that the two reads are independent.

25 November 2026. The API page has **not** been changed for any of
this yet. It is left as it was so that the second reader reads the
same page. Both reads are to be answered together.

I checked five of these against the code myself (1, 2, 3, 6 and the
missing `painted` in 9). Each held. The rest I have read and believe,
and have not run.

## The findings, the worst first

| # | Finding | Mine to answer |
|---|---|---|
| 1 | **The first piece contradicts itself.** A show not told its stroke takes "the longest brush the book says". A book whose only brush is a hill's 0.02 then caps every river at 0.02. So "a hill a fifth as long" breaks "the river as today". Two builders would split here | A plain mistake in section 16. The show's stroke must be the longest of every brush in use, counting those nobody said |
| 2 | **"One more number beside seen and here" breaks the record of the book.** The record is one number made of every prop of every dot. Add a prop and every number changes, so "every dot where it is today" cannot be checked by the record that exists. Keep it outside the props, and it cannot go "from one end over to the other" in a page turn, which only props do | The spec must say which, and how the record is then taken |
| 3 | **A frame is not "rows of numbers" on the path the real page uses.** On the graphics card, what the painter is handed is sheets on the painter's own card. A separate watercolour painter cannot read them. So a second painter gets the processor only, or a frame has two shapes. The page says neither | The largest hole in "a painter is one sum of a frame" |
| 4 | **`frame(made, taps, tick)` is not a plain sum.** A tap told no chance takes the machine's. Settings turned between taps cannot be replayed from one setting. A tap during a turn sets out from that turn, so fifty taps means rebuilding the chain or keeping hidden state. Ticks must be whole, and the Rust sketch invites parts of one | My own doubt, confirmed and made worse |
| 5 | **The language cannot say the real book without rules it does not give.** The maple needs two moves in a fixed order. Three hill lines each saying "all" each claim every dot, where today a dot goes to the nearest line that reaches it. `behind` is two different things (a wing's lag, by distance; a leaf's stringing, by chance). `sway.far` is three different measures (an angle, a distance, a slide), and the numbers I put in by hand were wrong. The twinkle as a life alone drops its small run. The clouds' slide, moved into a scene, is said twice and may disagree. `only`, `still`, `swell`, `bulge` have no stated place | The language is not yet a language. It is a good list of words |
| 6 | **"None means the whole thing" is a trap.** Today a line with no reach takes every dot. Forget `"dots"` and the river becomes one stiff thing carried along a line, with no refusal. And nine pairs of words are allowed by the tables and mean nothing together, none said to be refused | The default should be the common case |
| 7 | **Watercolour, as an engineer.** "Each depth a wash of its own" is not possible: depth is a different number for every dot, and what is painted over what is by row order, with "on" and "under" overriding depth. Stateless, the pooled edges move with the dots every tick: it will boil. And the cost is an offscreen layer for each thing, three passes, 120 times a second. Six more things a frame does not say: painting order, the page's measure, the rate, the brush's angle, a steady seed for each dot, and that a travelling dot belongs to two things | The sketch promised more than a frame can give |
| 8 | **Rust.** Words not kept yet are lost when a book reads clean. What was made is filled in as it goes, so `&Made` is not enough. Sums kept to seven digits will not match JavaScript's, so the record of the book cannot be shared between the two. Five types are named and not defined. A scene is not above an entity, so "the nearest said" between them means nothing | "It translates" was too easy |
| 9 | **The JavaScript example is wrong on a 60 Hz screen** (it would run at half speed), and leaves out what a real page needs: how many dots a screen can draw, making the scenes ahead with progress, letting go of memory, the painter's own settings, how long a dot takes to come. Collecting every slip is new work: today the first one stops it. The painting example omits a number the engine needs | The "whole of using it" was not the whole |
| 10 | **The editor claim does not hold.** One palette and one share of dots are settled for the whole book, so changing one painting shifts dots everywhere. Only changing a brush is plausibly cheap | Overclaimed |
| 11 | **More ambiguity in the first piece.** "Each of the boat's dots is a dot" against "a dot that leaves the boat is drawn out". One stroke length and one count of places are shared by all dots today: is a shorter brush cut short, or drawn through fewer places? "Carried" is never defined | Section 16 is not yet fit for two builders |
| 12 | **Ergonomics.** `dots` would mean three things. `stroke` already means two, and `brush` would sit beside them. And `tempo` is my word: he asked for things to move slowly, not for that | Names |

## What held

- A frame's names match what the strokes hand on.
- The default brush, a tenth of a second, matches the show's stroke.
- The show's calls and what it may be told exist as written.
- The river, the galaxy, the fireflies, the boat and the wings'
  pivots do translate into the new words.
- A timing curve as a name or four numbers is already so.
- Chance is whole-number arithmetic, and would be the same in Rust.

## What I make of it

- **The style is right and the page is not ready.** Data in, sums
  out, a painter on a frame: none of that was challenged. What was
  challenged is that I wrote it as finished.
- **The first piece is not fit to hand to two builders.** Findings 1,
  2 and 11 are each a place they would build different things.
- **Three of my own claims fell:** that `frame` is one plain sum,
  that an editor can make again cheaply, and that watercolour needs
  only a frame.
- **Nothing should be built from the API page as it stands.**
