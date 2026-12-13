# Filament gallery

Nine WebGL2 studies use the same [Filament brush](../bend/README.md#how-the-paint-moves)
as [Tidal](../README.md#tidal-in-filament). The gallery reuses the scene motion
and changes the paint. Only the selected painting runs.

Open `Gallery.html` directly in a WebGL2 browser. Click a thumbnail or use
the arrow keys. Press H to hide or restore the controls. Pause and change
looks at a fixed time to compare Dots, Oil and Filament. During playback,
Hold scene lets the paint keep flexing. Set Vibration to zero to check for
any stray motion. The Little Mariner has a Replay button. The Bend and
September Wheat have a Restart button and keep playing until paused.
The remaining six studies loop every 12 scene seconds.

### Weather

In The Bend the crossing takes 18 seconds. Afterward the boat rests on
the moving river. In September Wheat the stems repeat every 12 seconds.
Both skies keep running on their own clocks. In either painting try the
Clouds menu while paused at 20 seconds.

* **Air** carries the bank right as moist air reshapes its dabs.
* **Drift** carries the same dabs without the local weather response.
* **Off** removes the cloud paint. Check the exposed sky and the foreground.

The capture option `clouds` takes `'air'`, `'drift'` or `'off'`. Air is
the default. The cloud banks use the same [simulation](../bend/weather.js).
The Bend supplies a peeled RGBA layer. September Wheat uses a
[painting-specific extraction](wheat-sky.js) to lift its two banks and
rebuild blue sky underneath. A different illustration will need its
own guide. Neither simulation changes the wheat wind or the river path.

All three looks now share a small, continuous movement of the whole mark.
Hold scene freezes the subject while the paint moves. With Vibration at
zero the held frame should stay still. Release the scene at zero to check
how much of the motion belongs to the subject itself. Filament also flexes
the inside of each trail. A dot with no trail remains round.

In The Little Mariner, Sky trails sets the brush history for the two high
swirls in Oil and Filament. Try 0.1 s for the book setting, 0.5 s for the
gallery default and 1.0 s for the longest reach. In capture mode pass
`{ skyTrail: 0.5 }`. This leaves the particle speed and all other guides alone.
See the [rule audit](../../../../../docs/brushwork-rule-audit.md) for
the separate cloud models used by these studies.

| Painting | Link query | Watch |
|---|---|---|
| The Little Mariner | `?scene=Boat` | The original Finding Light boat and three wave layers. The engine samples each dot's earlier positions for its trail. |
| Sea Glass | `?scene=Glass` | Look into the tube as dabs climb toward the lip. |
| September Wheat | `?scene=Gust` | A gust reaches the heads in sequence. Each stalk bends from its root. |
| The Falls | `?scene=Falls` | Compare long strokes at the drop with flecks at impact. |
| The Bend | `?scene=Bend` | The reflection stays with the hull as it passes behind the reeds. |
| Foam Lace | `?scene=Lace` | Short strokes break up along the shoreline. |
| Embers | `?scene=Ember` | Follow the flame above the logs. |
| Moonlit Sound | `?scene=Sound` | Compare the burst of spray with the dark water at the base of the rocks. |
| Northern Lights | `?scene=Veil` | Watch the direction of the light along the ribbon and up its fibers. |

## Photographs

Open `Photos.html` to compare a photograph with its moving interpretation.
Use Compare to give the painting the whole stage. Pause and use the Style
menu or the bracket keys to compare finishes at the same instant.
Use Hold scene to isolate the
brush movement. See the [field notes](../../../../../docs/brushwork-field-book.md#photographs--first-studies)
for what to watch in each painting.

The photographs supply color and edges. The moving canvas draws particles.
Each crop has its own motion guide. Moving the crop changes where a guide
meets an object, so a replacement image needs a new guide.

The photo edition adds [14 presets](photo-looks.js) from the
[Brushwork filters](../filters.js) to Filament, Oil and Dots. Try
`?scene=Merced&look=chalk` or `?scene=Prairie&look=gouache%20studio`.
Gallery Oil, Gouache Studio and Flowing keep the engine's short-term
smoothing during live playback. Changing the style, scene, layers, cloud
mode or vibration, or seeking, starts with a clean frame. The gallery
leaves progressive accumulation and trails off. Single captures remain
independent. For a sequence that matches playback pass
`{continuous: true}` on each call to `window.gallery.render` in time order.
For a clean comparison, use the same start time and frame interval.
Ink, Watercolour, Chalk, Moonlight and Pointillist have
adjustments for dense paint. Ink keeps the original light and dark values
in the same order. Mosaic snaps to a grid, which can hide small movements.
Use Dots to inspect continuous particle travel.

Open **Layers** and use Solo to inspect a single group. The checkboxes
let you combine groups. Show all restores the painting at the current
instant. Each mark, including the broad underpaint, belongs to one group.
The cloud switch also controls visibility of the prairie cloud layer.

These groups describe the paint on the visible surfaces of the photo.
They use color and position to estimate boundaries. For example, Trees
in Along the Merced selects green canopy, and Reflections selects the
broken highlights above the river pigment. Some dark leaf shadows fall
in Branches in October Light. Only the prairie rebuilds the sky under
the moving cloud bank. Expect gaps when hiding other groups. The
experiment has a fixed camera and no editable Studio planes.

For captures, pass the [layer names](photo-list.js) in `hidden`. For
example, to see falling water with spray and no surrounding rock or pool,
open `Photos.html?capture`, await `window.ready` and run
`await window.gallery.render('Green', 4, 'Filament', {hidden: ['rocks', 'foliage', 'outflow']})`.

| Input | Source | Crop before resizing to 960 × 720 |
|---|---|---|
| `Maple.jpg` | [October Light](https://commons.wikimedia.org/wiki/File:Red_maple_tree_in_autumn_fall.jpg) · C. E. Price · public domain | Full frame |
| `Green.jpg` | [Bridal Veil](https://commons.wikimedia.org/wiki/File:Green_cascade_in_Bridal_Veil_Falls_%28Unsplash%29.jpg) · Tim Mossholder · CC0 | 4016 × 3012 at (0, 3004) |
| `Merced.jpg` | [Along the Merced](https://commons.wikimedia.org/wiki/File:El_capitan_and_merced_river_in_Yosemite_park.jpg) · Jon Sullivan · public domain | Full frame |
| `Prairie.jpg` | [Before the Rain](https://commons.wikimedia.org/wiki/File:June_2006_rain_on_the_prairie_%280577e1ea-8448-4378-af63-74b6f60edeb3%29.jpg) · National Park Service · US public domain | 2880 × 2160 at (4470, 0) |

Unzip the source crops into `photo-art` and run from the repository root.

```sh
node libs/particle-shapes/examples/living-painting/filament-gallery/build.mjs photo-art Photos.html --photos
node --test libs/particle-shapes/test/living-photos.test.mjs
```

## Rebuild

Unpack the gallery inputs. From the repository root, with the workspace
dependencies installed, run the following with the unpacked directory as
the first argument after the script name.

```sh
art="/absolute/path/to/filament-art"
node libs/particle-shapes/examples/living-painting/filament-gallery/build.mjs "$art" "$art/Gallery.html" "$art/thumbs"
node --test libs/particle-shapes/test/living-filament*.test.mjs
```

The art directory contains seven reference JPEGs, five transparent or
opaque PNG planes in `Bend/peeled`, and the original Finding Light paint
tables in `layers`. The build parses the tables as data. The optional
`thumbs` directory contains previews rendered with the particle painter.
All required resources are embedded in the resulting HTML.

For deterministic frames, open `Gallery.html?capture`, await `window.ready`,
then await `window.gallery.render('Glass', 3, 'Filament', { hold: 2, vibration: 1 })`.
This returns a JPEG data URL. The paint clock is at three seconds and the
wave is held at two seconds. Omit `hold` to run them together.
