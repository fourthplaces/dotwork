# Maple Currents (an experiment, 29 Nov 2026)

Craig loved "Currents" (only flow is shown) and asked to fold that fluidity into the engine's work, and to have a lot
of fun with the maple. Seven short pieces on one page (`index.html`), each a few sentences whose lit words set a state:

1. **Wind**: a current bends round the maple's three clouds of leaves; in a gust some leaves ride it away, and come home on it.
2. **Seasons**: colour as a value over time; it moves through the tree like wind; the leaves fall, winter blows them off, spring blows them back.
3. **River**: the leaves fall and become the river (the land painting's river), which flows; then the water is drawn up through roots and trunk.
4. **Flock**: the leaves lift as a murmuration, become the gull (flapping), and come home.
5. **Stars**: every leaf gravitates in a spiral toward an unseen middle and becomes the galaxy, which turns; the morning lets them go.
6. **Depth**: the maple's clouds at their depths (from `../layers/maple-scene.js`), turned, with a 3D wind round them.
7. **Drawn by the Current**: only motes; a picture is a soft hill of density, and the current runs round its contours.

It is NOT the engine: a small stand-in, written beside it so the ideas can be tried quickly. It keeps the engine's
rules (dots only; every place a formula of time, so the bar scrubs; any state from any other; nothing pops, things
arrive and leave on the wind; solid things do not fade; depth darkens). The paintings are the book's own, already dots:
`make-data.py` keeps a share of them in `data.js`.

How the flow could become an engine block: a **current** is a still field a state says (wind, things it bends round,
turnings, a pull toward a shape); **motes** ride its streamlines, each worked out once, so a mote's place at any moment
is a lookup and scrubs; a **picture's dots can join it** (leaving: ride forward from where it stood; arriving: ride
backward from where it will stand); and **manners of change** (fall, spiral in, rise up a trunk, ride the wind) are
formulas chosen by the change.

Serve this folder (for example `python3 -m http.server`) and open `index.html`; `#wind`, `#river` and so on open a piece.

## Particle maples (`maple-trees.html`)

Craig, after the first round: the particle trees landed, the rest less so. "Maybe we can do an illustration of a maple
and do many different kinds of sprites of that and then see how that might turn out when we particleize it."
`sprites.js` draws eighteen maples in code (Japanese, spring, sugar, weeping laceleaf, bonsai, winter, sapling,
windswept, ink, the book's three-cloud doodle, lantern night, the leaf as the tree, stained glass, dusk, samaras, a pixel
sprite, a grove, and the book's own painted maple for comparison), each in two layers, wood and crown. The page makes
each into the same 4,800 dots (dots scattered over the paint, each taking its colour), so tapping another tree carries
every dot on the wind to its place in the next. "Drawing" shows the illustration under the dots.
