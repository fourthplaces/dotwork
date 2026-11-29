# The ledger: what Craig has said about the engine

**Status: current.** What Craig has said, in his words. Added to as he
says it.

23 November. Kept by Claude. This is the list a design of the whole
must be checked against, line by line.

**Why it exists.** Craig: "I want to make sure that you're keeping
track of everything that we actually talked about. What's your
confidence on that? Are you fully confident?" Claude was not. The
design draft (`docs/particle-design.md`) was written from a summary of
the conversation and from memory. Checked against this list, it left
out or went against much of it.

**How it was made.** Claude read every message Craig sent in this
conversation, from its saved record: 538 messages, 21 to 23 November.
Each of his short answers was read beside the question it answered.
Also read in full: the plan, the contracts, and the parts of
`docs/engine.md` on fading, winds and journeys.

**What was not read in full.** Astra's nine reviews (about 130,000
characters) were read by their headline findings only. Where they
landed is in the plan (section 8a) and the contracts. The running
record (`docs/particle-studio.md`, 8,700 lines) was searched, not read
through.

**At the end of each point** is where it now lives in the design
(`docs/particle-design.md`, second draft). The first draft was checked
against this list and said 25 of its 85 points, said 8 in part, left
out 35 and went against 11. The second was written from this list, and
then read against it by an independent reader, whose findings were
mended.

Where Craig later changed his mind, the later word is given and marked
*later*.

---

## 1. What it is, and how it should feel

1.1 "It's a rule-driven system ... This is really just a storytelling
platform." Not a simulation. (20 Nov, `engine.md`) *(Design: section 1.)*

1.2 "This should all be emergent based off of the patterns ... the
rules and the effects." (21 Nov) "Natural affordances to the system."
(21 Nov, and many times since) *(Design: section 1.)*

1.3 "knobs / settings / part of the abstraction. we should be building
on what we have." (21 Nov) *(Design: section 9, 17.)*

1.4 "Everything should feel much more zen." (21 Nov) *(Design: section 1.)*

1.5 "It should almost feel like paint moving across the screen." "It
doesn't have to look like fluid; it just has to feel like wind or
energy." (21 Nov) *(Design: section 1.)*

1.6 Oil paint was tried and taken back. "What we had before originally
was pretty good with dots that slightly trailed behind. That seemed
like it was just tasteful enough while still remaining digital."
(21 Nov) *(Design: section 1.)*

1.7 "It doesn't need to look like a leaf. This is like a painting."
(21 Nov) *(Design: section 1.)*

1.8 "People will use this on their mobile phones." (22 Nov) *(Design: section 1, 10, 13.)*

1.9 "I just don't want the engine to get in the way." As fast as it can
be made. (22 Nov) *(Design: section 1, 10, 13.)*

1.10 "If we miss some functionality by a simpler engine, that's totally
fine ... clearly defined rules that work well together." (23 Nov) *(Design: section 8, 14.)*

1.11 "The transitions cannot be designed without taking transitions
into consideration from square one." (23 Nov) *(Design: section 8, 14.)*

## 2. How it is put together

2.1 Three layers: "the actual rendering engine; the dots moving around
the screen; the scene that holds dots together (boat, landscape,
seagull)." (22 Nov) Astra added a fourth owner: the story's timing.
Each hands the next plain facts and none reaches back. *(Design: section 3.)*

2.2 "This whole thing should be pretty much functional ... a timer that
runs on an interval, and then that updates." "There should be like
global state, no hidden state within functions." "Pure with
memoization." (22 Nov) *(Design: section 3, 12.)*

2.3 "Scenes share similar properties to entities, in that the entities
have frames, and then the scenes also have frames. It's the same
abstraction." (21 Nov) *(Design: section 4.)*

2.4 "Almost like a little domain-specific language." (23 Nov) The
plan's words: asset, form, thing, place, dot, move, change, dab. *(Design: section 2.)*

2.5 Values are inherited. "That boat inherits the stage settings ...
If the boat moves to another scene, and it's faster, then the boat
moves faster." "I would need to be careful about the dot size being
explicit." (23 Nov) What makes a thing look like itself is said on the
thing; what gives a page its feel is said on the scene. *(Design: section 9.)*

2.6 Three relationships that are not one tree: what a thing inherits
from, what it stands on, whose paint it takes. (Astra, taken into the
plan) *(Design: section 4.)*

2.7 Kept as they are, by the plan Craig agreed (23 Nov): the dabs and
the two painters; the clock; how a painting becomes points; a
journey's route; the winds; the book's format; everything he settled
by eye. *(Design: section 3, 6, 8, 11, 17.)*

2.8 Everything a dot does is worked out from the time: nothing pushed
and left to coast. The same moment is the same picture however it was
come to. A saved moment goes on the same. (plan, contracts G2 to G4) *(Design: section 3, 12.)*

2.9 The picture keeps time with the world. (the clock; contract G1) *(Design: section 3, 12.)*

2.10 Preparing, once, before the first page: forms made, counts
settled, the book checked, what is wrong said by its line in the book.
(plan) *(Design: section 13.)*

2.11 The graphics card draws ("WebGL drawing", "Yes, settle it",
22 Nov). Whoever paints is given the same dabs. (contracts H1, H2) *(Design: section 3, 11.)*

2.12 Two layers, and the lower one owns the transitions. Shown the
built engine, with paint shooting in the galaxy, and Claude's finding
that it had no idea of a dot's own life (24 Nov): "we do have an idea
about the life cycle of ... a dot, don't we? You place a dot on a path;
you figure out where it's going. Figure out what it's connected to.
This is all just a function, isn't it? Pure. Multiple layers. When an
entity is deleted. It's no longer held, no longer, quote unquote,
rendered. And when it's no longer there, then the rendering engine ...
knows that the 'pixel' is gone. Essentially, what we're doing is we're
rendering these pixels on the screen, and what's above that are just
lines, I suspect, shapes that are moving. And the rendering engine
underneath that handles what refreshes might look like. Including
transitions. So that top layer only cares about the lines, the moving
lines, the flows of these lines. Sprites, entities, shapes, what's
held. And then underneath that, it can be anything we want. If we
wanted to have like watercolors, for example, we could." Before it:
"Don't mend anything." "I want you to make sure that we're discussing
the foundation first." "That we're getting to the root instead of
patching." "The fix should be simple. If it's not, then it's pointing
to a deeper issue." And after: "Maybe what we can do is we can figure
out what that top layer looks like first. Maybe we can anchor that in.
Make sure that it's well designed. And then once that top layer is in,
we can figure out then how to render that bottom layer." *(Design: not yet. The second draft and the engine
built from it put the transitions beside the scene, in one layer.)*

2.13 The layer underneath is a tick, with no timer of its own. Asked
whether it should be worked out from the time or simply watch
(24 Nov): "my sense is potentially even decouple the bottom layer from
even the timer. It should be almost like on tick. I should be able to
define at any point where the frames stand so I can basically sort of
like animate back in time or forward in time. So the timer should
maybe not exist, or even that should be decoupled. Given ... the
frames at the top at any particular point. Render what is below that.
This also takes into consideration ... the previous state that we may
be transitioning from with the dots. So, for example, if we tick from
one state on the top layer, and then all of a sudden an entity is
dead. We know based off of the previous state that there was a death.
And then we can store that. And then transition." Then, when Claude asked for each tick to be told how much time it
stood for: "I don't know about that ... This is just a little bit
fuzzy. I think here's the thing that's bleeding in here is that we're
bleeding in time again." "There could be a step count." "We can also
adjust the steps based off of the user's device, right?" "We can also
run this on an interval ... if we want to be honest about the frame
rate, we can do like a request animation frame and then we can just
run a tick next or tick previous." "Run on interval: let nextFrame =
next(frame);" And of the top
layer as plain dots: "Yes, it reads." *(Design: the paint layer's
page, section 1a.)*

2.14 A transition's paths belong to the top layer. Of the two layers
playing (24 Nov): "Yes, gone" (the flashing). Then: "So the wind
animation is completely off." "the transitions." "movement on the
screen is great." And, while Claude was measuring: "you know what I
think it was - we set paths as soon as we transitioned from one thing
to the next. During transition what if we create paths with a top
layer and then render that?" "As part of the transition layer we can define how
we want pills to render from one state to the next." And, trying it
against another rendering: "suppose we want to have another layer for
watercolor, completely different rendering system. I suspect that the
transition layer can essentially define the paths for the watercolors
and how it transitions from one thing to the next, and so this can go
on for any kind of rendering system." *(Design: the transition
layer's page, a draft.) Today the layer underneath still sets each travelling
dot's route at the tap.)*

2.15 Timing is a function with no clock. Of paint on its way in the
three layers (24 Nov): "it looks like we need an ease in and ease out
function. I suspect that this is just a timing function. Is that about
right? ... right now it feels really abrupt." "It appears there's zero
ease." "I want to make sure this is an easy affordance. Basically just
a function call right?" "I think tweening engines work like this too."
"A tweening engine is basically just a function on a clock. All we
need to do is just take the functions without the clock. We have the
same thing or similar thing." *(Design: the transition layer's page,
section 8b. Built.)*

2.16 A point is on the path it was given, placed by its tick through
its ease. Of the three layers with timing in (24 Nov): "So the dots
are not following the path that they were assigned. They're kind of
spinning to their new path, so they appear to be random. The ease in
the linear transitions is not there still. It's still chunky. My sense
is that the timing function is a little bit off. I don't think you're
addressing it the right way? Essentially the path should be something
like tick -> easeFunction -> actualPosition." *(Design: not yet.)*

2.17 The transition layer, again, in a clean room. Of the three layers
with one step in every picture (24 Nov), asked whether the chunkiness
was gone: "No. Not even close. So I think my hunch is that the
approach to this is fundamentally incorrect. So, I would like to take
a step back and understand how to really bring attention to the
transition layer. In a clean room." *(Design: not yet. What is built
of the transition layer is not to be built on until he says.)*

2.18 What a transition is, by itself. In the clean room (24 Nov): "dot
needs to get from A -> B. There is a path defined there, I suspect,
and then a step function. What else?" Of the rest that Claude listed
(its colour, how much it is seen, its size): "Sure, that's all a
property of 'transition this A dot to B dot' X, Y, Z, Color are all
transition props." To a bare page of plain dots, two arrangements, one
ease, and nothing else: "let's go". *(Design: the clean room,
`playground/demos/transition-room/`.)* Of the bare page, once he could see
it (24 Nov): "better."

2.19 The ease is to be adjustable. Of the bare page (24 Nov): "I would
like to be able to adjust the easing functions too". *(Design: the
clean room. An ease is four numbers, the two handles of its curve; to
adjust it is to move a handle.)*

2.20 An end of a transition may be moving. Of the page with the ease
to adjust (24 Nov): "clear. how does this feel to you?" Asked what
goes into the clean room next, of a B that moves or a curved path: "A
B that moves". *(Design: the clean room. An end is anything that can
say where its dots are at a tick; the one line is unchanged.)*

2.21 At a tap, the dots of what is being left go on moving as they
were; they are not stopped where they were. Shown both on the page
and asked which (24 Nov): "Go on moving". *(Design: the clean room.
It is what the one line gives when each end is read at every tick.)*

2.22 The ease is judged. Of the clean-room page (24 Nov): "easing
works. Great. Move on." *(Design: `particle-transition-whole.md`,
section 2.)*

2.23 The whole transition, on one page, to be built in one go. Shown
`particle-transition-whole.md` and asked whether to build it (24 Nov):
"Yes, build it". *(Design: that page; built, its section 11.)*

2.24 Of the whole transition on the book's pictures (24 Nov): "I think
the thing now is that it needs to follow a windy path. That's the
thing that's kind of missing because it looks a little unnatural."
*(Design: `particle-transition-whole.md`, section 12.)*

2.25 A wind's line is a well. Of the galaxy (24 Nov): "it kind of
folds into a center; it doesn't follow sort of like a windy path.
There's something a little bit off about how the dots gravitate
towards these lines ... picking dots that are closest to a specific
line and then moving it towards there. Like a gravitational well. Is
that easy to do with our system?" *(Design:
`particle-transition-whole.md`, section 12. Built. Judged: "No, still
off.")*

2.26 A wind is paths defined first, which claim the dots nearest them.
Of the paths drawn still (24 Nov): "That's the strange path I was
talking about. It needs to be less from the center. Fewer lines."
"1 define paths, 2 pick nearest dots to path and 'claim' them, 3
animate." *(Design: `particle-transition-whole.md`, section 13.)*

2.27 The paths are a river: random, a fat trunk to thinner branches.
(24 Nov) "Why is it still so uniform?" "It should be random, right?"
"There's so many lines." "They should spider out, almost kind of like
rivers and deltas. Make it like that." "Rivers and deltas. Like a
tree, fat trunk over to thinner branches. Big stream, big river to
small rivers." (See also 5.3, 21 Nov.) *(Design: section 13. Built;
not yet judged.)*

2.28 Variations are welcome. (24 Nov) "You can play around with
different variations. I'm curious how that might work." *(Design:
section 13: the page keeps each as a choice.)*

2.29 The river is judged, and timing is named. Of the river moving
(24 Nov): "So the paths need to be random. This does not look like the
wind actually. It looks kind of chunky, not like how a wind would
blow. Can you really try and look into this? I suspect that the wind
actually needs to come in different times. I think animation coming in
at different times might actually be more necessary, to be honest.
Think about that." *(Design: not yet. See 2.31.)*

2.30 One window for a change; inside it, each its own time. (24 Nov)
"And we can fit that into one transition window." "So, the whole
transition may take a specific period of time. We fit everything in,
we'll say 3 seconds, but within that second, those 3 seconds, some
transitions may be faster than others." *(Design: in the code
(`whole.js`, "paces") and tested. Not on the page, and not judged.)*

2.31 Step back, and think about how wind moves. (24 Nov) "I'm curious
how you think Wind would move. I really want to take a step back. And
decouple from what we currently have and think about the right way to
go about this." *(Design: not yet. Claude's thinking is in the studio
record, marked as Claude's.)*

2.32 A bare sketch of that thinking. Asked whether to sketch it on a
bare page, away from the book (24 Nov): "Yes, sketch it". *(Design: a
sketch, `playground/demos/transition-room/wind.js` and `wind.html`. Not
judged.)*

2.33 Random dots, blown and swirled. (24 Nov) "You know, it might be
really good if you had a whole bunch of elements, dots on the screen,
random dots on the screen, and see how they might blow like wind,
swirl like wind." *(Design: the sketch opens on this.)*

2.34 Many variations to look at, and the old engine's. (24 Nov) "Let's
try a whole bunch of different tests. We had a really, really clear
and crisp example in the old engine. There were like 30 different
variations or something like that that would be good to look at
again." *(Design: fourteen winds on the sketch page, each only
settings. The old page is `playground/demos/winds/`: twelve were made on 21
November, and he kept five.)*

2.35 The paint is to turn into wind, not be blown by it. Of the sketch
(24 Nov): "this doesn't really cut it for me ... We had lines that
these particles followed, like wind, and the effect that we had
previously was actually pretty good. This isn't really cutting it,
unfortunately. Yeah, it just looks like you're moving sand around.
Are not turning into wind. It looks like wind is blowing across the
particles. But what I'm asking for is for the particles to turn into
wind." *(Design: on the sketch: each dot drawn as a stroke of where it
has just been, and carried paint gathering onto a few of the wind's
own lines.)* Shown that, and asked whether the paint is turning into
wind now (24 Nov): "Yes, closer".

2.36 A river, in strokes: the wind gusts and branches. Of the sketch
with strokes (24 Nov): "So, this is getting much, much closer. Is
there any way to do something like a river almost? I would love just
to see how, you know, the wind can kind of gust and branch, and that
can branch." *(Design: the sketch's "rivers and deltas". Not judged.)*

2.37 Areas to go to, and the way there by rivers and deltas. (24 Nov)
"So, what I would love to see is if we have, let's say, a set of
general areas where we want dots to go, then we figure out how to get
them there through rivers and deltas. That'll be really good." "From A
to B, find your nearest river that flows into the nearest delta."
*(Design: `rivers.js`, "riverBetween": a river made from where the
paint is and where it is to go.)* Shown it on the sketch page, in
strokes, and asked whether the rivers and deltas move the way he
meant (24 Nov): "Yes, that's it".

2.38 Try it with a scene. (24 Nov) "Can we try with a scene now? One
scene to the next?" *(Design: the book page opens on "Rivers and
deltas", in strokes.)* Of it (24 Nov): "Stars are shooting across
now".

10.7b Asked again that nothing be patched. Of the rivers and deltas on
the book page (24 Nov): "Wondering if this is all part of the
transition layer? I hope we're not patching code." *(Design: not yet.
Claude's answer is in the studio record.)*

2.39 A dot has a name. Told that the shooting stars, the galaxy and
the 1,106 flights were one fault (a place taken for a dot, because the
name was not part of what is handed down), (24 Nov): "well. I want to
understand why this is happening. Sounds like there's an issue with
the design?" And: "oh interesting. Yeah dots should have names or IDs
right?" *(Design: `particle-named-dots.md`, written on his "Yes, write
it" and built on his "Yes, build it"; its section 13. Not yet
judged.)*

2.40 How fast it is, is asked. While it was being built (24 Nov): "How
performant is this?" *(Design: `particle-named-dots.md`, sections 11
and 13: measured, and not put right.)*

2.41 Named dots are judged better; and every transition is to be by
chance. Of the rebuilt book page (24 Nov): "Better! But we need to
randomize it" "on each transition" "Is that possible?" *(Design:
`particle-named-dots.md`, section 14. Built.)*

2.42 Not all into the middle; a bunch of paths to see. Of a new river
at every tap (24 Nov): "So here's the thing though, it's all going
into the middle. It should kind of, you know, it looks like basically
the same thing. It's not really that random. It should kind of
squirrel around any parts at any point of the page. So, can I see a
bunch of paths? Maybe we can play around with a few." *(Design:
`particle-named-dots.md`, section 15: eight kinds of river, shown side
by side on `rivers.html`. Not judged.)*

2.43 Many patterns at once: long, short, and swirls. Of the bunch
(24 Nov): "I mean, I almost want to see one swirl around the screen. I
mean, wind kind of has many different dynamic patterns. It's not, and
this looks like it's kind of stuck with a specific pattern. So one
might take a really long path. One might take a really short path. One
might dance a little bit before it makes it to its journey. Like going
on a little fun ride." "Like some swirlies." *(Design:
`particle-named-dots.md`, section 15: a stream may swirl, or make a
loop, and "each stream its own way".)* Of the twelve (24 Nov): "I love
the variations of this. This is really good."

2.44 Paint fades almost to black on its way, and comes up in the
colour of where it arrives. (24 Nov) "The thing that I would love to
do is figure out how we can get the particles to fade out during
transition into almost black and then fade into the color that they
find themselves in. Is that an easy thing to do with our transition
logic?" *(Design: `particle-named-dots.md`, section 16: one number,
"shows". Built; not judged. This is ledger 5.4, 5.5 and 5.8 again,
which section 9 of that page had set aside.)*

2.45 A change takes longer. (24 Nov) "Let's increase transition time"
*(Design: the book page's window is five seconds, where it was three,
and has a slider from one to twelve. Claude chose five; the number is
his.)*

10.7c He checks that it is clean. (24 Nov) "Also, I just want to check
in to make sure that we are working on the transition logic and
everything that we're doing is, you know, clean." *(Claude's answer is
in the studio record.)*

2.46 The longer change is better. (24 Nov) "Yeah. Better."

10.7d He asks again, and has it cleaned. (24 Nov) "How clean is this?"
Then: "Okay, cool. Let's continue. Let's clean it all up." *(Done:
`particle-named-dots.md`, section 17. The earlier attempts and the
sand sketch are removed; the top layer holds one scene; three things
inside the layers are put right at their root; drawing is in one
file. Speed is not touched.)*

2.47 The graphics card is to work out where the dots are, in layers.
Told that a tick of a page turn takes about 10.5 thousandths of a
second where 8.3 are needed, and that trimming would not buy several
times over (24 Nov): "may require re-thinking our approach". "I'm
curious about a clean way of doing this with a layered approach. Is
there? I agree that it makes a lot more sense to let the graphics card
render this. It'd be silly to take away a job that is fundamentally
designed for those graphics cards. I was kind of curious what this
entails for the API." And of writing it up: "Yes, write it". *(Design:
`particle-on-the-card.md`, a draft. Not built. Three things in it are
his to decide.)*

2.48 Designed around the card, and planned before it is built. Of the
first draft, which carried the processor's design over (24 Nov): "I
just want to make sure that we actually do this right and that we're
actually fully leveraging the graphics card. Designing around the
graphics card, how would this be built? Maybe we should look at that
first." Told it is the same layers, each a pass on the card: "Cool.
Let's plan that out, and then, given everything that we know, let's
plan out what we have, what we know ... And then I would like to look
at it and make sure that it's the shape that we want. Acceptance
criteria as well, namely, it needs to be on the graphics card. Among
other things. The APIs or the functionality that we hope to expose."
"We also have things like the wind functionality ... the stroke
functionality ... the transitions ... transition in for pixels,
transition out for pixels ... If we can pull that up and make sure
that we keep that into consideration while we design this out." "And
maybe we can sketch out some pseudocode before we really start to
commit and really look at this critically." *(Plan:
`particle-on-the-card.md`, rewritten: what we have, what we know, the
acceptance criteria from this ledger and the contracts, the shape,
pseudocode, what is exposed, and six things that are his to decide.
Not built.)*

2.49 The shape is agreed. Shown the plan and asked whether it is the
shape he wants (24 Nov): "Yes, this shape". *(Each layer a pass on the
card, handing the next a sheet of dots that stays on the card. The six
things that are his to decide are still open. Not built.)*

2.50 The book, worked out on the graphics card, is judged. Shown the
book's page played from the card (`book.html?card`), with the same
page from the processor to compare (25 Nov): "This looks really good."
*(Built: `particle-on-the-card.md`, "What is built so far". The page
still uses the processor unless its address says `?card`: which is to
be the one way is not yet decided.)*

2.51 Which is the one way, and what to do next, left to Claude. Asked
whether the book's page should use the card by default, and in what
order to do what is left (25 Nov): "whatever you prefer". *(Claude's
choice, to be changed if he says: the book's page is worked out on the
card; `?processor` in its address is the way it was, to compare.)*

2.52 The foundation, looked at, and a plan to mend it. Asked whether
the code's rough places point to anything deeper (25 Nov): "I want to
make sure that none of this is indicative of any stink." "anything
about the architecture / foundation?" "Is the engine design right?"
Told the core is right, three joints are wrong, and the floor (what
the book says) is not designed: "is everything fixable?" Told yes:
"great let's save this plan and knock them out one by one". *(The
plan: `particle-foundation.md`. The same tick the same strokes however
it was come to; a stroke's length in seconds; once and every tick kept apart; then the
floor, drafted for him.)*

2.53 The floor. Shown the draft of what the book says to the engine
(`particle-floor.md`: entities said once, scenes that place them, three
ties, sameness said by the book, every word kept or refused, all plain
data) and asked whether it is the shape he wants (25 Nov): "Yes, this
shape". *(Built: `particle-floor.md`, section 9. The book is one file
of plain data; `src/said.js` is the one place its words are written.
His answer was to the shape. Still open, and not built: the words
themselves, depth seen, hills parting, a thing's own dot count, and
three things carried over from the old scene file.)*

2.54 The floor is seen. Of pages 4 to 11, where eleven things have
their own names now and their dots are dealt afresh (25 Nov): "looks
great." And of the code, told the old name was still on what the floor
had changed: "Okay, let's continue renaming. Let's make sure that we
feel great about the code." *(Done: `particle-floor.md`, "Seen, and
renamed through".)*

2.55 Of what was still open after the floor (the floor's words, depth
seen, hills parting, a thing's own dot count, a second cold read of
the card) (25 Nov): "go ahead". *(Claude's reading: do what needs no
eye, and bring the rest as designs. Built: which entity is painted
over which is decided by "on" and "under", so the boat is over the
river on page 5 and hills part by rule and not by accident; and an
entity may say its own dot count. Designed, not built: depth seen.
`particle-floor.md`, section 10. The words themselves are still his.)*

2.56 Depth, seen. Shown the design (two numbers the painter is told,
each nothing until turned: darker with distance, smaller with
distance) (25 Nov): "Yes, build them". *(Built: two sliders on the
book's page, at 0. The numbers for where far begins and how small are
the old engine's (4.2). Not yet seen by him. The tilted view is not
built.)*

10.20 "let's fix whatever feels a little funky. I want to make sure
this is all clean and perfect and great and you love it. I want to
make sure you love it." (25 Nov) A fresh reader audited the whole
engine cold: forty findings. The plan was written, then all of it
done, changing nothing the engine does. One word for one thing (a
form, a holding, and ten more); what was said twice, said once; what
nobody read, out; comments and tests that said more than was so,
corrected. Two things left, each with its reason. *(`particle-clean.md`,
section 10.)*

10.21 Asked whether a fresh reader should check the cleaning cold
(25 Nov): "Yes, read it cold". Its verdict: not clean; the renaming
had stopped at the code's names, and one more thing of the kind the
cleaning removed was still there. Thirty points, each checked and
mended or left with its reason. *(`particle-clean.md`, section 11.)*

10.22 "I want to make sure that the architecture holds, that
everything is nice and clean and sharp. That's the consideration that
I have, that nothing is bolted on. I think it's papered over."
(25 Nov) Told where: the record a thing is worked out from holds
functions, not numbers; the book's entities are flattened into the
old layer at the door; the card, which is the default, is held only
by pages opened by hand; and four things are features under a tidy
name. Asked whether to write these up as a plan: "Yes, write the
plan". *(`particle-architecture.md`. Not built.)*

10.23 Of the plan (25 Nov): "Yes, start with A". *(Done: the card's
six checks run by one command, with no window, in 36 seconds:
`npm run checks`. Proved to bite by breaking a sum of the card's on
purpose. `particle-architecture.md`, section 8. B and C not begun.)*

10.24 Of B, the record as data, while a cold reader was still judging
the structure (25 Nov): "go". *(Done: a record is numbers and names;
it copies as data. The reader then showed the plan wrong about what
stands in C's way, and found a tap after stepping back sets out from
the wrong thing. `particle-architecture.md`, sections 8 and 9.)*

10.25 Of B, and of the bug the cold reader found (25 Nov): "Yes,
commit, mend it". *(Done: a tap after stepping back sets out from what
was showing; the card is warmed before the first page, as the
processor is. How far back a show may be stepped is not changed: it is
his. `particle-architecture.md`, section 9.)*

10.26 "Yes, commit, go on" (25 Nov). And, while it was going: "are
you happy so far?" Answered: yes, more than this morning, because the
last three things were held by something other than Claude's word;
and not yet with C. *(C's cases are written as tests, with no engine
code changed: nine, of which seven do not hold today and are marked.
`particle-architecture.md`, "C's cases".)*

10.27 Three things that stood before C, each put to him with what
Claude would take (25 Nov): "Yes, both" (commit C's tests, and take
the three). *(So: an entity that says no size of its own is itself at
the size it is first shown at in its book. There is no camera in the
engine: a tilted entity is turned in its frame and drawn flat; this
changes how the galaxy looks, and he has not seen it. A form may be
shared: an entity names its form, and several may name one.)*

10.28 "Yes, commit, go on" (25 Nov), twice. *(C's first two steps:
an entity's own size when it says none; and which way it faces is its
frame's, as a mirror. The second moved the gull on pages 3 and 4 by at
most 1.3 thousandths of the page, and nothing else. Not yet seen by
him. `particle-architecture.md`, "C, the second step".)*

10.29 "Yes, commit, build it" (the galaxy with no camera), and while
it was built: "I want to make sure these are clean fixes." (25 Nov)
*(Built, not committed: `particle-architecture.md`, "C, the third
step". It takes a sum out of two files and adds none. Two things say
no: the book as it was, as it must until he has seen the galaxy; and
the card's check at an hour in, by the known drift, which is now over
its bar and is to be mended at its root, not loosened.)*

10.30 Of the galaxy with no camera, after asking whether it and blur
were one thing ("The galaxy particles move on lines, so they should
blur with or without camera. Are we saying the same thing?" Yes: the
camera is only where the disc is drawn): "let's move on" (25 Nov).
*(Taken as: keep it.)* And of the drift: "whatever is the clean fix
that integrates well with the engine. No patching or papering over."
*(Done: the processor says where each running place stands, by one
sum, and the card carries on from there. A day in, 1.2 millionths of
the page. `particle-architecture.md`, "The galaxy kept".)*

## 3. Entities

3.1 "Instead of a thing, let's call it an entity." (22 Nov) *(Design: section 2.)*

3.2 "Particles can remain with the boat as it moves between scenes.
Right now it's just dying and being reborn ... something is still
alive, and so particles shouldn't leave that live entity." (22 Nov)
Contract B2: an entity carries its paint; moving, growing or turning
lets go of nothing. *(Design: section 4, 7.)*

3.3 An entity has pictures of itself, and each picture may have its
own motion. "Multiple states for anything ... a profile front-facing
with various states, and those could have various frames ... three
depths to any object." (22 Nov) *(Design: section 4, 5.)*

3.4 "The sailboat is basically a sprite ... If it can move, sway, or
change shapes, that would be awesome." (22 Nov) *(Design: section 4, 5.)*

3.5 Turning to face the other way. "This should be possible with any
entity." "If we do a rotation, the particles actually just shift. It's
not like an actual rotation, it's the particles that move to the other
direction." Asked if she now turned as pictured, by shifting: "Yes."
(22 Nov) Contract C5. *(Design: section 4, 7.)*

3.6 The boat seen from many sides: "like you're taking a picture from
all different angles." Coming round through views in between: "Much
smoother." (22 Nov) *(Design: section 4, 7.)*

3.7 An entity moves from place to place smoothly, not at an even
speed. (22 Nov) *(Design: section 4.)*

3.8 The boat has the same amount of paint from every side. (22 Nov;
it ended her exploding as she moved) *(Design: section 4, 10.)*

3.9 Paint an entity lets go of. First: "it should just drift away ...
Kinda like dust." (22 Nov) *Later:* "they should just fade out.
Particles should not get smaller than they actually are. Or split
apart even further." (23 Nov) Then: "scatter looks good. what about
fade?" *(Design: section 6, 8 (answer 5).)*

3.10 One entity standing on another, and one making way for another.
"Hills part for river." (21 Nov) "The river is hiding the boat
completely." (22 Nov) Contracts B5, B6; Astra: both "must be words
from the start". *(Design: section 4, 11, 13.)*

3.11 Two entities made from the same drawing may be on the page at
once. "Multiple birds moving from scene to scene ... a consistent
motif." (21 Nov; contract A3) *(Design: section 4.)*

3.12 LOCKED: what a thing is (25 Nov). Lost in Claude's words
("I have no idea what these things mean ... A landscape is an entity,
a page is an entity, right? ... Plain English, plain."), then: "So a
piece of the thing that's just a sprite, right? So there's no piece of
a thing. It's just dots, a painting with different sprites, ways of
looking at it." And: "Well, same with the boat, same with everything.
We have an object, an entity, it's a sprite. I want to lock in what a
thing is. It's a sprite that we can shuffle through."
*(So: three sizes and no more. A page. A thing on it. A dot. A thing
is a sprite: one or more pictures of it, each made of dots, that can
be shuffled through. There is no "piece of a thing" in what a thing
is. This is 3.3 and 3.4 said again and made the rule. Two things in
the book use pieces today, and are now out of line with it: the
gull's wings, which swing as a marked part of one picture, and the
maple, which is one picture cut into four. How those are brought into
line is not decided. Plain words from here on: page, thing, picture,
dot. `particle-blocks.md`, section 3.)*

3.13 A shape on a line (25 Nov): "right and so we can have a line
where a shape travels between both ends. Could be the leaves of a
maple for example."
*(Taken as: a line, and a thing that travels it from one end to the
other. With 3.12, the thing is a sprite, so a falling leaf is a small
thing with a few pictures of itself, on a line. By the rule of 4.39
the thing was told to move, so its dots ride along as dots. The
engine does not do this yet: the only thing it carries along
anything is the clouds, level across the page. And on 21 November a
leaf carried whole "came out like a blob", when a leaf was a few dots
in a round cluster; whether a leaf with a picture of its own does is
his to see. Not built.)* And: "go from one end to the next, and then
back." *(To and fro along the line. The engine does this for paint
today: the hills' paint goes along its line and comes back. For a
thing, it is the same manner on the same kind of line. Whether "and
then back" is a smooth sway, slowing at each end, or an even run that
turns round, is not said.)*

## 4. Paint on a page

4.1 Layers set back in depth. "Canvases that we paint to, sent back on
the z-axis. The whole panels can move from left to right." "The camera
doesn't pan, but the layers do pan." "Move the layers further apart.
Or have a knob for that." (21 Nov) *(Design: section 5, 11.)*

4.2 Depth is real. "Sitting on a Z-axis plane ... an actual world to
play in." (22 Nov) "It should get darker as I go further back into
layers." (21 Nov) Strokes sized by depth: "Depth is better." Dots to
scale: "Keep it." (22 Nov) The view may be tilted to look: "if
somebody does tilt it ... the waves kind of stand out" (21 Nov); "I
want to be able to ... change the camera angle with my cursor."
(22 Nov) *(Design: section 5, 11.)*

4.3 Paint runs along lines. "I want the particles to move on the
wave." "Dots follow a little path instead of just floating around.
Otherwise, it doesn't look like brush strokes." "The hills should
utilize the line bezier curves." (21 Nov) *(Design: section 5.)*

4.4 "Particles following a path to be a bit variable as it moves."
"Reverse flow. Maybe something like a yoyo effect." (21 Nov) *(Design: section 5.)*

4.5 Paint on a line keeps the shape it was painted in and does not
pile up at the start. "The well is basically anywhere on the line.
Instead of at the beginning." (22 Nov; contract C3) *(Design: section 5.)*

4.6 Paint that runs, is let go and is given again, by a stated rule: a
star twinkles, a firefly, a leaf falls, the galaxy keeps its shape as
it runs inward. (contract C4; Astra: a word from the start) *(Design: section 5.)*

4.7 A stroke bends with its path. "The curvature of these strokes
needs to follow the path." "5px pills still need to bend around
curves." "Some strokes bend hard, and the dots need to bend that much
too." (21, 22 Nov) *(Design: section 11.)*

4.8 How long a stroke is. "Length of the dot is a combination of
stillness along speed. If motionless they should just be dots."
(21 Nov) "It was a function of drag and velocity." (23 Nov, taking
back a trial that made "inchworms") *(Design: section 11.)*

4.9 "For things that are stationary, the dots should not stretch ...
colors only stretch if they follow a path, if they are moving
independently." (21 Nov) Said again and made the rule on 23 Nov: an
entity moved whole is not smeared. *(Design: section 11.)*

4.10 No blur and no shadow behind moving dots. "The dots keep blurring
when they move. This is jarring." (21 Nov) *(Design: section 11.)*

4.11 A dot drawn out into a stroke gets fainter, not thinner. "Fainter
is better." Thickness: "Settle 0.6." (22 Nov) *(Design: section 11.)*

4.12 Effects come out of the rules and may be layered: twinkling
stars, fireflies, falling leaves ("like a leaf catching wind", "very
few leaves to fall at a time"), a very slight glow, which he then set
to nothing (21 Nov; `engine.md`). *(Design: section 5.)*

4.13 Pace. "A speed of flow ... for a storybook, something much
slower." (22 Nov) "I think the transitions moving faster would be
great, and then having a way to make sure that when we're on a page
that they're actually quite slow." (23 Nov) *(Design: section 9, 11.)*

4.14 Brush. "A river with long dots. And moving hills with smaller
dots. Or wind with smaller dots." "A viscosity of the air ... slower
moving waves, and longer tails." "The viscosity can happen per line."
Pace and brush: "Yes, those two." (23 Nov) *(Design: section 9, 11.)*

4.15 The same dot stays the same dot. "Literally same hill. Same dot."
"Like they were removed and re-added." (22 Nov) The promise in
`engine.md`: a dot that is only being carried does not change at a
change of scene. *(Design: section 7, 8 (rule 2).)*

4.16 A still page is calm, not dead. ("Calm", 21 Nov) *(Design: section 5.)*

4.17 A dot that begins or ends does it with a small fade. "I'm looking
at the river on the homepage, and when particles live or die, I think
there should be a small transition. The fade-in, fade-out." (24 Nov)
Done on the reader's home page only (the river in the sphere,
`packages/particles`). The new engine's top layer still begins and
ends a round at full strength: not done there, and not asked for yet.

4.18 Of the new engine: "I want to understand what the issues are with
the new engine, and I want to make sure that any changes are clean
additions. One of the things that is apparent to me is there is no
fading in, fading out of particles as they arrive on the scene and
leave the scene. They just appear and then disappear." (24 Nov)
Measured, and so: at rest every dot that arrives or leaves does it at
full strength. *(Studio: "The new engine: dots appear and disappear".)*

4.19 Where it belongs. "This is just generally the behavior of ...
these particles as they appear in relationship to the layers above.
That is ... the arrival of these particles and the death of these
particles ... and this also goes into ... how particles ... behave
when they move from one point to the other. And so we have this drag
that I suspect also belongs to the rendering side of things, correct?
... this should be an easy addition because presumably we already
have ... some of this logic around particles and how they should
behave." (24 Nov) He is right: the drag is the strokes layer
(`transition-room/strokes.js`), on the rendering side, and it already
asks whether a dot was there a few ticks ago. Arriving and leaving are
the same question. Where a dot goes is still the change's, not the
rendering's. Not built yet.

4.20 Of leaving: "the leaving part is kind of interesting ... I want
to make sure that we design for that. Are you confident that it
fits?" Then: "Okay, great. Let's design this." (24 Nov) *(Design:
`particle-coming-and-going.md`, for him to judge. A dot falls out of
sight before it ends, since when it ends is known ahead; so nothing is
drawn after it has gone. Not built.)*

4.21 "Okay, and do you like the design of this?" I said: the part at
rest, yes; the part in a change, less, because it made up for the rule
that cuts a travelling dot short; and that I would change that rule on
the same page. "Okay, sounds good. Let's try that." (24 Nov) *(Design:
`particle-coming-and-going.md`, second draft. The rise and fall are in
the picture, not the drawing; a dot travels only if it and the dot it
is going to will both still be there when the window ends, so every
dot that sets out arrives. This replaces 6.x's "a dot is over when
either place holds another dot". Not built.)*

4.22 "I want to make sure that you're happy with this design." "Is
there a simpler design that satisfies exactly the problem that we're
solving?" (24 Nov) Yes. *(Design: `particle-coming-and-going.md`,
third draft: the top layer says one more fact, how near a point is to
either end of its time; a dot has one more number, how much of it is
here; the drawing multiplies. One number to set. The rule change of
4.21 is taken out: it was for a fault he had not raised. Not built.)*

4.23 "Yes, build it" (24 Nov). Built, tests first. At rest the most
that is painted of a dot as it arrives or leaves is one step, where it
was all of it. *(Design: `particle-coming-and-going.md`, section 10.)*
Not yet seen by him.

4.24 Which dots are drawn out, said again. (25 Nov) "Wondering if we
can be selective about what dots blur and which ones don't? Mainly,
looking at particles that are following a path vs entities that are
moving with fixed points. E.g: a sail transitioning from one place to
another shouldn't blur because it's the whole thing moving, not the
particles themselves. Is this easy to do?" This is 4.9 ("colors only
stretch if they follow a path, if they are moving independently"; an
entity moved whole is not smeared), which the new engine does not
keep: its strokes see only where a dot is on the page, and cannot
tell an entity moving from a dot moving. *(Claude's answer: not easy
today without a patch; clean once an entity has a frame apart from
its inside, which is the plan's C. Not built.)*

4.25 Of the sail still blurring, and stepping back from the fix
(25 Nov). "solid objects are still blurry when they move. Like the
sail." Then, stopping the build: "NO more coding." "we're designing
now." "I'd like to understand ... the nature of these specific layers
... we have movement going on where dots follow a path. That
information is presumably somewhere. When we're asking a dot to follow
a path ... we're asking a specific behavior." "We have some way of
drawing. We have some way of defining that behavior. Have some way of
painting that behavior." "The painting layer is sort of like a
projection of that, the logic that is above." And: "I really want you
to pressure test this ... the behavior of the dots, what we're asking,
what's being painted, what's happening, everything about motion, what
might be asked of in the future. We have wind, we have a lot of knobs
to play with."
*(Design and the test of it: `particle-behaviour.md`. Claude had first
proposed taking the frame's motion out of each stroke; measured on the
boat, that would have left the sail blurry on most turns, and he was
told so. What falls out instead is his own rule of 4.9: whoever asks a
behaviour says how much of the dot's way is drawn, and the strokes
multiply. Not built. Five questions in it are his.)*

4.26 The cut that matters (25 Nov): "I think what we want to do is
actually define some of the rules around the behavior. I don't
necessarily care about what happens to these entities as they, for
example, move between stages. It's a matter of ... the behavior that
is defined when we apply specific behavior. For example, if we have a
path and we say that a dot should move along that path, then that is
clearly different behavior than ... an entity moving along a path."
And of the boat: "In the case of a boat moving across scenes, then
that's an entity moving along a path, and that may or may not warrant
a blur. I don't know. For this specific case, I would say probably
not because those dots are fixed. But then again, I think what matters
more is what falls out of the patterns that fit together neatly."
*(Taken as: a behaviour is known by what it is applied to, a dot or
an entity, and not by its kind; and page turns are set aside for now.
Five rules put back to him in `particle-behaviour.md`, section 9. Not
agreed, not built.)*

4.27 The way to find them (25 Nov): "What we're trying to do is
compose a set of Lego blocks that we can put together to come up with
these visual effects. And I suppose what we can probably do is run
through a set of exercises to figure out ... what those algorithms are
so that they actually fit neatly together."
*(Thirteen exercises proposed, and six kinds of block to test them
with: `particle-behaviour.md`, section 10. Not begun.)*

4.28 "Yes, the first four" (exercises); and as they were worked: "when
you draw a line, you can draw an arrow, a direction for where
particles flow. What would be good is to define ... what those rules
might be. Yes, in various scenarios. That's really, really good."
And: "because in the UI we will draw lines + arrows to indicate where
we want stuff to flow"; "we may want a boat for example flowing on a
line". (25 Nov) *(The four exercises and what they found:
`particle-behaviour.md`, section 11. The rules of an arrow, put back
to him with nine scenarios: section 12. Not agreed, not built.)*

4.29 "Yes, 5 to 9" (25 Nov). *(Worked on paper:
`particle-behaviour.md`, section 13. Ten more findings; a grid that
holds seven of the book's effects and three that wait; and that
stacking is nesting. Not agreed, not built.)*

4.30 "Yes, 10 to 13" (25 Nov). *(Worked on paper:
`particle-behaviour.md`, section 14. The whole set on one page:
section 15. What the engine has of it and lacks: section 16. A page
turn turns out to be made of the same blocks. I wrote that the turn
staggers the boat's dots, measured it, and it does not: they set out
and arrive as one. The sail smears only because the strokes draw
every motion. Not agreed, not built.)*

4.31 The editing experience, and what the system is for (25 Nov).
"somebody might draw a boat that goes to the AI. The AI takes the
boat, takes a picture from various angles, and creates a sprite out of
that doodle. And then the user creates another doodle, creates a line,
and then defines a flow of water, for example, or wind ... Maybe they
tell the AI to create a bunch of doodles and create something that
looks like wind ... particles that are flowing on the lines ... at
various times randomly. Also fading in, there's a decay when a
particle appears and then disappears. Also ... the transition ... the
flow of the particles ... must continue as they navigate to their next
place." "Particles that also decay and die that aren't used that are
left over on the screen ... what happens when particles move from ...
a stationary object, such as a boat ... reusing color from another
entity ... the red part of a sail becomes a red thread. I don't know
if that fits. I do, however, want to make sure that everything that
we're talking about actually does fit together, and anything that
doesn't fit, we kind of put off the table for a little bit or discuss
aside ... it's the Lego blocks that I really care about. It's the
system that we really care about, and the limitation of this system is
okay, we don't have to have it do everything that we want. That's
actually pretty expected. It should be limited. That's what makes it
fun."
*(Each line of it written as blocks; a tenth rule, that blocks join
without a break; ten things on the table and seven set aside:
`particle-behaviour.md`, section 17. Not agreed, not built.)*

4.32 "I want to make sure that this ... [respects] the design and the
storybook animation that we came up with. I just want to make sure
that it's actually aligned." (25 Nov) *(Checked by counting every word
the book's file uses, and what changes for each entity between pages:
`particle-behaviour.md`, section 18. Every motion in the book can be
said with the set; every word that waits has a home in it. One gap:
between pages things also change size, depth and facing. Mended by a
bone already there: for an entity, a block changes its frame. How it
looks was not checked.)*

4.33 Pace and brush (25 Nov). Of alignment: "I don't anticipate
everything being completely aligned, but I want to make sure that ...
the Lego blocks roughly make up what we hope to build." "What I did
essentially was try to figure out what the formula was so that we
could arrive at basically what we have." "We're just trying to figure
out what the algorithm looks like. We don't need to be aware of how it
looks, per se." And: "we may want to have entities move at different
paces ... a river that moves down a stream and then it has longer
strokes than ... hills that have a slight movement to them as well.
The river would have longer strokes; the hills would not. Both would
move really, really, really slowly because we're building a storybook
and we don't want to have too much movement that would distract the
reader." This is 4.14 said again.
*(So pace and brush are two numbers: how fast, and how far back in its
own past a stroke reaches. A stroke's length is the one times the
other, which is 4.8. Both said on the arrow, or handed down from the
entity, scene or book. `particle-behaviour.md`, section 19. Not
built.)*

4.34 Timing, thinking out loud (25 Nov): "Transition timing ... is
probably another thing that we want to make sure that we have some
control over. Maybe some variability around timing functions as well,
or transitions as well. I suspect that this is all over ... a specific
window. I think about how a movie editor works, and if you run the
whole thing start to finish, these scenes follow sort of like
keyframes, and so these transition functions ... allow for frames to
be shortened or lengthened." "By the way, I'm just kind of thinking
out loud here." *(Notes only: `particle-behaviour.md`, section 20.)*

4.35 "If it can be made functional, even better, if we can. That would
be ... my general preference, and I'm assuming that we can. But I also
want to be considerate about ... our constraints, and so ... this
would be a preference." (25 Nov) *(It is 2.2 said again, and already
a bone: everything shown is worked out from the time. So each block is
to be a plain sum. Where the constraints are, and why none breaks it:
`particle-behaviour.md`, section 20.)*

4.36 "what I want to do is actually write everything down. I want
your confidence about that. Let's pressure test what we currently
have." And: "I would also love to get an extra set of eyes on this. If
you can give me instructions, I will have another AI look at this."
(25 Nov) *(Written down with how sure Claude is of each part:
`particle-blocks.md`. Read cold by a reader who did not write it:
eleven findings, the main ones checked and true. The set says how
things move inside a scene; it does not say a page turn, which the
first draft claimed. Four things Claude had told him were wrong: that
the leaf is an entity on a path, that every waiting word has a home,
that the first step was small, and that a stroke of a dot's own past
comes for nothing. The page is rewritten; what was found is its
section 9. A brief for another AI: `particle-blocks-review-brief.md`.
Not built.)*

4.37 Astra's read of the blocks, pasted by Craig (25 Nov). Its
verdict: "Not yet a set that demonstrably fits together." Seven
findings; and "the examples currently establish vocabulary coverage
more convincingly than composition. The unresolved joints are
ownership, deformation, simultaneous operations, and time."
*(Astra had not seen the first reader's results. Three of its seven
the second draft had already met. Four are new: a wing that bends is
neither plainly carried nor plainly its dots' own motion; nesting
does not say how two blocks on one thing combine; a stroke's length
is not pace times brush but for steady flow; and a page turn's
window cannot be stretched without changing which dots travel
(checked: true). `particle-blocks.md`, third draft, sections 10 and
11. Claude agrees with the verdict.)*

4.38 "Yes, those two" (25 Nov): the two joints inside a scene, worked
on paper. *(`particle-behaviour.md`, section 22. A wing that bends:
"carried" does not mean stiff; what a block is applied to is what the
author said, and decides how it is painted. A boat that travels and
rocks: every place and path has a home, the painting or the scene;
the painting's happen first and go with the thing. Proposals, not
agreed. Neither needs anything built.)*

4.39 Asked "Do you agree that what the author says, not how a thing
bends, decides whether it is drawn out?": "Yes, agreed" (25 Nov).
*(So: a block applied to a part or an entity carries its dots, bent
or not, and they are drawn as dots unless said otherwise; a block
applied to dots is their own motion, and is drawn out. This is the
first rule of the blocks he has agreed. The four rules for two blocks
on one thing were not put to him and are still a proposal.
`particle-behaviour.md`, section 22. Not built.)*

4.40 Where the line between the two falls (25 Nov): "Well, I suspect
that there's probably a busier curve, and the way that paint draws
around that is up to the painting engine." *("Busier" is taken as
"Bézier": said aloud. Taken as: what is above hands down a curve, the
way a dot came and how much of it; how paint is laid round that curve
is the painting engine's own. This corrects Claude's rule that
"painting decides nothing". It is how the engine already stands: the
strokes hand on the way as places along it, and the painter bends a
ribbon through them, as wide and as faint as it chooses (4.7, 4.11).
And it is where another painting layer would be put in.)* And: "So if
I draw a doodle, that may be translated to a Bezier curve." *(Yes: a
drawn line becomes a curve, and the curve is the path a block is
given. He asked for this for the hills on 21 November, 4.3. Today a
path is written as points and measured into short pieces; a Bézier
would be turned into the same.)*

4.41 The API first, then two builders (25 Nov): "I would love to have
Astra build this in parallel. What I would love to do first is
actually figure out what the API looks like for this. Let's do that
with the most ergonomic API you can think of." *(A proposal:
`particle-blocks-api.md`. The book is the API. A form has a list of
moves; each reads as a sentence: who, along or about what, how. Where
it is written is where it is drawn. Section 9 says the first piece to
build exactly, `brush` alone, with seven things that must be so when
it is done, so that two builders make the same thing. Not agreed, not
built.)*

4.42 The whole of the API, and what it must stand up to (25 Nov): "I'm
also talking about, like, the JavaScript API ... how a developer
actually feeds data into this and whatnot. Let's write this little
language down, and then I would like to pressure test it. I'd also
like to see what it looks like if we were to have a watercolor
painting engine on top." And: "I also want to make sure that this also
translates to Rust, if we could build it in Rust if we wanted to."
*(Written: `particle-blocks-api.md`, second draft, in five parts: the
little language; the JavaScript API (read, make, frame, show, a
painter); what a painter is handed, and a watercolour painter on top;
the same in Rust, with what in today's engine would not translate;
and the first piece to build. Being read cold as this is written. Not
agreed, not built.)*

4.43 Of the API as written: "is this functional? How do you feel
about the design of this? Oop? Or what?" and then: "great. I'd like
astra to review this and then I will get back to you. give me
instructions" (25 Nov). *(Told: functional at its core, not
object-oriented; two thin edges hold state, the show and the painter;
and one reservation, that `frame` as one sum hides the pairing made at
a tap. A brief for Astra: `particle-blocks-api-review-brief.md`.
Claude's own reader came back first, with twelve findings:
`particle-blocks-api-first-read.md`. The API page is left unchanged
until Astra has read the same page; both reads are to be answered
together. Nothing is to be built from it as it stands.)*

4.44 Astra's read of the API, sent on by Craig as an ask to Claude
(25 Nov): revise `particle-blocks-api.md` from the two independent
reviews; make the first piece precise enough "that two builders
working separately would implement the same `brush` behavior"; keep
it on paper; keep the rule of 4.39. Five things asked: `brush` tested
in seconds, not by a stroke's length; defaults settled against real
forms; each check able to be run by itself; the promise of replay
corrected; the other claims tightened.
*(Done on paper: `particle-blocks-api.md`, third draft. Section 16 is
the brief: a shape's brush by its kind and who said it, what a dot
says in a page turn, how far back is kept, how the strokes place a
stroke, and ten checks with named forms, fixed ticks, and what is
expected. Astra's figure was measured again and holds: with a brush
a fifth as long, the far hill keeps 4.1% of its stroke at the turn of
its sway and 20.5% four seconds on. Measured for the brief: carried
things are drawn out a little today (the gull's wings up to a
hundredth of the page), and will not be. Seven decisions are set out
as his, each with what it changes in the book: section 19. Not
built.)*

4.45 How to choose between options (25 Nov): "I think there's an
aligned answer that fits with ... the Lego blocks here, and so ... if
these are knobs that we can play with, then sure, I don't see why not
having either or. But I think the thing that I really care about is
making sure that ... we choose the options that actually fit with the
algorithm that we pick. That isn't bolted on."
*(Held against that, three of the seven "decisions" are not
decisions. The slide along the brush is a move applied to dots, so it
is their own and is drawn out: Claude's pick of "a dot" was the
bolted-on one, and is taken back. A wing is carried, so dots; its
form may say a brush. Paint leaving a thing grows its stroke, because
a trail cannot lengthen faster than time passes. So one thing changes
in the first piece and only one: what is carried loses its stroke.
`particle-blocks-api.md`, sections 16.3, 16.4 and 19.)*

4.46 Of a line with nothing said to run on it (25 Nov): "well, a line
might have an object running on it, right? A line could presumably not
have anything attached to it but then it would just be a line."
*(So a line is a thing of its own: drawn and named by itself, and what
runs on it, paint or an object, is said apart. With nothing on it, it
is a line, and that is not a slip. This is his rule that a path is
only a path, and it is how an author works: the line first, then what
goes along it. It answers the fourth "decision" without choosing
between refusing and guessing. An object on a line is not built; the
word is kept as one that waits. `particle-blocks-api.md`, section 4.)*

4.47 "my sense, I want to make sure this fits too" (25 Nov), of a line
as a thing of its own. *(Tested against the blocks, the book and the
engine, by counting. It fits: every one of the book's 17 forms with
arrows turns into lines and moves one for one, and the sky's four
lines, written out three times today, would be said once. It needs
four rules it did not come with: a line has a home; a move names a
line of its own home; one move of paint to a line; and always named,
with no line written inside a move. It strains at the falling leaf,
whose line is a place on the page written in the leaf's own measure;
that is kept, not mended. One thing Claude had said was wrong: that
one line may carry both paint and a thing. `particle-blocks-api.md`,
section 4.)*

4.48 Of the falling leaf, thinking out loud (25 Nov): "we can also be
pretty creative in terms of some of the behavior here ... one shared
object, or maybe ... a burst of objects, or a burst of dots, or maybe
a mix of shapes ... 5 or 6 random shapes that you shuffle through ...
the top layer can send objects to the bottom layer, the painting
layer. The top layer can be dynamic ... could send dots to the bottom
layer for painting ... Or a collection of items or various shapes.
May resemble dots or maybe even a leaf." "thinking out loud"
*(Notes only: `particle-behaviour.md`, section 23. Measured for it: a
falling leaf today is three dots, of which one falls. The one new
thing in his thought is that a dot might say what mark it is painted
as, a round dot or one of a few shapes. Not agreed, not designed.)*

4.49 The brush, built (25 Nov), on "Great, that sounds really good.
Let's go." *(Built from `particle-blocks-api.md`, section 16, tests
first. A dot says one more thing, its brush: how far back in time its
stroke reaches. Paint that was told to move has one, a tenth of a
second unless a book says otherwise. What is carried has none, and is
drawn as a dot however it is carried: the boat, the gull, the trees,
the clouds. In a page turn, paint that leaves a thing draws out from
where it left. Measured against the commit before: no dot moved, 735
of 735 rows to the bit; the strokes of 209 of 245 shapes are the same
to the bit, and the other 36 are the carried things, now dots. 259
tests pass; the card's checks all say yes. What the building had to
decide is section 16.10. Not yet seen by him.)*

4.50 Homework before adding (25 Nov). Of the brush, seen: "Great. this
looks good." Of what comes next: "are those easy things to add? Things
don't need to follow a line if it's not the right abstraction." "what
about falling leaves?" "assuming these aren't bolted on, I want you to
do your homework before adding."
*(Done by experiment, with nothing added: `particle-behaviour.md`,
section 24. A thing moving on a page is two placings and a page turn
between them, and the engine does it already: tested on page 7 with
the boat moved, every one of 11,354 dots was "the same dot", nothing
but the boat moved, and the boat was drawn as dots. What is missing is
a show that plays it by itself, and that wants designing first. A
falling leaf is 3 dots of which 1 falls, because its line begins at
its middle: a number in the book, not a fault of the engine. A leaf
carried along a drawn line was read through and is not worth building
now: one use, and it would not give the trail he asked for.)*

4.51 "Yes, fix the leaves" (25 Nov). *(Done, a test first. Each
falling leaf's line now begins a little before all of its paint, back
along the way it first goes: so the whole leaf is on its line and
falls. It is a number in the book, set by the script that writes the
book's file (`playground/demos/book/from-the-older-book.mjs`,
"begunBeforeItsPaint"), which says why. The engine's rule is
untouched. Measured against the commit before: only the five leaves
changed, on pages 2 and 3; every other row on every page is the same
to the bit. A leaf is 3 dots that all fall where 1 of 3 did; on a full
page of dots, 9 of 9.)*

4.52 Astra's read of the brush as built, sent on by Craig (25 Nov):
five faults, each with a case; and of them he said: "\"defects\" are
fine is the base holds" "and if ti renders well".
*(All five were run here first and are real. The base holds: Astra
found, independently, 3,299,043 dot values unchanged from the commit
before the brush, the same 209 shapes unchanged and 36 now dots, and
the leaves' change in the five leaves only. Mended simply, a test for
each first: a dot that has not yet set out keeps the brush the turn it
is leaving gives it now; a turn that is going hears the stroke when it
is turned; a dot given again where a traveller landed has that place's
own brush; a brush a little shorter than the longest still begins
where its dot was; a very short brush is not rounded away. Nothing on
a page at rest changed: every dot and every stroke the same to the
byte. Left, and said: a dot that no picture made has a made-up brush
of 65,536 ticks, which can leak into a page turn between hand-made
things, not into the book; and in a turn tapped during another, a
dot's brush may step once as it sets out.)*

4.53 "are there falling leaves?" (25 Nov). Measured: five, on pages 2
and 3, each 3 dots on his screen among some 4,650, and each off the
page about a third of the time. Told what would make them show: "sure
try that - tis doesn't affect the engine right? Just the
illustration?"
*(Right: only the illustration. Two things said of the leaves in the
script that writes the book's file, and nothing of the engine: each
leaf's line ends where it leaves the page, and each leaf has a dot
count of its own, 60 on a full page. Measured after: each leaf is 15
dots on his screen and on the page all of the time. Only the five
leaves changed, on pages 2 and 3; every other row on every page is the
same to the bit. Not yet judged by him.)*

## 5. A change of scene: how it should look

5.1 "The strokes on the screen move almost like wind to their new
position ... follow their path to their next resting place ... almost
kind of like water." (21 Nov) *(Design: section 6, 8.)*

5.2 "It's slightly jarring to see particles fly across the screen ...
a particle can only go so far." (21 Nov) *(Design: section 8 (answer 4).)*

5.3 Paint moves in streams, not each dot alone. "They should be
clumped together and flow like a river that splits into multiple
streams. Like a trunk to branches and smaller branches." "You can pick
one at random ... the dots go into the stream that is picked."
"Grouping particles together into larger groups so that it seems less
chaotic." (21 Nov) *(Design: section 6, 8.)*

5.4 It fades as it goes. "Fade it out briefly as it transitions.
Should feel calmer." (21 Nov) Fading is toward the ground: "Fading out
means increasing contrast until it matches the background." (21 Nov)
And it is smooth: "colors are still chunking in ... It's abrupt."
(21, 22 Nov) *(Design: section 6, 8 (rules 5, 7).)*

5.5 "Be fast to transition the paint strokes out and then bring them
into place where they want to go and then bring light to the new
scene, that way all the colors kind of come in at the same time."
(22 Nov) *(Design: section 6, 7.)*

5.6 "Knobs around how in sync the fade out goes ... a delay between
brush strokes ... all at the same time, or they all go at their own
time ... I still want to see the windy, shadowy shapes." (22 Nov) *(Design: section 8 (answer 4).)*

5.7 "I think the colors should only fade in when they're actually in
position. Not as they are transitioning in. Otherwise, it looks a
little too chaotic." (23 Nov) *(Design: section 6, 8 (rule 6).)*

5.8 "The transitions should be pretty quick. Fading out, and then once
they fade into position, they should fade in ... It's taking a long
time for the grayed-out wind to go where it's designated ...
Gracefully. Since it's all faded out, we can be a little bit more
quick." Seen: "Yes, keep it." (23 Nov) *(Design: section 6, 7.)*

5.9 "It's really hard to see this and say yes without the decay / fade
functionality that we talked about." (23 Nov) *(Design: section 6, 9.)*

5.10 Strokes come in on a curve. "It looks a little spiky coming in."
Then: "There's no spikiness to the strokes." (23 Nov) *(Design: section 6, 11.)*

5.11 Of the storybook with its words (the settled engine): "I would
love the transitions to feel more like wind; right now they're too
fast. And I can't really see what's going on." (24 Nov) This turns
5.8 the other way. The stage's settled numbers then: a journey takes 2
seconds, all of the paint is lost to sight on its way, it goes out in
0.3 seconds and comes up in 0.33. Stills of page 3 to page 4 show the
old picture gone by one second and nothing of the wind. Given a link
with a journey of 6 seconds, six tenths lost to sight, and one second
to leave: "Yes, settle it" (24 Nov). Those are the stage's settled
numbers now. 5.7 still holds: paint is seen in full only where it
arrives. *(`packages/particle-game/src/stage.js`, SETTLED.)*

5.12 "I suspect that we can change the pace and the transition speed,
right? These are simple variables in our engine, right?" (24 Nov)
Yes: each is one settled number of the stage, and each may be given to
one stage, tried from a page's address, or turned while it plays.

5.13 Given a windier link (a journey of 8 seconds, three tenths lost
to sight, 1.5 seconds to leave): "So good." (24 Nov) He has not said
to settle them: the settled numbers are still 6, 0.6 and 1.

5.14 Of the new engine, the tree turning into the valley:
"transitioning from tree to mountains loks like shooting stars"
(24 Nov). Measured and seen in stills: paint is still plainly seen
while it dashes from its place to the river, and from the river to its
new place. It is not a leap, and not today's fade. One number governs
it, how soon travelling paint fades ("fades", 20). It is on the page
as a slider for him to judge; the number itself is not changed.
*(Studio: "Shooting stars, tree to valley".)*

5.15 With "how soon it fades" turned up: "Yes, gone" (24 Nov). The
settled number is 160, where it was 20. (His page had been loaded
again when I looked, so I could not read the number he chose: 160 is
the one my still and my count were clean at. The slider stays.) Asked
"fix is clean?": the cost of a high number was taken out of the line,
tests first, before it was settled.

5.16 Told the new engine's edges (the drag snapping at the end of a
page turn; dots cut short on their way) came from one old rule: "are
the edges easy to fix? I just want to make sure they don't fight the
bones" and then "please fix" (24 Nov). The rule is replaced: a dot
sets out only if it, and the dot it would become, will both last the
window; it has one name all the way; and a change is kept until no
stroke looks back into it. This replaces "a dot is over when either
place holds another dot". *(Design: `particle-coming-and-going.md`,
section 11.)*

5.17 "as these pills follow their path, they're kind of chunking in
again. This is especially when fading in. When they're following their
path, they're a little bit stiff and so they need to curve to their
path." (24 Nov) The curve is done: a stroke bends through where its
dot was half way back *(section 12)*. The chunking in is measured and
not done: it wants a change to how a journey's time is spent, which is
his to say *(section 13)*.

5.18 To the proposal for pills chunking in: "Yes, do it" (24 Nov). A
travelling dot now goes out of sight where it is, then goes, and comes
up where it lands; it is never both plainly seen and on its way. "How
soon it fades" (5.14, 5.15) is taken out: one number could not serve
both ends of a journey. This is 5.5, 5.7 and 5.8 as he first said
them. *(Design: `particle-coming-and-going.md`, section 14.)* Not yet
seen by him.

5.19 "Can we also increase stroke in the playground? I see it goes up
to 40. I want to make these strokes longer" (24 Nov). The slider on
the new engine's page goes to 120.

5.20 "I want to be able to set drag to 500 please" (24 Nov). It goes
to 500. And with a long stroke: "also strokes are not fading in on
birth", "they are just appearing". A dot had no stroke until it was as
old as a stroke is long, then all of it at once. A new dot's stroke
now grows from where it began. *(Design:
`particle-coming-and-going.md`, section 15.)*
*(25 Nov, the foundation's Fix 2: a stroke's length is told in seconds,
as a change's window is. The slider reads seconds, to 4.2: his 500
ticks, on his screen of 120. Settled: a tenth of a second, his 12.)*

## 6. A change of scene: its rules

6.1 What is the same is not touched. "Everything that was in place, as
soon as I click a transition, it just briefly changes. That's the
issue." (22 Nov; contract D1) *(Design: section 7, 8 (rule 2).)*

6.2 "When transitioning out, the brush stroke should follow the path
it was already on and transition over into the new path ... not
abruptly changing direction." (21 Nov) "The direction of where the
strokes are headed should remain persistent through all transitions
... apply that rule to every single transition." (21 Nov) Said again
on 23 Nov: "we had a rule." *(Design: section 6, 8 (rule 4).)*

6.3 A journey is one pure function, with ten promises Craig ran the
tests for himself (22 Nov): it begins where the dot is; ends at its
place; sets out the way it was going, at the speed it had; from rest
if it was still; arrives the way its place is going; never doubles
back, when its place is ahead of it; the wind never draws it aside by more than two fifths of the
way; never slower than asked, and at most twice the even pace at its
ends; the same in gives the same out; seen in full at both ends and
least in the middle. *(Design: section 6, 8 (rule 4).)*

6.4 Nothing overshoots. "The colors move past, jerk really quickly,
and then they go back." (22 Nov, a fault) *(Design: section 6, 8 (rule 4).)*

6.5 "A particle can go a few ways: it can be repurposed or it can fade
into the quote-unquote ether." "One condition is moving one particle
to another point. Another condition is moving a particle to no point."
(23 Nov) *(Design: section 6.)*

6.6 "There's a transition speed. From one scene to the next. I suspect
this also includes when objects move ... There is decay. An item, a
particle fades out. If it's reused, then it flies to where it's being
reused. If it's not, then it goes through a different transition
phase." "decay -> find new home speed rule." (23 Nov) *(Design: section 6, 7.)*

6.7 "Arriving would mirror the decay element ... One function.
Mirrored." "I should be able to play this forward or reverse, and it
should remain consistent." (23 Nov) *(Design: section 6, 8 (rule 10).)*

6.8 "Every leaving and every arriving in change takes the same time."
One length for a change. (23 Nov) *(Design: section 7.)*

6.9 No rule for going back along its own path. "The behavior should
emerge from the algorithm." (23 Nov) *(Design: section 7 (a tap part-way).)*

6.10 Paint handed on. "#1 should be explicit. I'm assuming there's no
decay then? ... point to a specific area where we're gathering color
from. E.g: the gold from a sail turns into a golden thread?" (23 Nov) *(Design: section 7; and 16 for filling again.)*

6.11 A dot wears the look of what it is leaving until it is out of
sight. Nothing a reader sees changes at a stroke: place, how much is
seen, colour, strength, size. (contracts D8, D9) *(Design: section 6, 8 (rule 5).)*

6.12 "Yes, go and come." Asked: "Should paint that the story does not
hand on stop travelling, and simply go and come?" (23 Nov, 19:42) *(Design: section 8, 15.)*

6.13 "Winds are essential to this system." "I think the windy
transitions, those are going in, right?" (23 Nov, 21:48) *(Design: section 8, 15.)*

6.14 "The animation from one scene to the next has some specific
rules, but how things animate in and out of it feels like it could be
variable." (23 Nov) *(Design: section 8.)*

6.15 A tap part-way through a change goes on from what is showing.
(contract D10; the plan leaves "turn back, or go on" for Craig) *(Design: section 7, 16.)*

## 7. Winds

7.1 "A layer for the transitions that allows us to really customize
and switch between them ... so that we don't throw any of these out
and we can continue to play with them." (22 Nov) *(Design: section 8.)*

7.2 The five, chosen by eye: Ribbons, Rising, Swirl, Two eddies, One
stroke. (22 Nov) *(Design: section 8.)*

7.3 "The animations should be relatively consistent between all
effects. The only thing that really should change is how these strokes
are grouped together. And maybe ... what their path might be ...
something really, really simple here that runs through almost
something like a pure function." (22 Nov) *(Design: section 8.)*

7.4 What a wind says, as settled in `engine.md`: its lines (long lines
at a lean, rings about a point, several eddies, or one line), how far
apart they are, how much chance in which line a dot picks, how closely
a journey keeps to it; and in what order dots set out. *(Design: section 8.)*

7.5 What a wind does not decide, as settled in `engine.md`: who goes
where; that a stroke keeps the heading it had; that a dot on a journey
is on its curve; that it turns colour as it travels; that it fades
toward the ground and comes back. *(Design: section 8.)*

7.6 A way of going, and a wind, are two words in the plan: a way is
how paint goes or comes where it is (fade, scatter, rise, fall); a
wind carries paint between two places. *(Design: section 8.)*

7.7 "Do we have a setting for the transition time? knobs around that?
we should." (23 Nov) *(Design: section 8.)*

7.8 A look is a transition's, not the engine's. Asked to choose
between the old page fading out and the new fading in, and paint seen
travelling: "This to me feels like it's a function of a transition,
right? So this can be something that we can have, I don't know, 30
different transitions, right? It's not a matter of either or."
(23 Nov, late) *(Design: section 8.)*

## 8. How much paint, and on what

8.1 "Each item should get its own dot count ... If a tree needs 10k
dots, we give it 10k dots." Its own, fixed when it is first shown.
(23 Nov) From its own size, not the size it is shown at (Astra). *(Design: section 10, 13.)*

8.2 "The limit around how much a device can draw sounds about right. I
think a clear limit like that makes sense." (23 Nov) It must count
paint going while other paint comes, and a tap part-way (Astra). *(Design: section 10, 13.)*

8.3 On a phone. "The strokes can be much, much smaller on device,
maybe even fewer particles." "We don't need to increase brightness,
just reduce particle count." Then, the same day: "increasing dot count
on mobile phones because it looks a little bit too dim on my device."
(22 Nov) *(Design: section 10, 16.)*

## 9. What only Craig can settle

These are places where he has said two things, or where the plan left
the choice to him. For each, the design now says the answer it takes
meanwhile (its section 16), so that he can change it.

9.1 **Is paint used again, or does it go and come?** The rule book
opens: "what is there is reused where it can be, and the rest comes
and goes." On 23 November he described it so: "If it's reused, then it
flies to where it's being reused." Forty minutes later he agreed to
"go and come": paint not handed on by name does not travel. Two hours
after that: "Winds are essential." A wind is seen as paint travelling.
With go and come almost nothing travels, so a wind has almost nothing
to show. Both cannot hold.

*His answer (23 November, late).* Shown the two looks side by side
(A: the old page fades out and the new one fades in; B: paint seen
travelling) and asked which a page turn should look like, he first
tapped B, then said he was confused, and asked again, said: "This to
me feels like it's a function of a transition, right? So this can be
something that we can have, I don't know, 30 different transitions,
right? It's not a matter of either or. Or shouldn't be, at least what
I'm thinking."

*Claude's reading of that, to be confirmed.* Neither look is a rule of
the engine. The engine must be able to do both: paint may travel from
where it was to where the next page needs it, and whether it does, and
how much of that is seen, is said by the transition. So "go and come"
(the plan's decision 10) stops being a rule and becomes what the
plainest transition does. The two looks shown were the old engine with
one setting changed, and that setting is already a wind's to say.

*Confirmed.* Claude put that reading to him in those words ("'go and
come' stops being a rule of the engine. It becomes the plainest
transition ... tell me if I've read you wrongly") and asked whether to
write the design around it. Craig: "Yes, write it."

9.2 **If paint travels, is it seen on its way?** Wholly faded (what he
kept on the 23rd, quick), or as "the windy, shadowy shapes" (what he
asked for on the 22nd).

9.3 **An entity turning into another picture of itself.** His words on
the 22nd point one way: "particles shouldn't leave that live entity",
and a turn is "the particles that move to the other direction". The
plan left it to be seen three ways.

9.4 **"Entity" or "thing".** He chose "entity" on the 22nd. The plan
he read on the 23rd says "thing".

9.5 **A phone:** fewer dots, or more.

9.6 Left open in the plan, and still open: leaving and arriving at
once or one after the other; pace as one knob or two; whether the sail
fills again when its gold is taken; a tap part-way turning back or
going on.

9.7 **How this section stands after 7.8** (23 November, late).

- 9.1 and 9.2 are settled: whether paint travels, and how much of it
  is seen, are a transition's to say.
- 9.3: the design takes his words of the 22nd. A living entity keeps
  its paint, and its dots shift. Fading one picture across to the next
  is not offered.
- 9.4: the design says "entity".
- 9.5, and the rest of 9.6, are carried into the design's own list of
  what is still his to say (its section 16), each with the answer the
  design takes meanwhile.

## 10. How Claude is to work

10.1 Design with him; do not run ahead. An honest view, not agreement.

10.2 He judges looks by eye. Claude can only measure, and says so.

10.3 "No more guessing." Measure first. "Please see for yourself."

10.4 Nothing bolted on. "I want to make sure we're not patching this
over and that we're getting to the root." "I feel like we're playing
whackamole."

10.5 Tests before code.

10.6 Plain, short, labelled writing. "When you ask me a question, I
need you to be a little bit more coherent. Slop."

10.7 "You cannot incrementally build this confidently without taking
into consideration the whole." Design from above first, then build in
one go.

10.7a Said again, of the clean room, when offered the next piece to
choose (24 Nov): "if we're going to be slicing this up, I think we're
going to be missing the mark. So I want to move forward with one.
We'll figure out what you want to do next. My concern is we have been
slicing this up quite a bit, and by doing so, we've been missing the
marks." *(Design: `particle-transition-whole.md`: what is left of the
transition on one page, to be built in one go.)*

10.8 Decisions are written down in his words. Commit and push only on
his word.

10.9 The engine makes the pictures. The book's words are his.

10.10 Only the new engine. "You pointed to /spread/. I thought you
said this was the new engine. I should not be looking at the old
engine. I want to continue working on the NEW engine. ONLY the new
engine. I want to make sure we are making progress with the new
engine, too." "Why did you point to the old engine and tell me to test
against phone? I'm confused..." (24 Nov) What went wrong (Claude):
asked for the storybook, I gave the old engine's page first, called it
"the settled engine", which does not say it is the old one, and then
tuned it for an afternoon instead of asking whether he meant to be
there. From now: he is shown only pages the new engine draws
(`playground/demos/transition-room/`); the two are called "the old engine"
and "the new engine" and nothing else; and before acting on what he
says of a page, I check which engine draws it and say so first.

10.11 The old engine is set aside. "So let's park the old engine, put
it into place so we don't get mixed up with it again. I don't want it
deleted, I just want it set aside. So that we're focusing purely on
the new engine." (24 Nov) Nothing of it is deleted or moved. Every
page the new engine does not draw says "SET ASIDE" on itself; the home
page has the new engine first and the rest under "Set aside"; the
package's tests are the new engine's alone, and the old engine's run
under their own name. *(Studio: "The old engine, set aside".)*

10.12 "Cool, let's clean up everything. Are you happy with the code,
honestly?" (24 Nov, evening) Cleaned what was plainly left over from
the day; and answered: not wholly. *(Studio: "The evening's
clean-up".)*

10.13 Told the code was correct but too wide to read, and asked
whether to lay the files out again changing nothing they do: "Yes, do
it" (24 Nov, evening). Done for the new engine's eight files; shown to
be the same code character for character. *(Studio: "The new engine's
files laid out so they can be read".)*

10.14 "Let's clean everything up. The algorithms look really good, by
the way??" (24 Nov, evening) Of the new engine. The change of page,
which was one function of 493 lines, is in named parts; the pages' own
scripts and styles are laid out. *(Studio: "The long functions, and
the pages".)*

10.15 "Fix everything that's open." (24 Nov, night) Of six things.
Mended: a long stroke follows the way its dot came; the drawing has a
test; a test keeps the layout. Looked into and not mended: how long a
page turn takes to work out. Given a slider, and found to be mostly
his own rule of one window: dots landing in bunches. Not fixes but
parts not yet made: the painted look, things moving within a page,
words. *(Design: `particle-coming-and-going.md`, sections 16 to 19.)*

10.16 "I would love for a review by Astra." "I just want to see how
Astro feels about our code." (24 Nov) Astra reviewed the new engine
and found six things. Given them, each run and measured: "Yes, fix
them." And while they were being mended: "I want to make sure that
we're not doing any patchwork." So each was mended at its root, and
where what is kept could disagree with what would be said afresh, a
test holds that it does not. *(Design:
`particle-coming-and-going.md`, section 20.)*

10.17 "how do you like the code?" Told what I did not like: "let's fix
it all". (24 Nov) Of nine things. Mended: the two ends rewritten; the
strokes' memory named, with its three rules; what a thing may say
written in one place and held by tests; the tests laid out; history
out of the comments; the stroke test over the slider's whole range;
the measuring scripts in the project. Reworded, and not yet read by
him: the ID on the named-dots page. Quicker, and still too slow: a
page turn, 14.5 ms a tick to 12 against 8.3. *(Design:
`particle-coming-and-going.md`, section 21.)*

10.18 "I keep on asking to clean it, and you keep on giving me the
same response. I wanted to clean it completely. Stop until it's done.
Let's write down a plan. I'm going to mark down everything that's not
clean. And then what I want to do is audit to make sure that
everything structurally holds together. One thing leads to the next.
Everything can be clean, and that doesn't point to something deeper.
Thing that I want to know is with everything that is there, does that
point to something deeper?" (24 Nov) Three readers read the engine
cold. It pointed to one thing: a clean middle with no ends: no top
(what is shown lived in a page), no bottom of its own (it stands on
the old engine's scene file), no edge (no place, no one way to load
it). And to how it had been cleaned: by passes over layout, held by
tests that read text. Done: an edge, a top, the middle, a package of
its own, and the seam at the bottom. Not done: the engine's own scene
file. *(The plan, every finding, and what became of each:
`particle-clean.md`.)*

10.19 "Commit, carry on" (24 Nov) Carried on with what the plan had
left. Done: one name for one thing (a page turn is told like a change;
one number is all of a turn's chance; a river says which river claims
a place and which stream; the canvas and a river's bounds have their
own places). And the bottom: the engine has its own scene files, and
reads no file of the old engine. Every shape of the book says what it
said; no dot of any page goes anywhere else. A tick of a page turn
went from 14.3 to about 10.5 thousandths of a second; 120 a second
needs 8.3. A second fresh reader then found the bottom carried over and not
designed in (what a layer says was listed nowhere; a wrong word was
not refused), and tests and words that claimed more than was proved.
Those are mended; what is still not clean is listed. Four things the old file did, carried over as they were, are
written down for Craig to know (hills do not part for the river here;
paint runs slower the farther back its layer; a tilted layer is seen
from the old camera; a stream of few dots closes onto its line).
*(`particle-clean.md`, sections 6, 7 and 9.)*

## 11. The book, and what comes after

11.1 "Doodles to illustrations to particles ... AI should never
generate directly from the doodles themselves or generate particles
themselves. It should always be done from an illustration." (21 Nov)

11.2 "Characters run through the book ... elements bleed into one
another ... specific beats within a scene ... specific beats within a
character." (22 Nov)

11.3 "A whole storybook demonstration to see this thing working end to
end." Then: "APIs fit for something like a visual editor, you can
doodle, use a doodle as a source of truth. Those doodles become
sprites that have pictures taken from different angles ... crafted by
an AI to tell a story and follow words." (23 Nov)

11.4 Keep the doodle, its reading, and what is made from it, apart,
each naming what it was made from. (Astra, for the editor)

11.5 "I need to see how this looks with the storybook that we came up
with." Given its two pages (the storybook with its words, on the
settled engine; and the same twelve pages with the new change of
scene, in the transition room): "Nailed it." (24 Nov) He did not say
which of the two pages, or what in it, he meant.

11.6 "How do you feel about this API?" "I want to make sure that
everything is nice and clean, everything is tightened up, everything
is as a developer would design for ergonomics." (24 Nov) Of the
stage: what a page calls to show a book and change its numbers.

None of section 11 is in the draft. The book as plain data is the only
part the engine must meet now.

11.7 Of the bones, and what they are for (25 Nov): "I want to make sure
that the architecture is great. This is what I care about. the bones."
And: "I want to make sure that the architecture feels really good,
that all the layers make a lot of sense ... the painting layer may be
decoupled for, for example, maybe a completely different painting
layer. The entities layer may tell a completely different story ...
This is part of the ... dream that I have around building a
storytelling platform. Not limited to the painting that we currently
have, but ... allows for different ways of sharing ideas. With sort of
like a same or similar sort of like foundation, these layers kind of
working with one another."
*(Taken as a direction to hold the layers to, not as work asked for.
Measured against it the same day: `particle-studio.md`, "The bones,
held against the dream".)*

11.8 Of writing the bones down (25 Nov): "I also want to make sure the
architecture is written down as well so that we can match the current
code with that. Make it part of the blueprint."
*(No page was called the blueprint. Taken as: one standing page that
says the engine as it is built, which the code is held to. Written as
`particle-blueprint.md`, with `test/blueprint.test.mjs` holding the
code to it: its layers and what each takes from, its records, what a
dot has, what a frame says. If he meant another page, it moves
there.)*

11.9 One engine, and where we stand (25 Nov). "Does it make sense to
fold all of this into one engine? Would that just make it easier? No
painting layer." "Well, I think this kind of points to our old engine,
doesn't it?" "it was a combination of the win from the work that we
did previously. So I don't know, I'll leave this up to you. Where do
you think we stand here?" Told what Claude would do, he said: "Great,
that sounds really good. Let's go."
*(What he said yes to: stop designing on paper; tidy the design into
one plain page and commit it; build the brush, Astra and Claude each
from the same brief; then bring the old engine's abilities across one
at a time in the new engine's rules, a thing on a line first, each
seen by him before the next. One engine with one painter built in,
and inside it the two steps kept apart: where each dot is, and how it
is drawn. The old engine stays set aside, as the list of what is
wanted. This lifts "NO more coding" of 4.25. The one plain page:
`particle-blocks.md`.)*

11.10 The book's file is the one source; and a sketch of a move
(25 Nov). Of the leaves' change: "much better". "Was that easy to add?
I want to make sure that was an easy thing to add" ... "just a k[n]ob
on the engine". Then, asked whether to make the book's file the one
source and sketch how a move plays by itself: "Yes, both".
*(The script that wrote the book's file from the older book is
retired: `the-gull.json` is edited by hand now, and what the script
had decided of its numbers is written beside it,
`playground/demos/book/README.md`. The file itself did not change, so no dot
moved. The helper only that script used is gone from the engine. And a
sketch, nothing built: `particle-moves.md`. A page may say what
happens next on it, with "then"; a move is a page turn in which
nothing travels, so nothing below the show changes; the show works out
when each move begins from the tap and the book. Two things asked of
him in it.)*

11.11 Homework on the sketch of a move (25 Nov). Asked "happy with
this?", told that the sketch was on paper and two things in it were
not shown (that the show can work a page's moves out from the tap;
and how a curve fits), and offered two pieces of homework with no
engine change: "sounds good".
*(Measured, `particle-moves.md` section 11. The first holds: every
move of a tap can be made at the tap, asked in any order, and nothing
but the boat moves. The second does not: a move made as a page turn
moves each dot straight by itself, so the boat can go straight and
grow but is squashed if it turns, and cannot follow a curve. That is
the dots told, not the thing. What fits "a thing travels a line" is
what carries the clouds; what fits "a thing shuffles its pictures" is
the sketch. Both need one new thing: a page's own time, begun when it
is come to. Nothing built. Not agreed.)*

11.12 A thing on a line, sketched (25 Nov). Asked whether to sketch a
page's own time and a thing going to and fro on a line: "Yes, sketch
it".
*(`particle-travels.md`. Nothing built, nothing measured. A page says
its lines by name; a thing says which it goes along, at what pace,
and what happens at the end: back, round, or stay. It is carried as
the clouds are, so it keeps its shape and a curve is the plain case.
Only "stay" needs a page's own time: a page asked with two numbers,
the tick and the tick it was come to. Proposed to build first: back
and round only. Not agreed.)*

11.13 Before building a thing on a line (25 Nov). Told what was
uneasy in the sketch and that the earlier work should be committed
before building: "okay sounds good".
*(Committed, 731ca99. Then, before the tests, the book's waiting
words were read, which should have been read before sketching. Three
wait, and all are about a thing moving at a page turn: "takes" (3.7),
"arc" (3.7), "through" (3.6). Measured: the story moves the gull at
every turn after the first and the boat at five. So the sketch is a
design for a thing moving on a page that stays (3.13), and is not
what the book waits for. The sketch of a move had used "takes" for
something else; that is marked wrong. Nothing built.
`particle-travels.md`, section 10.)*

11.14 Before anything more is built (25 Nov). "Before we begin I want
to make sure that everything we bui[ld] on top of what we have
actually fits, and fits well" ... "and that what we have built now is
the r[i]ght lego blocks. Well put together".
*(Answered from the code and from today's measures, nothing built:
`particle-travels.md`, section 11. In short: the engine has two
blocks for motion and each next piece belongs to one of them. What
goes for ever is a page's, worked out from the tick. What has a
beginning is a page turn's, worked out from the tap. So no "page's
own time" is needed, and that part of the sketch is withdrawn.)*

11.15 "takes" is kept (25 Nov). Asked whether to commit the notes and
begin with "takes", tests first: "Yes, go".
*(Built, tests first. A page of the book may say how long the move to
it takes, in seconds: the whole of the change to it (3.7; and the
design: "The scene says how long its change takes ... One for the
whole change. Plain seconds"). Where the book says none, the show's
own length holds: the nearest said, as with a brush. It touches three
places: reading the book, the book, and the show's tap. Nothing below
the show changed; no dot moved. Page 6 says 3: on the real page the
turn to it is 3 seconds, and to page 7 the show's 5. 273 tests pass;
the card checks say yes on all 6. Five words still wait: wind, arc,
loose, paintFrom, through.)*

11.16 The boat and the gull are dim (25 Nov). Looking at the book
after "takes": "the boat is very dim" ... "same with the seagull".
*(Measured, nothing changed. Not from "takes": every dot of both is
fully seen, at rest and through a turn. Two causes. One: where a
thing is shown small its dots are drawn small with it, and on pages 5
to 8 the boat's dots are about one screen-dot in radius; the painter
draws a dot that small as all soft edge, so it is faint. On pages 9
and 10 they are two to three and are full. Two: the brush took away
the short streak a carried dot used to have, which was a tenth to a
sixth of the boat's light there and about half of the gull's. The
sums are a rough model of the painter, not the screen read back. Both
causes are the painter's: how a small dot is laid. What to do is his
to see.)*

11.17 The dim boat: the first answer was partly wrong (25 Nov). On
adding sliders for a small dot: "so long as nothing is being patched
over". Asked then: "happy with this change?"
*(So the real screen was read back before any knob, and 11.16 does
not stand as written. The same pages were drawn by the engine as it
is and as it was at three older commits (before the brush; before the
frame work; before that), stopped at one tick, and the pixels read.
In a box about the boat's place and about the gull's, the page is 4
to 10 in 100 dimmer than before the brush, and was the same at all
three older commits. So the brush did not take "about half of the
gull's light": that came from a sum that left out how dots overlap.
And nothing built in these days made them dim: they have been about
this bright since before the frame work. What remains true: on pages
5 to 8 their dots are about one screen-dot in radius, and the boat's
view on pages 6 and 9 is painted in dark colours. The sliders would
have been laid over a cause not understood, and are not built. What
he is comparing it with is not known, and is asked.)*

11.18 Why there is any see-through at all (25 Nov). "why is it dim to
begin with? Why is there opacity?"
*(Found, nothing changed. The painter fades the edge of every dot
over 1.2 screen-dots, and the fade lies inside the dot, the same
width whatever the dot's size. A dot smaller than that has no solid
middle. Worked out from the painter's own sum: a dot of radius 0.75
is 24 in 100 opaque at its brightest and gives 15 in 100 of the light
of a solid disc its size; radius 1, 52 and 23; radius 1.14, 68 and
28; radius 2.4, 100 and 57. Nobody asked for that edge: it is the
painter's own, and for a small dot it is a fault. Paint is made
see-through in three other places, each meant: a streak is drawn
fainter (0.6 at its longest); a dot fades as it comes and goes; a
travelling dot is a tenth seen, which is his slider. And not
see-through at all: the boat's view on pages 6 and 9 is dark as
painted, 88 75 77 on average, and its dots carry that colour.)*

11.19 The edge of a dot, mended (25 Nov). Told the mend and what it
would change: "no patching".
*(Built, check first. The painter fades a dot's edge across one
screen-dot, half outside and half inside, and no more; and all the
light a dot gives is its area, at every size. One place: the painter.
Nothing below it changed, and no dot moved. The check was written
first and failed three ways before the mend: a dot of radius 0.75
gave 15 in 100 of a big one's light for its size, and one lying
between the screen's dots gave none at all. After: 1.00, at every
size. On real pages the whole page is about a fifth brighter (1.12 to
1.20 times), not the four to six times a single dot's sum suggested:
dots lie over one another. 273 tests pass; the card checks say yes on
all 6, the drawing's now 22 lines. How it looks is his: stills of
five pages before and after are in tmp/edge.)*

11.20 A longer brush for the water (25 Nov). "Can we increase the
length of stroke for the river?" "and the water?" "all water" "is
that easy?"
*(Yes: one word in the book on each of the four water things, the
river and the three waves: "brush": 0.3, three times the tenth of a
second everything else has. No engine change. Checked dot by dot:
across 300,000 rows no number but the brush differs, and only on
those four. The record of the book was retaken, since the brush is a
number of a dot. Three tests of the show and two of the brush had
taken it that the book says no brush anywhere; they now hold the rule
whatever the book says, and a new one holds what the book says of its
water. 274 tests pass; card checks all 6 yes. On the real page: still
120 pictures a second, a tick still 0.3 thousandths. Whether 0.3 is
the right length is his to see.)*

11.21 Homework for the gull's arc, begun and set down (25 Nov).
"Yes, go". Not finished: the water came first.
*(Read so far, nothing built. 1. A dot's way at a page turn may be
drawn aside, on the processor and on the card, but both are gated to
paint that travels by the river; a dot that stays with its thing is
"never" drawn aside. Opening that gate is the change an arc needs.
2. The old engine's arc: it rose by three tenths of how far she went,
0.22 of the page at the most, as a half sine of how far along she
was. 3. A DOUBT ABOUT "takes" AS BUILT (11.15): in the old engine
"takes" was how long a THING's move from place to place took, said by
the thing or by its page, while the whole change had its own longer
length. It was built here as the length of the whole turn, from the
design's line "the scene says how long its change takes". The two
are not the same. His to say which he means.)*

11.22 The names: "duration", and a plan for the rest (25 Nov). On
"takes": "what are the best ergonomics around this? ... What did a
developer do? Simplest. Clearest. Sharpest" ... "well what do
animation engines use?" ... "I mean this is an engine though why not
duration" ... "let's make sure it sounds like an engine" ... "look at
all naming and make sure it sounds like an engine".
*(Done, not committed: the book's "takes" and the show's "window" are
both "duration", renamed by hand; 274 tests pass, card checks all 6
yes. The rule stays: said on a page, the nearest said holds, the
show's own where none is said. For the rest, a plan and no renaming:
`particle-names.md`. Every name a developer meets, with a proposed
engine word beside it, and six big words that are his to choose.)*

11.23 A sphere (25 Nov). "I'm wondering if we can do something like a
3D sphere. Is that possible with our engine?"
*(Answered from what the engine has, nothing tried. A dot has a
depth; a thing may be tilted in space and drawn flat as it then
stands; there is no camera. So a still ball of dots is within reach.
A ball that turns needs a placing that changes with the tick, which
is the same missing piece as a thing travelling a line. And nothing
hides the far side of it: dots are painted in a settled order, not by
which is in front at this moment.)*

11.24 Parallax (25 Nov). "I think we also looked at parallax as well.
As I move the camera around, there's like a parallax effect where we
have layers that are sliced up on the screen. I'm wondering if we can
do that. Easily" ... "parallax would be great. I'd imagine something
like this for phone as you move it".
*(Built, check first. It is in the record already: 4.2, "I want to be
able to ... change the camera angle with my cursor". The painter may
be told where the eye is, "eye": how far it has moved to one side,
across and down. What is at the middle depth is drawn where it is;
what is farther is drawn aside with the eye and what is nearer
against it, each by its depth over how far it is from the eye. One
place, the painter, beside "darker" and "smaller". Where a dot is
does not change, and nothing is drawn in or out, so there is still no
camera in where the dots are. The book's page moves the eye with the
pointer, with a finger, or with a phone's tilt, and has a slider for
how far. Seven new lines in the drawing's check, all yes; 274 tests
pass; card checks all 6 yes. NOT CHECKED: the tilt on a real phone. A
phone gives its tilt only to a page served securely, and the page is
served plainly on the home network, so on a phone today it is the
finger that moves it.)*

11.25 Parallax taken out again; and the same look from what is there
(25 Nov). "My thinking is without camera. If we can move objects on a
line, then we get that for free right? Like if we can take the waves
and move them horizontally like a yoyo, then we have that right?" ...
"Maybe with existing tools that we have" ... "I'd prefer less for
now" ... "let's enhance what we have".
*(The eye knob of 11.24 is taken out, whole: the painter, its check
and the book's page are as they were. It was never committed. Then
two tries with words the book has today, measured, nothing changed:
1. A swing about a point far below, by a small angle: it does not
carry a wave whole. Its dots move differently from one another by up
to a third of the page, since most of a wave's paint runs on a line.
2. The clouds' word, "slide", on the waves: some of their dots are
flung far off the page to one side. Slide and paint that runs on a
line do not go together today; nothing in the book uses the two at
once, so it had not shown. A FAULT, not yet looked into. So: not with
what is there today, for a thing whose paint runs on a line. The
enhancement that would do it is to "slide": let it go to and fro, and
make it right for paint on a line.)*

11.26 Parallax: think first, build nothing (25 Nov). "Before we
actually do anything, what I want to do is actually design this and
make sure that before we even think about adding something like this,
whether or not it's actually something of an affordance that we
should add to the system. I would prefer to take out parallax for now
and really think about parallax".
*(Parallax is out: 11.25. Nothing is built, and the slide fault is
left alone. One thing looked up for the thinking: the book already
does parallax by hand. From page 6 to 7 to 8 the valley slides
sideways, and each thing is written a different shift: the mountain
0.1, the far hills 0.2, the near hill 0.28, the far trees 0.18, the
middle tree 0.32, the near tree 0.4; and twice that again to page 8.
Nearer things move more. It is said thing by thing, in each page.)*

11.27 A tree, and lines that carry (25 Nov). On a track for the
waves: "I don't know if I'd even call it a track. I would just call
it, you know, you add an object, a child, we'll say, to a
parent-child relationship. And parents can have effects, children can
have effects. Descendants can have effects. Ancestors can have
effects ... just add child. Each layer has its own animation to it
... So it's a structure addition, is what I'm suspecting." "We'll
take a look at the editor ... this ultimately needs to map to the
editor, and so it does have these layers." Then: "there's kind of a
motion primitive that would be a line ... and then you have the
objects that you draw on top of that. And then the motion primitives
can have your defined behavior. So you can have an object following a
track ... that object primitive may also be something like the wind
effect ... that object that you add can be repeated, and then maybe
you have like a repeated count or like a random count ... There's
like a gravity to these lines, these motions, and they can pull
things out of the thin air ... if we define sort of like primitives
that it can pull from. A particle being one of them, which is then
rendered as paint on the screen. So a particle can therefore just be
an entity as well." And, of writing it down and testing it on paper:
"Great, that sounds really good."
*(Written down, nothing built: `particle-tree.md`. Two ideas: a tree
(a thing may hold things; a child rides its parent), and a line that
carries (its riders are particles or things, so many, each with a
life; pulled from the thing's own paint, or out of thin air). The
editor's boards already draw the tree: the boat "is part of the River
and rides on it". Five cases said on paper with the same few words.
It would replace "on", pieces, "swing" with a part, "slide", and a
leaf strung on a line. It reopens 3.12, three sizes. Not agreed as a
whole; three questions are his.)*

11.28 The clean core of the tree, built (25 Nov). Asked whether these
were clean proposals: "Whatever is the most aligned, I'm just kind of
spelling out what feels about right. But I also want to make sure
that you know we're not trying to bend over backwards. I want to take
this opportunity just to check in with you to make sure that you know
these are actually clean proposals." Told which parts were clean and
which were bent (`particle-tree.md`, section 12): "great, build
wha[t]'s clean".
*(Built, tests first. Two things, and no more.
A THING'S OWN MOTION: where a page holds a thing it may say "effects",
a list, each { move: [across, down], duration, yoyo: true }. It goes
from where it stands to its whole move and back, gently at each end,
for ever. The whole thing is carried: every dot as far as every
other, drawn as dots.
A CHILD: a thing a page holds may say "children", by name. A child's
"at" is from its parent's middle; it stands on its parent; and it
rides its parent: what moves the parent moves the child as far, with
its own motions laid on top. So down the tree.
HOW IT FITTED: the reader of the book lays the tree out flat, each
thing with the motions that carry it, its own and those of all that
hold it. Below that, nothing knows there is a tree. A thing's motion
is folded into where it stands, each tick, by one sum that the
processor and the card both use: so the card's own sums did not
change, and nothing was written twice. A dot's name does not change,
so page turns pair dots as before.
HELD BY: 13 tests written first, each seen to fail; the card's check
page, whose made-up book now has a thing with motions, a child with
its own, and one that slides and moves at once. 287 tests pass; card
checks all 6 yes.
IN THE BOOK, for his eye: the three waves on the two sea pages each
go to and fro, all in six seconds, the far one 0.03 of the page, the
middle 0.06, the near 0.1. Only they moved; the record was retaken.
NOT BUILT, on purpose: a child taking a share of what is above it; a
line that carries things; anything made out of thin air; a move that
does not come back. NOT LOOKED INTO: the fault of "slide" with paint
on a line. A CHOICE HE HAS NOT SEEN: a child always stands on its
parent, so it is painted after it. The boat in the sea stands between
two waves today, so it was left loose and is not anyone's child.)*

11.29 The waves, farther (25 Nov). "can you increase to and fro".
*(The book only: the far wave now goes 0.075 of the page, the middle
0.15, the near 0.25, two and a half times what they were; still six
seconds, still together. A wave is wider than the page by 0.36 each
side, so its edge stays out of sight. The record retaken.)*

11.30 The waves, farther again (25 Nov). "More".
*(The book only: 0.15, 0.3 and 0.5 of the page, five times the first
amounts. Each wave now starts half its move to the left, so it goes
as far either side of the middle; that keeps its edge out of sight,
with 0.11 to spare for the near wave. The record retaken.)*

11.31 A knob for to and fro (25 Nov). "give me a knob".
*(Built, test first. A book has one more thing that may be turned
while it plays, beside how long a dot takes to come: "motion", how
far its things' motions go, as a share of what each says. 1 is as
said; 0, nothing is carried. It goes the way "comes" goes: the book
says it, a picture asks it at each tick, and the processor and the
card are both told. The card's check page turns it to 1.7 on its
made-up book, so the card is held to it. The book's page has a
slider, "to and fro: how far", from 0 to 3. 288 tests pass; card
checks all 6 yes. With the book's waves at 0.15, 0.3 and 0.5, the
near wave's edge comes into sight a little above 1.4 on the slider.)*

11.32 The streaks stretch when their thing moves (25 Nov). Looking at
the waves going to and fro: "so here the dots are technically
following the line within the to and fro that's moving, so they
should remain the same shape right? Not stretching" ... "or changing
direction" ... "This to me feels like it points to something
fundamental about how we're doing the rendering engine. Are my senses
correct?"
*(Measured, nothing changed. He is right. The near wave's paint
leaves a streak 0.040 long at rest. With the wave going to and fro it
is 0.078 as the wave goes one way and 0.013 as it goes the other:
doubled, then cut to a third; and it leans. The middle wave, whose
paint runs the other way, does the opposite. THE CAUSE IS
FUNDAMENTAL, and was a known debt (the brush's brief, "already
known"): a streak is drawn through where its dot was ON THE PAGE. It
does not know what moved the dot. The one rule, who was told to move,
is kept today as one yes or no on a shape: its dots have a brush, or
none. That holds while a dot is either carried or told. In a tree a
dot is both at once, and it breaks. WHAT IS RIGHT: a streak is the
way the dot was told to go, and nothing of what carries it. Other
engines call the two "world space" and "local space". Not built.)*

11.33 The streak proposal, read cold, and withdrawn (25 Nov). "If
you're confident about the change and you think that it's rather
contained, then I am interested in what your proposal is. And then I
would like to check ourselves to make sure that we are confident
about that and making sure that it's not bolted on. No bolted-on
stuff. No patched stuff." And, of the layers: "if we move the parent
layer ... we can move that parent layer around without affecting sort
of like the effect of the streak within the child or the descendant
objects. Is that correct?"
*(Proposed: `particle-carried.md`, a dot says how far it has been
carried and a streak leaves that out. A reader who did not write it
found it bolted on, and it is withdrawn: section 10. Through a page
turn it takes the wrong amount out and makes travelling dots' streaks
worse than today; it cannot say a thing that turns; and its
measurement was true by construction. The reader also found a fault
in the knob built that day, stale streaks when it is turned, which is
mended, test first. What it proposed instead: ask where a dot was
then with its thing held as it is now, two clocks, which covers
moving and turning with no new number on a dot. Its price is not
measured. Not built, not agreed.)*

11.34 What two clocks would cost (25 Nov). "Yes, measure it".
*(Measured, nothing built: `particle-carried.md`, section 11. On the
graphics card, in the real browser on his machine, a full page: asked
once, a quarter of a thousandth of a second a picture; at the 6
places a streak has with the water's brush, three quarters to one.
Of 8.3 to spend. On the processor it is far over: 25 to 61. Not
measured: a phone; what is saved by keeping nothing of past ticks;
and two clocks itself, for which asking afresh stood in.)*

11.35 Committed; and two clocks, designed and sent to a cold reader
(25 Nov). Asked whether to commit what was done and write the
two-clocks design: "okay go ahead." ... "whatever you feel like" ...
"assuming nothing is bolted on".
*(Committed and pushed, bfebd1c: the tree, a thing's motions,
"duration", the waves, the knob, and the three pages on paper. Then,
nothing built: `particle-two-clocks.md`, the design. A streak asks
where its dot was a moment ago with everything that carries it held
as it is now. Every motion in the engine sorted as the dot's own or
as what carries it. What goes away: what the streaks remember, the
card's kept sheets, the yes or no on a shape. Where it is worse: a
streak that has just begun grows in 3 to 6 steps. A cold reader is
trying to break it and has been asked to try it out for real on
copies of the files. And the page that times the card,
`card-speed.html`, now also times asking afresh at each place of a
streak, so that it can be run on a phone.)*

11.36 Two clocks, read cold and tried for real (25 Nov).
*(`particle-two-clocks.md`, section 11. The reader built it on copies
of the files and measured: clean with named gaps, the right shape.
The waves' streaks come back to their at-rest length and lean; a dot
leaving a moving wave at a page turn keeps its tail on its own way,
where the withdrawn proposal was 20 to 48 in 100 off; a swing is
right; no name disagrees in 5.5 million askings. Wrong as written,
and corrected in the page: a thing moved whole at a page turn is
carried, not its dots' own; the processor and the card must change
together at every step; a new streak grows in stairs, worse than
said; the cost left three things out; three tests held by
construction. Open: whether a thing is asked at common ticks or each
dot at its own moments. Not ready to build. Not built.)*

11.37 The formula, not the look (25 Nov). Asked how the bones and
the shape are: "whatever gets the Lego blocks all set up and
straight, I don't care as much as it looks, so long as we have the
formula that we figured out that we agreed upon. I want to come up
with an agreement about the formula, and we can do all that sort of
like math in our heads. I don't want to chase visuals. I want to make
sure that it's performant and that we'll say the shape of the code
looks great. Stop looking at visuals ... Agreement with me is to make
sure that the code looks good."
*(Taken as how the work is judged from here: by the formula agreed,
by the shape of the code, and by its cost. Not by stills, and not by
asking him whether a thing looks right.)*

11.38 The formula, agreed (25 Nov). Shown seven lines as the formula
as understood: "Yes, that's it".
*(Written at the head of the one plain design page:
`particle-blocks.md`, section 0. 1. A tree: a scene holds things, a
thing may hold things, particles at the bottom, a child rides its
parent. 2. A thing is a sprite. 3. Who was told to move: a dot's own
motion leaves a streak, what carries it leaves none, so a streak is
the dot's own way with all that carries it held as it is now. 4. What
goes for ever is a page's; what begins and ends is a page turn's.
5. A line is only a line. 6. The nearest said holds. 7. How paint is
laid is the drawing's. Line 1 takes the place of "three sizes" in
3.12. Three places where the code does not yet match are listed
there.)*

11.39 All one thing (26 Nov). "I wonder if particles and these sorts
of things are really separate. I think the designer is probably also
going to have some capacity to find particles, and so I wonder if
it's all just one thing." Shown line 1 of the formula rewritten so:
"It's like don't bother splitting, trying to create a seam where one
doesn't really exist."
*(Line 1 of the formula now reads: a thing is a set of particles; it
may hold things, separate ones or some of its own particles; a single
particle is the smallest thing; a child rides its parent. So a wing
is a child that is some of the gull's own particles, and "piece",
"part" and "particle" are one idea. Particles stay rows of numbers in
the engine, for cost: how they are stored, not what they are. The
test it is held to: it must remove a special case, not add one.
Nothing built.)*

11.40 The second iteration of the design (26 Nov). "Well, yeah. I
mean, there's an old designer that basically had this formula that
was already set up. So maybe what we can do is we can take
inspiration from that and figure out what we want to do." ... "Let's
take a look at everything we've done so far and pull it all together
and come up with another design in a new iteration."
*(The old designer is the particle studio's own design: the head of
`particle-studio.md`, and its boards. Read whole. Written, nothing
built: `particle-design-2.md`, the whole on one page. The formula;
the old designer set beside it, line for line, nearly all of it the
same idea in other words; one model said once (a book, a thing, a
scene, a use, a child, a line, a motion, a particle); where the
engine matches; seven seams that do not exist and are still in the
code; the work in order, each step closing a seam and none adding a
feature; how each is judged; what was tried and set down. Three
things in it are open and his: the wind as a force; whether the
nearest said reaches a thing's shape; a very long streak's cost.)*

11.41 Two clocks, read a third time; and decided (26 Nov). Of who
gives the yes or no: "For me or you?" Told: the formula is his;
whether a design meets it, is clean and is fast enough is Claude's to
judge and act on; committing stays on his word.
*(`particle-two-clocks.md`, section 13. A third reader built each dot
at its own moments on copies: ready, with named changes. It measured
better than today and than fixed moments on every count: a new streak
grows smoothly; a dot leaving a wave at a turn keeps its tail within
0.2 in 100 of its own way, where today is 83. It also found that
today's streaks at any page turn are wrong by 15 to 90 in 100. Wrong
in what was proposed: "the brush says the age", one number with two
meanings; in its place a dot says how long it has been, beside how
long it has left. Decided, by the formula, the code's shape and the
cost: to build it, processor and card together at each step, and to
stop and say so if the card cannot do it cleanly or a phone cannot
afford it. The card has been run by nobody. Not built yet.)*

11.42 The streak mend, begun (26 Nov). Asked whether to commit the
design pages: "Yes, commit" (e8daa0c). Asked whether to start
building: "Yes, start".
*(Two steps of six, built, tests first; nothing of how a streak is
drawn has changed yet. 1. Three tests that hold a streak to the dot's
own way, against the same book at rest: marked as still to do, and
failing today by 19 to 191 in 100. 2. A dot says how long it has
been, beside how long it has left, on the processor and on the card:
exact on a page against names watched tick by tick; in a page turn
never more than the name was held. 294 tests pass, 3 are still to do;
the card checks say yes on all 6. `particle-two-clocks.md`, section
14.)*

11.43 The foundation is the shape of the code (26 Nov). Asked to
check that the changes are not patches, and told the card should be
proved first: "I care about the foundation, and so if we bring the
foundation into consideration and come up with a clear design, then
I'm happy to move forward." Then, corrected: "not just the graphics
card. That would be part of it. The most important part is how well
the code is shaped. What falls out of that is performance; it's
architecture th[e]n performance. Those are the most important order
of operations."
*(So the order of judging is: the formula; then the shape of the
code; then performance, which should fall out of a good shape.
Whether the card can do a thing is one input to the shape, not the
foundation. Steps 1 and 2 of the streak mend are committed, 2efdf86.
Building on the engine is stopped. A trial on copies is running, of
the card's half; it was asked for the shape of its code as well as
its cost. A clear design, of the shape first, is owed before any
more is built.)*

11.44 Written down so it is not forgotten (26 Nov). "Can you please
make sure this rule is written down just so that we don't forget it
again?" ... "Please include that in [Claude] memory."
*(The order of judging, the formula, then the shape of the code, then
performance, never by how a thing looks, is now written in four
places in the project: the engine's own README, which is the first
page anyone opens; the head of the design page, with the formula; the
blueprint; and the second iteration of the design. And in Claude's
memory for this project, so that a later session begins with it.)*

11.45 The shape of the code, as a design (26 Nov). Told how the work
would go on: "Great, let's continue."
*(The rule pages committed, a3a2621. Then, nothing built:
`particle-shape.md`. Counted: three jobs are written twice, 1,727
lines on the processor and 1,219 on the card, four lines in ten of
the engine; when the book is shown, only a tap uses the processor's
copy; about 230 of 294 tests do. Proposed: the processor's copy is
the specification, written to be read and never for speed; the card's
is the implementation; a check holds one to the other; every rule is
decided in the first, and the card decides nothing. Where today's
code breaks that: both copies of the streaks are written for speed,
750 lines of remembering; and the card decides cases in a page turn.
Under it the streak mend is the shape put right, and deletes those
750 lines. Considered and not chosen: one source that both are made
from; the card only. Not settled: how to keep the card from deciding
cases; the tap. The card trial has not reported.)*

11.46 How a page turn is wired; and "a page is a thing" (26 Nov).
Asked how the code feels, and told the page turn is tangled: "here's
the thing with page turns. Isn't that just a thing that is? We may
have a boat that transitions to another thing, right? I mean, these
are just things at different altitudes, right? So page is a thing.
The thing may have a transition. Can't we just reuse the same
building blocks? Call a page a thing." Then: "I'm curious how
transitions are wired up? I don't want you to just agree with me. I
mean, I want to come up with something that feels solid."
*(Read from the code, nothing changed. A turn is decided once at the
tap: both pages asked for their dots; every dot paired in four passes
over the whole page (the same dot; a thing in another picture of
itself, by nearness inside it; the rest, by a river across the page;
what is left over); each given a path and a time; one record. The
passes pair by a picture, then a thing, then the page: three
altitudes, written flat. So his reading holds. But a page is not a
thing in the code: it is a special top that owns the count of dots
and what is painted over what, and a turn can only sit between two
whole pages. The one block that would make it true: a thing made of
things, each child a plain thing or a transition. Pushed back on:
inside a thing dots are matched by nearness and across a page by a
river, two real ways that should stay two; the top does have jobs of
its own; a turn lower down is another pass. Not designed, not
agreed.)*

11.47 The card, tried for real (26 Nov).
*(`particle-two-clocks.md`, section 15; `particle-shape.md`, section
9. On copies, in a real browser: a page at rest, a page turn, and a
page tapped during a turn. Every place of every dot's way within 1.4
millionths of the page of the processor's, no dot disagreed about, no
name wrong; re-run and confirmed for a page at rest. Read for shape
first: the card's streaks go from 312 lines to 95 and the
processor's from 438 to 37; nothing is remembered; no rule ended up
only on the card; the page turn's file on the card becomes the most
intricate there. It changed the design in three ways: step back
inside a dot's round, so no margin; asking for a dot's way is its own
question, not the same door as asking for its dots; no sheet of
moments. Cost, third: a page at rest the same, a turn a third more,
a long streak less; one machine, no phone.)*

11.48 Design before building, again (26 Nov). Told which way to go:
"Finish streaks". Then, before any of it was built: "I want to make
sure that we're very happy with the design, the architecture, the
shape of it, the Lego blocks, making sure everything fits together.
Do you feel that way now?" Told not yet, and why: "Yes, design
first".
*(Reading the trial's code to begin, it was plain that the streak
mend's hardest half sits inside the page turn, which is the part
called tangled and not designed; and that it cannot be done by
halves. So building stopped before it began; nothing in the project
changed. Written: `particle-transition.md`. Four blocks: what holds
dots, asked two questions; a leaf; a thing made of things, which is
the one that is missing; a transition, which exists and already takes
anything that holds dots as its ends. One rule for pairing: pair
inside, hand the rest up. Withdrawn in it: the claim that this
deletes four of the five kinds of dot. Six things not shown are
listed; three must be shown on copies before anything is built.)*

11.49 The page turn, tried on copies (26 Nov).
*(`particle-transition.md`, section 9. Three claims built on copies
and measured against the book; the first re-run and confirmed. 1. A
page built from one holder for each of its things is today's page to
the bit: 32.9 million numbers, none differ. One new block, 48 lines.
Worth having. 2. "Pair inside, hand the rest up" reproduces today's
pairing exactly, and is a renaming: the same three passes in the same
order, 180 lines for 184, nothing removed. Withdrawn. 3. A transition
can sit inside a page that is otherwise at rest, and halves the cost
of a thing moving on a page; a tap in the middle of it works. And the
turn itself is not made simpler by any of it: not one line changed.
Its intricacy comes from two true things, that both pages keep moving
and that a place may hold one dot after another. So Claude's "the
page turn is tangled" was overstated, and its promise that this would
untangle it was wrong. Decided: build the streak mend on the turn as
it is; build the thing made of things after; leave the pairing and
the turn alone. Three small faults found: the budget does two jobs;
a dot's chance goes by its row's number; and the page's own two
sections disagreed.)*

11.50 The streaks, mended (26 Nov). Shown the page turn's trial and
asked whether to commit the designs and build the streak mend: "Yes,
both".
*(Designs committed, 719f853. Then built, processor and card
together. The card trial's files were brought in whole as a working
base; the specification was then reshaped so that a thing that holds
dots is asked two questions, each through its own door: its dots at a
tick, and where its dots were ("was"), answered only with places. A
dot is stepped back inside its own round. At a page turn only a dot
that leaves its thing for another has a way of its own. The strokes
ask and keep nothing: 127 lines where there were 438 on the
processor, 95 where there were 312 on the card, and the card's kept
sheets deleted. The three tests of the fault, written first, pass and
are no longer marked. The strokes' own tests were rewritten, 9 where
there were 21: the rest had tested the remembering. One test of paint
leaving the boat was held to an outside check, the dot's own steps,
in place of where it was on the page. 284 tests pass; the card's six
checks say yes. 708 lines added, 1,352 removed. On the real page: 120
pictures a second, 0.26 thousandths of a second to ask the card at
rest and 0.4 in a turn. NOT DONE: the yes or no on a shape. It is
harmless now, and removing it also removes "a thing may be told a
brush" (4.39), which is his to say.)*

11.51 A thing made of things, built (26 Nov). The streak mend
committed on "Yes, commit" (f2a7b9e). Asked how I felt about the
code, I said the foundation was right and the middle did not match
it yet, and that a thing made of things closes the largest gap: "yes
go ahead".
*(Built, processor and card together, tests first. A new block,
things.js: it holds dots by holding its children, rows end to end,
answers both questions by asking them, and decides nothing. A page of
the book is one: a picture for each thing it holds, each with a top
layer of its own; the page's one top layer, and "book.top", are gone.
A top layer sizes its rows by what it holds, so the budget has one
job. On the card a thing writes its rows into a sheet it is given,
from a row it is given; the sheet, its same-tick check, "fill" and
"way" are said once for a scene and a thing alike (sheets.js,
"writing"), so a page costs a pass for each shape as before and
nothing is copied. A reader who did not do the work read the design
first and measured the book the same to the bit at five settings; it
found that my card plan would have filled a page twice a tick in a
turn and had "one thing with two modes", which is why "writing"
exists. 290 tests pass; the card's six checks say yes; the real page
120 pictures a second. NOT DONE, and said by the card plainly: a
change held inside a thing is refused on the card (the processor
holds one, and a test holds that); no book makes one yet. The show
cannot yet start a change lower than the page.)*

11.52 Consistency above all (26 Nov). The thing made of things
committed on "Yes, commit" (50b2978). Asked whether the blocks fit, I
named where they do not, and the two parts I could not promise:
pieces and slide. Craig: "I care about consistency. Let's look at the
parts you cannot promise and talk about that." And: "tradeoffs are
fine for consistency." Then, shown what the code says of each:
"great", and:

"let's mark this down and figure out everything else that's
inconsistent and then figure out how to bring everything into
consistency. Again, tradeoffs are fine. Consistency is the most
important part. Making sure these lego blocks fit. This is an art
project. Part of this art project is that it doesn't need to be
perfect. It just needs to be consistent."

*(What was talked through, read from the code and not tried. PROPOSED,
nothing built. 1. What is painted over what is the page's, a flat
order; who carries whom is the tree. Two true relations, not one
nesting. 2. A piece is some of its parent's own dots, as the gull's
wings are today, so that her dots stay hers at a page turn; it is
said as a child, and the maple's four things become one thing with
four such children. 3. A swing is a turn about a point: a motion of a
thing beside a move, with one more number for how it bends. A move
and a turn both in the thing's own plane, so a move of a tilted thing
follows the tilt. 4. Slide is not a motion: each dot goes round by
itself. It is a thing riding a line that goes round, and waits for
"lines by themselves". The whole audit and the plan:
docs/particle-consistency.md. A fourth reader then found three of
these wrong as said: `on` and `under` are the page's order and not
children; a move in the thing's own plane means a child placed in
its parent's plane, a real tree of frames, to be tried first; and
slide is not settled, with two candidates. The page says so.)*

11.53 Three trials on copies (26 Nov). Shown the audit and the plan,
and asked whether to try its three risky parts on copies: "Yes, run
them".
*(Each built on a copy of the engine and measured against the real
book; the real code untouched. 1. One measure of place: the book is
the same dot for dot, 2.4 million dots, when the numbers are written
in full; to six figures, six millionths off; to four, dots change
stream. Five measures are in use today, not three. 2. A child placed
in its parent's plane: one rule in one place; the book the same to
the bit; the card's checks yes. And my "a move in the thing's own
plane" was the odd one and is dropped: a move moves where a thing
stands, in whatever holds it; a turn turns its painting. 3. Slide:
it is a second copy of a dot's run. As a move that starts again it
is not the clouds; as the leaves are it keeps no shape; as the dots'
own run going round it is the clouds to a ten-millionth, and about
95 lines go. The cause of the flung dots was found, in the mechanism
that goes. Nothing built in the engine. docs/particle-consistency.md,
section 4.)*

11.54 The plan committed; step 1 built (26 Nov). Shown the trials and
asked whether to commit the plan and start building at step 1: "Yes,
both".
*(The plan committed, 76f143d. Step 1, "the record tells the truth"
(rule 12): every one of the 36 particle pages says near its top
whether it is current or history, and eight are current. "The one
page that is right" is brought up to date. Four pages that said
nothing was built of things that are built now say what was. The
README's example is mended, it names the checks, and it lists the
current pages. Two files of the engine that called a history page
"the plan" point at the shape. Held by four new tests
(test/record.test.mjs), written first: every page has a status; the
README lists exactly the current pages; every name and file the
README gives is there; no file of the engine calls a history page
the plan. 294 tests pass; the card's six checks say yes. Nothing of
how the engine works was changed.)*

11.55 Step 2 built: a number once (27 Nov). Craig: "please continue".
Asked where the reader of the book's files goes once it leaves the
engine, he chose "Beside the book, in playground/demos/book".
*(Rule 9. Chance's numbers are one table; the thinnest stream, the
soonest a dot may go and what is too faint to paint are each said
once, and the card is told them. How long a coming dot has been,
every prop from the place an end stands on, and where dots were are
each one sum on the processor. The card's checks moved in with the
engine (packages/particle-engine/checks/, served at /checks/), and
how near is the same is said once, with their list. The strokes'
check asks a show how far back to keep. Every page takes the engine
by its front door. The book lists its paintings, and is read beside
it (playground/demos/book/read.js); the engine reads no file. Held by
test/once.test.mjs and the wiring test. 298 tests pass. Every value
is the same: the tests that hold the book as it was pass unchanged.
The card's checks were run only on a software card in the cloud,
before and after, where they say the same; on Craig's Mac, not yet.)*

11.56 Step 3 built: one knob and one clock (28 Nov). Craig, asked
how he felt about going on: "let's keep moving then".
*(Rules 7, 8 and 10. Whatever is turned while it plays is turned by
set(name, value), and looked over: a name it has not is refused, and
a value the knob cannot take. A picture says it has been retold when
how long a dot comes or its motion is turned, and a change when its
brush is; the card watches that. Seconds are made ticks by one sum,
in clock.js, rounded up but for a hair; the tenth of a second a
streak is when nobody says is typed once. "Not said" is one sign,
nothing: for what must be told, and for the words of the book that
settled no, none, or 9. Held by test/knob.test.mjs. 304 tests pass.
At 60 and 120 ticks a second every value in the book is the same. At
144 a stroke and a dot's brush are a tick longer: 15 for a tenth of
a second, where they were 14 and 14.4. The card's checks say the
same before and after, on a software card in the cloud; on Craig's
Mac, not yet.)*

11.57 Step 4 built: one holder (28 Nov). Craig had said "let's keep
moving then"; of step 3 he asked "happy with the changes?" and was
told what was sure and what was not.
*(Rule 1. Rows are counted one way: a list of first rows, from 0,
worked out once. Every holder works a tick out once and gives it
again until it is asked another or is retold (dots.js, sameAt). The
line has one maker and one sum, and says what it is made of; the
three makers nothing in the engine used are beside the page that
shows a line. A change's record says its tap and its length, and
the tick every dot has arrived by is one sum. Held by
test/holder.test.mjs. 308 tests pass; every value is the same. Not
done here: where dots were after a turn is over, which is settled
with how long the page left is needed, in step 5.)*

11.58 All paint that changes place dims in a page turn (27 Nov).
Craig, of the storybook: "make sure when transitioning that the
pills dim as well" "it's jarring to see colors fly around". Shown
the same turn both ways, and told that the boat and the gull would
fade out and come back too, he chose "Everything that moves".
*(This turns 2.44's design: "shows" was only for paint that travels
by the river, and an entity's own paint, as she is shown in another
form or somewhere else, stayed in full sight and flew across. Now
every dot that changes place goes out of sight where it is, goes,
and comes up where it lands. Only the same dot in the same place of
both pages stays lit: it goes nowhere. On the processor and on the
card. Held by test/change.test.mjs. 308 tests pass. The card still
says what the processor says, in every check that said so before,
on a software card. Judged by Craig on the trial in the storybook
copy; on his Mac's card, not yet.)*

11.59 Step 5, first part: how long the page left is needed is said
once (28 Nov). Craig chose "Commit both and push" for step 4 and the
dimming, and the work went on.
*(Rules 1 and 2. A change says whether it is still leaving the thing
it set out from: until every dot has arrived, and as much longer as
is looked back. Where its dots are, where they were, the show and
the card all go by that one sum; it was three. So where dots were
no time ago is where they are, after a turn as during it. Held by
test/leaving.test.mjs. 312 tests pass; every stroke measured is the
same. The rest of step 5 is the card's, and not yet built.)*

11.60 Step 5, the card's part: one writer on the card (28 Nov).
Craig: "let's keep moving".
*(Rule 2. On the card a change writes its rows where it is told, as
a scene and a thing made of things do. So the card holds a change
inside a thing, which it refused before; a page holds one against
the processor, dot for dot and way for way. What is kept and what is
let go follows from what a thing is made of, said once. Everything
made on the card is written down, so a thing refused part way leaves
nothing, and the whole card can be given back. A dot's reach is
written once. Both ends of a change are mapped. The card's seven
limits are one list; a page provokes six of them and a test holds
that there are no others. 314 tests pass. Not done: the painter
cannot be let go.)*

11.61 Step 6: one measure of place (28 Nov). Asked how the engine
maps to the editor, and told the editor's words can be a layer over
the book's: "let's continue focusing on the engine side of things,
and then we consider the editor side of things." Asked how to write
the book's converted numbers: "numbers don't matter as much if the
effect is close enough. We're focusing on the lego blocks." "TBH I
think it's a distraction if we focus on the book numbers." "This is
just a test book."
*(Rule 7. Wherever a book says where, how far or how fast, it is a
share of the width of whatever holds the thing, from its middle: a
thing in a scene, a child in its parent, a spot or a speed inside a
thing. Five measures were in use. It is turned into the page's own
measure in one place for where things stand and one for a thing's
inside; below those nothing changed. A speed no longer goes by the
size the book first shows a thing at. The book respelt by a script,
to six figures: no dot more than four millionths of the page from
where it was. One tie in painting order, decided until now by how
numbers rounded, is said in the book. 318 tests pass. Two gaps for
an editor are noted and in no step: every tap kept, and a painting
changed without shifting dots on every page.)*

11.62 Components and instances, for step 7 (28 Nov). Thinking about
the editor: "I'd imagine the API looking something like this: const
scene = new Sprite(); const boat = new Boat(); scene.addChild(boat)."
"The entities are a little bit like components. The layers in
themselves would be part of the scenes." "I may have a boat ride a
river on one scene, and then it's not part of the river, but it's
just riding the river in one scene. And then another scene, it's
floating in the clouds." "What if we define entities, we'll say as
components, supposedly, and we just give them the same name per scene
so that we know that they can move from one scene to the next ... If
we define different IDs between scenes, then it's a different entity
entirely." "What if I just wanted to define a boat within a scene
without necessarily defining a component?" And of overrides:
"Whatever makes the most sense ... Having those kinds of knobs or
overrides might be nice if they're easy affordances ... if we have
like a flock of birds for example and they all behave the same way,
then that to me doesn't seem like it's a good experience." "When we
define movement of a boat or of a bird, we can also modify that per
scene."
*(PROPOSED, nothing built. A component is what a thing is, said once.
An instance is one use of it in a scene, by an id; the same id in two
scenes is the same thing, carried across the turn. An instance may be
said where it stands. The tree is each scene's own. An instance may
say its own motions, the nearest said holding; a component may say
how much its instances vary. Paint is not overridden, and a component
holds no children yet. docs/particle-consistency.md, "Step 7's first
rule".)*

11.63 Shapes in space, of dots only (28 Nov). "Something of another
consideration as well is allowing for 3D objects. I know we talked a
lot about flat, but being able to define, we'll say, a 3D sphere
feels important as well, or a set of 3D, or a mesh where the dots
gravitate around." "We could do even a little bit more if we mix a
little bit of concepts in regards to, we'll say, 3D spaces, as dots
can float around in XYZ coordinates." "I want to make sure it's not
bolted on." "No solid paint. Only dots." "Let's continue with what
you feel is good assuming nothing is bolted on. Everything fits."
*(PROPOSED, nothing of it built. A dot's place inside a thing is
already across, down and deep, and a thing's frame already turns it
in space; so a shape in space is one more formula for where a dot
rests, beside a painting. It is dots and never a surface: nothing is
hidden behind it, and its far dots are only dots farther off. A
motion may say a third number, deep. Dots that go round a shape do so
by a formula of the moment, not by a sum carried from tick to tick:
so any tick may still be asked, in any order. Step 7 is worded for
space from the start: a child stands in its parent's space, and a
parent's turn is a turn in space. Not there yet: a camera, so far
things are not drawn smaller; and a mesh as a source of dots.)*
*(Built, 28 November: a form's `wrapped: 'ball'`; `spin`; a move's
third number. A world that spins carries its moon. Shown to him as a
page of dots. Still not there: a camera, a mesh.)*

11.64 Her wings stay parts of her (28 Nov). Asked whether to build
her wings as true children now, he chose: "Move on, wings stay as
they are."
*(A piece is a child whose form is only a part of a painting: the
maple's three crowns, in its trunk. A piece that is some of its
parent's own dots, still its parent's when its form changes at a
page turn, is not built. Nothing needs it yet: a thing may already
say its own swing where it stands.)*

11.65 A thing's own word holds over a page's (28 Nov). Asked which
holds when a page and a thing both say a word, like brush, he chose:
"The thing's own word holds."
*(The plan had said a scene beats an entity. Built the other way: a
page's word is for the things that say nothing. The chain, the
farthest first: the book, the page, what holds a thing, the thing,
its form, its line; and then the use of the thing on a page, which
is nearest and beats them all.)*

11.66 The engine stands alone; a glue fires parts of a scene at a
word (28 Nov). "I think we want to decouple the engine from the story
that's being told. What we'll want to do is we'll want to trigger
various parts of a scene when we hit a specific word. In this sense,
there are two parts to the storytelling code that we'll be working
on. One is the engine that can stand alone. The other part is sort of
like the bit that glues these two other parts together."
*(PROPOSED, not built. The engine already takes nothing from the
story. What it lacks is anything that can be begun from outside but a
page turn: every motion begins at the first moment and goes for ever.
Proposed: named cues. A scene says its parts that wait, each by a
name; the engine is told "this cue, now"; each is still a formula of
the time since, so any moment may be asked. The engine knows no
words. The glue is a package of its own that says which word fires
which cue.)*

11.67 Any state, from any other, at any point (28 Nov). "What is a
scene? What is not a scene? Because things appear and things
disappear. They're all triggered by an event. An event could be a
word. It could be the end of a paragraph." "Suppose I have the whole
story on a single page. It should still work. Triggered at various
points." "This is a bit like ActionScript, where ActionScript had
frames and you could tween things between frames." Shown a first
design: "that's kind of roughly what I was thinking. Events might be
the wrong word to use, but essentially being able to flip through
states, transition through states at any point. If I switch between
one page to the next, or jump from page one to page 5, and then I
jump from page 5 to word 7 to word 3, it should all just work like
that."
*(PROPOSED, not built. A scene is a state of the stage; the engine is
told "go to this state, now" and plays the change from wherever it
is. The same id in two states is the same thing, so any two states
have a change between them and no path is needed. Written up for him
with six questions that are his to say.)*

11.68 Every gap has a place, and the design may change to give it
one (28 Nov). Shown an independent review's gaps: "do you have a path
forward for these real gaps? I want to make sure that everything is
addressable and in a way that's elegant." "We may change designs, and
that's totally fine. Make room for whatever gaps there may be so that
everything fits well." Shown four ideas (the taps are the record; how
a change looks is said; a change may be a difference; one standing in
space, and dots in xyz): "let's go".
*(Being built in that order. Written up in the states design doc, "A
path for the gaps". Of its questions he left to me: dimming is for
page turns only; "change" is the move between states and "turn" is
turning in space; the six 3D words may go and the test book be
respelt. He sees the 3D trial before it is settled.)*

11.69 One animation idea, not two (28 Nov). "This is just typical
animation functionality. Like if I want to change the XYZ coordinates
or the rotation of an object and just keep that object in rotation,
like a 3D rotation. I'm wondering if we have implemented that, if
that's part of the design." Told the rule (each part of a thing's
place in space, its position, rotation and scale, is a value over
time; a change between states tweens it; a motion that goes on is a
looping curve on top; they add up, and all of it may be asked about
any tick): "Right, that's exactly right." "I want to make sure that
everything fits well together."
*(Measured that day: place and size tween between states; a half turn
goes flat through its middle, since each dot goes straight; a spin is
only about a thing's own upright. NOT built: it is idea 4 of 11.68.)*

11.70 The 3D trial goes into the engine; depth may darken (28 Nov).
Shown the trial of one standing in space: "great let's go". And, as
it was being built: "Wondering if it's possible to darken dots as they
move through Z plane." "Curious how dots on a sphere transition? Can
dots move around on a sphere?" "How do dots transition from their
position on a sphere to another scene? Wondering about the wind
transitions."
*(Built: one standing for each thing; `turn`, `stretch` and `body` for
the six 3D words; a change carries the turn round; depth darkening is
a knob of the painter, for each dot. Measured for him: dots on a line
over a ball stay on the ball; ball to ball they are carried, ball to
another thing they go by the river, which bends across and down while
depth goes straight. A cue's single-thing change is no longer a
hidden scene of the book.)*

11.71 What is solid does not fade; what flies fades more (28 Nov).
Trying the one-page story on his phone: "Why does the bird and the
boat fade in and out between scenes? I want the flying particles to
fade out more. The entities that are solid shouldn't fade." "When
entities die their particles should be freed up to be used by other
parts of the scene." "I want to make sure these are clean fixes."
*(Only a dot that leaves its thing for another is less seen on its
way: the same line the engine already draws for whose way is its own.
A thing shown in another form of itself is in full sight. The test
book's `shows` went from a tenth to 0.04. Reuse was already so:
measured from the tree to the valley, 2,959 of the 3,015 dots of what
leaves fly to what is new, 56 fade.)*

11.72 Everything arrives on the wind, and leaves on it (28 Nov). "If
we can have wind going into all objects. Sometimes they're fading in,
and even for say something like a sailboat, if they live or they die,
there should be the wind going from and to all these objects." "That's
kind of like a little motif that goes throughout all storyboards.
Consistency with all transitions. It's either one of two things. If a
particle is not used, then it kind of fades away in whatever
direction, or it blows and gets reused, and this reuse is like wind
coming in."
*(The rule, as put to him: in a change no dot appears or vanishes
standing still. It stays with its thing; or it is reused and flies;
or, not used or new, it drifts off fading or blows in appearing.
Built as one word of a change, `drift`: how far, as a share of the
page. By the river where there is one. The test book says 0.3, his to
judge by eye.)*
