# The Bend

An 18-second test of a painted sailboat passing behind cattails. The same five
layers feed a Dotwork project and an experimental WebGL2 particle painting.
They have different motion capabilities.

## Replay the painting

Start at the repository root with the matching example files and workspace
dependencies installed. Set `art` to the absolute path of the unpacked art
directory. Keep the source edits separate from `peeled/`.

```sh
art="/absolute/path/to/The-Bend"
(
  cd libs/rust &&
  RUSTC_WRAPPER='' cargo run -p dotwork-server --example replay_brushwork -- "$art" "$art/peeled"
)
node libs/particle-shapes/examples/living-painting/bend/build.mjs "$art" "$art/The-Bend.html"
node --test libs/particle-shapes/test/living-{bend,filament}.test.mjs
```

The replay uses the saved sketch, generated illustration, directed scene plan
and five image edits. The edits are named `sky_base_0.png`, `clouds_1.png`,
`far_2.png`, `near_3.png` and `foreground_4.png`. The replay checks the
`Doodle.png` input and `Hero.png` references, supplies the saved responses
to the server's Brushwork engine and runs the Rust peel and export. A missing
edit or fallback fails the replay. This tests reconstruction without another
generation request. It cannot measure how often a fresh model call succeeds.

The editable `The-Bend.dotproj` in the output has five Backplates, parallax,
cloud drift and foreground sway. The viewer samples the exported layer PNGs
and hands the resulting particles to the existing stroke painter. The HTML
includes all required images and scripts. It opens offline in a WebGL2 browser.
The boat course, water boundary, cottage and reed guides are authored for
this composition on a 960 × 720 page. The native project does not include
those custom behaviors or the Filament look.

## Inspect the result

1. Open Sketch and Illustration to compare the horizon, boat and river bend.
2. Open Layers and move Spread to separate the planes. Click Boat to reveal
   the water behind it. Shift-click a layer to isolate it. Repeat to show all.
3. In Brushwork, scrub past the reeds. Compare Dots and Oil at the same time.
   The boat and its reflection share a switch. Wind drives cloud parcels and
   rooted stems. Depth changes relative travel between planes.
4. Choose Filament. Halfway through playback press Hold scene. The clock
   still drives each strand. Set Vibration to zero for a still comparison.
   Press Hold scene again to return to the current time. Reset all restores
   the controls. The URL query `?look=Filament` opens this look directly.

## How the paint moves

The entity supplies a three-point path and stable key. Filament uses seven
samples of a curve through those points. At fraction `s` along the curve
the transverse displacement is

```text
A [0.8 sin(πs) cos(ωt + φ) + 0.2 sin(2πs) cos(2ωt + ψ)]
```

Both ends stay attached. The key controls phase, frequency and a variation
in amplitude. The fundamental runs at 0.20–0.48 Hz. At default strength,
the amplitude is at most 9% of the stroke length and at most 1.55 painting
pixels. Zero-length marks remain dots. This is a stylized standing wave
on each animated path. See [the design notes](../../../../../docs/brushwork-motion-and-paint.md#what-can-move-inside-a-mark)
for the physical analogy and its limits.

For repeatable captures, open the HTML with `?capture`, await `window.ready`,
then call `window.bend.render(8, 'Filament', { hold: 8, vibration: 1 })`.
The first argument is playback time in seconds. The optional hold time
selects the underlying pose independently.
