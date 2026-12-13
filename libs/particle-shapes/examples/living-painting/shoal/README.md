# Shoal

Study one breaking wave with a fixed camera. The original Breakers illustration is absent from this study. The existing Brushwork stroke painter receives particle trajectories.

## Reproduce the study

Run from this directory after installing the workspace dependencies. Use a C++17 compiler, Node and the workspace copy of esbuild. Keep the generated movies, recordings and standalone pages outside the repository.

```sh
out="$(mktemp -d)"
clang++ -std=c++17 -O3 -ffp-contract=off flume.cpp -o "$out/flume"
env HEIGHT=2.8 SPEED=0.76 RAMP=2.4 SHELF=1 STEEP=1.23 SHEAR=3.75 BACK=.45 TROUGH=.55 LIFT=1.1 JETWIDTH=2 OFFSET=6.8 LEVEL=.55 FORE=1.6 JETDEPTH=1.4 SECONDS=2.6 DX=.09 FPS=40 "$out/flume" "$out/break.bin"
node build.mjs "$out/break.bin" "$out/Shoal.html" '{"cx":15.3,"cy":0.9,"width":12.7,"start":0.27,"end":1.875,"rate":0.25}'
node build.mjs "$out/break.bin" "$out/Shore.html" '{"angle":0.64,"elevation":0.16,"peel":-0.016,"cx":15.8,"cy":1.25,"width":11.75,"start":0.34,"end":1.94,"rate":0.25,"model":"coast"}'
echo "$out"
```

Open either HTML file in a WebGL2 browser. B toggles dots, Space pauses, the arrow keys step one recorded frame and R restarts. The selected interval replays at quarter speed by default. The end cuts directly to the beginning. Switch to 1× for the simulated timing. Brushwork paints the marks locally as the recording plays.

## What to look for

1. In Shoal, press B. Follow the leading edge over the slower water below it. An empty space opens under the lip before the front strikes the surface. Each visible water dot belongs to a persistent particle. Step backward with the arrow keys to locate the impact.
2. Toggle B again. The same trajectories supply the painted water. Local depth, speed and aeration affect color and stroke shape. The sky and seabed have their own decorative dabs.
3. In Shore, compare the near and far ends of the crest. Surface dabs come from slices of the same two-dimensional recording at different times. Height variation, small ripples, foam color, lighting and extra spray are artistic choices. Neighboring slices do not exchange forces.

## Scope

The offline FLIP/PIC experiment places a steep swell and a faster surface current over a sloping bottom. Gravity and pressure on a staggered grid change particle velocities. The simulation then advances positions and limits crowding. The example retains 25,574 particles, with 105 samples at 40 Hz. The web pages embed those samples and interpolate between them. Changing a physical parameter requires regenerating the recording.

This is a short single-break experiment with an imposed initial velocity profile, a speed cap and solid end walls. There is no air solver. The enclosed cavity remains too coherent, foam can form repeating bands, and the later wall rebound is outside the study interval. A long beach run-up and backwash need a longer domain or open boundary. The experiment lives outside the Studio and Metal playback paths.
