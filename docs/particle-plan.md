# The particle engine, built again from what we now know: a plan

**Status: history.** The plan of 23 November. Overtaken. What is true
of the engine now: `particle-blueprint.md`.

Third draft, 23 November, by Claude, for Craig. Astra has reviewed the
second; what that changed is section 8a and is marked **(Astra)**
where it lands. **Nothing here is built.**

Craig: "given everything that we currently know, let's try building
this whole thing from scratch again and see how it falls out. This
comes after we write a plan, check in with Astra, and make sure that
it is the best design we can come up with. And that there's nothing
else that's bolted on. Everything should feel emergent, like one
coherent system." And: "I would love for this plan to be written down.
I would love for you to pressure test it."

The first draft is in the history of this file. This one has Craig's
decisions in it, and the pressure test (section 8), which changed the
plan in five places. Those are marked **(changed by the test)**.

**What governs every choice below.** Craig, 23 November, reading
Astra's review: "I think if we miss some functionality by a simpler
engine, that's totally fine ... It doesn't have to necessarily match
what we currently have. What I want to do is just make sure that we
have clearly defined rules that work well together." So where a
simple rule and today's behaviour disagree, the simple rule is taken,
and what is lost is written down.

Read with `docs/particle-contracts.md`.

---

## 1. What it is for

Pictures made of dots of paint, that change into one another, for a
storybook. Later an editor: a doodle is the source of truth, becomes a
thing seen from several sides, and a story is arranged to follow its
words, by a person or by an AI.

So: one system a person can hold in their head; a book that is plain
data; fast enough that it never gets in the way.

## 2. The five ideas

As Craig agreed them, and as Astra's review narrows each **(Astra)**.
One was sound as written; four needed saying more exactly.

| | The idea | What it is exactly |
|---|---|---|
| 1 | Everything is inside something, and is said in its measure | True of WHERE things are: frames inside frames. But what a thing inherits its settings from, what it stands on, and whose paint it takes are three other relationships, and are not the same tree. A boat may take the scene's pace while standing on a river, without taking the river's brush |
| 2 | Nothing is set. It is given somewhere to go | True of everything a reader SEES. Who a thing is, whose a place is, and how many dots there are, are simply so. What is promised is that what they show changes over a time |
| 3 | A scene is a list of who is there, and a change is the difference between two lists | Sound. Compare what each thing IS as well as whether it is there; then join that to what is showing at this moment |
| 4 | Paint is neither made nor lost on the stage. It moves | Since "go and come", using the same dots again is housekeeping. The rule that matters: every dot is some thing's, and paint changes hands only where the story says so |
| 5 | A change is the same played backward | True of a change's SCHEDULE: one prepared timetable, read either way. It does not follow just from each end using its own settings (8a.1) |

"One system" is clear ownership and how things combine. It is not one
formula for everything.

## 3. A small language

Craig: "we're trying to atomize all of the little pieces that go into
this and build them up into something that arrives at what we
currently have. Almost like a little domain-specific language."

### The words

| Word | What it is |
|---|---|
| **Asset** | Something drawn: a painting, a doodle, the views of one object. Never changed once given. |
| **Form** | One picture of a thing, ready to play: its points, their colours, how they move. Data. |
| **Thing** | One of the cast, or one piece of a place: a form, a frame, places, dots. |
| **Place** | One spot in a thing that one dot may hold. |
| **Dot** | One particle of paint. |
| **Move** | A dot going from somewhere to somewhere. Either end may be nothing. |
| **Change** | Going from one scene to the next. |
| **Dab** | What is painted for one dot, in one picture. |

### Who holds whom

Book, scene, a thing as the story made it, that thing as this scene
has it, a line in it, a place, a dot.

### What can be said, and how it is inherited

Anything said by a holder is true of all it holds, unless one of them
says its own. Craig: "if I have a boat and the stage scene has a
specific kind of setting, then that boat inherits the stage settings
... If the boat moves to another scene, and we'll say it's faster,
then the boat moves faster."

There are two kinds, and they are inherited differently
**(changed by the test)**; and each setting has its own rule within
its kind **(Astra)**:

| Setting | How it is inherited |
|---|---|
| where, which way, how big | frames combine, as frames do. (Where and how deep are not multipliers.) A thing as the story MADE it at a size, and as a scene SHOWS it at a size, are not two frames to be multiplied |
| **pace** | rates multiply; and each thing keeps its own running count of time, so that a change of pace does not make it jump |
| **quality** | the device's, said when the book is prepared. It picks a steady share of each thing's paint: turning it does not shuffle what is there |
| **density** | the most particular one. (Today it settles four things at once: how many dots, how faint, how far they settle from their places, how strongly they are held. That is what makes a firefly a firefly, and it must have its like here) |
| **length** | the scene's: one for the whole change (see 8a.1). In the scene's own seconds: three seconds at half pace are six on the page |
| **brush** | the most particular one, with what the painting itself says of its brush as the beginning |
| **way** | the most particular one, at whichever end the dot is |
| **wind** | belongs to the handing-on between two things, not to either |

Pace is to time what size is to space. That is idea 1, and it is why
a book-wide "slower" still slows a river that has its own speed.

When what a thing inherits changes from one scene to the next, it goes
there over the change (idea 2), not at the tap.

So, for nothing: a river with long strokes beside hills with short
ones; a boat that always rises when she goes; one quiet page.

**What makes a thing look like itself is said on the thing** (its
brush, its density), and goes with it. **What gives a page its feel is
said on the scene** (pace, way, length). Craig: "I would need to be
careful about ... the dot size being explicit ... because that would
also carry over."

### What happens, and all that happens

- A thing: stays; moves, grows, turns; becomes another picture; comes;
  goes.
- A dot: stays, or makes one move.
- A move: leaves, travels, arrives.

## 4. A change

**For each dot, one move:**

| From | To | |
|---|---|---|
| a place | the same place | it stays |
| a place | nothing | it goes |
| nothing | a place | it comes |
| a place | another place, **named by the story** | it is handed on |

**Leaving and arriving are one function** of how far through, giving
where the dot is from its place and how much of it is seen. Leaving
plays it forward, arriving backward. A **way** is one such function:
fade, scatter, rise, fall. It has one length. Craig: "One function.
Mirrored." "Isn't this part of decay?"

**Paint handed on is said outright** **(changed by the test)**. Craig:
"#1 should be explicit ... we would point to a specific area where
we're gathering color from. E.g: the gold from a sail turns into a
golden thread?" The story names where it comes from (a thing, a part
of it, a colour of it) and where it goes. It travels by the wind, in
plain sight, with no decay.

**Paint that is not handed on simply goes, and other paint comes.**
Nothing travels unseen. See 8.3.

**The look of a dot** (size, strength, colour, what it is painted
behind) is its thing's. Leaving, it wears the look of the thing it is
leaving; arriving, of the thing it comes to.

**Whose way, whose length?** A dot leaving uses what the thing it is
leaving inherits; a dot arriving, what the thing it comes to inherits.
So going there and coming back are mirror images without a rule
saying so.

**No rule for going back along its own path.** Craig: "I don't care to
have explicit logic for this. The behavior should emerge from the
algorithm."

## 5. How much paint

Craig: "Each item should get its own dot count. There shouldn't be a
fixed allocation that divvys them up on the page. If a tree needs 10k
dots, we give it 10k dots."

- A thing's count is its density and its size. Nothing on the page
  with it changes that.
- The device has a limit: how many dots it can draw. Preparing the
  book says, page by page, how many it asks for, and whether that can
  be drawn. Craig: "a clear limit like that makes sense."
- **Quality** is a measure, inherited from the book: a phone asks for
  a share of everything.

## 6. The whole of it, in one page

```
book + assets  ->  preparing  ->  things and places  ->  dots  ->  dabs  ->  painting
   (data)          (once)          (frames)             (moves)   (one each)
```

**Preparing**, once: every form is made from its assets; each thing's
count is settled; the book is checked, and what is wrong is said by
the line of the book it is in; what the device cannot draw is said.

**Each step:** things move; places follow their things and their own
motion; dots follow their moves; one dab is made for each dot seen.

**A change of scene:** the difference between two lists.

**Everything a dot does is a function of time** **(changed by the
test)**: where it is at rest, how it runs along a line, how it leaves
and arrives. Nothing is pushed and left to coast. That is what lets a
way be played backward, and what would let the graphics card work out
every dot. See 8.5.

## 7. What is kept, and what is made again

**Kept as they are:** the dabs and the two painters (`dabs.js`); the
clock; how a painting becomes points; a journey's route; the winds;
the book's format; everything Craig settled by eye (`docs/engine.md`).

**Kept as what must stay true, but written again**
**(changed by the test)**: the tests. See 8.6.

**Made again:** the engine's core; forms as data; relationships
between things ("on", "under"); the stage's settings.

---

## 8. The pressure test

Claude went through every word a layer can say today (`layers.js`,
its first 150 lines), the winds, the twelve-page book and the tests,
and tried to say each in the language above; and set the five ideas
against each other. What held is in 8.8. What did not:

### 8.1 "One length for a change" was wrong

A thing may already say how long its own move takes: the boat comes
round over three seconds while the change about her takes two. So a
change does not have one length. **Length is a choice, inherited like
any other.** There is still one function and one way of saying it;
there is not one number.

### 8.2 "The most particular wins" was not enough

Today's "slower" for a whole book multiplies every line's own speed.
If pace were only a choice, a river that says its own speed would
ignore the book. Sizes already compound down the chain. So there are
two kinds of thing to say, measures and choices (section 3). Found by
trying to say `flow` in the language.

### 8.3 Nothing needs to travel unseen

On 23 November Craig set paint to be wholly out of sight on its way.
Then the travelling does nothing a reader can see. But it is most of
what a change costs today: working out which dot goes to which place
is seven tenths of a tap, and at the sea 13,000 dots choose places
over three steps.

So: paint that the story does not hand on goes out where it is, and
other paint comes up where it is wanted. The engine may use the same
dots again; that is its own housekeeping, and paint is still neither
made nor lost (idea 4). Travelling is for paint the story hands on,
in sight.

**This was Craig's to choose, because it gives something up, and he chose it: "Yes, go and come."** The
winds (ribbons, rising, a swirl) were made to be seen, and on 21
November he chose five of them by eye. With paint unseen on its way
they already show nothing but the order things go in. Under this plan
a wind is what carries paint that is handed on. If he wants every
change to stream, that is `seen on the way`, a choice, and the cost
comes back with it.

### 8.4 A thing becoming another picture

The boat's sixteen views are sixteen separate paintings; no dot of one
is a dot of another. Today her dots are each given a near place in the
next view, and half to four fifths of them change colour where they
are. Craig saw that as a flicker.

In the language there are two honest ways, and it is a choice:

- **One picture goes and the next comes**, in place, by the mirrored
  way. Nothing is paired. It falls out of what is already there.
- **Her paint shifts**, as now. It needs a correspondence between two
  views, prepared.

Craig called the turn through views "Much smoother" on 22 November,
which was the second. The first has not been seen. To try both.

### 8.5 A way cannot be a push

Today paint with nowhere to go is pushed and left to slow down. That
cannot be played backward: there is no push that gathers. So a way
must say where a dot is at each moment, not what shoves it. The same
goes for anything else that is to be mirrored, or worked out by the
graphics card. This is a real fork: **a function of time, not a
simulation.** What may be lost is some softness in how a dot trails a
place that moves; where that matters it is said as a lag, which is
also a function of time.

### 8.6 The tests do not carry over as they are

The first draft said the 173 tests would hold the new engine. Counted:
the engine's own tests reach into its arrays (in the largest file, 61
tests and 75 lines that do). They say what must be true in the old
engine's words. What they hold carries over; they must be written
again to ask it from outside. That is work, and it is the first work.

### 8.7 Smaller findings

- **Pace is two knobs today**, `flow` for what runs and `sway` for
  what swings. One, unless Craig wants them apart.
- **Three things are already inherited today**, each by its own
  one-off code: a scene may say `stroke`, `vary` and `yoyo` for all
  its layers. The idea was there; it was done three times.
- **"What a place has switched on"** (leaves falling, fireflies) is
  not a word. It is which things are in the scene.
- **A thing in a scene needs its own level**: "the boat, on this page,
  is slow". The book already says where she is on each page; this is
  the same place.
- **A thing that is whole** (never thinned) stops being a special
  flag. Every thing's count is its own.
- **A line's speed and depth.** Said in the thing's own measure and
  nothing else, a far layer's line keeps its speed on the page,
  because a far layer is already painted larger so that the scene
  looks as painted. The 14 in a hundred the sky gained over the sea
  came from a correction, not from depth. To be checked when built.
- **Passing through pictures on the way** (the boat coming round
  through three views) needs a word: by way of.
- **Haze** (a scene making far things thinner) is a rule over depth,
  not a value. The book does not use it. Left out.
- **Leaving and arriving at once, or one after the other.** At once,
  there are twice the dots for a moment. One after the other, the
  dots that went are the dots that come, and there is a dark moment
  between, which Craig has already asked to be quick. A choice.
- **The mirror is to be measured, with some give.** Chance is in it
  (each dot its own pace). The test: how much of the picture is seen,
  through a change, is the same curve backward for the change back.

### 8.8 What held

- Everything a layer says of its picture (painting, part, lying back,
  tilt, bulge, swell) is a form. Everything it says of its motion
  (slide, runs, swing, arrows and their kinds) is how a form's points
  move: about twelve words, all functions of time already.
- Where it is, how big, how deep: a frame.
- `on` and `under`: relationships between two things in a scene.
- Versions, facing: pictures of a thing.
- Density, brush, pace, way, wind: said by a holder.
- The twelve-page book can be said in it, with the three things that
  were code (places, cast, what is switched on) becoming data or
  dissolving.

### 8.9 What this plan still cannot answer

- Whether a function of time feels as alive as today's engine.
- Whether one picture going and the next coming is as good as paint
  shifting, for the boat.
- How a long stroke looks on a curving path (pace and brush).
- How fast it is. Nothing is measured.

---

## 8a. Astra's review of the second draft (23 November)

Astra: "This is a promising foundation, but it is not yet the best
design I can see. I would build a new core beside the old engine,
after tightening the contracts and changing the proof." Reasoned from
reading; measured where said. Claude takes all of it. In short:

**8a.1 Each end using its own settings does not mirror a change.** If
one thing leaves over one second and another comes over three, there
and back are not mirror images: half a second in, the first is half
gone; half a second from the end of the way back, it is wholly there.
What mirrors is ONE prepared timetable, read either way. And two
things are not the same: running a change backward, and asking a
scene that is moving to go somewhere else. The second keeps the way
things are going, and so takes another course.

**The simple rule taken for it.** Claude first offered: what goes,
goes from the start of a change; what comes, is there by its end. Then
a simpler one, and Craig took it: "I think every leaving and every
arriving in change takes the same time. I think the simpler option is
better."

So: **in one change, every leaving and every arriving takes the same
time.** A change read backward is then its own mirror with nothing
more to say.

*What is given up:* one thing cannot fade more slowly than the things
around it in the same change.

*And so, for the same reason:* a change
has one length after all, said by the scene, and everything in it
(going, coming, moving) takes that. The test (8.1) found that a thing
may say its own today: the boat comes round over three seconds. Under
this rule, a page where she comes round slowly is a page that says a
longer length. *Given up:* one thing moving slowly while the rest of
the page changes quickly.

Craig, having seen the boat come round both ways side by side: "To be
honest, I don't really tell the difference, so I think just
simplifying it makes a lot of sense." Settled: one length.

**8a.2 "A push cannot be played backward" was too strong.** A push and
a steady drag have a path that can be read at any moment, either way.
What cannot be done is to undo it by pushing again. And "a lag" is not
the same as today's following: a dot that follows a moving place
answers to where that place has BEEN, which a fixed delay does not
give at a stop, a bend or a change of pace. Working things out
directly is to be tried first, and its softness judged; if a small
follower must stay, that does not make the system less one system.

**8a.3 A thing's count needs a size of its own.** Counted from the
size it is shown at, the boat would ask for 56 times as many dots at
her largest as at her smallest. (She has 13,905 at both today.) So: a
thing's count comes from its own size and its density; the size it is
shown at changes its frame and its marks. And what the device can
draw must count paint going while other paint comes, pictures
followed quickly, and a tap in the middle of a change.

**8a.4 "Go and come" is right, and it changes what is seen.** Nothing
needed a particular dot to arrive. But the journeys also settled who
left first and who arrived when. If the order a wind gives is wanted,
it must be said as itself, or a wind with nothing handed on shows
nothing.

**8a.5 Paint handed on needs more than two names.** Which points, and
how many? Does the sail keep those places and fill them again? What if
the two ends want different amounts? May two handings-on want the same
paint? What does it look like on the way? Today paint is handed on
only from things that are going; taking some from a thing that stays
is new.

**8a.6 A third way for a thing becoming another picture:** keep what
corresponds, and let only what does not go and come. The boat's views
were made from one model and then painted separately, which threw
away which point is which; keeping that would do most of it.

**8a.7 The dabs cannot stay just as they are.** A stroke whose length
is its brush's is a length along its path, whatever its speed, and
one curve cannot draw every long winding stroke.

**8a.8 Two things must be words from the start:** standing on a thing
and making way for one are different (the one settles depth, the other
only what is painted over what); and paint that runs, is let go and is
given again (a star twinkling, the galaxy keeping its shape as it runs
inward) is a coming and going of its own, not a place moving.

**8a.9 What the book cannot yet be said in.** Leaves falling again and
again; stars and fireflies renewing; the galaxy's paint keeping its
shape; the boat turning through views while she moves; the boat
keeping her paint as she grows; hills passing the river; the sky kept
while its density and depth change; the winds' order. "The whole book
can be said in it" was too soon. And the names that hand paint on
today need care: the sea's "river" is its middle wave.

**8a.10 For the editor:** keep the doodle, its reading, and what is
made from it, apart, each naming what it was made from, so that
changing a doodle remakes what depends on it and disturbs nothing
else.

**Measured by Astra:** the tests, 173 pass, 3 todo. At full quality
page 8 asks for about 126,445 dots and is given 47,986. A stroke for
the same motion is 0.500, 0.317 and 0.158 long at 30, 60 and 120 steps
a second.

---

## 9. How it is built

**Beside the old engine**, which plays the book until the new one is
judged better. Astra's earlier doubt was about swearing to replace it
before there is evidence; a proof from scratch is what gets the
evidence.

**Held three ways at every step:** tests that ask from outside; the
two side by side on the same book, for Craig's eye; and measuring,
from the first day.

**In this order** **(Astra)**:

| | Step | It is done when |
|---|---|---|
| 1 | The contracts are made to agree with this plan, and what the old tests hold is written down | a list Craig can read; nothing says one length, or paint travelling unseen |
| 2 | **The proof.** Two tiny scenes made for it, not pages of the book. A curved stream that stays. A small rocking thing that changes place, size, pace and picture. Some paint of one colour handed on; the rest goes and comes. Leaving and arriving of unequal lengths, not all at once. A tap in the middle that turns it back, or elsewhere. With the least data format, each thing's own clock, a saved moment, and a count of what is asked of the device | read at one moment, it is the same however many steps got there; what stays keeps its motion; the timetable read backward mirrors each group; a tap mid-change shows no jump; no dot is two things'; a saved moment goes on the same |
| 3 | The same, with a piece of the real boat on the river and a piece of the galaxy | Craig has seen it beside today's |
| 4 | A thing becoming another picture, three ways (8a.6); one thing standing on another; one making way | Craig chooses |
| 5 | The rest of what a form may do: lines, swings, paint that renews | the river runs, the stars twinkle, the galaxy keeps its shape |
| 6 | Ways, both directions. Pace and brush, and the dabs made to draw them | each can be tried from the address |
| 7 | Paint handed on, by its full rule (8a.5) | the gold of a sail becomes a thread |
| 8 | The whole book, as words and numbers | it plays, beside today's |
| 9 | The stage, the device's limit, speed on a phone | a tap holds no picture |
| 10 | The old engine is taken away | one engine |

The proof is not "a few hundred lines". It is whatever passes those
six things. If it fails, little is lost and we know where.

## 10. What may go wrong

- **A rebuild loses small lessons.** Before step 3, every thing found
  by eye that no test holds is written down from the old engine.
- **The look shifts.** Side by side at every step.
- **It takes longer than it seems.** The old engine works throughout.
- **Astra advised against a wholesale rewrite** on 23 November, and
  for changing the old engine one mechanism at a time. Craig has
  asked for from scratch. Step 1 is the hedge: it is small, and it is
  the thing most likely to show which of them is right.

## 11. What Craig decided (23 November)

1. Paint handed on is said outright, from a named place, and may be
   seen all the way.
2. A line's speed is said once, inside its thing. "I'd prefer to go
   simpler though."
3. Each thing has its own count. The device's limit is a stated limit.
4. No rule for retracing. "The behavior should emerge from the
   algorithm."
5. The same way in and out unless said.
6. One function, mirrored. No share for leaving and another for
   arriving.
7. A thing's own way of going should come for free. It does, by
   inheriting.
8. Pace and brush. "Yes, those two."
9. Values are inherited. "That makes a lot of sense."
10. Paint that the story does not hand on does not travel: it goes,
    and other paint comes. Asked, Craig: "Yes, go and come."

## 12. What is now Craig's to decide

None stops step 1.

1. **A thing becoming another picture:** one goes and the next comes;
   her paint shifts; or what corresponds is kept and the rest goes and
   comes (8a.6). To be seen.
2. **Leaving and arriving at once, or one after the other?**
3. **Pace: one knob, or running and swinging apart?**
4. **Should a wind still say who goes first**, now that nothing
   travels unseen? (8a.4) If not, a wind is only for paint handed on.
5. **When paint is taken from a thing that stays** (the gold of the
   sail), does the sail fill those places again, or stay bare? (8a.5)
6. **A tap in the middle of a change:** turn back the way it came, or
   go on smoothly to the new place? (8a.1)
