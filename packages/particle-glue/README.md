# The glue

The small part between a story and the particle engine. The engine stands alone: it knows states (its scenes, by
name) and goes from any one to any other at any tick. A story is words. The glue says which state stands at which
word, and tells a show.

**One rule.** A story says cues: at this place in the words, go to this state. The state that stands at a word is
the one the last cue at or before it went to; before every cue, the state the story opens on. It is worked out from
the word alone, so the reading may be anywhere, in any order.

```js
import { readStory, createReading } from '@dotwork/particle-glue';

const story = readStory({
  text: 'On the sea something small was going. It was a boat.\n\nThen night came.',
  opens: 'open sea',
  cues: [
    { at: { word: 'something' }, go: 'a boat' },   // the first word that reads "something"
    { at: { word: 9 }, go: 'company' },            // the tenth word (counted from 0)
    { at: { paragraph: 1 }, go: 'night' }          // or { paragraph: 1, ends: true }
  ]
});
const reading = createReading(story, show, { names: book.names });
reading.to(3, tick);   // the reading has come to word 3: the show is told 'a boat'
```

It takes nothing from the engine: it is handed anything with `tap(state, tick)` and `state(tick)`. A state is its
name or, for a difference, the state as it is said.

- Tests: `npm test` here. One runs it with the engine on a small book. And one is THE BAR every step of the engine's
  work is held to, `test/everything-together.test.mjs`: the whole gull book and its story, jumped about in by chance,
  in the middle of changes, with every motion going (about three minutes).
- A page that shows it: `playground/demos/one-page` (the gull's whole story on one page; touch any word).
- Why it is a part of its own: `docs/particle-ledger.md`, 11.66 and 11.67.

A cue may also set one thing, where it would otherwise go to a whole state:

```js
{ at: { word: 'together' }, set: { boat: { at: [0.07, 0.2] } }, change: { duration: 4 } }
```

The state that stands from that word on is the state that stood, with that difference. The show is told it as it
is said, when the reading comes to it (`{ name, after, holds }`), and the engine makes it then: nothing of the
story is put in the book beforehand. It may show only paintings the book already shows.

Not here yet: a place that is a moment of a sound, and reading two stories at once.
