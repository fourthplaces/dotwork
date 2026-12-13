//! Optional live scene-transition preview knobs for changing paint.
//!
//! Only paint that changes between scenes (a hold that leaves, arrives, or swaps to another
//! painting) is moved; a hold that stays the same painting glides directly as before. `original`
//! is the engine's historic morph dispersion and, at its defaults, leaves every byte unchanged.
//!
//! Every route is a pure function of the dot's continuous position, a stable per-dot hash, the
//! seed and a signed travel `s`: `0` at rest (so both scene endpoints are untouched), rising
//! toward `+1` as outgoing paint leaves downstream and coming from `-1` (upstream) as incoming
//! paint settles. Ideas follow `particle-shapes` `change` (a flowing wave carry), `line` and the
//! river kinds (a coherent stream with soft local eddies); see
//! `docs/brushwork-forces-and-transitions.md`.
//!
//! The six fluid winds of a book's `windMode` (`starry`, `vortices`, `tide`, `trade`, `gather`,
//! `still`) are the web's `apart` advection, baked once per mode and seed into a [`WindField`].

use std::f32::consts::TAU;

mod wind;

pub use wind::WindField;

/// How changing paint travels between scenes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionMode {
    /// The historic seeded wind-stream dispersion (default).
    Original,
    /// One directional stream of smooth, coherent gusts with soft local eddies.
    Wind,
    /// A few seeded vortices whose arms wind tighter near their eyes.
    Swirl,
    /// A downstream route that turns loop-the-loops along the way.
    Loops,
    /// No travel and no extra dimming: a pure crossfade.
    Dissolve,
    /// Fluid wind: a multi-octave curl-noise night breeze.
    Starry,
    /// Fluid wind: travelling Lamb-Oseen whirlpools that wind paint into spirals.
    Vortices,
    /// Fluid wind: buoyant mist lifting fast above, slowly below.
    Tide,
    /// Fluid wind: one gust front sweeping across the page, with a rolling wake.
    Trade,
    /// Fluid wind: coherent flocking ribbons swooping through curl currents.
    Gather,
    /// Fluid wind: a slow, viscous drift on broad eddies.
    Still,
}

impl TransitionMode {
    pub fn parse(mode: &str) -> Option<Self> {
        match mode {
            "original" => Some(Self::Original),
            "wind" => Some(Self::Wind),
            "swirl" => Some(Self::Swirl),
            "loops" => Some(Self::Loops),
            "dissolve" => Some(Self::Dissolve),
            "starry" => Some(Self::Starry),
            "vortices" => Some(Self::Vortices),
            "tide" => Some(Self::Tide),
            "trade" => Some(Self::Trade),
            "gather" => Some(Self::Gather),
            "still" => Some(Self::Still),
            _ => None,
        }
    }

    /// One of the six fluid winds, whose routes are read from a baked [`WindField`].
    #[inline]
    pub fn is_field(self) -> bool {
        matches!(
            self,
            Self::Starry | Self::Vortices | Self::Tide | Self::Trade | Self::Gather | Self::Still
        )
    }
}

/// The live transition settings; [`Default`] reproduces the historic transition exactly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionSettings {
    pub mode: TransitionMode,
    /// Travel scale, `0..=2`.
    pub strength: f32,
    /// Extra in-flight dimming of changing paint, `0..=1`.
    pub fade: f32,
    pub seed: u32,
    // Seed-derived constants, computed once per settings change.
    dir: [f32; 2],
    phase: [f32; 3],
    eye: [f32; 2],
}

impl Default for TransitionSettings {
    fn default() -> Self {
        Self::new(TransitionMode::Original, 1.0, 0.0, 0)
    }
}

impl TransitionSettings {
    /// Clamps `strength` to `0..=2` and `fade` to `0..=1`; non-finite numbers become defaults
    /// (callers that must refuse them use [`TransitionSettings::parse`]).
    pub fn new(mode: TransitionMode, strength: f32, fade: f32, seed: u32) -> Self {
        let strength = if strength.is_finite() { strength.clamp(0.0, 2.0) } else { 1.0 };
        let fade = if fade.is_finite() { fade.clamp(0.0, 1.0) } else { 0.0 };
        let u = |k: u32| unit(hash(seed ^ k.wrapping_mul(0x9E37_79B9)));
        // Downstream is mostly to the right, tilted a little by the seed.
        let tilt = (u(1) - 0.5) * 0.7;
        let dir = [tilt.cos(), tilt.sin()];
        let phase = [u(2) * TAU, u(3) * TAU, u(4) * TAU];
        let eye = [-0.12 + u(5) * 0.24, -0.1 + u(6) * 0.2];
        Self { mode, strength, fade, seed, dir, phase, eye }
    }

    /// The wasm `setTransition` contract: an unknown mode or a non-finite number is refused.
    pub fn parse(mode: &str, strength: f64, fade: f64, seed: u32) -> Option<Self> {
        if !strength.is_finite() || !fade.is_finite() {
            return None;
        }
        let mode = TransitionMode::parse(mode)?;
        // Clamp in f64 so huge finite values never become f32 infinities.
        Some(Self::new(mode, strength.clamp(0.0, 2.0) as f32, fade.clamp(0.0, 1.0) as f32, seed))
    }

    /// Presence multiplier for changing paint at morph arc `arc` (`0..=1`). Dissolve never dims.
    #[inline]
    pub fn dim(&self, arc: f32) -> f32 {
        if self.fade <= 0.0 || self.mode == TransitionMode::Dissolve {
            1.0
        } else {
            1.0 - self.fade * 0.85 * arc.clamp(0.0, 1.0)
        }
    }

    /// A stable `0..1` hash of dot `i` under this seed.
    #[inline]
    pub fn dot_hash(&self, i: usize, seed_byte: u8) -> f32 {
        unit(self.dot_bits(i, seed_byte))
    }

    /// The stable hash bits of dot `i` under this seed (what [`Self::dot_hash`] reads).
    #[inline]
    pub fn dot_bits(&self, i: usize, seed_byte: u8) -> u32 {
        hash(self.seed ^ (i as u32).wrapping_mul(0x85EB_CA6B) ^ (u32::from(seed_byte) << 24))
    }

    /// The scene-unit offset of a changing dot at scene position `(x, y)` with signed travel `s`
    /// (`-1..=1`) and dot hash `h`. Exactly zero when `s == 0`. Independent of the scene clock:
    /// the same geometry, progress and seed always give the same offset, so a replayed turn
    /// replays the same gusts. Not used by `Original`, which keeps its historic path, nor by the
    /// fluid winds ([`TransitionMode::is_field`]), whose routes are read from a [`WindField`].
    #[inline]
    pub fn offset(&self, x: f32, y: f32, s: f32, h: f32) -> [f32; 2] {
        let arc = s.abs().min(1.0);
        if arc <= 0.0 || self.strength <= 0.0 {
            return [0.0, 0.0];
        }
        let sign = s.signum();
        // Soft varied pacing: every dot still starts at 0 and reaches 1 together at the ends.
        let paced = arc.powf(0.7 + h * 0.7);
        let k = self.strength;
        let [dx, dy] = self.dir;
        let (nx, ny) = (-dy, dx);
        let [p0, p1, p2] = self.phase;
        match self.mode {
            TransitionMode::Original
            | TransitionMode::Dissolve
            | TransitionMode::Starry
            | TransitionMode::Vortices
            | TransitionMode::Tide
            | TransitionMode::Trade
            | TransitionMode::Gather
            | TransitionMode::Still => [0.0, 0.0],
            TransitionMode::Wind => {
                // Coherent gusts: a smooth field over position that evolves with the turn's own
                // signed progress `s`, shared by neighbours.
                let along = x * dx + y * dy;
                let across = x * nx + y * ny;
                let gust = 0.5
                    + 0.3 * (across * 5.1 + p0 + s * 1.8).sin()
                    + 0.2 * (along * 3.3 - across * 2.2 + p1 - s * 2.6).sin();
                let travel = sign * k * paced * (0.42 + 0.3 * gust);
                // A flowing wave carry across the stream (`change`'s wave), growing with travel.
                let wave = (along * 7.0 + travel * 9.0 + p2 + s * 3.0).sin() * 0.045 * k * paced;
                // Soft local eddies: the curl of a smooth field, small and position-coherent.
                let e = 0.022 * k * paced;
                let ex = (y * 11.0 + p1 + s * 2.2).sin() * e;
                let ey = (x * 11.0 + p0 - s * 2.0).cos() * e;
                [dx * travel + nx * wave + ex, dy * travel + ny * wave + ey]
            }
            TransitionMode::Swirl => {
                // One seeded eye, smoothly displaced by position (continuous everywhere, so no
                // dot ever jumps to another vortex).
                let cx = self.eye[0] + 0.05 * (y * 2.7 + p1).sin();
                let cy = self.eye[1] + 0.05 * (x * 2.3 + p2).cos();
                let rx = x - cx;
                let ry = y - cy;
                let r = rx.hypot(ry);
                // Differential rotation (inner faster) makes winding arms, not a spinning disc;
                // a smooth angular ripple varies arm tightness around the eye.
                let ripple = 1.0 + 0.25 * (ry.atan2(rx) * 3.0 + p0).sin() * (r * 6.0).min(1.0);
                let turns = sign * k * paced * (2.4 + h * 0.5) * ripple / (0.55 + r * 3.0);
                let (sa, ca) = turns.sin_cos();
                let grow = 1.0 + k * paced * (0.35 + h * 0.25);
                let wx = (rx * ca - ry * sa) * grow;
                let wy = (rx * sa + ry * ca) * grow;
                // Soft local eddies riding the spiral.
                let e = 0.028 * k * paced;
                let ex = (y * 9.0 + p2 + s * 2.4).sin() * e;
                let ey = (x * 9.0 + p1 - s * 2.4).cos() * e;
                let drift = sign * k * paced * 0.18;
                [wx - rx + dx * drift + ex, wy - ry + dy * drift + ey]
            }
            TransitionMode::Loops => {
                // A downstream route with loop-the-loops; phase is coherent along the stream.
                let along = x * dx + y * dy;
                let u = sign * paced;
                let travel = u * k * 0.48;
                let radius = 0.055 * k * (0.75 + h * 0.5);
                let ph = along * 4.0 + p1;
                let phi = ph + u * TAU * 2.0;
                let lx = radius * (phi.sin() - ph.sin());
                let ly = radius * (ph.cos() - phi.cos());
                [dx * (travel + lx) + nx * ly, dy * (travel + lx) + ny * ly]
            }
        }
    }
}

#[inline]
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^ (x >> 16)
}

#[inline]
fn unit(x: u32) -> f32 {
    (x >> 8) as f32 / (1u32 << 24) as f32
}
