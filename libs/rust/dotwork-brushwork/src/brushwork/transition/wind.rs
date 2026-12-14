//! The six historic fluid winds of `particle-shapes` `change.js` (`apartWays`), for changing paint.
//!
//! The web bakes each leaving / arriving dot's way once at the tap by advecting it through a 2D
//! fluid field (drag toward a wind that is curl noise, travelling vortices, a gust wake or flocking
//! currents) and plays the baked way back. Here the same advection runs once per `(mode, seed)`
//! from every node of a small fixed grid over the scene, for both directions of travel, and is
//! stored as a short sampled path per node. A dot then reads its way by bilinear interpolation
//! between the four nodes around it and Catmull-Rom interpolation along the path: no trig and no
//! allocation per dot, smooth in space (neighbours move as one cluster, never split by a hard
//! flock or region edge) and smooth in time, so any progress can be seeked or replayed.
//!
//! Units: the web page is `2.4` wide and a 4:3 scene `4/3`, so the web's numbers act on scene
//! positions times [`PAGE`] and their ways come back divided by it.

use std::f32::consts::{PI, TAU};
use std::fmt;

use super::{hash, unit, TransitionMode, TransitionSettings};

/// Web page units per scene unit.
const PAGE: f32 = 1.8;
/// The web `PAGE.wide`.
const PAGE_WIDE: f32 = 2.4;
// The web `APART` defaults: travel (share of page width), curl, gust (peel coherence), stagger.
const TRAVEL: f32 = 0.48;
const CURL: f32 = 0.45;
const GUST: f32 = 0.45;
const STAGGER: f32 = 0.22;
/// Share of the turn's arc that leaving paint has to finish its way in (web `leaveWin`).
const LEAVE: f32 = 1.0 - STAGGER * 0.55;
/// Share of the turn's arc that arriving paint has to finish its way in: the same generous window
/// as leaving paint, so newcomers set out while the old paint is still on its way.
const ARRIVE: f32 = LEAVE;
// A dot's ink fades over its own flight (unsmoothed local progress), so it is gone while still
// moving and never parks visibly at either end of its way.
const INK_FROM: f32 = 0.08;
const INK_TO: f32 = 0.94;

// The grid: NX x NY nodes, CELL scene units apart, centred on the scene (beyond it, a dot takes
// the nearest edge's way). Each node keeps SEGMENTS + 1 samples plus one ghost at each end.
const NX: usize = 24;
const NY: usize = 18;
const CELL: f32 = 0.08;
const X0: f32 = -0.5 * CELL * (NX - 1) as f32;
const Y0: f32 = -0.5 * CELL * (NY - 1) as f32;
const NODES: usize = NX * NY;
const SEGMENTS: usize = 12;
const SUBSTEPS: usize = 4;
const SAMPLES: usize = SEGMENTS + 3;

// Per-dot chance salts (web `APART_CHANCE`).
const ALONG: u32 = 79;
const FAR: u32 = 83;
const TAKES: u32 = 89;

/// The baked ways of one fluid wind. Allocated once (with its engine); baking and reading never
/// allocate.
#[derive(Clone)]
pub struct WindField {
    baked: Option<(TransitionMode, u32)>,
    /// `[side][node][sample]` scene-unit displacement from the node; side 0 leaves (`s > 0`),
    /// side 1 arrives (`s < 0`, the way traced back from where the dot lands).
    paths: Box<[[f32; 2]]>,
    /// The eddies' stream function at each node (web `psiAt`), which paces the peel.
    psi: Box<[f32]>,
}

impl fmt::Debug for WindField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WindField").field("baked", &self.baked).finish_non_exhaustive()
    }
}

impl Default for WindField {
    fn default() -> Self {
        Self::new()
    }
}

impl WindField {
    /// An unbaked field (every offset is zero until [`WindField::bake`]).
    pub fn new() -> Self {
        Self {
            baked: None,
            paths: vec![[0.0; 2]; 2 * NODES * SAMPLES].into_boxed_slice(),
            psi: vec![0.0; NODES].into_boxed_slice(),
        }
    }

    /// A field baked for `tr`.
    pub fn for_settings(tr: &TransitionSettings) -> Self {
        let mut field = Self::new();
        field.bake(tr);
        field
    }

    /// Advects every grid node for `tr`'s mode and seed. Does nothing for a mode that is not a
    /// fluid wind, or when those are already baked (strength and fade do not need a bake).
    pub fn bake(&mut self, tr: &TransitionSettings) {
        if !tr.mode.is_field() || self.baked == Some((tr.mode, tr.seed)) {
            return;
        }
        let air = Air::new(tr.mode, tr.seed);
        let still = tr.mode == TransitionMode::Still;
        // `still` is slower and more viscous; every dot's own reach is applied when it is read.
        let dist = TRAVEL * PAGE_WIDE * if still { 0.62 } else { 1.0 };
        let drag = if still { 3.2 } else { 5.4 };
        let steps = SEGMENTS * SUBSTEPS;
        let dt = 1.0 / steps as f32;
        let pull = 1.0 - (-drag * dt).exp();
        for node in 0..NODES {
            let x0 = (X0 + (node % NX) as f32 * CELL) * PAGE;
            let y0 = (Y0 + (node / NX) as f32 * CELL) * PAGE;
            let psi = air.psi(x0, y0);
            self.psi[node] = psi;
            let dir = heading(y0);
            let flock = flock_of(psi, y0);
            for (side, sign) in [(0usize, 1.0_f32), (1, -1.0)] {
                let base = (side * NODES + node) * SAMPLES;
                let path = &mut self.paths[base..base + SAMPLES];
                let (mut px, mut py) = (x0, y0);
                let (mut vx, mut vy) = (dir[0] * dist * 0.42, dir[1] * dist * 0.42);
                path[1] = [0.0, 0.0];
                for step in 1..=steps {
                    // The field's own clock runs forward through the turn: a leaving way is
                    // read at `+t`, an arriving way (traced back from its landing) at `-t`.
                    let clock = sign * step as f32 * dt;
                    let [wx, wy] = air.wind(px, py, clock, dir, flock);
                    let wm = wx.hypot(wy);
                    let wm = if wm > 0.0 { wm } else { 1.0 };
                    vx += (wx / wm * dist - vx) * pull;
                    vy += (wy / wm * dist - vy) * pull;
                    px += sign * vx * dt;
                    py += sign * vy * dt;
                    if step % SUBSTEPS == 0 {
                        path[1 + step / SUBSTEPS] = [(px - x0) / PAGE, (py - y0) / PAGE];
                    }
                }
                // Ghost samples so the spline keeps its pace through both ends.
                let (a, b) = (path[1], path[2]);
                path[0] = [2.0 * a[0] - b[0], 2.0 * a[1] - b[1]];
                let (a, b) = (path[SAMPLES - 2], path[SAMPLES - 3]);
                path[SAMPLES - 1] = [2.0 * a[0] - b[0], 2.0 * a[1] - b[1]];
            }
        }
        self.baked = Some((tr.mode, tr.seed));
    }

    /// The scene-unit offset of a changing dot at scene position `(x, y)`, at `local` in its own
    /// painting, with signed travel `s` (`-1..=1`) and per-dot `bits`
    /// ([`TransitionSettings::dot_bits`]). Exactly zero at `s == 0`, at zero strength, and when
    /// the field is not baked for `tr`; every dot has finished its way well before `|s| == 1`.
    #[inline]
    pub fn offset(&self, tr: &TransitionSettings, x: f32, y: f32, local: [f32; 2], s: f32, bits: u32) -> [f32; 2] {
        self.sample(tr, x, y, local, s, bits).0
    }

    /// Whether this field drives `tr`'s changing paint (baked for it, at non-zero strength). When
    /// it does, each dot's ink comes from [`WindField::sample`] instead of a global crossfade.
    #[inline]
    pub fn drives(&self, tr: &TransitionSettings) -> bool {
        tr.strength > 0.0 && self.baked == Some((tr.mode, tr.seed))
    }

    /// [`WindField::offset`] together with the dot's remaining ink (`0..=1`, `tr.dim` included),
    /// both from one peel and one interpolation. Ink is full before the dot sets out (`s == 0`
    /// included) and zero once its way is done, fading with its own flight progress; an arriving
    /// dot runs the same way backward, so it is nowhere until it sets out and full once landed.
    /// Ink is `1` when the field does not drive `tr` ([`WindField::drives`]).
    #[inline]
    pub fn sample(&self, tr: &TransitionSettings, x: f32, y: f32, local: [f32; 2], s: f32, bits: u32) -> ([f32; 2], f32) {
        let arc = s.abs().min(1.0);
        if arc <= 0.0 || !self.drives(tr) {
            return ([0.0, 0.0], 1.0);
        }
        let fx = ((x - X0) / CELL).clamp(0.0, (NX - 1) as f32);
        let fy = ((y - Y0) / CELL).clamp(0.0, (NY - 1) as f32);
        let ix = (fx as usize).min(NX - 2);
        let iy = (fy as usize).min(NY - 2);
        let (tx, ty) = (fx - ix as f32, fy - iy as f32);
        let n00 = iy * NX + ix;
        let nodes = [n00, n00 + 1, n00 + NX, n00 + NX + 1];
        let near = [(1.0 - tx) * (1.0 - ty), tx * (1.0 - ty), (1.0 - tx) * ty, tx * ty];
        let psi = nodes.iter().zip(near).map(|(&n, w)| self.psi[n] * w).sum::<f32>();

        // The peel (web `placeGroup`): when this dot sets out, from where it sits in its
        // painting along the wind, the eddies' stream there and its own chance. `trade` peels in
        // one gust front sweeping across the whole page.
        let chance = |salt: u32| unit(hash(bits ^ salt.wrapping_mul(0x9E37_79B9)));
        let (along, far, takes) = (chance(ALONG), chance(FAR), chance(TAKES));
        let peel = if tr.mode == TransitionMode::Trade {
            ((x * PAGE + 1.2) / 2.4).clamp(0.0, 1.0) * 0.82 + (0.5 + psi * 1.4) * 0.18
        } else {
            let [hx, hy] = heading(y * PAGE);
            let raw = (0.5 + local[0] * hx + local[1] * hy).clamp(0.0, 1.0);
            raw * 0.42 + (0.5 + psi * 2.2) * 0.58
        };
        let u = (peel * GUST + along * (1.0 - GUST) + (along - 0.5) * 0.16).clamp(0.0, 1.0);
        let leaving = s > 0.0;
        let window = if leaving { LEAVE } else { ARRIVE };
        let takes = (0.44 + 0.18 * takes) * window;
        // Arriving paint first lands where it peels first, so its start (in arc) runs backward.
        let start = if leaving { u } else { 1.0 - u } * (window - takes);
        let p = ((arc - start) / takes).clamp(0.0, 1.0);
        let q = smooth(p);
        let ink = (1.0 - smoothstep(INK_FROM, INK_TO, p)) * tr.dim(p);
        if q <= 0.0 {
            return ([0.0, 0.0], ink);
        }

        let ft = q * SEGMENTS as f32;
        let k = (ft as usize).min(SEGMENTS - 1);
        let along_path = catmull_rom(ft - k as f32);
        let side = usize::from(!leaving);
        let mut o = [0.0_f32; 2];
        for (&n, w) in nodes.iter().zip(near) {
            let base = (side * NODES + n) * SAMPLES + k;
            for (j, p) in self.paths[base..base + 4].iter().enumerate() {
                let w = w * along_path[j];
                o[0] += w * p[0];
                o[1] += w * p[1];
            }
        }
        // Each dot's own reach (web `scale`), times the strength knob.
        let reach = tr.strength * (0.65 + 0.72 * far);
        ([o[0] * reach, o[1] * reach], ink)
    }
}

/// The wind's downstream heading at web height `y` (web `placeGroup`'s default heading: right,
/// lifting a little in the upper half), eased across the middle instead of switching.
#[inline]
fn heading(y: f32) -> [f32; 2] {
    let uy = -0.35 + 0.4 * smoothstep(-0.15, 0.15, y);
    let inv = 1.0 / (1.0 + uy * uy).sqrt();
    [inv, uy * inv]
}

/// Which of the eight `gather` flocks a way follows (web `flockId`) and how much of the next one,
/// so a dot near a flock's edge rides between the two instead of jumping.
fn flock_of(psi: f32, y: f32) -> (usize, usize, f32) {
    let f = ((0.5 + psi * 2.5 + y * 0.45).clamp(0.0, 0.99) * 8.0 - 0.5).clamp(0.0, 7.0);
    let i0 = (f as usize).min(6);
    (i0, i0 + 1, smoothstep(0.2, 0.8, f - i0 as f32))
}

#[inline]
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    smooth(((x - e0) / (e1 - e0)).clamp(0.0, 1.0))
}

#[inline]
fn catmull_rom(t: f32) -> [f32; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        0.5 * (-t3 + 2.0 * t2 - t),
        0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
        0.5 * (-3.0 * t3 + 4.0 * t2 + t),
        0.5 * (t3 - t2),
    ]
}

#[derive(Clone, Copy, Default)]
struct Eddy {
    kx: f32,
    ky: f32,
    phase: f32,
    amp: f32,
}

#[derive(Clone, Copy, Default)]
struct Vortex {
    x: f32,
    y: f32,
    r2: f32,
    spin: f32,
}

#[derive(Clone, Copy, Default)]
struct Flock {
    phase: f32,
    freq: f32,
    lane: f32,
}

impl Flock {
    /// The flock's swoop at field clock `t`.
    #[inline]
    fn swoop(&self, t: f32) -> [f32; 2] {
        let ang = (t * self.freq * PI + self.phase).sin() * 1.45;
        [ang.cos() * 0.85, self.lane * 0.55 + ang.sin() * 0.85]
    }
}

/// The seeded air of one mode (web `eddies`, `vortices`, `flocks`), in web page units.
struct Air {
    mode: TransitionMode,
    eddies: [Eddy; 4],
    vortices: [Vortex; 4],
    flocks: [Flock; 8],
}

impl Air {
    fn new(mode: TransitionMode, seed: u32) -> Self {
        let chance = |salt: u32, k: usize| {
            unit(hash(hash(seed ^ salt.wrapping_mul(0x27D4_EB2F)) ^ (k as u32).wrapping_mul(0x1656_67B1)))
        };
        let still = mode == TransitionMode::Still;
        let mut eddies = [Eddy::default(); 4];
        for (m, e) in eddies.iter_mut().enumerate() {
            let ang = PI * (m as f32 / 4.0 + 0.3 * chance(97, m));
            // `still` stirs with broad, slow eddies; the others with several octaves.
            let scale = match (still, m) {
                (true, 0 | 1) => 0.85,
                (true, _) => 0.46,
                (false, 0 | 1) => 0.54,
                (false, 2) => 0.28,
                (false, _) => 0.16,
            };
            let freq = TAU / (scale * PAGE_WIDE);
            let amp = match m {
                0 | 1 => 0.65,
                2 => 0.35,
                _ => 0.18,
            } / freq;
            *e = Eddy { kx: ang.cos() * freq, ky: ang.sin() * freq, phase: TAU * chance(103, m), amp };
        }
        let mut vortices = [Vortex::default(); 4];
        for (k, v) in vortices.iter_mut().enumerate() {
            let odd = k % 2 == 1;
            let r = 0.34 + 0.22 * chance(113, k);
            *v = Vortex {
                x: -0.95 + k as f32 * 0.65 + (chance(107, k) - 0.5) * 0.3,
                y: -0.45 + if odd { 0.6 } else { 0.12 } + (chance(109, k) - 0.5) * 0.25,
                r2: r * r,
                spin: if odd { 1.0 } else { -1.0 } * (1.15 + 0.5 * chance(127, k)),
            };
        }
        let mut flocks = [Flock::default(); 8];
        for (k, f) in flocks.iter_mut().enumerate() {
            *f = Flock {
                phase: TAU * chance(131, k),
                freq: 1.5 + 1.2 * chance(137, k),
                lane: (k as f32 / 7.0 - 0.5) * 1.4,
            };
        }
        Self { mode, eddies, vortices, flocks }
    }

    /// The eddies' stream function at rest (web `psiAt`).
    fn psi(&self, x: f32, y: f32) -> f32 {
        self.eddies.iter().map(|e| (e.kx * x + e.ky * y + e.phase).sin() * e.amp).sum()
    }

    /// The eddies' divergence-free flow at field clock `t` (web `curlAt`): the curl of `psi`
    /// drifting in phase.
    #[inline]
    fn curl(&self, x: f32, y: f32, t: f32) -> [f32; 2] {
        let mut v = [0.0_f32; 2];
        for e in &self.eddies {
            let c = (e.kx * x + e.ky * y + e.phase + t * 0.65).cos() * e.amp;
            v[0] += c * e.ky;
            v[1] -= c * e.kx;
        }
        v
    }

    /// Four travelling Lamb-Oseen whirlpools, each fading beyond a few core radii (web
    /// `vortexAt`); they drift downstream as the field clock runs.
    #[inline]
    fn swirl(&self, x: f32, y: f32, t: f32) -> [f32; 2] {
        let mut v = [0.0_f32; 2];
        for w in &self.vortices {
            let dx = x - (w.x + t * 0.18);
            let dy = y - w.y;
            let r2 = dx * dx + dy * dy + 1e-4;
            let r = r2.sqrt();
            let core = w.spin * (1.0 - (-r2 / w.r2).exp()) / r.max(0.12);
            let tang = core * (-r2 / (w.r2 * 4.0)).exp();
            v[0] += -dy / r * tang;
            v[1] += dx / r * tang;
        }
        v
    }

    /// The wind a body of paint is pulled toward (web `advect`, body branch) at `(x, y)` and field
    /// clock `t`, for a way heading `dir` and riding `flock`.
    #[inline]
    fn wind(&self, x: f32, y: f32, t: f32, dir: [f32; 2], flock: (usize, usize, f32)) -> [f32; 2] {
        let [cx, cy] = self.curl(x, y, t);
        let [dx, dy] = dir;
        match self.mode {
            TransitionMode::Trade => {
                // A gust front's Kelvin-Helmholtz wake rolling along the stream.
                let wake = (x * 5.2 + t * 6.5).sin() * 0.85;
                [dx * 0.95 + cx * CURL * 1.15, dy * 0.3 + (wake + cy * 1.45) * CURL]
            }
            TransitionMode::Vortices => {
                let [vx, vy] = self.swirl(x, y, t);
                [dx * 0.42 + (vx * 1.75 + cx * 0.7) * CURL, dy * 0.3 + (vy * 1.75 + cy * 0.7) * CURL]
            }
            TransitionMode::Tide => {
                // Buoyant mist lifts fast in the upper air and slowly below (eased, not a step).
                let lift = -0.82 + 0.42 * smoothstep(-0.07, 0.17, y);
                [dx * 0.52 + cx * CURL * 1.35, lift + cy * CURL * 1.25]
            }
            TransitionMode::Gather => {
                let (a, b, w) = flock;
                let [ax, ay] = self.flocks[a].swoop(t);
                let [bx, by] = self.flocks[b].swoop(t);
                let (fx, fy) = (ax + (bx - ax) * w, ay + (by - ay) * w);
                [dx * 0.55 + fx + cx * CURL * 1.1, dy * 0.25 + fy + cy * CURL * 1.1]
            }
            _ => {
                let gain = if self.mode == TransitionMode::Still { 1.8 } else { 2.35 };
                [dx * 0.5 + cx * CURL * gain, dy * 0.32 + cy * CURL * gain]
            }
        }
    }
}
