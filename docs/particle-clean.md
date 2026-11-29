# The new engine, made whole: the plan

**Status: history.** The plan by which the engine was made whole on 24
November. Done. What is true of the engine now: `particle-
blueprint.md`.

24 November. Written at Craig's word:

> "I keep on asking to clean it, and you keep on giving me the same
> response. I wanted to clean it completely. Stop until it's done.
> Let's write down a plan. I'm going to mark down everything that's not
> clean. And then what I want to do is audit to make sure that
> everything structurally holds together. One thing leads to the next.
> Everything can be clean, and that doesn't point to something deeper.
> Thing that I want to know is with everything that is there, does that
> point to something deeper?"

**How this page was made.** Not from what I remembered. Three readers
each read one part cold and in full, were told to leave nothing out,
and were asked at the end whether their findings shared a cause. They
were not told what I thought. One read the engine's eight files. One
read everything around it: pages, tests, measuring scripts, how it is
loaded, where it lives. One traced what it stands on. I checked the
record for every decision about how the engine is put together.

Each finding has a number and a place in the code. A box is ticked
`[x]` when it is mended and checked. `[~]` means looked at and left as
it is, with the reason in section 6. `[ ]` means not done.

---

## 1. What it all points to

Yes, to one thing.

**The engine is a clean middle with no ends.**

The three layers (what is held, a change, the strokes) are sound, and
a test fails if one asks another for anything not written down. But
the engine was grown as an experiment inside a demo. It was never made
into one thing. So it is missing three things, and nearly every
finding below is one of them.

| | What is missing | How it shows |
|---|---|---|
| **A top** | Nobody owns what is shown, and when | It lives in the script of `book.html`. Pages, tests and measuring scripts write it out by hand: seven copies, and they differ |
| **A bottom** | It has no scene source of its own | It reads its scenes through the old engine's scene file. That file is not a format being read: 93 in a hundred of its code runs on every page, and it is 44 to 59 in a hundred of every tick. It is the old engine's first half, still running |
| **An edge** | It is not a thing with a place | No folder of its own, no list of its files, no package, no one way to load it. Five ways of loading, from a list written in five places. Its tests live in the old engine's package |

**Why every clean-up turned up more.** Each time I cleaned inside the
middle. The dirt is at the ends, and each pass uncovered a little more
of them.

**Your own record already says there are four owners**, not three
(ledger 2.1): the drawing, the dots moving, the scene that holds them,
and "the story's timing". The new engine was built with three.

### And a second thing, about how I cleaned

The reader of the engine's insides named it, and it is right.

**My cleaning was passes over layout and comments, held by tests that
read text.** A test that counts line widths, or looks for banned
words, cannot see how the parts are wired or what is written twice.
So wiring and repetition were never looked at, and more turned up
each time. And the passes left marks of their own:

- Tables in comments with their columns collapsed, and headings glued
  to the line before, where my tool re-wrapped them (I103, I104).
- Code bent round a banned word: `Math.floor(v + 0.5)` where the
  honest word is "round", because a test bans words that begin
  "round" (I102).
- A list of what a thing may say, in prose, whose test watches three
  of the five things that read it (I62).

So the plan does not clean by another pass. It gives the engine its
ends, and it replaces tests that read words with tests that look at
what a file takes from which other file.

---

## 2. Does one thing lead to the next?

The chain from the book's words to the picture on the screen. For each
link: who hands what to whom, whether that is written down in one
place, and whether it holds.

| # | Link | Whose it is now | Written down? | Holds? |
|---|---|---|---|---|
| 1 | The book as written, its cast, its paintings | Kept as they are, by your decision (ledger 2.7) | Yes, in those files | Yes. A missing file fails far from where it is missing |
| 2 | A scene as written, made into what a scene holds: entities, shapes, a lens | **The old engine's file** (`layers.js`) | **No.** It has to be traced | It works. But what comes out is shaped for the old engine: its camera, its change of scene |
| 3 | What a scene holds, made into points with names | The top layer (`held.js`) | Yes (`particle-top-layer.md`, tests) | Yes, on its upper side. Its lower side follows the old engine call for call |
| 4 | Points, made into rows of dots | `picture.js` | Yes ("WHAT CAN BE ASKED") | Yes |
| 5 | Two pictures, made into a change | `whole.js`, `rivers.js`, `transition.js` | Yes | Yes. But which dots are "the same dot" rests on a name made by link 2 for another purpose |
| 6 | Any such thing, made into strokes | `strokes.js` | Yes | Yes |
| 7 | Strokes, drawn | `painter.js` | In two file headers | Held only by a page that builds its input by hand. A change in what the strokes hand on would be caught by neither side |
| 8 | **What is shown at a tick** | **A page** (`book.html`) | **No** | Only on that page. Seven copies elsewhere |
| 9 | **What a tick is**: ticks against seconds, keeping time with the world | **A page** | **No** | Converted in five places that must agree |
| 10 | **A page turn as you judged it** | **A page's sliders** | **No.** The engine's own defaults are other numbers | Four hand-made copies, which disagree |
| 11 | Putting the engine together | Every page, test and script, by hand | No | By hand, today |

**So:** links 3 to 6 hold and are written down. That is the clean
middle. Link 2 is the missing bottom. Links 8 to 10 are the missing
top. Link 11 is the missing edge. Link 7 is held too loosely.

---

## 3. Everything that is not clean

Grouped by which missing thing it belongs to. **T**: the top. **B**:
the bottom. **E**: the edge. **I**: inside the eight files. **W**:
words that no longer say what is true.

Paths are under `playground/demos/` unless they begin `packages/`.

### T. The top: what is shown, and a page turn as judged

- [x] **T1. The fourth owner is a page's script.** `transition-room/book.html` 240-262 (what is shown, the tick, whether it is going), 269-298 (the tap), 442-455 (one tick a picture, ticks passed over, letting a change go), 464-471 (stepping, going back). No engine file has any of it.
- [x] **T2. Written by hand seven times, and the copies differ.** `book.html`; `transition-room/index.html` 155-174 and 225-248 (by another rule); `packages/particle-game/measure/swap.mjs` 17-28; `measure/cost.mjs` 62-77 (never lets go); `measure/follows.mjs` 73-74 (never lets go); `test/whole.test.mjs`, twice.
- [x] **T3. Tests test the page by copying it.** No test runs `book.html`'s script. A fault in the page's own swap would pass every test.
- [x] **T4. How a page turn is made is written four times, and they disagree.** `book.html` 278-293; `measure/book.mjs` 67-82 (says "as the book's page makes it", but always the first river, and another "comes"); `transition-room/rivers.html` 129-140; `whole.test.mjs`, six by hand.
- [x] **T5. The settings you judged are not the engine's defaults.** `whole.js` has shows 1, comes 60 ticks, 360 ticks, no pacing. What you judged (shows 0.1, a window of 5 s, a stroke of 12, gusts 0.5) is in `book.html`, twice: the sliders' values (142-147) and the script (240, 246-249). The script's copies are dead: each slider overwrites them at load.
- [x] **T6. "A river only if both ends have 12 dots or more" is in three callers**, not the engine. `book.html` 289-290, `rivers.html` 136-137, `measure/book.mjs` 78-79. No test holds it.
- [x] **T7. "Every tap another chance" is page code.** `book.html` 276-277; `rivers.html` 115, 169.
- [ ] **T8. Ticks and seconds are converted in the page, in five places that must agree.** `book.html` 198-216, 226, 246, 286, 328, 444-445. The change counts "comes" in ticks; the picture counts its own "comes" in seconds.
- [x] **T9. How many dots a book has at a size is page code**, copied from the old stage, and other numbers everywhere. `book.html` 221-229; `rivers.html` 110-113; `measure/book.mjs` 63-64; `whole.test.mjs` 1228, 1816; `held.test.mjs` 500-501; `picture.js` 157-158.
- [x] **T10. `?budget=` alone breaks the page.** `book.html` 227 takes it without changing the amount. With `?budget=6000` the page stops at "making the scenes of the book" with an error.
- [x] **T11. "Every scene is made before the first is shown"** is something each caller must know. `book.html` does it; `cost.mjs` does it by hand; `rivers.html` does not.
- [ ] **T12. A page tells a change from a scene by `began !== undefined`**, eight times. `book.html` 257, 260, 396, 473; `index.html` 162, 166, 170; `swap.mjs` 25.
- [x] **T13. The window has two controls that do not know of each other.** The slider (`book.html` 142, 326-331) and the `[` `]` keys (475-476). After two `]` the page says 360 ticks and the slider still says 5.0.
- [ ] **T14. The page's handle for measuring is used by nothing.** `window.room` (`book.html` 478-514, `rivers.html` 179-185), `window.found` (`painter-test.html` 263).
- [ ] **T15. The picture's space (2.4 by 1.8) is written three times**, and another once. `painter.js` 16; `book.html` 223; `painter-test.html` 87; `index.html` 191 uses 2.6 by 1.8.

### B. The bottom: what it stands on

- [x] **B1. The seam is written nowhere.** What the engine takes from the scene files has to be traced: two functions of `layersFile`, three fields of a scene, three of a frame, thirteen of a shape, and five conventions said only in two comments of `particle-game/layers.js` (411, 427).
- [x] **B2. What it is handed is not the scene as written.** It is what `layers.js` makes "for the game" (its own words, 493, 529): a bundle of functions whose order of calling is the old engine's step loop. `held.js` follows it call for call.
- [x] **B3. The spread by depth is put on, taken off, put on and taken off.** `layers.js` 320 puts it on for the old camera; `layers.js` 532 takes it off; `held.js` 325-327 puts it on; `picture.js` 107-109 takes it off. A picture's place equals the place with no spread at all, to 2 in ten million.
- [x] **B4. "Painted behind" is worked out every tick and nobody reads it.** `layers.js` 298; kept by `held.js` as `BACK` (60, 360); taken by nothing. 50,079 calls a tick on the turn from page 8 to 9.
- [x] **B5. "Where its entity stands" is the old engine's, and does nothing here.** `layers.js` 531-532, 312. A top layer holds one scene, so its entity never moves. Asked with it or without: 29,400 places differ by exactly nothing.
- [x] **B6. Things marked "ask every tick" that never move.** A layer that makes way (`layers.js` 443): 6,380 rows. A thing held still (437): 4,750 rows.
- [x] **B7. How far a swing has turned is passed down and does nothing here.** `held.js` 352-353; `layers.js` 437 would work out the same. It is there because the old engine carries a swing across a change.
- [x] **B8. A boat coming round through its views is made and dropped.** `layers.js` 543-547 makes a chain of scenes; `picture.js` 146-149 walks to the end and keeps that. Page 6 is made as three scenes; two are never held.
- [x] **B9. A line is measured three times.** `layers.js` 191-193, and hands out neither length nor measure; the old engine again; `held.js` 166-182 again.
- [x] **B10. How many points there are is the old engine's sum, copied.** `held.js` 36-38 says so. `held.js` 122-124, 392-409.
- [x] **B11. The old stage's settings are in the new engine as bare numbers.** 1.6 apart and 64 colours (`picture.js` 151, 142); amount 2.5 (`picture.js` 158, `book.html` 228); 48,000 dots (`book.html` 227).
- [x] **B12. `held.js` keeps a "made once" table that can no longer hit** (82, 127-128): it is keyed by a picture's name but lives inside one top layer, which holds one scene. So every picture is made afresh for every page: 245 made, 105 different.
- [x] **B13. Making a scene changes what it was given.** `layers.js` 251-253 freezes a layer's arrows the first time they are used.
- [x] **B14. A missing file fails far from where it is missing.** `spread/book.js` 93 and the scene files make nothing, silently, when a file before them is absent.
- [x] **B15. Three files are loaded and not used.** `particle-game/winds.js`, `spread/spread.js`, `spread/river.js`. Checked twice: every dot of every page is the same without them.
- [~] **B16. Loaded and never read:** 18 of 44 paintings; the brush at each dot, 3.9 MB of 10.5; a scene of the boat made at load and never used (`layers/boat-scene.js`).
- [x] **B17. Each call makes five or six small things to throw away.** `layers.js` 206, 320, 532. The top layer is careful not to.
- [x] **B18. The scene file cannot be read by someone working on the new engine.** 550 lines, the widest 454 characters, 157 over 120; 57 in a hundred of it is comment, much of it history. What a shape is, which is the one thing the new engine reads, is said nowhere in it.
- [x] **B19. It is shared with the old engine's bundle.** Editing it for the new engine makes a tracked built file stale, and `npm test` does not notice.
- [x] **B20. `picture.js` has its own `settled`** (146); `layers.js` has another (487). They mean different things.

**Two findings at the bottom change what you would see, so they are
yours to decide, and are not mended by this plan. See section 6.**

- **B21. Which dot is "the same dot" rests on a name made for another purpose.** The scene file's `inside` (a string of up to 318,698 characters, true only within one page load) decides it. So the boat on pages 10 and 11, the same view at another size, is named another picture: 13,905 rows. The gull and the three hills likewise.
- **B22. A shape's `id` is the old engine's word for a change of scene, and it is in the top layer.** In the book a thing's id says whose paint it takes: the mountain's is `maple_top`, the galaxy's is `river`. `held.js` seeds a picture's places from it. `particle-top-layer.md` section 4 says the top layer knows nothing of who goes where at a change.

### E. The edge: where it lives, how it is put together

- [x] **E1. The list of script files, in order, is written in five places.** `book.html` 151-182; `rivers.html` 65-94; `held.test.mjs` 22-46; `whole.test.mjs` 27-56; `measure/book.mjs` 20-50. They agree today, by hand.
- [x] **E2. The engine is reached five different ways.** Script tags written by the page with a time stamp; plain script tags; `require`; all files joined into one string and run in a box; each file run into node's own world.
- [x] **E3. Tests run the engine in another mode than the browser.** The loaders strip `'use strict'` from every file. `held.js`, `whole.js`, `picture.js` and `rivers.js` are never tested strict, though a browser runs them so.
- [x] **E4. Engine files carry lines for both ways of loading, unevenly.** `whole.js` 41 and `strokes.js` 38 choose `require` or bare names. `picture.js` exports, but required by itself it fails ("dots is not defined"). `painter.js` and `panel.js` export nothing.
- [x] **E5. The names taken from the engine are two hand-written lists.** `whole.test.mjs` 62-64 (18 names, one renamed to dodge a clash); `measure/book.mjs` 51-53.
- [x] **E6. Load order that nothing enforces.** `transition.js` before `whole.js` and `strokes.js`; `picture.js` calls `idOf`, which is `whole.js`'s; `panel.js` needs `transition.js`'s eases.
- [x] **E7. Two means against stale copies.** The server sends "do not keep"; two pages also add a time stamp; two rely on the server. One test (`layout.test.mjs` 71-79) exists only to guard a hazard of that way of loading.
- [ ] **E8. The engine is in two demo folders named by history.** `particle-engine` has one file. `transition-room` has the other seven, the pages, and is named for an experiment. Its `index.html` is that experiment; the storybook is `book.html`.
- [x] **E9. The package is the old engine's; its default commands are the new one's.** `packages/particle-game/package.json`: name, description, exports, build are the old engine; `test` and `measure` are the new, whose source is not in the package.
- [x] **E10. The package's README does not mention the new engine**, and says "this is the engine behind the particle storybook".
- [x] **E11. One test folder for both engines**, told apart only by lists written three times.
- [x] **E12. The new engine depends on files in set-aside folders, and nothing marks them as live.**
- [x] **E13. The tests of those live files are in the set-aside suite**, which `npm test` does not run.
- [ ] **E14. The repo's own commands miss the new engine.** The root `npm test` does not run its tests.
- [x] **E15. The panel's look is split between `panel.js` and each page**, written twice and differently (`book.html` 67-98, `index.html` 55-86).
- [ ] **E16. Test helpers written more than once.** The loader, three times; a source of chance, twice; stripping comments before a word check, four times; "a place that holds one dot until tick 50, then another", three times; "all the stroke there is", three times in two forms.
- [ ] **E17. Tests copy engine code and numbers.** `held.test.mjs` 489-505 rebuilds the book's top layers by hand, a copy of `bookPictures`. `whole.test.mjs` 185 is a hand copy of the judged pacing.
- [ ] **E18. The drawing's test is run by no command**, and builds by hand what the strokes hand over.
- [ ] **E19. The layout test does a formatter's job.** The formatter's settings are only in a comment; the formatter is not in the project.
- [x] **E20. The engine's own boundary tests are written in the old engine's words** (they ban "journey", "wind", "dab") and cover four of the eight files.
- [x] **E21. The written list of what a thing may say is not all that is asked.** Pages, the painter and scripts also read `began`, `lasts`, `to`, `way`, `count`, `kindOf`, `river`, `B`. The test that nobody asks for more watches only the strokes, a line and a change.
- [x] **E22. Names from history.** `whole.js` holds a change. `room.test.mjs` tests `transition.js`. `whole.test.mjs` (2,041 lines) tests five things; there is no test file for the picture or the rivers. "Clean room" is in three file headers. `measure/book.mjs` is a loader. Four things are called "book".

### I. Inside the eight files

109 findings. `H` is `particle-engine/held.js`; the rest are in
`transition-room/`.

**How the files depend on each other**

- [x] **I1.** Three ways of taking what another file has. A line that chooses `require` or bare names (`whole.js` 41, `strokes.js` 38). Bare names with nothing said (`picture.js` 47, 99, 57-59; `panel.js` 19, 41, 54, 93). Handed in as an argument (`picture.js` 138; `whole.js` 82).
- [x] **I2.** The same file is called `ROOM` in `whole.js` and `STROKE` in `strokes.js`.
- [x] **I3.** `picture.js` 182 exports, but loaded by `require` it fails: "dots is not defined".
- [x] **I4.** Only `transition.js` and `strokes.js` are ever loaded by `require`. The `require` line in `whole.js` and the exports of `H`, `picture.js`, `whole.js`, `rivers.js` are used by nothing.
- [x] **I5.** `idOf` and its table (`whole.js` 44-52) are not used by `whole.js`. Only `picture.js` uses them. So the scene's file depends on the change's file. The table is never emptied and is shared by every book made on a page.
- [x] **I6.** Load order is by hand (see E1, E6).
- [x] **I7.** One shared space of names. Every top-level name of every file is everyone's. So names shadow each other: `strokes.js` 338 has its own `dots` over `transition.js`'s; `whole.js` 744 its own `smooth` against `rivers.js` 91's; `rivers.js` 344 its own `between` against `transition.js` 192's.
- [x] **I8.** Tests strip `'use strict'` (see E3).
- [x] **I9.** The engine has no home (see E8).

**Made or exported, and used by nothing**

- [x] **I10.** `HELD_NUMBERS` is exported (`H` 491) and used only in `H`.
- [~] **I11.** The top layer's `swinging` setter (`H` 472): no user. `pace` (469), `name` (385), `whose` (378): tests only.
- [x] **I12.** `BACK` (`H` 60, 360) is written for every point every tick; nothing reads it (see B4).
- [x] **I13.** `P.name` (`H` 148) is never read.
- [x] **I14.** `H` 257-258 repeat `H` 240-241 exactly.
- [x] **I15.** The "made once" tables (`H` 82-83, 128-129, 157-158): no hit in 245 pictures (see B12).
- [x] **I16.** `least = Math.min` (`H` 230) is used once; `H` 174 and 184 call `Math.min` plainly. Its comment says it exists because of how the tests run the file.
- [x] **I17.** `H` 432-436 looks as if it can never run.
- [x] **I18.** `picture.js` 39, `top.at(0)`, does nothing: every picture is the same with the line taken out.
- [x] **I19.** `top` on a picture (`picture.js` 91) and `beats` on the book (170): read by nobody.
- [x] **I20.** `PICTURE` is exported and read only at `picture.js` 167. `pictureOf` is brought into a test and never called there.
- [x] **I21.** `transition.js`: `bezier` and `mix` have no user outside the file; `transition` and `still` only tests; `it.A` and `into.n` nobody.
- [~] **I22.** `transition.js` allows more than anything asks: a wait or a rest as one number, a path for props other than across and down, a table by number of places (238-258). The change always hands rows, for across and down, of one length.
- [x] **I23.** Branches for dots that say no `left` (`transition.js` 48-49, 364-365; `whole.js` 308, 322, 693, 701). Nothing makes such dots, and the written list says `left` must be said.
- [~] **I24.** `rivers.js`: `BETWEEN_NUMBERS` export unused; `claimed`, `nearest` (551-555) and `trunk.course` (402) tests only; `mb` is handed to every course (394), written up (220), and no course takes it; `b.points` (360) is a third copy of the same points.
- [~] **I25.** `strokes.js`: `wasX`, `wasY`, `midX`, `midY` are in the answer and only tests read them; the `kept` count is for tests; `|| n !== size` (354) can never matter; a second `n` (153).
- [x] **I26.** `panel.js` 131 returns `box`: not in its list, used by nobody.
- [~] **I27.** A dot's depth, `z`: written (`picture.js` 114), mixed by every line every tick, read by nothing.

**The same thing written more than once**

- [x] **I28.** The chance hash: `H` 99-107 and `whole.js` 55-63, identical.
- [x] **I29.** The running source of chance: `H` 108-114 and `rivers.js` 336-343.
- [x] **I30.** "What is told, laid over what is settled, unknown names refused": `H` 42-46, `whole.js` 282-288, `rivers.js` 326-331. They differ in what they do with a name told as nothing.
- [x] **I31.** The one line is written twice. `transition` with `between` (`transition.js` 119-137, 192-214), and `through` (231-372). The way is read three times; the mix is written out at 344 beside `mix` at 108.
- [ ] **I32.** Which dot a row holds: `idBetween` and `sooner` (`transition.js` 44-51), and `whichDot` (`whole.js` 689-705). A change says the same at both ends, so the line's rule decides nothing for it.
- [~] **I33.** The sum of "retold": `transition.js` 191; by hand at `whole.js` 807; by hand at `strokes.js` 89.
- [~] **I34.** How far a dot is through its own time: `transition.js` 308-311, and again `whole.js` 755-768, the second with a curve of its own.
- [~] **I35.** Walking a line by its length: `H` 166-198; `rivers.js` 119-136; `whole.js` 567-582. The third is the change doing geometry on what the river made.
- [x] **I36.** In `H`: the colour of a spot at 135-139 and 210-211 (the second without its check); "an entity is its entity or its id" at 416, 454, 455; the settled frame at 441 and 445.
- [x] **I37.** In `whole.js`: `home * 1048576 + place` five times (374, 377, 441, 447, 454); "rows gathered by a key" at 395-404 and 509-518.
- [x] **I38.** The five kinds four times: the names (`whole.js` 113), the numbers (114-118), the count (350), and the word `'became'` compared at `painter.js` 210 and `measure/follows.mjs` 87. One function (121) depends on their order.
- [x] **I39.** The pacing's names three times, with different numbers: `whole.js` 112, 291, and fall-backs at 592-601 (far 1 against 2.2, chance 0 against 0.3, gusts 0 against 0.5).
- [~] **I40.** `rivers.js` 314 repeats the keys of 225-313, and the comment at 37 lists them again.
- [ ] **I41.** Sizing a canvas: `painter.js` 17-26, again 198-203, again `panel.js` 58-59.
- [ ] **I42.** The written list of what a thing may say calls itself "the one place" and is also written at `picture.js` 11 and `whole.js` 26-30.
- [x] **I43.** "Keep within bounds, then mix" at `transition.js` 108, 128, 314, 344.

**One file or one function with more than one job**

- [x] **I44.** `picture.js`: one scene as dots, and the whole book (138-180), which knows the book, 64 colours, 1.6 apart, the boat's chain of views, and the settled budget.
- [x] **I45.** `transition.js`: the line; the eases; the path; "where was this dot"; and the list of what every layer above it may say. Its header still says "this file is the whole of it".
- [x] **I46.** `whole.js` also holds a table of names used only by another file (44-52), a general nearest-first grid (127-224) and a hash (55-63).
- [x] **I47.** `rivers.js` holds the river-maker and a menu with labels for a page to show (51-88).
- [x] **I48.** `painter.js` holds the painter and `drawWays` (197-248), a second drawing that reaches into a change and into its river.
- [x] **I49.** `strokes.js` `over` (378) answers "may this change be let go", a question about what a page shows. It is there because the answer needs the stroke's length.
- [~] **I50.** `createHeld` is one closure of 450 lines. And its `fits(scenes)` (405-409) takes the whole book, though the layer "holds one scene"; the book's maker works the same share out twelve times (`picture.js` 159).
- [ ] **I51.** In `whole.js`'s pairing, steps 1 to 3 are functions and step 4 is written in line (342-365); `twoEnds` takes eight things (663).

**Made in steps, and the order between calls**

- [x] **I52.** A top layer can be used only after it is made, then its amount set, then `fits`, then `show`, in that order (`picture.js` 157-160). Out of order, nothing is said: counts differ, so names differ, so "the same dot" between pages is lost with no error.
- [x] **I53.** A change fixes thirteen facts onto the line after it is made (`whole.js` 254-276).
- [x] **I54.** A change and its two ends are wired in a circle (`whole.js` 241-242): the ends must know when the line made from them is over. And that asks every dot at every tick what the window already says.
- [x] **I55.** "Drawn aside" is a side door: the ends write it while answering, and the line reads it after (`whole.js` 678, 722; `transition.js` 322). It is right only because the line asks in that order.
- [x] **I56.** `served` (`whole.js` 801-821): the second end is right only straight after the first, for the same tick.
- [~] **I57.** "Rows are written over at the next asking" puts an order on every caller (`transition.js` 388-392; `strokes.js` 327-331; 70-71).
- [x] **I58.** `H`'s `at` writes down the moment (343), and a new pace takes hold from whichever moment was asked last (88). Its header says a pure function of scene and moment.
- [ ] **I59.** Other facts added after making: `rivers.js` 354-360, 402; a colour hung on a list (`H` 211-212); the strokes' answer made of nothings (156-166); `transition.js` 405-406.
- [x] **I60.** `strokes.js`: setting the stroke's length rounds it and keeps it in bounds (389); giving it at making does not (152).
- [ ] **I61.** `painter.js` sets up the graphics card once (116, 123-147), and every painting trusts nothing has touched it.

**What a thing says, and how things are asked**

- [x] **I62.** More is read than the written list allows (see E21).
- [x] **I63.** `home`, `place`, `entity` are "may" in the list, but a change requires them of both scenes. So a plain line cannot be an end of a change.
- [x] **I64.** On a line, `A` and `B` are its two things. On a change they are inner ends, and the scenes are `from` and `to`. One page uses `.B`, another `.to`.
- [ ] **I65.** `lasts` is a function (`transition.js` 140) and also a fact of a change (`whole.js` 276).
- [x] **I66.** A change has a `way` that may be set, of which only the ease may safely be changed. The page knows that; nothing says it.
- [x] **I67.** A rest at each end is honoured by one kind of line and ignored by the other.
- [x] **I68.** Two "is it over" questions: `thing.done(tick)` and `strokes.over(thing, tick)`.
- [x] **I69.** What is told is refused by name in three makers and taken blindly in four (`strokes.js` 151-152; `picture.js` 38, 138; `painter.js` 197).
- [ ] **I70.** What is told comes partly at making and partly by setting, another way each time.
- [ ] **I71.** The order and kind of what is handed differs from maker to maker; `pictureOf` has a may-be-left-out in the middle.
- [x] **I72.** `river.nearest` gives a number or a pair, by a flag (`rivers.js` 552-555).
- [~] **I73.** `H` says whose a point is in four ways.
- [x] **I74.** `pictureOf`'s own "comes" is none; the settled half second applies only through the book's maker.
- [x] **I75.** A scene whose "comes" is turned while it plays would now say otherwise about ticks gone, and does not say it has been retold.
- [~] **I76.** A new row of dots has every ID 0, though -1 means "no dot" (`transition.js` 32, 36).

**One layer knowing what is another's**

- [x] **I77.** The lens is put on and taken off (see B3), and goes by two roads (`H` 437; `picture.js` 178).
- [x] **I78.** `whole.js` 494-499 makes a row of ones only to pass a sieve in `rivers.js` 212.
- [x] **I79.** The river rides on the change so the painter can reach inside it (`whole.js` 275); the change's own account of a river (74-82) names three things, not those.
- [x] **I80.** The lowest file's comments describe the files above it (`transition.js` 42-43, 153-154).
- [ ] **I81.** A dot's identity is spread over three files: `H` makes the names (149, 416), `picture.js` adds to them and files them (57-59), `whole.js` owns the table and the packing.
- [x] **I82.** `painter.js` knows the book's page is 2.4 by 1.8 (15-16) and the page's colour (147), and fixes the look in code (75, 82, 96, 158, 223), under a header that says "It decides nothing".
- [x] **I83.** `rivers.js` assumes the page's extent in bare numbers (249, 264, 272, 301, 386, 421).
- [x] **I84.** `picture.js` 74 reads a colour out of text.
- [x] **I85.** The panel styles half of itself (see E15).

**Done by hand in a page, a test or a script** (I86 to I93: see T1, T4, T6, T9, T8, T5, and E15, T15)

- [x] **I92.** The ease keys 1 to 8 are bound by each page (`book.html` 474; `index.html` 245), and one page works the names out again.

**Settings, numbers, measures**

- [x] **I94.** Seven blocks of settled numbers, each named another way: `HELD_NUMBERS`, `PICTURE`, `HOW`, `PACES`, `BETWEEN_NUMBERS`, `RIVERS`, `KEEPS`, `WAYS_LOOK`.
- [~] **I95.** Numbers outside any block. `H` 70, 121. `picture.js` 142, 151, 157-158. `strokes.js` 152, 175. `whole.js` 140-145, 166, 308, 444, 452, 469, 524-525, 565, 601, 605, 631. `rivers.js` 210, 415-416, 419, 454. `painter.js` throughout.
- [ ] **I96.** The same settled thing in two places: 30,000 dots (`H` 35; `picture.js` 157); amount 1 (`H` 70) against 2.5 (`picture.js` 158); two settled eases (`transition.js` 120, 295; `whole.js` 73).
- [~] **I97.** Measures differ under one name. "Comes" is seconds in a picture and ticks in a change. A stroke's length is ticks, so its length in time follows the screen. Pacing is shares of the window, but its "far" is a length in the scene. A dot's size is one thing to the painter and another on the bare page.
- [ ] **I98.** The change's "chance" reaches only the order of pairing (`whole.js` 524-525). How loosely a dot keeps to its river, and when it sets out, come from its row and fixed numbers: the same at every tap. And "chance" is two things under one name in one bag.

**Names**

- [ ] **I99.** One word, several things: picture, place, kind, keeps and kept, comes, lasts, pace, tap, count, how, stream.
- [ ] **I100.** One thing, several words: the window; the tap; the stroke's length; seed and chance; told, numbers, look, how.
- [x] **I101.** From history: "room", `ROOM`, `STROKE`, `whole.js`, "the stage", `by_`.
- [x] **I102.** Code bent round banned words (above).

**Comments**

- [x] **I103.** Damage from my re-wrapping. Tables with their columns gone: `whole.js` 536-544, 643-648; `transition.js` 110-117; `rivers.js` 219-224; `painter.js` 185-190. Headings glued or broken: `transition.js` 152; `whole.js` 328, 386-389, 435-438, 481-486, 535, 636; `strokes.js` 43, 150; `H` 118-119, 315-316, 339-340, 389-390, 413-414; `rivers.js` 380-381, 436-438, 460-462, 498-501.
- [x] **I104.** Comments sitting on the wrong thing: `transition.js` 40, 181-185, 186-191; `picture.js` 25-36; `H` 217-225.
- [x] **I105.** Comments that do not match the code: `transition.js` 10, 27-34, 156, 161-162; `H` 12-13, 33, 72; `painter.js` 10, 12; `panel.js` 13; `rivers.js` 45-47; `strokes.js` 18; `whole.js` 8, 797-800.
- [ ] **I106.** History still in comments, though I said it was out: dates in six headers, and 43 lines that carry a date or "agreed", "judged", "kept".
- [x] **I107.** `whole.js` has three numberings of its own, beside the design pages' section numbers.
- [x] **I108.** Two styles of comment mixed in the code (`transition.js` 61, 64, 83, 236, 259, 335; `whole.js` 276, 560).

**What outlives a call**

- [x] **I109.** Kept with no reason said: `H` 70, 226, 318, 341, 68; `strokes.js` 153, 156-168; `panel.js` 32, 98.

**Found clean, in the reader's words:** `transition.js` keeps nothing between calls and every answer comes from the tick alone. `rivers.js` takes nothing from any file and is fixed by its chance. `H` puts two names into the shared space and takes none. `strokes.js` keeps its memory in one named place under stated rules. No file of the eight is unused.

### W. Words that no longer say what is true

- [x] **W1.** `index.html` (the demos' home) 22 names four layers; `book.html` 9-13 says three.
- [x] **W2.** The home page says "the storybook's twelve pages"; the page opens on page 8.
- [x] **W3.** `book.html` shows "ease adjusted" before anything is adjusted.
- [x] **W4.** `book.html` 28-30 names three controls; there are six sliders and a list.
- [x] **W5.** `transition-room/index.html` 9 says nothing is there but dots and `transition.js`; it loads `panel.js` too.
- [x] **W6.** `whole.test.mjs` says "every length the slider allows, 12 to 500"; the slider goes from 0.
- [x] **W7.** `measure/cost.mjs` and `follows.mjs` point at sections of the design page that are no longer where the numbers are.
- [x] **W8.** `set-aside.js` says every page the new engine does not draw loads it; one does not.

---

## 4. What will be done

In this order, because each rests on the one before.

**Nothing you see changes.** Each step is checked the same way: every
dot and every stroke of a page turn against the commit before it, the
tests, and the pages opened.

### Step 1. An edge

- One folder holds the whole engine.
- Each file says which file it needs, by the language's own means, and
  is loaded one way: by pages, by tests and by measuring scripts.
- One list of the scene files, and only those that are needed.
- Mends E1 to E8, E12, B15, T15.

### Step 2. A top

- A fourth layer in the engine: what is shown. It owns the tap, the
  change being let go, the tick back, a new chance at every tap.
- It owns a page turn as you judged it, and the book at a size, and
  what a tick is. Each said once.
- `book.html` keeps its canvas, its sliders and its keys, and asks
  the layer. Tests and measuring scripts ask the same one.
- Tests first.
- Mends T1 to T14, E17, E21.

### Step 3. The middle, finished

- Everything in I: what nothing uses is taken out; what is written
  twice is written once; each file has one job; nothing is fixed on
  after it is made; one measure under one name.
- A change made whole in one go. The picture and the book in files of
  their own. Names that say what a thing is.
- Mends I, E15, E22.

### Step 4. A package of its own

- The new engine's tests and measuring scripts leave the old engine's
  package. The old engine keeps its own. One command runs the new
  engine's tests from the top of the repo.
- Mends E9 to E11, E13, E14, E16, E18 to E20.

### Step 5. A bottom

- The engine gets its own scene file: what makes a scene as written
  into what a scene holds. Written for the new engine, readable, with
  what a shape is said in one place and held by a test.
- Without what only the old engine needs: its camera's spread, what is
  painted behind, where an entity stands, a swing carried across.
- The old engine keeps its file untouched. From then it is set aside
  by a move, and not only by a label.
- What does not change at each call is worked out once. This is where
  the speed is: it is nearly half of every tick.
- The book as written, its cast and its paintings stay as they are, as
  you decided (ledger 2.7).
- Mends B1 to B20.

### Through every step: tests that look at wiring

- Tests that ban words are replaced by tests of what a file takes
  from which other file. "The top layer takes nothing from a change"
  is then a fact about its first lines, and not a search for words.
- No comment is re-wrapped by a tool again. The damaged tables and
  headings are mended by hand.
- **The formatter is still not in the project.** Putting it in means
  a download, which needs your word. Until then the layout test
  stays, as a guard and no more.

### Step 6. Words

- Every stale word in W, the READMEs, the home page, and the record.

---

## 5. What done means

- [ ] Every box in section 3 is ticked, or is in section 6 with its reason.
- [ ] The chain in section 2 reads "written down: yes, holds: yes" at every link.
- [ ] One command runs every test of the new engine. All pass.
- [ ] Every dot and every stroke of a page turn is what it was before this plan, or differs by rounding only, and where it differs that is said with its size.
- [ ] Every page of the new engine opens without error, at its old address.
- [ ] The old engine's own tests still pass, and its pages still open.
- [ ] A fresh reader, told to find what is not clean, finds nothing in sections T, B, E or I.

---

## 6. Left as they are, each with its reason

### Yours to decide

These change what you would see at a page turn. I can measure them; I
cannot judge them.

- **B21. Which dot is the same dot.** Today the boat on pages 10 and
  11 is treated as another picture of herself, and her dots are paired
  by where they sit in her. If she were named the same picture, they
  would be paired dot for dot. That would look different.
- **B22. Whose paint a thing takes.** The book says it. The top layer
  uses it to place a picture's points. Taking it out of the top layer
  moves which point sits where on eleven things.
- **I98. A tap's chance reaches only which dot goes to which place.**
  How loosely a dot keeps to its river, and when it sets out, come
  from its row, the same at every tap. Letting the tap's chance reach
  those too would make every page turn differ more.
- **E8. The pages' folder is still called `transition-room`.** Their
  addresses are your links.
- **E19. The formatter is not in the project.** It needs a download.
  Until then a test holds line widths, as a guard and no more.

### Looked at and left

- **I22.** The line allows a path for any prop, and a wait or a rest
  as one number, though a change asks for less. The design says each
  prop may have a path of its own, and tests hold it.
- **I27.** A dot's depth is carried and nothing reads it yet. Your own
  words name it among a dot's props: "X, Y, Z, Color are all
  transition props."
- **I33.** Three places read "retold, or none". That is what "it may
  say" means.
- **I34.** How far a dot is through its own time is worked out in the
  line, and again where a change dims a dot. The second is another
  quantity: how far through each *rest* it is.
- **I35.** Three files each walk a line by its length, over three
  kinds of line: a drawn one, a way made of pairs, a shape asked place
  by place. One helper would have to serve all three.
- **I40.** The courses a stream may take are also listed in the order
  chance picks from. The order is the point of the list.
- **I50.** The top layer is still one long function. Its parts are
  marked; it no longer takes the whole book.
- **I57.** A thing's rows are written over at the next asking. That is
  said in the one list, and it is why answers cost nothing to make.
- **I73.** A point's name is said in words and as three numbers. The
  words are the layer's promise; the numbers are for comparing many.
- **I76.** A new row of dots has every ID 0. A new row *is* that many
  dots; -1 would say there are none.
- **I95.** Numbers that shape one function are said beside it. What a
  maker may be *told* is in its named block.
- **I97.** The book and the show are told seconds; a change and the
  strokes count ticks; the show is the one place that turns one into
  the other. A stroke's length is still in ticks, as its slider says.
- **E18.** The drawing's test is a page, and no command runs it: it
  needs a graphics card. It now takes the page's fit from the engine.

### The bottom: what was carried over as it was, and is yours to know

The engine now has its own scene files (section 7, step 5). Carrying
the older file over, I kept everything that changes what you would
see, and found four things in it that I would not have guessed. None
is new: each was already so. I can measure them; I cannot judge them.

- **Hills do not part for the river here.** A layer that is "under"
  another was to sink behind it where the other's paint is ("Hills
  part for river"). The older engine said that by a fourth number at
  each place. Nothing in the new engine reads it, and nothing did
  before this step. So on pages 4 to 8 the ground and the three hills
  hold their paint where they would with no river.
- **How fast paint runs depends on how far back its layer is.** An
  arrow's speed is divided by its layer's distance from the eye: a far
  layer's paint runs slower than the book says, a near one's faster.
  In the book that is from 65 in a hundred (the sky, page 1) to 144
  (the fireflies, page 8); the river runs at 96. It may be meant, as
  near things pass faster. It is carried over as it was.
- **A tilted layer is still seen from the older engine's camera.**
  The galaxy's disc is drawn in on its far side and out on its near
  side as that camera, 4.2 away, would see it. Nothing else in the
  new engine is seen from anywhere.
- **A stream of few dots closes onto its line.** How wide a stream
  is, is read from its paint, and needs more than four dots to a
  stretch. With fewer, every dot runs on the line itself.

And two smaller ones:

- **B16.** Every one of the book's fifteen files is needed: I left
  each out in turn, and the book would not make. What is inside them
  and never read (18 of 44 paintings; the brush at each dot) is the
  book's own, kept as written.
- **B21, in part.** A shape's name was a dump of everything its layer
  said: its caption too. It is now made of the words the engine does
  something with, and no other. The same 273 pairs of shapes are named
  alike, so no dot is paired otherwise. The longest name is 2,185
  letters. It was 318,698. Whether the boat on pages 10 and 11 should
  be the same picture is still yours.

---

## 7. How it went

### Step 1, and step 4 with it: an edge, and a package of its own (done)

They turned out to be one move.

- **The engine lives in `packages/particle-engine`**: `src` (its
  files), `test`, `measure`. The old engine's package has only the
  old engine's tests again.
- **Each file says what it takes from which other file**, by the
  language's own `import`. Nothing is found by a shared name. So the
  order of loading is no longer anyone's to remember.
- **One front door**, `src/index.js`. A page, a test and a measuring
  script all take the engine from there, the same way.
- **One list of the book's files**, `src/book-files.js`, with one way
  of reading them for a page and one for a test. The three files that
  were loaded and not used are not in it.
- **The pages keep their addresses.** The demos' server lends the
  engine an address among them, `/engine/`.
- **Tests now run the engine as a browser does** (strict). Nothing
  failed for it.

| Checked | |
|---|---|
| Every dot and stroke of a page turn, against the commit before the plan | the same |
| The engine's tests | 132 pass, in 16 seconds (they took 50) |
| The old engine's tests, in its own package | 177: 174 pass, 3 marked as not yet rules, none fail |
| The old engine's built file | up to date |
| The four pages, and one of the old engine's | open with no error |

One test went: it guarded a hazard of the old way of loading, which is
gone.

### Step 2: a top (done)

- **A fourth layer, `src/show.js`: what is shown.** It keeps one
  thing, what was tapped. What is shown at a tick is worked out from
  that and the tick, so it may be asked about any tick, a tick back or
  a tick on. It owns the tap, the change being let go, a new chance at
  every tap, and the last two turns.
- **A page turn as you judged it is the engine's**, said once
  (`JUDGED`): a window of 5 seconds, 0.1 seen on the way, comes and
  goes in half a second, a stream lands half together, a stroke of 12
  ticks. What takes time is said in seconds; the layer makes ticks of
  it, and nothing else does.
- **How many dots a book has is one number**, and how thickly a thing
  is painted follows from it (`src/book.js`). `?budget=` alone no
  longer stops the page.
- **What a tick is** (`src/clock.js`): a screen's rate from when it
  drew, and how many ticks are due.
- **`book.html` has its canvas, its sliders and its keys, and asks
  the engine for the rest.** Its sliders open at what the engine holds
  as judged, so those numbers are written once. `[` and `]` move the
  window's slider: one control.
- **Tests and measuring scripts play the book through the same
  layer.** The two tests that copied the page's loop are gone; the
  layer's own tests hold what they held, at 12, 40, 120 and 500 ticks.
- "May this change be let go" left the strokes for the layer whose
  question it is.

| Checked | |
|---|---|
| Every dot and stroke of a page turn, against the commit before the plan | the same |
| The engine's tests | 146 pass, in 11 seconds. 17 are new, for this layer, written first |
| The book page: sliders, a tap, the change let go, a tick back, `]`, `?budget=6000` | as it should, no error |
| The rivers page | twelve drawn, no error |

### Step 3: the middle (done)

With every number still the same:

- **The line's file was three things; it is three files.** `dots.js`
  (what a dot is, and what can be asked of anything that holds dots),
  `ease.js`, `line.js`. **The one line is written once**, where it was
  written twice.
- **The change's file is `change.js`**, and no longer holds a table of
  names, a hash for chance and a nearest-first search: those are
  `names.js`, `chance.js`, `nearest.js`. The chance functions were
  written out in three files; now in one.
- **A change is made whole in one go.** Nothing is fixed on
  afterwards. It is no longer wired in a circle with its two ends. Its
  two ends are worked out as one thing, so neither depends on being
  asked first; and which dot a row holds is written once, not at both
  ends.
- **One table of names for one book**, made by the book. It was one
  table for the whole page, never emptied.
- **The judged pacing is the show's**, with the rest of what you
  judged. A change keeps only what a pace is when it is not said.
- **Tests that searched for banned words are gone.** In their place,
  `test/wiring.test.mjs`: every file has its place and takes only from
  the files its place allows; nothing takes in a circle; no file asks
  the machine the time or takes the machine's chance, but where it is
  said. It caught its first thing an hour after it was written.
- **The 1,900-line test file is six**, by subject, with the pictures
  made by hand in one shared file and the book's in another.

Then, to finish step 3:

- **The rivers' kinds have a file of their own.** A branch of a river
  is made whole. One two-faced question became two.
- **The second drawing (a change drawn still) has a file of its own.**
  The numbers that fix how a stroke looks have names, and the file's
  opening no longer says "it decides nothing".
- **The ease panel looks after its own look and its own keys.** It was
  styled twice, differently, by two pages.
- **The one list of what a thing may say now has what a line and a
  change also say.** A test holds it both ways: each kind of thing
  says exactly what is written for it, and nothing reads a name that
  is not written.
- **What each maker is told is named one way**, and refused by name
  everywhere.
- **Comments:** the tables and headings my re-wrapping broke are
  mended by hand. Dates and "agreed by" are out of the file openings.

### Step 5: a bottom (done)

First, the seam:

- **The seam is one file, `src/scene.js`.** It says what a scene holds
  and what a shape is. A test holds it both ways: the seam hands on
  what is written, and the top layer reads nothing that is not.
- **Out of the engine: what it did only because the older engine
  did.** The spread by depth, put on and taken off; what is painted
  behind what; where an entity stands; how far a swing has turned; a
  table that could never hit; a boat's views on the way, made and
  dropped.
- **The top layer is told once, whole.** It was made, then told three
  more things in an order nothing checked.
- **A colour is three numbers from the seam on.**

Then, the engine's own scene files. The older engine's file is no
longer read: not by the engine, not by a page, not by a test.

| File | What it is |
|---|---|
| `src/palette.js` | The book's colours: one palette for all its scenes |
| `src/drawn-line.js` | An arrow drawn on a painting, smoothed and measured |
| `src/layer.js` | What a layer says, written down; and what it paints |
| `src/scene.js` | A scene as its layers stand; and what a shape is |

- **It is written for this engine.** A shape says where a place is
  inside its entity, and nothing else. It is not handed four numbers
  and a camera to undo.
- **What nobody reads is not worked out.** "Painted behind" was 50,079
  askings a tick. It is gone.
- **What does not move is asked once.** 25 shapes of the book were
  asked at every tick and never moved: a layer under another, a thing
  held still.
- **A drawn line is measured once**, for a painting and its lines. It
  was measured again for every scene. (The top layer still measures
  each place's own way along it: that is another length.)
- **Making a scene changes nothing it was given.** The older file
  fixed a layer's arrows the first time it used them.
- **An answer is written into what the asker gives.** Each asking made
  five or six small things to throw away.
- **A part a painting has not is refused.** It was taken, quietly, to
  mean all of the painting.
- **It can be read.** The widest line of code is 100. What a layer
  says is one list at the top of `layer.js`.

| Checked | |
|---|---|
| Tests written first, on paintings made by hand | 38 new: each thing a layer says, the line, the palette |
| The book's 245 shapes, against the older file | each says the same; of 383,656 places asked, the most one differs is 3 parts in a hundred million million |
| Which shapes are named alike | the same 273 pairs, and no other |
| All twelve pages at rest, and four page turns, against the commit before the plan | no dot goes anywhere else; the most one differs is under one part in a million |
| The engine's tests | 193 pass, in 7 seconds |
| A tick at rest, page 8 | 5.7 ms before this step, 3.7 after |
| A tick of a page turn, 8 to 9 | 14.3 ms before, about 10.5 after (five runs: 8.9 to 10.8) |

**It is not fast enough.** 120 ticks a second needs 8.3 ms. With a
short stroke a tick of a page turn is about 10.5; with a long stroke,
12 to 17. (I first wrote 8.9 here, from one run. It was the best of
five, and not the figure.) What
is left of a tick is spread over every layer: the top layer about a
quarter, the strokes a quarter, the scene files a quarter, the change
and the rivers the rest. There is no single piece left to cut.

What was carried over as it was, and is yours to know, is in
section 6.

### Step 6: words (done)

The home page, the bare page's opening, the set-aside note, the old
package's README (which now says it is the old engine), and a README
for the new package.

**One copy is left on purpose:** `transition-room/index.html`, the
bare experiment of one line between two sets of dots. It has no book
and no page turn, so it has no use for the layer.

**Not yet:** E8 is half done (the engine is in one folder; its pages
are still in a folder named `transition-room`, because their
addresses are your links). E12 and E13 wait for step 5.

---

## 8. The fresh reader's check, and where that leaves it

The plan's own test for done is its last box: a fresh reader, cold,
finds nothing. I ran it. **It did not pass.** The reader ran the tests,
read every line of the package and its pages, and wrote its list
before reading this page.

### What it found that this page had not

**Three faults in the top I had just built.** They were the kind you
asked about, and on no list.

| Fault | Now |
|---|---|
| A show changed its book after the book was made. Two shows of one book overwrote each other | A show reads its book and changes nothing of it. A test holds it |
| A show could be told a rate other than its book's | The rate is the book's; told to a show, it is refused |
| One bag of settings served three owners: a page turn took "tail" and did nothing with it; "gusts" was split from the pacing and put back in two places | A page turn has only a page turn's settings; a stroke's length is the show's; gusts is one part of the pacing |

**And smaller ones, mended:** a river now refuses to be made of too
few dots itself (it was a rule in three callers, then in the show); a
show refuses a page the book has not; a stroke's length is held as the
whole number it is; a change drawn still refuses a name it has not;
a change's two ends are made with their shared rows, not given them
afterwards; a clock in the top layer that nothing could pace is gone;
the front door hands out only names something takes (twelve had no
user); the engine's own files read no bare `window`; and a test now
holds, by name, what comes in by another door than an import.

### What it found that this page had wrongly called done

**I had ticked boxes where I had mended some cases and not all.** That
is the habit section 1 names, and the reader caught it again. Nine
boxes are un-ticked, and three more are marked as left, with why:

- **Comments.** A table collapsed again (my layout tool ran over it
  after I wrote it), and five more headings and misplaced comments.
  All mended by hand now. No tool will wrap a comment again.
- **The test folder was split and not gone over.** Openings that named
  files that are gone; two tests going round the front door; seven
  imports and three exports that nothing used. Mended: each unused
  import was taken out by the tests themselves, kept out only if every
  test still passed.

### Still not clean, honestly

| | What | |
|---|---|---|
| **E16, E17** | Test helpers written more than once: a source of chance four times; "all the stroke" twice; "a place that holds one dot until tick 50" three times. One test rebuilds a row of dots by hand; the top layer's test gives colours and shapes in the form before the seam | not done |
| | Section headings from the old single test file, stranded above things they no longer describe (`by-hand.mjs`, `the-book.mjs`, `book.test.mjs`, `line.test.mjs`) | not done |
| **I106** | Dates and "before, it did" in the tests' comments and names | not done |
| **I99, I100, I65** | One word for several things: "comes" is five; "picture" three; "lasts" a function and a number; a river's "stream" gives a river. And the top layer's `show(scene)` beside the layer called the show | not done |
| **I70, I71** | Five ways to turn a setting after making; `change(from, to, told, tick)` beside `pageTurn(from, to, tick, told)` | not done |
| **I96** | Two settled values for one name: 30,000 dots in the top layer and 48,000 in the book; two eases | not done |
| | `chance.js` says nothing takes chance from a running source; a show takes one. The rivers' page passes a "source" that always says the same | not done |
| | Making a top layer is still two steps: made, then told its scene | not done |
| | `page.js` has three jobs. `river-kinds.js` holds a page's wording, and the word "chance" is one the page must know | not done |
| | The bare page, `index.html`, sizes its own canvas, uses another page size, and keeps its own small show | left on purpose, and still so |
| | The lists in two tests are typed into the tests, not read from the words in `dots.js` and `scene.js`: if the two drift, nothing fails | not done |
| **I11, I24, I25** | Things only tests read: a point's name in words, a river's inner questions, where a stroke was half way back | left: they are how tests look inside |
| **B2 and eight more** | What makes a written scene into shapes is still the older engine's file | not done: the largest piece |

### So, as it stands

- **Sound, by the fresh reader's own account:** the middle of `src`;
  the imports; the one list of what a thing says; the strokes' memory;
  the seam; the show as a real fourth owner.
- **Not sound yet:** the test folder, the naming, and the bottom.
- **The reader's measure of what is left**, apart from the bottom:
  about a day of careful work, with nothing you would see change.

**Checked last:** 155 tests pass. All twelve pages and four page turns
against the commit before the plan: no dot goes anywhere else, and the
most one differs is under one part in a million. The four pages open and
work. The old engine's 177 tests pass in its own package.

---

## 9. The second fresh reader, after the bottom

I ran the plan's last box again, on the whole engine with its own
scene files. **It did not pass.** The reader broke a copy of the code
58 ways to see which tests noticed, and checked the ticks on this page.

### What it pointed to

Two things, in its words and mine.

- **The engine's own rules stopped at the bottom.** One owner for a
  fact, a wrong name refused, a stated list of what is said: these
  held from the dots upward. The scene files I had just written were
  carried over, not designed in. So what a layer says was listed
  nowhere in code, was given its missing values in two files, and a
  slip in a word was a setting that silently did nothing.
- **Words outran proof.** Comments and test names said things nobody
  had checked by breaking them.

### Mended, each with a test first

| What | Now |
|---|---|
| What a layer, an arrow, a swing or a scene may say was unlisted, and a wrong word passed | One list (`SAYS`, `layer.js`), with what each is when not said. A word not in it is refused by name |
| Missing values filled in twice, in `scene.js` and `layer.js`; the top layer filled others | Settled once, where a layer is said whole |
| A shape's name was a dump of all a layer said, its caption included | Made of the words the engine reads. The same pairs are alike; no dot moves |
| Four words nothing in the book says (a scene's haze, vary, yoyo, stroke) and three of a layer's | Gone. Said, they are refused |
| `layer.js` had its own chance | In `chance.js` |
| The top layer could be told another pace, and filled a table at every tick: both only for tests | Gone. A point's name is said from who holds it |
| `show.js` held the page turn too | `turn.js`. One place takes the machine's chance |
| How many dots a book has was one number, and it could be told two | It is told one |
| Two functions called `lineOf`, two called `ticksOf` | `drawnLine`; `wholeTicks` |
| The rivers' page typed the engine's own sum for a chance | It takes the chance of the first turn it makes |
| Three names handed out with no taker | Not handed out |

### Tests that did not hold their names: now they do

Each was broken in a copy afterwards, to see its test fail. All eleven
breaks are caught.

- The wiring test saw only one way of taking from a file.
- "What was tapped after that tick is gone."
- "As long as the sooner of them."
- "Lasts until the last has arrived."
- "It may answer that it was not there."
- "Some more loosely than others by chance."
- "One share for the whole book": held by no test at all.
- Green counts most, in the palette.
- From how far off a tilted layer is seen.
- The first few pictures left out, in a screen's rate.
- An arrow's reach, in what is kept for a painting.

### Words that were not true: corrected

Ten, in `layer.js`, `scene.js`, `drawn-line.js`, `clock.js`,
`change.js`, `chance.js`, `held.js`, `index.js`, `book.js`, `dots.js`.

### Then, after the commit (`0d8339b`)

| What | Now |
|---|---|
| **I69.** A line's way was taken as told: a wrong word sent a dot nowhere, unsaid | A way is looked over when a line is made and when its way is turned. A word it has not is refused; it must say its ticks |
| A page turn was told the book's rate and "comes" again, by two callers, and nothing checked they agreed | The show is the one maker of a page turn. It may be told a chance, as a turn may. No page or script makes a turn by hand |
| **T11.** Making every scene ahead was held by no test | Held |
| **I38.** Code rested on the order of the kinds of dot | It names the kinds it means |
| **I83.** Eleven bare numbers in a change | Named once each, with what each is for |
| Held by no test: the same-painting short way; "said twice, held once"; how strong paint is; rounds beginning apart; whose a going dot is | Each held. Seven breaks of a copy, all caught |

### Then, after the second commit (`4153dc5`)

| What | Now |
|---|---|
| **I58.** The top layer wrote down the moment it was asked about, for its inner question to read | The moment is handed to it |
| **E15.** The look of a row of buttons was said twice, in the panel and in the book's page | Said once, by the panel; the page's row takes it |
| **I41.** The bare page sized its canvas by hand | It asks the engine, as the two drawings do |

### Looked at again, and left, each with its reason

- **I70. A setting is turned by its owner.** A book's "comes", a
  stroke's length, a change's ease and a line's way are each one
  thing, set on the thing that owns it. The show is told by name
  (`set`), since a page's sliders go by name, and it hands each on to
  its owner. That is five places and one rule.
- **I35. Three files walk a line by its length.** A drawn arrow, a
  river's stream and a shape asked place by place are sampled
  differently. One helper for all would move where dots go by a
  river. It would not be seen, but I could no longer show you that no
  dot moved. Yours to say.
- **I51. `twoEnds` takes the tap, the pairs and the times**, each as
  it is made, and the tick and when it is over. They are the change's
  parts, in the order they are worked out.
- **I59. The strokes' answer starts as nothings.** Before its first
  asking it has nothing to say.
- **T8. "Comes" is seconds in a picture and ticks in a change.** Each
  owner counts in its own measure: a scene is written in seconds, a
  change counts ticks. The book's rate joins them, in one place each.
- **`book.js` has the pictures, a screen's share of dots, and making
  scenes ahead.** All three are "the book, made ready to show". None
  is another owner's.
- **Which dot is which is said in five files.** Each adds what only
  it knows: the picture, the layer, how many places, the page's row,
  the pair. That is the chain, and not the same thing five times.
- **T12.** The bare page asks whether a thing began. "Began" is what
  a line says, in the one list.
- **T14.** `window.page` is for looking into the page by hand.
- **Three pictures made by hand each change a dot at tick 50.** They
  are three different pictures.
- **Kept between askings:** which painting is which, what is kept for
  a painting and its lines, a river's last look. Each is kept under
  what it was made from, so it cannot be stale.

### Still not clean, honestly

| | What |
|---|---|
| **T15** | The bare page draws on a page 2.6 wide, where the engine's is 2.4. Making it 2.4 changes how that page looks: yours |
| **I83** | Bare numbers are still in the rivers |
| | Held by no test: which kind of dot a still drawing draws |
| | One word for several things: "stroke" (a layer's brush slide, which is the book's own word, and the ribbon drawn); "picture"; "inside" |
| **E14** | The project's own `npm test` does not run the engine's tests; `test:engine` does. It is the root package file: yours |
| | The small curve box in the ease panel sizes its own canvas: it is a fixed square, not a page |

### One thing taken out that the design names

The top layer could be told another pace for what runs, from a moment
on (`particle-top-layer.md`). Nothing used it but two tests, and it
made the layer's first promise untrue: that it answers from the scene
and the moment alone. It is out. If you want it, it is a small thing
to build where it is used.

### As it stands

- 200 tests pass. No dot of any page goes anywhere else. The four
  pages open and work. The old engine's tests pass, untouched.
- **It is not done.** The table above is what a third cold reading
  would find first. None of it changes what you would see.

---

## 10. The third cleaning (25 November): a cold audit after the floor

Craig: "let's fix whatever feels a little funky. I want to make sure
this is all clean and perfect and great and you love it."

A fresh reader read all 37 files of the engine, the book's script, and
the tests' names. Forty findings. Below is each, and what is to be
done. "How it went" is at the end.

### One name, one thing

| # | Finding | To do |
|---|---|---|
| 0 | "Picture" was a page's dots, one way an entity looks, and one shape as the top layer holds it | A form (the plan's word) and a holding. Done before the audit |
| 1 | `shareOf` is the book's share of paint, and a dot's own share of a turn | The dot's is `ownTurnOf` |
| 2 | `easeIn` is an ease's name, and "the ease of a way" | The second is `easeOfWay` |
| 3 | In a change, `tap` is the two scenes at the tap, and a tick | The scenes are `atTap` |
| 4 | `chance` is a seed, how uneven a dot's time is, and a table | The unevenness is `uneven`; the table is `OWN_CHANCE` |
| 5 | `comes` is seconds everywhere, and ticks in a change | The change's is `resting` |
| 6 | The top layer's `kinds` are the book's colours | `colours` |
| 7 | One holding has four names; and the card's `holding` is a count of changes | `holding` everywhere; the card's is `changesKept` |
| 9 | `counted` is a form's name, and a painting | The name is `countedAs` |
| 27 | `turned` is a kind of dot, a tilt, a counter, a list | The counter is `retellings`; the list is `mayTurn` |
| 28 | The painter's `sheet` is one grid, not a sheet | `waysGrid` |

### Said twice

| # | Finding | To do |
|---|---|---|
| 12 | The eye's distance, 4.2, in two files | Once, in `page.js` |
| 13 | `fine` written twice | Once, in `sheets.js` |
| 20 | "No more than KEEPS" is KEEPS and two over, written three ways | One named number |
| 21 | A stroke's least places as a word and as a 3; a wrapper that only wraps | The word; the wrapper out |
| 22 | A page turn restates a change's numbers | Taken from the change |
| 23 | 2048 across, in the painter and the card's strokes | Once |
| 26 | A round's own seed mixed by hand in two files | One function (the card's copy must stay: it is the card's sum) |
| 39 | The book's script repeats the engine's list of paintings | It asks the engine |
| 40 | A full turn written five ways | One |

### Handed on and read by nobody

| # | Finding | To do |
|---|---|---|
| 8 | A read book hands on its title, a scene's page and line, labels, and `as` twice | Not handed on. They may still be said: they are for people |
| 14 | "Half way back" is worked out every tick and nothing reads it | Out |
| 19 | A default name in "what is told" that is never used | Out |
| 32 | A change says `shape: undefined`, and a test filters it to pass | The key is left out |
| 38 | The book's file says defaults and its pages' numbers | The script leaves them out |

### Comments and tests that say more than is so

| # | Finding | To do |
|---|---|---|
| 10 | Seven comments point at what is not there | Each corrected |
| 11 | "The four" means two different fours in one file | Said apart |
| 15, 16, 37 | Five tests would pass if the thing were broken | Each made to hold, or renamed to what it holds |
| 17 | Tests carry words nothing reads (`inside`, `follows`) | Out |
| 31 | What a row's `shape` is, is described wrongly; a test's list misses `made` | Corrected |
| 33 | The card reads two names round the list | Through the list |
| 18, 35 | "Must be told" and "has nothing called" are worded several ways; an inherited name slips through | One wording; own names only |

### Looked at, and left

| # | Finding | Why |
|---|---|---|
| 24 | A program for the card is put together in two places | The painter's has paint of its own; the sheets' has none. Two kinds |
| 25 | A smoothed line is measured in two files | A drawn line is a layer's, in a painting's measure; a river is a change's, on the page. Joined, the two layers would lean on each other |
| 26 | "Each dot in turn" has its own way from a name to a number | Changing it deals every dot afresh. The book as it was holds it |
| 29, 30 | `dots` and `places` each mean several things | Each is the plain word where it is. Said here, not renamed |
| 34 | The top layer accepts shapes a scene never makes | Its tests are held on hand-made shapes |
| 36 | Some things are handed out and only tests take them | The engine's rule counts a test as a taker |

### How it went

Everything in the first four tables is done. Nothing the engine does
was changed by it: the book as it was holds dot for dot (92 of 92
entities), 220 tests pass, and all six card checks say yes.

**Beyond the audit, in the same pass:**

- A show gives back what its strokes keep (`letGo`); and on the card,
  each show's strokes say what they need, so two shows on one card no
  longer let go each other's changes. A new check holds it.
- The card refuses before it makes anything, so a refusal leaves
  nothing on the card.

**Two findings changed a test, not the engine.** "Half way back" was
read only by the strokes' tests. They now read the way itself, and two
of them hold every place of the way where they held one.

**One slip of mine on the way.** A search for a change's "comes" also
caught the book's own "comes" in one test, and the count of dots that
come in nine. The tests failed and said so; each was put back.

**Not done, and why.**

- Running paint drifting over a day, on the card. The mend is delicate
  work on the card's most intricate sum. A written limit is better
  than a hurried mend there.
- Every change kept through a run of quick taps. It follows from "any
  tick may be stepped back to", which is Craig's.
- The six rows of "Looked at, and left", for the reasons beside each.

---

## 11. A cold reader over the third cleaning (25 November)

Craig, asked whether a fresh reader should check the cleaning: "Yes,
read it cold". It was given the commit's own claims and asked where
they were not true.

**Its verdict: not clean.** "The cleaning was a word swap that stopped
at identifiers." It was right. Thirty points; the tests passed
throughout, which is the point: none of this was something a test
would catch.

| What it found | What became of it |
|---|---|
| "A holding" was defined, in its own file, as what a form is; and three sentences no longer read as English after a word was swapped | Rewritten |
| "Picture" still meant a form in three files' comments and nine test names | Each corrected |
| "Holding" meant the record, the thing that makes it, and its number | The number is "who", as the rows already call it; the maker is "taken" |
| Variable names left from the old words (`g`, `group`, `version`, `P`) | Renamed |
| The painter took the ways' width under another name, undoing the rename where both widths meet | Each by its own name |
| Four more names with two meanings (`turnOf`, `OVER`, `kindOf`, `letGo` in the show) | One each |
| "Where it was a stroke ago" was still handed on, though only tests read it: the same case as "half way back", which the commit removed | Kept inside the strokes. The tests read the way's first place |
| A full turn still written in three ways | Once, in `page.js` |
| An import nothing used | Out |
| Six comments pointing at the wrong file, or at nothing | Corrected |
| Three file headers repeated word for word lower down | The repeats out |
| Nothing held that strokes let go keep nothing | A test holds it |
| A test still named for "half way back" | Renamed to what it holds |
| The wiring test let a file be listed as taking from one it no longer takes from | It is exact both ways now; three stale listings out |
| A change asked for by itself, with no strokes shown, is swept at the next showing | Said where it happens |

**Looked at, and left, with the reason:**

- "Picture" is also what a screen draws ("120 pictures a second").
  That is a page's picture, drawn: one sense, not two.
- The way a dot came is `path` as rows from the processor and `ways`
  as a grid on the card. They are two shapes of one thing, and the
  painter tells which it was given by which is there.
- A line is measured the first time a spot of it is asked about, in a
  file that otherwise only makes. It is measured once and is the same
  whenever that is. Said where it is kept.

**One more slip of mine.** Renaming a one-letter variable, the search
also caught a dot's green. Twenty-six tests failed at once and said
where.

**Held.** 221 tests. The book as it was, dot for dot. All six card
checks.

**What this says about how I cleaned.** Twice now a pass of mine has
been right in the code and wrong in the words around it, and a cold
reader has found it. A cleaning is not done until someone who did not
do it has read it.

