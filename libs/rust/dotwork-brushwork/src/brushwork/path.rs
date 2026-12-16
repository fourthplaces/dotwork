//! Full-width flow guides (`arrows` with a `path`): paint that streams along a drawn curve.
//!
//! A guide is a polyline of `[across, down]` points in the painting's own units (across spans
//! `[-0.5, 0.5]`), strictly monotone across, covering the whole width, listed either way. Its
//! signed `speed` is how far the paint goes along the curve per second (in painting widths), in
//! the direction the points are listed; a negative speed goes back against them.
//!
//! The curve is a cubic Hermite through the points (centred-difference slopes), sampled once at
//! load into uniform tables of height, slope, arc length by across, and across by arc length, so
//! moving a dot costs a few table reads: no search and no allocation per frame. A dot keeps its
//! painted height above the curve, goes its own share of the curve's length (a small steady
//! per-dot pace change so a band never slides as one card), and wraps from one end to the other.
//! Where a dot is at any moment comes from the moment alone, so a seek lands where playing would.
//!
//! A guide that is short, out of order, broken, or not full width is not a flow guide (`None`):
//! it moves nothing here. Nor, until they are supported, is a guide with a limited `reach`, one
//! that `returns` (yoyo), or a path + `swirl` hybrid (swirl wins): each would otherwise move the
//! whole painting, e.g. the sky around a guide.

use serde_json::Value;

/// Table segments across the width (and along the arc length).
const SAMPLES: usize = 256;
/// How near a guide's ends must come to the painting's edges to count as full width.
const EDGE_TOLERANCE: f32 = 0.01;
/// Each dot's pace differs from the guide's by at most this share (steady, deterministic).
pub(super) const PACE_SPREAD: f32 = 0.06;
/// Largest signed curvature (per painting width) a guide reports, so a bend stays finite.
pub(super) const MAX_CURVATURE: f32 = 200.0;

/// The painting's flow width: dots wrap within `[-0.5, 0.5]` across.
const LEFT: f32 = -0.5;
const WIDTH: f32 = 1.0;

#[derive(Debug, Clone)]
pub(super) struct FlowPath {
    /// Arc-length speed toward increasing across (painting widths per second); never zero.
    speed: f32,
    /// Curve height at `LEFT + k * WIDTH / SAMPLES`.
    height: Vec<f32>,
    /// Curve slope (d down / d across) at the same places, from the Hermite's own derivative.
    slope: Vec<f32>,
    /// Signed curvature (per painting width, toward increasing across; positive turns clockwise
    /// in y-down) at the same places, from the Hermite's own second derivative; zero past the
    /// guide's ends, where the curve runs on level.
    bend: Vec<f32>,
    /// Arc length from `LEFT` to the same places (`along[0] = 0`).
    along: Vec<f32>,
    /// Across at arc length `k * length / SAMPLES`.
    across: Vec<f32>,
    /// Whole arc length over the width.
    length: f32,
}

/// Where one dot is now and which way it is going (unit tangent in painting units).
#[derive(Debug, Clone, Copy)]
pub(super) struct Flowed {
    pub x: f32,
    pub y: f32,
    pub dir: [f32; 2],
    /// Signed curvature of the guide here (per painting width) in the travel direction: the 2D
    /// cross of the tangent with its turn, positive clockwise in y-down. Capped finite.
    pub curvature: f32,
}

impl FlowPath {
    /// The first full-width flow guide among a form's `arrows`, or `None`. A guide with zero (or
    /// non-finite) speed is no flow: its paint stays where it was painted.
    pub(super) fn from_arrows(arrows: &[Value]) -> Option<Self> {
        arrows.iter().filter_map(Value::as_object).find_map(|ar| {
            let raw = super::schema::RawArrow::from_map(ar);
            let points = raw.path?.as_array()?;
            // Limited reach, returning (yoyo) travel, and path + swirl hybrids (swirl wins, as in
            // the JS host) are not supported yet: moving the whole painting would be wrong.
            if raw.reach.is_some()
                || raw.swirl.is_some()
                || raw.returns.and_then(Value::as_bool) == Some(true)
            {
                return None;
            }
            // (unsaid: the legacy default; said but not a number: no flow)
            let speed = match raw.speed {
                None => 0.02,
                Some(v) => v.as_f64()? as f32,
            };
            Self::decode(points, speed)
        })
    }

    fn decode(points: &[Value], speed: f32) -> Option<Self> {
        if !(speed.is_finite() && speed != 0.0) || points.len() < 2 {
            return None;
        }
        let mut xs = Vec::with_capacity(points.len());
        let mut ys = Vec::with_capacity(points.len());
        for p in points {
            let pair = p.as_array()?;
            let x = pair.first()?.as_f64()? as f32;
            let y = pair.get(1)?.as_f64()? as f32;
            if !(x.is_finite() && y.is_finite()) || pair.len() != 2 {
                return None;
            }
            xs.push(x);
            ys.push(y);
        }
        // Listed right to left: the arrow points the other way across.
        let reversed = xs[xs.len() - 1] < xs[0];
        if reversed {
            xs.reverse();
            ys.reverse();
        }
        if xs.windows(2).any(|w| w[1] <= w[0]) {
            return None;
        }
        if xs[0] > LEFT + EDGE_TOLERANCE || xs[xs.len() - 1] < LEFT + WIDTH - EDGE_TOLERANCE {
            return None;
        }

        let n = xs.len();
        // Centred-difference (Catmull-Rom style, uneven spacing) slopes, one-sided at the ends.
        let knot_slope: Vec<f32> = (0..n)
            .map(|k| {
                let (a, b) = (k.saturating_sub(1), (k + 1).min(n - 1));
                (ys[b] - ys[a]) / (xs[b] - xs[a])
            })
            .collect();

        let mut height = Vec::with_capacity(SAMPLES + 1);
        let mut slope = Vec::with_capacity(SAMPLES + 1);
        let mut bend = Vec::with_capacity(SAMPLES + 1);
        let mut seg = 0usize;
        for k in 0..=SAMPLES {
            // Beyond the guide's own ends (within tolerance) the curve runs on level.
            let raw = LEFT + WIDTH * k as f32 / SAMPLES as f32;
            let x = raw.clamp(xs[0], xs[n - 1]);
            while seg + 2 < n && x > xs[seg + 1] {
                seg += 1;
            }
            let h = xs[seg + 1] - xs[seg];
            let t = (x - xs[seg]) / h;
            let (m0, m1) = (knot_slope[seg] * h, knot_slope[seg + 1] * h);
            let (y0, y1) = (ys[seg], ys[seg + 1]);
            let (t2, t3) = (t * t, t * t * t);
            height.push(
                (2.0 * t3 - 3.0 * t2 + 1.0) * y0
                    + (t3 - 2.0 * t2 + t) * m0
                    + (-2.0 * t3 + 3.0 * t2) * y1
                    + (t3 - t2) * m1,
            );
            let d = (6.0 * t2 - 6.0 * t) * y0
                + (3.0 * t2 - 4.0 * t + 1.0) * m0
                + (-6.0 * t2 + 6.0 * t) * y1
                + (3.0 * t2 - 2.0 * t) * m1;
            slope.push(d / h);
            // y'' / (1 + y'^2)^1.5; the table's linear read smooths the jump at each knot.
            let dd = (12.0 * t - 6.0) * y0
                + (6.0 * t - 4.0) * m0
                + (6.0 - 12.0 * t) * y1
                + (6.0 * t - 2.0) * m1;
            let m = d / h;
            let kappa = dd / (h * h) / (1.0 + m * m).powf(1.5);
            let on_guide = raw >= xs[0] && raw <= xs[n - 1];
            bend.push(if on_guide && kappa.is_finite() { kappa.clamp(-MAX_CURVATURE, MAX_CURVATURE) } else { 0.0 });
        }

        let step = WIDTH / SAMPLES as f32;
        let mut along = Vec::with_capacity(SAMPLES + 1);
        along.push(0.0_f32);
        for k in 1..=SAMPLES {
            let ds = step.hypot(height[k] - height[k - 1]);
            along.push(along[k - 1] + ds);
        }
        let length = along[SAMPLES];
        if !(length.is_finite() && length > 0.0) {
            return None;
        }
        let mut across = Vec::with_capacity(SAMPLES + 1);
        let mut j = 0usize;
        for k in 0..=SAMPLES {
            let s = length * k as f32 / SAMPLES as f32;
            while j + 1 < SAMPLES && along[j + 1] < s {
                j += 1;
            }
            let span = along[j + 1] - along[j];
            let f = if span > 0.0 { ((s - along[j]) / span).clamp(0.0, 1.0) } else { 0.0 };
            across.push(LEFT + step * (j as f32 + f));
        }
        across[0] = LEFT;
        across[SAMPLES] = LEFT + WIDTH;

        Some(Self {
            speed: if reversed { -speed } else { speed },
            height,
            slope,
            bend,
            along,
            across,
            length,
        })
    }

    /// Linear read of a table sampled uniformly over `[0, span]` at `u` (clamped).
    fn read(table: &[f32], u: f32, span: f32) -> f32 {
        let f = (u / span * SAMPLES as f32).clamp(0.0, SAMPLES as f32);
        let k = (f as usize).min(SAMPLES - 1);
        let r = f - k as f32;
        table[k] + (table[k + 1] - table[k]) * r
    }

    /// Curve height at across `x` (clamped to the width).
    pub(super) fn height_at(&self, x: f32) -> f32 {
        Self::read(&self.height, x - LEFT, WIDTH)
    }

    /// Where a dot painted at `(x, y)` is at `moment` seconds; `pace` is its own speed share
    /// (`1 ± PACE_SPREAD`). `None` for a dot painted outside the width (left where it is).
    /// At `moment = 0` the dot is exactly where it was painted.
    pub(super) fn flow(&self, x: f32, y: f32, moment: f64, pace: f32) -> Option<Flowed> {
        if !(LEFT..=LEFT + WIDTH).contains(&x) {
            return None;
        }
        let length = f64::from(self.length);
        let went = moment * f64::from(self.speed * pace);
        let s0 = Self::read(&self.along, x - LEFT, WIDTH);
        let x0 = Self::read(&self.across, s0, self.length);
        // Whole rounds kept in f64 so a long session never loses the fraction.
        let s = f64::from(s0) + went;
        let rounds = if (0.0..=length).contains(&s) { 0.0 } else { (s / length).floor() };
        let s_now = (s - rounds * length) as f32;
        // Measured from the dot's own painted place, so no table error moves it at rest.
        // (whole widths gone round are dropped; only the painted place's tiny table error can
        // step past an edge, and comes back round)
        let mut nx = x + (Self::read(&self.across, s_now, self.length) - x0);
        if nx < LEFT {
            nx += WIDTH;
        } else if nx > LEFT + WIDTH {
            nx -= WIDTH;
        }
        let nx = nx.clamp(LEFT, LEFT + WIDTH);
        let ny = y + (self.height_at(nx) - self.height_at(x));
        let m = Self::read(&self.slope, nx - LEFT, WIDTH);
        let way = self.speed.signum();
        let inv = (1.0 + m * m).sqrt().recip() * way;
        // A dot rides a vertical shift of the curve, which keeps its curvature; travelling back
        // against increasing across turns the other way.
        let curvature = Self::read(&self.bend, nx - LEFT, WIDTH) * way;
        Some(Flowed { x: nx, y: ny, dir: [inv, m * inv], curvature })
    }
}
