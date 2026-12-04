// Currents (Tame Impala) on a Metal canvas. The drawing is Dotwork's currents-wgsl module as naga
// compiled it to Metal, in the look's own spice spices/metal/currents.metal (see the note at its top).
// This file only fills that code's FrameUniforms and Params from LayerThing's LTFrame and LTDials, the
// way Dotwork's wgsl-engine and this look's web output (outputs/web/main.js) fill them, then calls the
// generated shade().
//
// - Every Params field is the dial of the same id; naga's hot1_/hot2_/hot3_ are hot1/hot2/hot3. Numbers
//   come from .x; colours are RGBA in 0-1 sRGB, as the web output packs them; the seed is LTDials's four
//   FNV-1a floats, the same four the web output gets from the rng spice. Padding stays 0.
// - ambient_secs is LTFrame.time: the output is continuous, so the clock runs every display frame and
//   the water drifts on its own. cue_secs is LTFrame.seconds. backing_scale, mm_per_px,
//   transition_secs and calm hold the web output's constants (1, 0.25, 0, 0).
// - The hidden `stir` dial is moved by the look's states (Stir / Calm on tap), as on the web.
// - The board's uv is 0,0 at the top left, the same as the generated vertex stage gave shade().

fragment float4 look_main(LTVertexOut in [[stage_in]],
                          constant LTFrame& frame [[buffer(0)]],
                          constant LTDials& d [[buffer(1)]])
{
    FrameUniforms fu = {};
    fu.resolution = frame.size;
    fu.backing_scale = 1.0;
    fu.mm_per_px = 0.25;
    fu.ambient_secs = frame.time;
    fu.cue_secs = frame.seconds;
    fu.transition_secs = 0.0;
    fu.calm = 0.0;

    Params p = {};
    p.tilt = d.tilt.x;
    p.fov = d.fov.x;
    p.flow = d.flow.x;
    p.lines = d.lines.x;
    p.duty = d.duty.x;
    p.wake = d.wake.x;
    p.swirl = d.swirl.x;
    p.fold = d.fold.x;
    p.islands = d.islands.x;
    p.reach = d.reach.x;
    p.bend = d.bend.x;
    p.speed = d.speed.x;
    p.seed = d.seed;
    p.ballX = d.ballX.x;
    p.ballY = d.ballY.x;
    p.ballSize = d.ballSize.x;
    p.pool = d.pool.x;
    p.chrome = d.chrome;
    p.stream = d.stream.x;
    p.hot1_ = d.hot1;
    p.hot2_ = d.hot2;
    p.hot3_ = d.hot3;
    p.ink = d.ink;
    p.deep = d.deep;
    p.far = d.far;
    p.gap = d.gap;
    p.relief = d.relief.x;
    p.gloss = d.gloss.x;
    p.grain = d.grain.x;
    p.dusk = d.dusk.x;
    p.stir = d.stir.x;

    return shade(in.uv, fu, p);
}
