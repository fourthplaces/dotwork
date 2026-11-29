# Particles in three dimensions

*20 November 2026.* A throwaway test, not the engine. One page, no
libraries, plain 2D canvas. Serve this folder's parent and open
`particles-3d/index.html`, or open the file directly.

A shape is a list of places (x, y, z and which particle sits there).

- **The universe** is declared at the top of the page and listed in a
  panel: five single particles (snow, earth, water, green, ember) and
  five made of them (leaf, mist, and three furs). Change it there.
- **Colour.** A made-up particle is the blend of its parts unless it is
  given a colour of its own. The three furs share one recipe and differ
  only in colour, so the rabbit has shading and is still all fur. A
  particle with its own colour shifts to the blend of its parts before
  it splits, and from the blend back to its own colour after its parts
  join.
- **Only those particles are ever on show**, each as one dot. There is
  no drifting ether.
- **How one shape gives way to the next** (Craig's five steps): what is
  no longer wanted dies. First it comes loose from its shape. Then each
  made-up particle splits into its parts: a leaf into two green and one
  water. Parts the next shape needs are reused: the water goes to the
  cloud. Parts nothing needs fade out. Whatever else is needed (the
  cloud's snow) appears at random out of the ether and is pulled in.
  When all the parts of a made-up particle reach its place they become
  one dot. **Grass, then Cloud** shows all of it. The Fade slider sets
  how long fading out takes.
- **Shapes:** a sphere and a box made by arithmetic, the two together,
  grass, a cloud, a band of water, and a rabbit whose dots come from a
  generated 3D model (`rabbit.js`, made by
  `../doodle-to-image/to-dots.py --all-sides`) and are made of the
  three furs. The page does not care where places come from.
- **Nothing is solid.** Every shape can be seen through. Far particles
  are drawn smaller and dimmer; nothing hides anything.
- **Drag to turn.** Spin, Perspective and Depth can be switched off.
  Looseness sets how far particles settle from their places.

What it leaves out: entities with their own settings (there is one shape
at a time), fields, heat, and any idea of a world or a camera beyond
turning.

This page went through several versions the same day as Craig worked
out the behaviour: a visible ether with birth and decay; then whole
particles turning into akin ones; then the five steps above.

## Three versions

- `index.html`, the **claims** version: when the scene changes, every
  particle is given a place to go, or told to die. Described above.
- `wells.html`, the **wells** version (later the same day): nothing is
  assigned and there is no gravity. A free particle leans to the nearest
  empty well of its kind that nothing else leans to, and is drawn to it
  more strongly the longer it has leaned. Death frees everything at
  once; a made-up particle no well will take comes apart; the ether
  supplies what is missing and takes back what is left over. What it
  does is listed at the top of the particle code in that file, and as
  "The rules of the game" in [engine.md](../../engine.md). It has more
  scenes (two clouds, overlapping clouds, a rabbit beside grass) and a
  Growth slider for how fast attraction grows. Each page links to the
  other.
- `flow.html`, the **flow** version (same night): the wells page plus
  one thing. A shape may have an arrow. Its points travel along the
  arrow, carrying the particles that picked them. A point that passes
  the arrow's head starts again at its tail; the particle it carried is
  let go, spent, and fades, and the point is supplied afresh at the
  tail. Scenes: **River**, **Grass by a river**, **Rabbit by a river**,
  and two spirals that wind in to the middle and sink like a whirlpool,
  one with the arrow pointing inward and one outward; and **Rainbow
  spirals**, six spiral lines each for a different single particle
  (rose, ember, gold, green, water, violet), so each line draws its own
  colour. Particles in this page are drawn as soft round dots with a
  gentle glow, dimmer the farther away they are; a Glow slider sets how
  much glow. **Wind**, **Wind over grass** and **Wind, river and
  rabbit**: wind as air carried along a few lines, each with an arrow
  and a curl. A shape has a **density** (1 for a rabbit, 0.6 for the
  river, 0.15 for air): the less dense, the farther from their wells
  its particles settle, the less strongly they are drawn, and the
  fainter they show, so air spreads into a haze that fills the space
  and moves together. Clouds are 0.5. A Density slider scales every
  shape in the scene. **Counts are worked out, not chosen:** a shape
  gets its density times the space it takes up (about 8,400 to a unit
  of space at full density), thinned alike if a scene would pass
  30,000. A scene may have more than one arrow. **A whole shape can
  travel** by an arrow: **Clouds drifting** has three clouds crossing,
  and **Landscape** is a full scene: a range of mountains far off,
  a dense plain running back to it, trees with deep green crowns,
  grass, crossing clouds and wind. Far things are drawn smaller and
  hazed toward pale blue. It is heavy: about 32,000 points. Every arrow has a speed in the same measure
  (a river at 0.25, wind at 0.7, the spirals in between), and a Speed
  slider scales them all.
  Every scene of the wells page still runs in it unchanged.

A version with simulated water (weight, particles pushing each other,
matter with no skeleton, a cup that pours) was built the same night as
`matter.html` and removed when Craig chose arrows instead. The flat test
it grew from is still in `../cup-and-water/`.
