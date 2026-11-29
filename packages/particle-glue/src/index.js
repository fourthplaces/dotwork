/* ============================================================
   THE GLUE: a story, and the state of the stage that stands at each of its words

   The engine stands alone: it knows states (its scenes, by name) and how to go from any one to any other at any
   tick. It knows nothing of a story. A story is words. This is the small part between the two
   (docs/particle-ledger.md, 11.66 and 11.67), and it takes nothing from the engine: it is handed a show.

   ONE RULE. A story says CUES: at this place in the words, go to this state. THE STATE THAT STANDS AT A WORD IS THE
   ONE THE LAST CUE AT OR BEFORE IT WENT TO; before every cue, the state the story opens on. That is all. It is
   worked out from the word alone, so the reading may be anywhere, in any order: on a word, ten words on, back to
   the third. ("I jump from page 5 to word 7 to word 3, it should all just work.") A page is not a word here: a
   page is only a place in the words that somebody chose to cue.

   A DIFFERENCE IS A STATE TOO. The state that stands after a "set" is the state that stood, with that difference:
   which is what the engine's own "after" says of a scene (said.js). The show is told that state as it is said,
   when the reading comes to it: { name, after, holds }, where "after" is the state that stood, by its name or,
   if that was a difference too, said the same way. NOTHING IS PUT IN THE BOOK BEFOREHAND. It is said whole, so
   what stands at a word is still worked out from the word alone.

   A story is said as plain data:

     text     the words. A paragraph ends at an empty line
     opens    the state that stands before any cue. Not said: the one the show was showing
     cues     each { at, go, change } or { at, set, change }.
                go      a state's name: the stage goes to that state, whole
                set     A DIFFERENCE: what stands otherwise from this word on, thing by thing, by its id, each
                        with only the words that change ({ boat: { at: [0.1, 0.2] } }); a thing said as null is
                        no longer held. Everything else stands as it stood. So one thing may be moved at one
                        word and another at the next, each in its own time; and a thing that goes from here to
                        there once is said so: its new place, and how long the change takes
                change  the manner of the move, if it is to be other than the book says (a manner the book
                        named, or its words)
              at, one of:
                { word: 7 }                the eighth word of the story (words are counted from 0)
                { word: 'boat' }           the first word that reads "boat" (letters only, great or small);
                                           with nth: 1 the second such, and so on
                { paragraph: 2 }           the first word of the third paragraph
                { paragraph: 2, ends: true }   when its last word has been read
   ============================================================ */

const CUE = ['at', 'go', 'set', 'change'],
  AT = ['word', 'nth', 'paragraph', 'ends'];
// (what a word reads: its letters and figures, small)
const reads = text => String(text).toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
const onlySays = (said, may, what) => {
  for (const word of Object.keys(said))
    if (!may.includes(word)) throw new Error(what + ' does not say ' + word + ': it says ' + may.join(', '));
};

// THE WORDS OF A TEXT, in order, each with the paragraph it is in.
function wordsOf(text) {
  const words = [];
  String(text)
    .split(/\n\s*\n/)
    .map(paragraph => paragraph.split(/\s+/).filter(Boolean))
    .filter(paragraph => paragraph.length)
    .forEach((paragraph, n) => {
      for (const word of paragraph) words.push({ text: word, paragraph: n });
    });
  return words;
}

// A STORY, READ. It gives its words, how many, its cues in the order they are read (each with
// the word it is at), and what stands at a word.
function readStory(said) {
  onlySays(said, ['text', 'opens', 'cues'], 'A story');
  const words = wordsOf(said.text),
    count = words.length,
    paragraphs = count ? words[count - 1].paragraph + 1 : 0,
    opens = said.opens ?? null;
  // WHERE A CUE IS: the number of the word it is at. (Past the last word, at the end: "count".)
  function placeOf(at) {
    if (!at || typeof at !== 'object') throw new Error('A cue says where it is at: a word or a paragraph');
    onlySays(at, AT, 'Where a cue is at');
    if (typeof at.word === 'number') {
      if (!(Number.isInteger(at.word) && at.word >= 0 && at.word <= count))
        throw new Error('The story has no word ' + at.word + ': it has ' + count);
      return at.word;
    }
    if (typeof at.word === 'string') {
      const found = words.map((word, n) => (reads(word.text) === reads(at.word) ? n : -1)).filter(n => n >= 0),
        n = found[at.nth ?? 0];
      if (n === undefined)
        throw new Error('The story has no word that reads ' + at.word + (at.nth ? ' so many times' : ''));
      return n;
    }
    if (typeof at.paragraph === 'number') {
      const first = words.findIndex(word => word.paragraph === at.paragraph);
      if (first < 0) throw new Error('The story has no paragraph ' + at.paragraph + ': it has ' + paragraphs);
      if (!at.ends) return first;
      const next = words.findIndex(word => word.paragraph === at.paragraph + 1);
      return next < 0 ? count : next;
    }
    throw new Error('A cue says where it is at: a word or a paragraph');
  }
  const cues = (said.cues ?? [])
    .map(cue => {
      onlySays(cue, CUE, 'A cue');
      const goes = typeof cue.go === 'string',
        sets = cue.set && typeof cue.set === 'object' && Object.keys(cue.set).length > 0;
      if ('go' in cue === 'set' in cue || !(goes || sets))
        throw new Error(
          'A cue says which state it goes to, by its name; or what it sets: a difference, thing by thing'
        );
      const more = 'change' in cue ? { change: cue.change } : {};
      return { word: placeOf(cue.at), ...(goes ? { go: cue.go } : { set: cue.set }), ...more };
    })
    .sort((a, b) => a.word - b.word);
  cues.forEach((cue, n) => {
    if (n && cues[n - 1].word === cue.word)
      throw new Error('Two cues at word ' + cue.word + ': one state stands there');
  });
  // THE STATE A DIFFERENCE MAKES ("state"): the state that stood, with what the cue sets. Named
  // for the whole state it is a difference of, and the word it is at ("go"). It is said whole:
  // what it is after is a state's name, or the state the cue before it made, said so too.
  let stood = opens,
    whole = opens;
  for (const cue of cues) {
    if ('go' in cue) {
      whole = stood = cue.go;
      continue;
    }
    if (stood === null)
      throw new Error(
        'A cue that sets a difference needs a state to set it on: the story says the one it opens on'
      );
    cue.go = whole + ', from word ' + cue.word;
    stood = cue.state = { name: cue.go, after: stood, holds: cue.set };
  }
  // THE CUE THAT HOLDS AT A WORD: the last at or before it. None, before every cue.
  function cueAt(word) {
    if (!(Number.isInteger(word) && word >= 0 && word <= count))
      throw new Error('The story has no word ' + word + ': it has ' + count);
    let found = null;
    for (const cue of cues) if (cue.word <= word) found = cue;
    return found;
  }
  // WHAT STANDS AT A WORD.
  const stands = word => (cueAt(word) || { go: opens }).go;
  return { words, count, paragraphs, opens, cues, cueAt, stands };
}

// A READING: a story, and a show that is told the state as the reading moves. "show": anything
// with tap(state, tick) and state(tick), as the engine's show has: a state is its name, or, for
// a difference, the state as it is said ({ name, after, holds }). It may be told the book's
// "names", to have every state the story goes to by name looked over before anything is read.
function createReading(story, show, told = {}) {
  onlySays(told, ['names'], 'A reading');
  // (the state before any cue, if the story says none: what the show was showing)
  const opened = story.opens ?? show.state(0);
  if (told.names)
    for (const state of [story.opens, ...story.cues.map(cue => (cue.state ? null : cue.go))])
      if (state != null && !told.names.includes(state)) throw new Error('The book has no state called ' + state);
  let word = 0;
  return {
    // THE READING HAS COME TO A WORD, at a tick: the state that stands there, which the show is
    // told. (Every time: a show does nothing when it is already going there.)
    // (in the manner its cue says, if it says one: else as the book says for that state)
    to(at, tick) {
      const cue = story.cueAt(at),
        state = (cue ? cue.go : story.opens) ?? opened;
      word = at;
      // (a difference is told as it is said; any other state, by its name)
      const told = cue && cue.state ? cue.state : state;
      if (cue && 'change' in cue) show.tap(told, tick, cue.change);
      else show.tap(told, tick);
      return state;
    },
    get word() {
      return word;
    }
  };
}

export { readStory, createReading };
