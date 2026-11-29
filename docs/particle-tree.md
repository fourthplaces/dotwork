# The tree: things inside things, and lines that carry

**Status: history.** A design of 25 November. A thing's motions and
children were built from it; the rest is overtaken by `particle-
consistency.md`. What is true of the engine now: `particle-
blueprint.md`.

25 November 2026, with Craig. **A design on paper.** A thing's
motions and children were built from it that day.
Every word in the examples is a placeholder until he says.

It began with parallax, which is not in it. See section 9.

**Read section 12 first.** Asked whether these were clean proposals,
I said three parts of this page were bent to look neater than they
are. They are marked there, and only the clean core is being built.

## 1. Where it comes from

His words, 25 November:

- "You add an object, a child, we'll say, to a parent-child
  relationship. And parents can have effects, children can have
  effects. Descendants can have effects. Ancestors can have effects."
- "There's kind of a motion primitive that would be a line ... and
  then you have the objects that you draw on top of that. And then
  the motion primitives can have your defined behavior."
- "That object that you add can be repeated, and then maybe you have
  like a repeated count or like a random count."
- "There's like a gravity to these lines, these motions, and they can
  pull things out of the thin air ... if we define sort of like
  primitives that it can pull from. A particle being one of them,
  which is then rendered as paint on the screen. So a particle can
  therefore just be an entity as well."
- "This ultimately needs to map to the editor."

And the editor's boards already draw it (`playground/mockups/particle-studio`):
the boat is "part of the River and rides on it"; five trees are one
tree used five times; the wind is in the scene and each tree takes it
by its own measure.

## 2. Two ideas, and no more

| Idea | In one line |
|---|---|
| **A tree** | A thing may hold things. A child rides its parent |
| **A line that carries** | A line pulls riders along it. A rider is a particle, or a thing |

Everything below is one of the two.

## 3. The tree

| Level | What it is | The editor's example |
|---|---|---|
| A scene | The top. It holds things | The valley |
| A thing | A picture, or children, or both. Made once | The Tree itself |
| A use of a thing | Where it is here, how big, and what differs | "Tree 3 blows a little more" |
| A child | A thing inside a thing. It goes where its parent goes | The boat on the river; a wing on the gull |
| A particle | The smallest thing: one speck of paint | |

"A particle can just be an entity": yes, in idea. It is the bottom of
the same tree. In the engine it must stay a row of numbers and not a
whole thing, since there are tens of thousands. That is a matter of
cost, not of meaning.

## 4. A line that carries

A line is only a line (his, 4.46). What it does is carry.

| It says | Means | Today's word |
|---|---|---|
| Its path | Where it runs | `path` |
| What it carries | A particle, or a named thing | Only ever a particle |
| How many | A count, or a count by chance | `dots`, for the leaves only |
| How long end to end | Seconds | `speed` |
| At the end | Start again, or come back | `run`, `yoyo` |
| A rider's life | It comes in and goes out | `comes` |
| How alike they are | In step, or each a little off | `vary`, `strung` |

**Where riders come from.** His "gravity", two ways:

- **From the thing's own paint.** The line pulls in what is painted
  near it. The engine does this today: a dot belongs to the nearest
  line that reaches it. A river's water, a hill's brushwork.
- **Out of thin air.** The line makes its riders. Wind, falling
  leaves, fireflies.

**Who was told** (the one rule, 4.39) still decides how it is drawn.
A particle carried by a line was told itself: it leaves a trail. A
thing carried by a line was told as a thing: its particles ride and
are drawn as particles.

## 5. Effects, and how they pass down

An effect is a motion of a thing: it goes to and fro, it turns to and
fro. Said as animation engines say it: what, how far, `duration`,
`yoyo`, `ease`.

- **A child rides its parent.** Whatever moves the parent moves the
  child, and the child's own motion is laid on top.
- **A child may take more or less of it.** "Catches the wind a little
  more." One number.
- **What is said above holds below, unless said nearer.** The rule a
  brush and a duration already follow.

## 6. Five cases, on paper

**The waves, swaying by depth** (the parallax-adjacent look). One
sway said once; each wave takes its share. They cannot fall out of
step.

```json
"sea": {
  "effects": [{ "move": [0.1, 0], "duration": 6, "yoyo": true }],
  "children": {
    "wave_far":  { "amount": 0.3 },
    "wave_mid":  { "amount": 0.6 },
    "wave_near": { "amount": 1 }
  }
}
```

**The boat on the river.** A child. Today `on` only sets how deep it
is.

```json
"river": { "children": { "boat": { "at": [0, 0.1] } } }
```

**The boat going down the river.** The river's line carries it.

```json
"river": { "lines": [{ "path": "...", "carries": "boat", "count": 1, "duration": 40 }] }
```

**The gull's wings.** Children, each turning about its shoulder. This
is what replaces "pieces of a thing".

```json
"gull": { "children": {
  "wing_left":  { "effects": [{ "turn": 0.5, "about": [0.4, 0.5], "duration": 0.4, "yoyo": true }] },
  "wing_right": { "effects": [{ "turn": -0.5, "about": [0.6, 0.5], "duration": 0.4, "yoyo": true }] }
} }
```

**Falling leaves, and wind.** A line that makes its riders.

```json
"maple": { "lines": [{ "path": "...", "carries": "leaf", "count": [3, 7], "duration": 8 }] }
"scene": { "lines": [{ "path": "...", "carries": "particle", "count": 200, "duration": 3 }] }
```

All five are said with the same few words. None needed a word of its
own. That is the evidence that it fits; it is paper evidence.

## 7. What it replaces

| Today, a special case | In this |
|---|---|
| `on` | A child |
| Pieces: the gull's wings, the maple | Children |
| `swing` with `part` | A child's effect |
| `slide` | A line that carries the thing and starts again |
| `arrows` on a picture | A thing's lines |
| A leaf strung along a line, with its own `dots` | A line that carries leaves |
| `runs`, the twinkle | A very short line |

## 8. What stays as it is

- **Which particle is the same particle** is said, not guessed.
- **A page turn.** It works on where particles are, and does not know
  there is a tree.
- **Any tick, any order, the same answer.** Every effect here goes
  for ever. What goes once is a page turn's.
- **The plan for it:** each tick, a thing's placing is its parent's
  with its own laid on top, worked out to one placing per thing
  before anything else runs. If that holds, nothing below needs to
  change. **This is the first thing to test.**

## 9. What it is not

Not parallax. Nothing here knows where the eye is or how deep a thing
is. Depth is read from motion the page's writer chose. If the true
kind is wanted later, the same effects could be driven by a reader's
tilt in place of time. Not designed.

## 10. What I am unsure of

1. **It reopens what he locked** (3.12): "three sizes, and no more."
   This is one idea, repeated, with a particle at the bottom.
2. **A page turn between two trees.** Things are matched by name. A
   boat under the river on one page and loose on the next: I think
   the name still does it. Not thought through.
3. **Carrying a thing whose paint runs on a line is wrong today.**
   Found 25 November, not looked into. Everything here leans on it.
4. **Every sum is written twice,** for the processor and the card.
5. **"Wind" already means something else** in the book: the way a
   page turns. Two meanings for one word.
6. **A thing made once, used many times.** The engine has it between
   a book and its pages. Inside a thing with children, it is new.
7. **The examples were written by hand and run through nothing.**

## 11. What I need from him

- Does the two-idea split in section 2 match his sense of it?
- `amount`, for a child taking more or less: is that how he would
  say it?
- May three sizes become one idea, repeated?

## 12. Checked for cleanness (25 November)

Craig: "I want to take this opportunity just to check in with you to
make sure that ... these are actually clean proposals." Then: "great,
build what's clean".

**Clean, and being built:**

- The tree: a thing may hold things; a child rides its parent.
- A thing's own motion, with a `duration` and a `yoyo`.

**Bent, and not being built:**

| Where | What is wrong with it |
|---|---|
| `amount` (sections 5, 6) | Mine, made up so the waves would read neatly. In a plain tree a child takes all of its parent's motion. "A share of it" is a third idea: something in the scene that things respond to. The clean way to do the waves is duller: each wave has its own motion, the same duration, its own distance |
| Section 7's table | Oversold. `slide` comes round at the page's edge, which a line carrying a thing does not do. A tree that bends from the foot is a bend, not a child turning. Those stay as they are |
| A line that carries things made out of thin air (section 4) | A second system, and the heaviest piece. Shown only on paper. A direction, not a plan |

**Also to watch:** this grew in one afternoon from "a thing going to
and fro" to the top of the engine.

