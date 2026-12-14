//! Authored per-stroke poses (a painting's optional `strokes`) and their gentle dab drift.
//!
//! A row is `[tailX, tailY, headX, headY, radius, z, r, g, b, visible, key, long, drift]`. Places
//! and `long` are in particle-shapes page units (2.4 wide, 1.8 high, y down, origin at the centre),
//! `radius` is in pixels on a 960 wide page, `z` adds to the hold's depth, `r g b` are 0..255,
//! `visible` is 0..1, `key` seeds the mark's own motion, `long` (when above 0) is its length and
//! `drift` (0..1) weighs its drift: 0 pins the mark, as a thread's core is, and 1 is the whole of it.
//! Places, `radius`, `z` and `long` must be within ±1e9.
//!
//! The drift is `libs/particle-shapes/src/motion/drift.js` as
//! `createDabDrift({ period: 36, seed: 17, gain: 0.8, stableKeys: true })`: a pure function of the
//! mark and the moment, moving both of its ends alike. As in `motion/finish.js` it is taken from the
//! mark as authored, so the length and size controls only change how the mark is shown. Rows are
//! allocated once, at load.

use std::f64::consts::TAU;

use serde_json::Value;

use super::BrushworkEngine;

const FIELDS: usize = 13;
const KEY: usize = 10;
const LONG: usize = 11;
/// Largest magnitude of a spatial number, far past any page and safe from `f32` overflow.
const REACH: f32 = 1e9;
/// Page units across one painting width.
const PAGE_WIDTH: f32 = 2.4;
/// Page units per pixel of a 960 wide page (drift.js `PX`).
const PX: f64 = 0.0025;
/// drift.js `EPS2`: marks shorter than this fade to a round orbit.
const EPS2: f64 = (1.5 * PX) * (1.5 * PX);
const PERIOD: f64 = 36.0;
const GAIN: f64 = 0.8;
/// drift.js `id * 5` for seed 17.
const SALT: u32 = 17 * 5;

/// Live adjustments of every authored stroke.
#[derive(Debug, Clone, Copy)]
pub(super) struct StrokeControls {
    life: f32,
    length: f32,
    size: f32,
}

impl Default for StrokeControls {
    fn default() -> Self {
        Self {
            life: 1.0,
            length: 1.0,
            size: 1.0,
        }
    }
}

impl StrokeControls {
    /// Everything the marks share at `moment`, worked out once per step.
    pub(super) fn at(self, moment: f64) -> StrokeFrame {
        let strength = (0.5 * f64::from(self.life)).min(1.0);
        let seconds = if moment.is_finite() {
            moment.rem_euclid(PERIOD)
        } else {
            0.0
        };
        let cycle = TAU / PERIOD;
        StrokeFrame {
            length: self.length,
            size: self.size,
            amp: (strength / 0.55) * GAIN * PX,
            turns: std::array::from_fn(|k| {
                let (sin, cos) = (k as f64 * cycle * seconds).sin_cos();
                [cos, sin]
            }),
        }
    }
}

/// One moment of the strokes' shared clock and controls.
#[derive(Debug, Clone, Copy)]
pub(super) struct StrokeFrame {
    length: f32,
    size: f32,
    /// Drift amplitude in page units; 0 holds every mark still.
    amp: f64,
    /// `[cos, sin]` of `k` cycles per loop.
    turns: [[f64; 2]; 8],
}

/// What a mark's key settles about its own motion, kept until the key changes.
#[derive(Debug, Clone, Copy)]
struct DriftSeed {
    bits: u32,
    /// Dance cycles per loop (4..=7).
    cycles: usize,
    phase_cos: f32,
    phase_sin: f32,
    hand: f32,
    /// Offset within the shared current.
    offset: f32,
}

/// drift.js `hash(from, salt)`.
fn hash(from: u32, salt: u32) -> f64 {
    let mut h = (from ^ 0x9e37_79b9).wrapping_mul(0x85eb_ca6b)
        ^ salt.wrapping_add(1).wrapping_mul(0xc2b2_ae35);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    f64::from(h ^ (h >> 16)) / 4_294_967_296.0
}

impl DriftSeed {
    /// drift.js `sow`, from the bits of a mark's `f32` key.
    fn sow(bits: u32) -> Self {
        let (sin, cos) = (hash(bits, SALT + 2) * TAU).sin_cos();
        Self {
            bits,
            cycles: 4 + ((hash(bits, SALT + 1) * 4.0) as usize).min(3),
            phase_cos: cos as f32,
            phase_sin: sin as f32,
            hand: if hash(bits, SALT + 3) < 0.5 {
                -1.0
            } else {
                1.0
            },
            offset: ((hash(bits, SALT + 4) - 0.5) * 0.5) as f32,
        }
    }

    /// How far the mark from `tail` to `head` has drifted, in page units.
    fn drift(
        &self,
        frame: &StrokeFrame,
        tail: [f32; 2],
        head: [f32; 2],
        radius: f32,
        long: f32,
    ) -> [f32; 2] {
        let [x0, y0] = tail.map(f64::from);
        let [x2, y2] = head.map(f64::from);
        let (tx, ty) = (x2 - x0, y2 - y0);
        let t2 = tx * tx + ty * ty;
        // drift.js reads a painter's `size` (radius / 1.54) back as a width in pixels.
        let width = f64::from((f64::from(radius) / 1.54) as f32) * 3.08;
        let said = f64::from(long);
        let length = if said > 0.0 { said } else { t2.sqrt() } / PX;

        // Heavy underpaint and long threads stay more rooted.
        let wr = if width > 7.0 {
            (width - 7.0) / 6.0
        } else {
            0.0
        };
        let lr = if length > 40.0 {
            (length - 40.0) / 60.0
        } else {
            0.0
        };
        let amp = frame.amp * (0.5 + 0.5 / (1.0 + wr * wr + lr * lr));

        // The shared current, phased by where the mark is.
        let (cx, cy) = ((x0 + x2) * (0.5 / PX), (y0 + y2) * (0.5 / PX));
        let p1 = 0.0042 * cx + 0.0029 * cy + f64::from(self.offset);
        let p2 = 0.0031 * cy - 0.0055 * cx;
        let (b1, a1) = p1.sin_cos();
        let (b2, a2) = p2.sin_cos();
        let [c2, s2] = frame.turns[2];
        let [c3, s3] = frame.turns[3];
        let mut dx = 0.42 * (c2 * a1 - s2 * b1) + 0.13 * (c3 * a2 + s3 * b2);
        let mut dy = 0.42 * (s2 * a1 + c2 * b1) + 0.13 * (b2 * c3 - a2 * s3);

        // The mark's own ellipse, its long axis along the stroke (doubled angle).
        let [hc, hs] = frame.turns[self.cycles];
        let (pc, ps) = (f64::from(self.phase_cos), f64::from(self.phase_sin));
        let vc = hc * pc - hs * ps;
        let vs = f64::from(self.hand) * (hs * pc + hc * ps);
        let thin = if width <= 2.0 {
            1.0
        } else if width >= 6.0 {
            0.0
        } else {
            (6.0 - width) * 0.25
        };
        let m = 0.29 + 0.01 * thin;
        let q = (0.06 + 0.07 * thin) / (t2 + EPS2);
        let (cc, ss) = (q * (tx * tx - ty * ty), q * 2.0 * tx * ty);
        dx += (m + cc) * vc + ss * vs;
        dy += ss * vc + (m - cc) * vs;

        [(dx * amp) as f32, (dy * amp) as f32]
    }
}

#[derive(Debug, Clone)]
struct Stroke {
    row: [f32; FIELDS],
    seed: DriftSeed,
}

/// One mark at one moment. `head`, `tail` and `drift` are in painting-width units.
#[derive(Debug, Clone, Copy)]
pub(super) struct StrokeMark {
    pub(super) head: [f32; 2],
    /// From the head to the tail.
    pub(super) tail: [f32; 2],
    /// Carries both ends alike.
    pub(super) drift: [f32; 2],
    /// Pixels on a 960 wide page.
    pub(super) radius: f32,
    pub(super) depth: f32,
    pub(super) rgb: [u8; 3],
    pub(super) visible: f32,
}

/// The authored rows of one painting, one per dot.
#[derive(Debug, Clone)]
pub(super) struct AuthoredStrokes {
    id: String,
    strokes: Vec<Stroke>,
}

/// Refuses rows that are not exactly `count` rows of finite numbers, spatial ones within `REACH`.
fn check(id: &str, rows: &[f32], count: usize) -> Result<(), String> {
    if rows.len() != count * FIELDS {
        return Err(format!(
            "Painting `{id}`: `strokes` needs {count} rows of {FIELDS} numbers, got {} numbers.",
            rows.len()
        ));
    }
    let refused = |(at, v): (usize, &f32)| {
        let field = at % FIELDS;
        let spatial = field <= 5 || field == LONG;
        !v.is_finite() || (spatial && v.abs() > REACH)
    };
    match rows.iter().enumerate().position(refused) {
        Some(at) => Err(format!(
            "Painting `{id}`: `strokes[{at}]` is not a finite number in range."
        )),
        None => Ok(()),
    }
}

impl AuthoredStrokes {
    /// Decodes the `strokes` of painting `id`, which has `count` dots.
    pub(super) fn decode(id: &str, raw: &Value, count: usize) -> Result<Self, String> {
        let list = raw
            .as_array()
            .ok_or_else(|| format!("Painting `{id}`: `strokes` must be an array."))?;
        // A non-number reads as NaN, which `check` refuses.
        let rows: Vec<f32> = list
            .iter()
            .map(|v| v.as_f64().map_or(f32::NAN, |v| v as f32))
            .collect();
        check(id, &rows, count)?;
        let strokes = rows
            .chunks_exact(FIELDS)
            .map(|chunk| {
                let mut row = [0.0; FIELDS];
                row.copy_from_slice(chunk);
                Stroke {
                    row,
                    seed: DriftSeed::sow(row[KEY].to_bits()),
                }
            })
            .collect();
        Ok(Self {
            id: id.to_string(),
            strokes,
        })
    }

    /// Decodes pre-parsed `[f32; FIELDS]` rows (e.g. from `.dwpt` v1 binary chunks).
    pub(super) fn from_rows(id: &str, rows: &[[f32; FIELDS]], count: usize) -> Result<Self, String> {
        if rows.len() != count {
            return Err(format!(
                "Painting `{id}`: `strokes` needs {count} rows of {FIELDS} numbers, got {} rows.",
                rows.len()
            ));
        }
        let mut strokes = Vec::with_capacity(count);
        for (row_idx, row) in rows.iter().enumerate() {
            for (field, &v) in row.iter().enumerate() {
                let spatial = field <= 5 || field == LONG;
                if !v.is_finite() || (spatial && v.abs() > REACH) {
                    let at = row_idx * FIELDS + field;
                    return Err(format!(
                        "Painting `{id}`: `strokes[{at}]` is not a finite number in range."
                    ));
                }
            }
            strokes.push(Stroke {
                row: *row,
                seed: DriftSeed::sow(row[KEY].to_bits()),
            });
        }
        Ok(Self {
            id: id.to_string(),
            strokes,
        })
    }

    /// Replaces every row in place, or none when any is refused.
    fn update(&mut self, rows: &[f32]) -> Result<(), String> {
        check(&self.id, rows, self.strokes.len())?;
        for (stroke, row) in self.strokes.iter_mut().zip(rows.chunks_exact(FIELDS)) {
            stroke.row.copy_from_slice(row);
            let bits = stroke.row[KEY].to_bits();
            if stroke.seed.bits != bits {
                stroke.seed = DriftSeed::sow(bits);
            }
        }
        Ok(())
    }

    /// Dot `i` as it is drawn in `frame`.
    pub(super) fn mark(&self, i: usize, frame: &StrokeFrame) -> StrokeMark {
        let stroke = &self.strokes[i];
        let [tail_x, tail_y, head_x, head_y, radius, z, r, g, b, visible, _, long, weight] =
            stroke.row;
        let radius = radius.max(0.0);
        let weight = weight.clamp(0.0, 1.0);
        let drift = if frame.amp > 0.0 && weight > 0.0 {
            let (tail, head) = ([tail_x, tail_y], [head_x, head_y]);
            let whole = stroke.seed.drift(frame, tail, head, radius, long);
            whole.map(|v| v * weight)
        } else {
            [0.0; 2]
        };
        let tail = [
            (tail_x - head_x) * frame.length,
            (tail_y - head_y) * frame.length,
        ];
        let in_painting = |v: f32| v / PAGE_WIDTH;
        StrokeMark {
            head: [head_x, head_y].map(in_painting),
            tail: tail.map(in_painting),
            drift: drift.map(in_painting),
            radius: radius * frame.size,
            depth: z,
            rgb: [r, g, b].map(|v| v.round().clamp(0.0, 255.0) as u8),
            visible: visible.clamp(0.0, 1.0),
        }
    }
}

impl BrushworkEngine {
    /// Adjusts every authored stroke from the next step on: `life` (dab drift, 0..=2), `length`
    /// (head to tail, 0..=4) and `size` (radius, 0..=4), each 1 by default and when not finite.
    /// Paintings without `strokes` are not affected.
    pub fn set_stroke_controls(&mut self, life: f32, length: f32, size: f32) {
        let held = |v: f32, max: f32| {
            if v.is_finite() {
                v.clamp(0.0, max)
            } else {
                1.0
            }
        };
        self.stroke_controls = StrokeControls {
            life: held(life, 2.0),
            length: held(length, 4.0),
            size: held(size, 4.0),
        };
    }

    /// Replaces the live pose of a painting that was loaded with `strokes`. `rows` must be that
    /// painting's dot count times 13 finite numbers, spatial ones within ±1e9; otherwise nothing
    /// changes. Allocates only to report an error, so it may be called every frame.
    pub fn set_stroke_pose(&mut self, painting: &str, rows: &[f32]) -> Result<(), String> {
        self.paintings
            .iter_mut()
            .filter_map(|p| p.strokes.as_mut())
            .find(|s| s.id == painting)
            .ok_or_else(|| format!("No painting `{painting}` with authored `strokes`."))?
            .update(rows)
    }
}
