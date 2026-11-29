//! THE JOURNEY between two scenes, in Rust: a line-for-line port of `journey` at the top of
//! playground/demos/particle-game/game.js, for every particle at once. A throwaway experiment, to set beside the JavaScript.
//!
//! What the page puts in, for each particle:
//!   INP (8 numbers)   where it is (x, y); the way it was going (hx, hy); its speed; its place (tx, ty); which line, by chance
//!   TIME (2 numbers)  the seconds it has; the seconds it waits before it sets out
//! What comes out:
//!   OUT (3 numbers)   where it is now (x, y), and how much of it is seen
//! `routes` is run once, at a change of scene. `step` is run for every picture.
#![allow(static_mut_refs)]

const BRISK: f64 = 0.03;
const ASIDE: f64 = 0.4;
const ROOM: usize = 16;

static mut INP: Vec<f32> = Vec::new();
static mut TIME: Vec<f32> = Vec::new();
static mut R: Vec<f32> = Vec::new();
static mut OUT: Vec<f32> = Vec::new();

#[no_mangle]
pub unsafe extern "C" fn setup(n: usize) {
    INP = vec![0.0; n * 8];
    TIME = vec![0.0; n * 2];
    R = vec![0.0; n * ROOM];
    OUT = vec![0.0; n * 3];
}
#[no_mangle]
pub unsafe extern "C" fn inp() -> *mut f32 { INP.as_mut_ptr() }
#[no_mangle]
pub unsafe extern "C" fn time() -> *mut f32 { TIME.as_mut_ptr() }
#[no_mangle]
pub unsafe extern "C" fn out() -> *mut f32 { OUT.as_mut_ptr() }

/// The wind's lines: long lines across the canvas, leaning and wandering (winds.js, `{ lean, wave }`).
struct Wind { c: f64, s: f64, apart: f64, wave: f64 }
impl Wind {
    #[inline]
    fn across(&self, x: f64, y: f64) -> f64 { -x * self.s + y * self.c }
    #[inline]
    fn onto(&self, k: f64, x: f64, y: f64) -> (f64, f64) {
        let along = x * self.c + y * self.s;
        let over = k * self.apart + self.wave * (1.7 * along + 2.1 * k).sin() + self.wave * 0.45 * (4.1 * along + k).sin();
        (along * self.c - over * self.s, along * self.s + over * self.c)
    }
}

/// journey.route, for one particle: the whole route as 16 numbers. It gives back the seconds the journey will take.
#[inline]
fn route(r: &mut [f32], x: f64, y: f64, hx: f64, hy: f64, speed: f64, tx: f64, ty: f64, its: f64, wind: &Wind, hold: f64, draw: f64, mut takes: f64) -> f64 {
    let step = ((tx - x).hypot(ty - y) / 7.0).max(0.005);
    let k = (wind.across((x + tx) / 2.0, (y + ty) / 2.0) / wind.apart + draw + 0.5).floor();
    r[0] = x as f32; r[1] = y as f32; r[2] = 0.0;
    for n in 0..4 {
        let f = (n as f64 + 2.0) / 7.0;
        let (sx, sy) = (x + (tx - x) * f, y + (ty - y) * f);
        let pull = hold * if n == 0 || n == 3 { 0.6 } else { 1.0 };
        let on = wind.onto(k, sx, sy);
        let (mut ax, mut ay) = ((on.0 - sx) * pull, (on.1 - sy) * pull);
        let (aside, most) = (ax.hypot(ay), step * 7.0 * ASIDE);
        if aside > most { ax *= most / aside; ay *= most / aside; }
        r[3 + n * 2] = (sx + ax) as f32; r[4 + n * 2] = (sy + ay) as f32;
    }
    let was = hx.hypot(hy);
    let mut m0 = 1.0;
    if was > BRISK {
        let (ux, uy) = (hx / was, hy / was);
        let end = (tx - x) * ux + (ty - y) * uy;
        if end > step {
            let mut last = step;
            for n in 0..4 {
                let o = 3 + n * 2;
                let on = (r[o] as f64 - x) * ux + (r[o + 1] as f64 - y) * uy;
                let want = end.min(last + (end - step) * 0.12).max(end.min(on));
                r[o] = (r[o] as f64 + (want - on) * ux) as f32; r[o + 1] = (r[o + 1] as f64 + (want - on) * uy) as f32;
                last = want;
            }
        }
        r[11] = (ux * step) as f32; r[12] = (uy * step) as f32;
        m0 = speed * takes / (7.0 * step);
        if m0 > 2.0 { takes = (takes * (2.0 / m0)) as f32 as f64; m0 = 2.0; }
    } else { r[11] = 0.0; r[12] = 0.0; }
    let arrives = its > BRISK * 0.3;
    r[13] = m0 as f32;
    r[14] = if arrives { (its * takes / (7.0 * step)).min(2.0) as f32 } else { 1.0 };
    r[15] = if arrives { step as f32 } else { 0.0 };
    takes
}

/// One of a route's ten points, along one axis (a: 0 for x, 1 for y).
#[inline]
fn point(r: &[f32], a: usize, n: usize, end: f64) -> f64 {
    if n <= 2 { r[a] as f64 + (n as f64 - 1.0) * r[a + 11] as f64 } else if n >= 7 { end } else { r[a + 3 + (n - 3) * 2] as f64 }
}

/// ONCE, at a change of scene: every particle's route.
#[no_mangle]
pub unsafe extern "C" fn routes(apart: f64, hold: f64, lean: f64, wave: f64) {
    let turn = lean * std::f64::consts::PI / 180.0;
    let wind = Wind { c: turn.cos(), s: turn.sin(), apart, wave };
    for ((i, t), r) in INP.chunks_exact(8).zip(TIME.chunks_exact_mut(2)).zip(R.chunks_exact_mut(ROOM)) {
        t[0] = route(r, i[0] as f64, i[1] as f64, i[2] as f64, i[3] as f64, i[4] as f64, i[5] as f64, i[6] as f64, 0.0, &wind, hold, i[7] as f64, t[0] as f64) as f32;
    }
}

/// FOR EVERY PICTURE: where each particle is, "now" seconds after the change, and how much of it is seen.
/// (journey.along, journey.at and journey.seen; its place stands still here, so the end of the route is simply its place.)
#[no_mangle]
pub unsafe extern "C" fn step(now: f64, fade: f64) {
    for (((i, t), r), o) in INP.chunks_exact(8).zip(TIME.chunks_exact(2)).zip(R.chunks_exact(ROOM)).zip(OUT.chunks_exact_mut(3)) {
        let u = ((now - t[1] as f64) / t[0] as f64).clamp(0.0, 1.0);
        let (u2, m0, m1) = (u * u, r[13] as f64, r[14] as f64);
        let u3 = u2 * u;
        let e = ((u3 - 2.0 * u2 + u) * m0 + 3.0 * u2 - 2.0 * u3 + (u3 - u2) * m1).clamp(0.0, 1.0);
        let s = (e * 7.0).min(6.9999);
        let n = s.floor();
        let (tt, n) = (s - n, n as usize);
        let (t2, t3) = (tt * tt, tt * tt * tt);
        let (b0, b1, b2, b3) = ((1.0 - 3.0 * tt + 3.0 * t2 - t3) / 6.0, (4.0 - 6.0 * t2 + 3.0 * t3) / 6.0, (1.0 + 3.0 * tt + 3.0 * t2 - 3.0 * t3) / 6.0, t3 / 6.0);
        let (tx, ty) = (i[5] as f64, i[6] as f64);
        o[0] = (b0 * point(r, 0, n, tx) + b1 * point(r, 0, n + 1, tx) + b2 * point(r, 0, n + 2, tx) + b3 * point(r, 0, n + 3, tx)) as f32;
        o[1] = (b0 * point(r, 1, n, ty) + b1 * point(r, 1, n + 1, ty) + b2 * point(r, 1, n + 2, ty) + b3 * point(r, 1, n + 3, ty)) as f32;
        let (a, b) = ((e / 0.3).min(1.0), ((1.0 - e) / 0.3).min(1.0));
        o[2] = (1.0 - fade * (a * a * (3.0 - 2.0 * a)) * (b * b * (3.0 - 2.0 * b))) as f32;
    }
}
