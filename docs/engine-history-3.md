# The particle engine: after the third review

The third round of reviews (20 Nov) and what Craig decided in answer,
kept in the order it happened. The rules that came out of it are in
[engine.md](engine.md). Earlier: [the morning](engine-history.md),
[the afternoon](engine-history-2.md).

## What the reviews found, and what followed

Two reviews of this document, the format and the behaviours, at
`7858d80`: [Codex](reviews/engine-review-3-codex.md) and
[Claude](reviews/engine-review-3-claude.md). Both ran the three sequences
by hand and wrote three more to break the rules.

**What held.** A scene as a state. One pool. Going to a scene as the one
operation. Matching things by identity, then by what they came from, then
by kind.

**What did not.** The rules for *things* are nearly complete. The rules
for *particles* are not, and the sections below are wrong or silent on
them. Until this document is rewritten, the following stand in for it.

Accepted, to be written in properly:

1. **Share out the counts before awarding any particle.** Work out what
   each thing in the new scene gets (scaled down if the pool is short),
   match things to things, then hand out particles so that no particle is
   given twice. Every thing that is short, including one that stays, then
   fills from what is free, and only then are sleepers woken. The worked
   example in the format doc was wrong: the sea wakes 100.
2. **"The scene showing" is two things**: the things of the last scene
   asked for, and the particles where they actually are now. A fading
   particle still has an owner and can be taken back mid-fade.
3. **A loose thing must be tied to its shape.** As written, hold-none
   water never finds its path, and the first scene of the first sequence
   empties in six seconds. To add: a thing's shape is its home; a particle
   that leaves re-enters where the motion enters (a path's end wraps to
   its start); a loose shape pulls strays back; and arriving is a
   temporary hold toward a spot in the new shape, for every material.
4. **Traits are of two sorts.** Numbers a living particle can ease (hold,
   weight, carry, drag, wander, glow), and its life cycle (how long it
   lives, where it is reborn, colour and size over its life), which
   cannot be eased. Life going from forever to a second is handled per
   particle, staggered, not as a number.
5. **"Nearest first" is replaced.** Things of a kind pair by the least
   total distance moved, not one at a time (a row of lanterns nudged
   sideways must move together). Particles are given places so that
   neighbours stay neighbours and nothing crosses. A shape's places are
   one fixed ordered list, so a thing that grows or shrinks keeps the
   places it had.
6. **A scene describes an end state.** "The rabbit falls" is how the
   scene "the rabbit is lying down" arrives, not something inside it. A
   move that happens once becomes a way of arriving. Ongoing moves must
   repeat.
7. **"Settles to the same thing" needs every thing placed.** A thing
   whose mount has gone and which is "left where it was" depends on where
   it came from. Every thing in a scene gets an explicit place.
8. **What it came from is a chain and can be several.** A lake relabelled
   from a sea relabelled from a river is the river's descendant when a
   page is skipped. Two rivers can become one sea. One moon can become
   two, sharing its particles.
9. **Carry is two traits**: being moved by its own thing's current, and
   being moved by fields. Otherwise a breeze meant for trees blows the
   river out of its bed. Wander is response to one shared turbulence.
10. **Nothing jumps** needs a real statement: position and velocity are
    continuous across a change, speed has a ceiling, and travel takes the
    scene's arrival time whatever the distance.

Missing altogether, raised by the reviews:

- Something that gives off something else (smoke from a moving boat, rain
  from a moving cloud).
- Fast things drawn as streaks.
- Particles stopping at a surface (not piling).
- What a leaving particle does while it fades.
- Numbers, with units, for every trait of every material.

### The life of a particle (Craig's answers, 20 Nov)

Asked the reviewers' questions one by one, Craig answered them all the
same way: these are not separate rules to choose. There is an underlying
behaviour of each particle, and the answers follow from it. Water and
fire should not be distinguished; it is a change of behaviour. A rabbit,
a deer and wind are shapes that hold particles or do not.

**Held, free, asleep.** A particle is in one of three states.

- **Held.** It has a place on a shape and is drawn to it.
- **Free.** No shape holds it. It moves by its own nature and whatever
  the scene's fields do.
- **Asleep.** Not drawn.

Everything between two scenes is particles passing between these states:

1. A shape that is still there goes on holding its particles.
2. A shape that is gone **lets go**. Its particles are free, with the
   motion they had.
3. A shape that has unfilled places **draws** free particles to it and
   takes them as they arrive. If it came from another thing, it calls
   that thing's particles first.
4. A scene with something loose in it (air, mist, water) takes free
   particles into that, up to what it asks for, and there they float.
5. A free particle that nothing wants **spreads outward and dissolves**,
   and sleeps.
6. Only if free particles run out are sleeping ones woken. They appear at
   the thing the new shape came from, if that is still there, and
   otherwise at the shape itself.

This is the earlier table (stay, become, pair, reuse, leave) said as
behaviour, and it settles what the reviews asked:

- *A tree leaves and nothing takes its particles.* They let go, spread
  outward and dissolve. No ghost of the tree.
- *A rabbit, then a deer.* The rabbit lets go; the deer draws those
  particles in. With an empty scene they dissolve. With air in the scene
  they float like droplets.
- *The rabbit hops, then falls over.* Two scenes, each a pose. The
  particles go from one to the other. It need not look like falling; it
  is the shape changing. No "once" move is needed for it.
- *A bird made from a tree that is still there.* The tree goes on holding
  its own. The bird draws what is free, and anything it has to wake
  appears at the tree, so it comes out of the tree without robbing it.

**Heat (proposed, to answer "it heats up, burns, dies").** One trait that
several others follow, so that water turning to fire passes through
something real instead of a blur.

- As a particle heats it rises, brightens toward white, grows restless,
  and lives less long.
- A particle is born at some heat and **cools as it ages**: white, gold,
  red, then grey, rising more slowly, then gone.
- So fire and smoke are one thing at two ages. A fire is hot particles
  born at its foot; what they cool into is its smoke.
- With **heaviness** as a second trait: water is heavy and cold, mist
  light and cool, fire light and hot, an ember heavy and hot, dust light
  and cold.
- Water becoming fire: the heat rises through the band from one side.
  Each particle lifts as steam, brightens, burns out, and is reborn hot
  at the fire's foot. It travels and changes; nothing dissolves in place.

This would replace weight, life, wander, flicker and colour-over-life as
separate traits with heat, heaviness and a base colour, alongside hold
and carry. It has not been reviewed.

**Skipped pages: yes** (Craig). What a thing came from runs back through
any number of renamings, so a lake renamed from a sea renamed from a
river draws the river's particles when the reader jumps straight there.

**Atoms: like draws like** (Craig, 20 Nov; strictness to confirm). A
particle has a **substance**: water, leaf, wood, stone, air. It is what
the particle is at present, given by whatever holds it, and remembered
when it is let go. A river and an ocean defined separately are both
water, so their particles flow into each other. They do not get mixed
into leaves.

A shape drawing free particles asks in this order:

1. Particles of the thing it came from, whatever their substance. Being
   renamed is how one substance becomes another.
2. Free particles of its own substance.
3. Sleeping particles, woken.

It does not take free particles of another substance. Those spread and
dissolve.

This changes two earlier statements. "A particle has no kind" becomes: a
particle has no *fixed* kind; it has the substance it currently is, and
changes substance only when something it belonged to is turned into
something else. And "birds become trees because they are nearest" no
longer happens by itself: the author says the trees come from the birds.
The cost is that more particles sleep and wake between unrelated scenes;
the gain is that a tree never pours into the sea by accident.

**Atoms as a substance: agreed** (Craig).

**Elements, and substances made of them (Craig's idea; proposed form).**
Substances can be added together to make new ones with their own
behaviour: a leaf is partly water. Proposed: four elements, and every
substance an amount of each.

| Element | What more of it does |
|---|---|
| Earth | Holds its shape; heavy |
| Water | Flows; is carried by a current; falls |
| Air | Light; restless; carried by wind |
| Fire | Hot: rises, glows, burns out and cools |

| Substance | Roughly |
|---|---|
| Stone, wood | Earth |
| Water | Water |
| Wind | Air |
| Mist, steam | Air and water (steam with some fire) |
| Fire | Fire and air |
| Smoke | Air, with fire cooling out of it |
| Ember | Fire and earth |
| Dust | Air and a little earth |
| Leaf | Earth and water |

If this holds up, the elements *are* the traits: hold and heaviness from
earth, flow from water, lightness and restlessness from air, heat from
fire, with colour kept separately. Becoming is the amounts easing.

It also refines "like draws like": a shape can draw free particles that
share what it is made of. A leaf, being partly water, may take up free
water; stone would not. That gives reuse between related things without
a tree pouring into the sea by accident.

**Atoms are only labels; the engine knows none of them** (Craig, 20
Nov). Fire, wind, stone and smoke are each just a kind of atom, and so is
anything made up, such as a "zipper" atom. Earth, water, air and fire
above are not built into the engine. They are one set of definitions,
the ones this universe starts with.

So there are two levels, and only the lower is fixed:

- **What the engine knows:** a small set of raw behaviours a particle can
  have (how firmly it holds a place, how heavy, how readily carried, how
  restless, how hot and how fast it cools, how it looks). These are
  numbers with no names of substances attached.
- **What a universe defines:** atoms. An atom is a name with either raw
  behaviours given directly, or a recipe from other atoms ("leaf is three
  parts earth, two parts water"), or both. It may also say which other
  atoms' free particles it will take up.

A universe is data handed to the engine alongside the scenes. The
starting one would define mist, air, water, fire, earth, leaf and the
rest, and say how they build on one another. An author can add to it or
replace it. Like draws like is then read from the definitions: an atom
takes its own, and whatever its definition says it takes.

**Molecules (Craig's idea, 20 Nov; proposed form).** Atoms can be bound
together into a molecule, and a molecule can split. Thrown together,
colours make one colour; split apart, the separate colours come back and
can be used to paint again. All of them together make white.

How this could work with what the engine already is:

- The engine draws glowing points whose light adds. Several particles
  sitting at the same spot already show as one dot of their mixed colour.
  So a **molecule is a few particles bound to one moving point**. Nothing
  new is needed to draw it.
- **Splitting** is those particles letting go of each other. When a tree
  appears and needs green, molecules drifting nearby come apart: the
  green goes to the tree, and what is left drifts on as a different
  colour.
- **The resting state becomes the ether**: every particle no shape is
  using, bound up in drifting motes. With all colours present the motes
  are white. A scene draws out of them the colours it needs, and what it
  lets go drifts, finds partners, and binds back into motes.
- This could **replace "asleep"**. Nothing ever leaves; unused particles
  are in the ether, visible as a few pale motes. That is the first idea
  of all: the particles in the background are the particles.

What it brings with it:

- **Colours are conserved, so they can run short.** If an atom keeps its
  kind, the pool holds a fixed amount of each. A scene that is nearly all
  water needs a universe that is mostly water, or it gets a thin river and
  a report. The alternative is that a particle loses its kind once it has
  been in the ether a while, and can be drawn out as anything; then
  nothing runs short, but "splitting" is no longer literally true.
- **Brightness.** Light adding means a mote of many particles is very
  bright. Motes would be small (a handful), or bound particles dimmed so
  a mote reads as one dot.
- Binding is to a shared point, not particle to particle. A particle
  still does not feel its neighbours.

**Decided by Craig (20 Nov): atoms, molecules, entities.**

- **Atoms are fixed for the whole book** and used everywhere in it. An
  atom keeps its kind for good.
- **A molecule** is a recipe of atoms bound together: a leaf molecule, a
  smoke molecule. The AI can define molecules. They too are global to the
  book.
- **An entity** is made of molecules in a shape: a tree, a sun, a river.
  (Craig first said "organism" and corrected it, since a river is one.
  Earlier sections call this a thing.)

What each level carries:

| Level | Fixed or changing | Carries |
|---|---|---|
| Atom | Fixed for good | Its colour and its raw nature |
| Molecule | Made and unmade | Which atoms, bound to one point; its colour is theirs added together |
| Entity | Per scene | A shape, where each molecule sits, and how they behave there (held, flowing, hot) |

What follows from an atom keeping its kind:

- **Going between two entities, by what they share:**

  | They are made of | What is seen |
  |---|---|
  | The same molecules | The particles go straight from one to the other |
  | Different molecules that share atoms | Molecules split and rebind where they are. Atoms not needed drift off into the ether; atoms missing are drawn in from it |
  | Nothing in common | The first lets go into the ether, and the second is drawn out of it |

- **A change of behaviour is not a change of kind.** A river whose water
  is told to blow about like wind is still water atoms, now loose and
  carried: blue wind. A wind defined as air atoms is a different thing,
  and the river gives way to it through the ether. Heat likewise is a
  state an atom is in, not a kind.
- **How much of each atom the book has** can be worked out from the book:
  the most of each that any scene needs at once. The pool is made up
  accordingly. If that is more than a device can carry, every scene is
  thinned alike.
- **The ether** is every atom no entity is using, drifting.

(On brightness: because overlapping points add their light, many atoms on
one spot are brighter, whatever their colour. Ten water atoms at a point
are a very bright blue. It only means molecules should be small, or bound
atoms slightly dimmed. A detail for the build.)

Not included: particles sticking to each other. Clumps are shapes (a
leaf is a small shape holding a few particles); one particle does not
feel its neighbour.

Unreviewed, and to be tested against every material and sequence before
it replaces the trait list.

Open questions for Craig are listed at the end of the reply of 20 Nov,
14:22: how strict substances are; a like thing far away; one thing
becoming two; how large departures should look; which phone.

