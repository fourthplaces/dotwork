# The particle engine: its contracts

**Status: history.** The contracts of 23 November, for the engine
before this one. What is true of the engine now: `particle-
blueprint.md`.

Second draft, 23 November, by Claude, for Craig to read and change.
This is step 1 of `docs/particle-plan.md`: the contracts made to agree
with the plan, and what the old engine's tests hold, written so that
it can be asked of a new engine from outside.

**What a contract is here.** One thing that must always be true, said
so that it can be checked by watching the engine, not by looking
inside it. The new engine is done when every one of these is held by a
test.

**The first draft** is in the history of this file. It was written
before Astra's review of the plan and before Craig's simpler rules,
and said three things that are no longer so: that a change may have
many lengths, that paint travels unseen, and that a page's paint is
shared out among what is on it.

**Where each comes from** is marked:

- *old, N* : the old engine's tests already hold it; N tests.
- *old, changed* : the old tests hold something like it; the rule has
  since changed.
- *new* : nothing holds it yet.

---

## A. Who is who

A1. **A thing's name is the story's, and is the same in every scene it
is in.** *old, 4*

A2. **A dot is some thing's, or it is nobody's. Never two things'.**
A place holds one dot or none. *old, 3*

A3. **Two things made from the same asset may be on the stage at
once.** *new*

A4. **Whose paint a thing takes is said outright**, apart from who the
thing is. *old, changed.* (Today it is said by giving one thing
another's name.)

## B. Where things are

B1. **A thing has a frame: where, which way, how big, how deep.** The
engine holds it, and takes the thing where the scene says. *old, 2*

B2. **A thing carries its paint.** Moving, growing or turning lets go
of nothing; each dot keeps its place in the thing. *old, 5*

B3. **Inside a thing, nothing depends on where the thing is or how big
it is shown.** A thing shown at half its size is the same thing, half
the size, in every way. *old, 4*

B4. **Nothing jumps when a thing sets out, arrives, or is sent
elsewhere part-way.** Its speed never changes at a stroke. *old, 3*

B5. **A thing standing on another is in front of what is behind it
there, wherever on it it stands.** *old, 1*

B6. **A thing that makes way for another is painted behind it where
the other's paint is, and is not moved by that.** *old, 1*

## C. What a form is

C1. **The same thing said twice is the same thing.** Two forms made
from the same things are alike, point for point. *old, 5*

C2. **A form's points are where they were painted**, and the same each
time the form is made. *old, 2*

C3. **Paint that runs along a line keeps the shape it was painted
in.** It does not pile up at the line's beginning. *old, 2*

C4. **Paint that runs, is let go at the end of its run, and is given
again** does so by a stated rule. A star twinkles; a galaxy keeps its
shape as it runs inward. *old, 1; mostly new*

C5. **A thing facing the other way is the same thing, mirrored about
its own middle.** *old, 1*

C6. **What is given to make a form is not changed after.** *old, 2*

## D. A change

D1. **What is the same in the next scene is not touched.** Its dots,
their places, and how they are moving. *old, 9*

D2. **A change has one length, said by the scene. Everything in it
takes that.** *new.* Craig: "every leaving and every arriving in
change takes the same time. I think the simpler option is better."

D3. **A dot stays, or makes one move. A move's ends are a place or
nothing.** *new*

D4. **Paint that leaves goes out of sight where it is. Paint that
arrives comes up where it belongs. They are one function, played two
ways.** *old, 3, for being seen; new for how it moves*

D5. **A change played backward is the change forward, mirrored.**
*new*

D6. **Paint that the story does not hand on does not travel.** It
goes, and other paint comes. *new.* Craig: "Yes, go and come."

D7. **Paint the story hands on is named: where from, where to. It
travels in sight, by a wind.** *old, changed.* A journey begins where
the dot is, the way it was going; it ends at its place, going as its
place goes; it never doubles back. *old, 11, for the journey itself*

D8. **A dot wears the look of the thing it is leaving until it is out
of sight, and of the thing it comes to when it comes up.** *old, 2*

D9. **Nothing a reader sees changes at a stroke.** Where a dot is, how
much of it is seen, its colour, its strength, its size. *old, 6*

D10. **A change that is interrupted goes on from what is showing.**
*old, 4*

## E. How much paint

E1. **A thing has as many dots whatever else is in the scene with
it.** *old, 2*

E2. **A thing has as many dots whatever size it is shown at.** *old, 1*

E3. **A thing's count is its own: its density, and its own size.**
Nothing is shared out among what is on a page. *old, changed.* Craig:
"If a tree needs 10k dots, we give it 10k dots."

E4. **What the device cannot draw is said when the book is prepared**,
by the page that asks for it. Nothing is shown that cannot be filled.
*old, changed, 3*

E5. **New paint always comes into sight.** *old, 1*

## F. Settings

F1. **Anything a holder says is true of all it holds, unless one of
them says its own.** *new*

F2. **Measures compound; choices are the most particular one.** *new*

F3. **Pace is each thing's own count of time.** A change of pace does
not make anything jump. *old, 1, for a thing that swings*

F4. **A setting that cannot be turned while it plays says so.** A name
there is no setting of is refused. *old, 1*

## G. Time, and the same again

G1. **The picture keeps time with the world.** Work that is not a
picture takes no time in it. *old, 7.* Kept as it is.

G2. **The same book, played the same way, is the same every time.**
*old, 2*

G3. **A saved moment, put back, goes on exactly the same.** *old, 9*

G4. **Read at one moment, the picture is the same however many steps
got there.** *new*

## H. Painting

H1. **How a dot looks is decided once, and whoever paints is given the
same dabs.** *old, 3.* Kept as it is.

H2. **Painting changes nothing in the game.** *old, 1.* Kept.

H3. **A stroke is as long as its brush says, whatever its speed and
however often the picture is drawn.** *old, changed.* (Today it is how
far the dot came in its last 20 steps.)

H4. **A thing moved whole does not draw its dots out.** A stroke comes
of a dot moving inside its thing (a wave, a river), or of paint coming,
going, or handed on. It does not come of the thing itself being moved
or resized on the page. *new.* (Craig, 23 November, of the boat
crossing: "the dots move, they end up stretching." Then: "Yes, the
rule.")

H5. **How paint goes and comes is a way, and a way is given.** The
engine asks a way only: where a dot is when it is so far gone; how long
it waits its turn; and, for paint handed on, how far to one side it
bows. It knows no way's look. Whatever a way says, every dot is in its
place when its thing has come and out of sight when it has gone, in the
change's one length, and nothing jumps if the story turns aside. A way
that does not ask whether paint is coming or going is the same both
ways round, backward. *new.* (Craig, 23 November: "The animation from
one scene to the next has some specific rules, but how things animate
in and out of it feels like it could be variable.")

---

## What the old tests hold that the new engine will not

By decisions already made. Each is a thing the old engine does, held
by a test, that is given up on purpose.

| What the old engine does | Tests | Given up by |
|---|---:|---|
| Paint used again travels to its new place, by a wind, unseen | 6 | "go and come" (D6) |
| A wind's waits are a share of the journey; who leaves first | 1 | open: Craig's to decide |
| Paint that nobody has a place for is pushed and drifts apart | 4 | a way is a function of time; `fade` is the way |
| A way of going may take its own time (`dust`) | 2 | one length (D2) |
| A thing may take its own time to move | 2 | one length (D2) |
| One share for the whole book, lowered and never raised | 3 | each thing its own count (E3) |
| A thing that may not be thinned | 2 | each thing its own count (E3) |
| A thing that becomes another picture: each dot given a place near it | 5 | open: Craig's to see three ways |
| Asked a third colour while turning, a dot starts from the nearer | 3 | go and come: a dot does not turn colour in place |
| New paint is put down beside its place and drawn in | 2 | arriving is leaving backward (D4) |
| A scene may say what follows it, of itself | 4 | open: "by way of" needs its rule |

About 34 of the old engine's 173 tests hold things on this list.

## What is not yet a contract, because it is not yet decided

1. A thing becoming another picture of itself.
2. Leaving and arriving at once, or one after the other.
3. Whether a wind still says who goes first.
4. When paint is taken from a thing that stays, whether it fills
   again.
5. A tap in the middle of a change.
6. Pace as one knob, or running and swinging apart.

## Counting

- 42 contracts above.
- 29 are held today by the old tests, as they stand or nearly.
- 5 are held today in an older form of the rule (A4, D7, E3, E4, H3).
- 8 are new: nothing holds them yet (A3, D2, D3, D5, D6, F1, F2, G4).
- The old tests are 173. About 34 hold what is given up. The rest hold
  a contract above, or one of the three parts kept as they are (the
  clock, the dabs, a journey's route).

The numbers of tests beside each contract are Claude's sorting of the
tests by their names, done once by reading. They are near, not exact.
