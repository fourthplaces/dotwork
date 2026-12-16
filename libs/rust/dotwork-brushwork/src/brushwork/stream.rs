//! Local streams: paint carried along a form's swirls (authored spirals) and its short, limited
//! `reach` paths, as the web host's `drawnOn` does.
//!
//! Every swirl (`swirl: { at, size, turns = 1.75, inward = true }`) is drawn as the web `spiral()`
//! line, and every path that says a finite `reach` as its own points; each is smoothed (Catmull-Rom)
//! and sampled once at load into `STEPS` pieces with arc length and smooth side normals.
//!
//! At load each ordinary painted dot is seated on its nearest guide in one pass: how far along it
//! was painted and how far beside it. A dot past either end of every guide (web `beyond`), or
//! farther than a guide's `reach`, is not seated and stays where it was painted. A dot just past the
//! inner end of a spiral, within its eye, is held in the eye: it does not move, but takes the
//! swirl's width. Seats are shared by every instance of a form (an `Arc`), so nothing is copied.
//!
//! A seated dot goes along its guide at the guide's signed `speed` (painting widths per second;
//! positive along the listed points, so an inward spiral winds in), its own small steady pace
//! share apart, wrapping from one end to the other; it fades in and out over a short length at each
//! open end, so the wrap is never seen. It keeps its painted offset from the guide, measured from
//! its own painted place, so at rest it is exactly where it was painted. On a spiral the offset is
//! eased in proportion as the line nears the eye, so no dot is ever carried across the middle.
//! Where a dot is comes from the moment alone (and the preview phase), so a seek lands where
//! playing would; nothing is allocated per frame.

use std::sync::Arc;

use serde_json::{Map, Value};

use super::path::{MAX_CURVATURE, PACE_SPREAD};

/// Pieces each guide is sampled into (bounds the load-time nearest search per dot and guide).
const STEPS: usize = 192;
/// Points the web `spiral()` draws its line through (minus one).
const SPIRAL_POINTS: usize = 40;
/// A spiral's inner end, as a share of its size (web `spiral`: `1 - 0.85`).
const EYE_SHARE: f32 = 0.15;
/// Length (painting widths) over which a moving dot fades at each open end, at most a share of
/// the guide's whole length.
const FADE: f32 = 0.05;
const FADE_SHARE: f32 = 0.12;
/// No seat for this dot.
const NONE: u16 = u16::MAX;

/// A guide's smoothed line, sampled at load.
#[derive(Debug)]
struct Line {
    xs: Vec<f32>,
    ys: Vec<f32>,
    /// Unit side normal at each sample (turning smoothly from joint to joint).
    side: Vec<[f32; 2]>,
    /// Signed curvature at each sample along the listed points (per painting width; positive
    /// turns toward `side`, clockwise in y-down), from the side normals' turn. Capped finite.
    bend: Vec<f32>,
    /// Arc length from the first sample.
    far: Vec<f32>,
    length: f32,
    /// A spiral's eye: its middle, and the radius of its inner end.
    eye: Option<([f32; 2], f32)>,
    /// Whether the eye is at the last sample (an inward spiral) or the first.
    eye_last: bool,
}

impl Line {
    fn smooth(points: &[[f32; 2]], eye: Option<([f32; 2], f32)>, eye_last: bool) -> Option<Self> {
        let last = points.len().checked_sub(1).filter(|&l| l > 0)?;
        let curve = |p0: f32, p1: f32, p2: f32, p3: f32, u: f32| {
            0.5 * (2.0 * p1
                + (p2 - p0) * u
                + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * u * u
                + (3.0 * p1 - p0 - 3.0 * p2 + p3) * u * u * u)
        };
        let mut xs = Vec::with_capacity(STEPS + 1);
        let mut ys = Vec::with_capacity(STEPS + 1);
        let mut far = Vec::with_capacity(STEPS + 1);
        for k in 0..=STEPS {
            let f = (k as f32 / STEPS as f32 * last as f32).clamp(0.0, last as f32);
            // The last sample sits at the end of the last piece (u = 1), never past it.
            let i = (f as usize).min(last - 1);
            let (p0, p1, p2, p3) =
                (points[i.saturating_sub(1)], points[i], points[i + 1], points[(i + 2).min(last)]);
            let u = (f - i as f32).clamp(0.0, 1.0);
            xs.push(curve(p0[0], p1[0], p2[0], p3[0], u));
            ys.push(curve(p0[1], p1[1], p2[1], p3[1], u));
            far.push(if k == 0 { 0.0 } else { far[k - 1] + (xs[k] - xs[k - 1]).hypot(ys[k] - ys[k - 1]) });
        }
        let length = far[STEPS];
        if !(length.is_finite() && length > 1e-6) || xs.iter().chain(&ys).any(|v| !v.is_finite()) {
            return None;
        }
        let side: Vec<[f32; 2]> = (0..=STEPS)
            .map(|k| {
                let (a, b) = (k.saturating_sub(1), (k + 1).min(STEPS));
                let (dx, dy) = (xs[b] - xs[a], ys[b] - ys[a]);
                let d = dx.hypot(dy);
                if d > 0.0 { [-dy / d, dx / d] } else { [0.0, 0.0] }
            })
            .collect();
        // The turn of the side normal (the tangent's turn) over the arc between the neighbours.
        let bend = (0..=STEPS)
            .map(|k| {
                let (a, b) = (k.saturating_sub(1), (k + 1).min(STEPS));
                let (na, nb) = (side[a], side[b]);
                let turn = (na[0] * nb[1] - na[1] * nb[0]).atan2(na[0] * nb[0] + na[1] * nb[1]);
                let ds = far[b] - far[a];
                let kappa = turn / ds;
                if ds > 0.0 && kappa.is_finite() { kappa.clamp(-MAX_CURVATURE, MAX_CURVATURE) } else { 0.0 }
            })
            .collect();
        Some(Self { xs, ys, side, bend, far, length, eye, eye_last })
    }

    /// Sample piece and share within it at arc length `s` (clamped).
    fn piece(&self, s: f32) -> (usize, f32) {
        let s = s.clamp(0.0, self.length);
        let k = self.far.partition_point(|&f| f < s).clamp(1, STEPS);
        let span = self.far[k] - self.far[k - 1];
        (k - 1, if span > 0.0 { (s - self.far[k - 1]) / span } else { 0.0 })
    }

    /// Place, unit side, unit tangent (along the listed points) and signed curvature (along the
    /// listed points) at arc length `s`, from one piece lookup.
    fn at(&self, s: f32) -> ([f32; 2], [f32; 2], [f32; 2], f32) {
        let (k, f) = self.piece(s);
        let lerp = |a: f32, b: f32| a + (b - a) * f;
        let p = [lerp(self.xs[k], self.xs[k + 1]), lerp(self.ys[k], self.ys[k + 1])];
        let (sx, sy) = (lerp(self.side[k][0], self.side[k + 1][0]), lerp(self.side[k][1], self.side[k + 1][1]));
        let d = sx.hypot(sy);
        let side = if d > 1e-6 { [sx / d, sy / d] } else { [0.0, 0.0] };
        // The side is the tangent turned a quarter: turn it back.
        (p, side, [side[1], -side[0]], lerp(self.bend[k], self.bend[k + 1]))
    }

    /// Distance from the eye at arc length `s` (spirals only).
    fn eye_distance(&self, s: f32) -> f32 {
        match self.eye {
            Some((c, _)) => {
                let (p, ..) = self.at(s);
                (p[0] - c[0]).hypot(p[1] - c[1])
            }
            None => 0.0,
        }
    }

    /// Nearest place on the line to `(x, y)`: `(along, beside, away, beyond_first, beyond_last)`.
    fn nearest(&self, x: f32, y: f32) -> (f32, f32, f32, bool, bool) {
        let mut best = 0usize;
        let mut least = f32::INFINITY;
        for k in 0..=STEPS {
            let d = (self.xs[k] - x).powi(2) + (self.ys[k] - y).powi(2);
            if d < least {
                least = d;
                best = k;
            }
        }
        // Refine on the pieces either side of the nearest sample.
        let (mut along, mut away_sq) = (self.far[best], least);
        let (mut before_first, mut past_last) = (false, false);
        for k in [best.saturating_sub(1), best.min(STEPS - 1)] {
            let (ax, ay, bx, by) = (self.xs[k], self.ys[k], self.xs[k + 1], self.ys[k + 1]);
            let (dx, dy) = (bx - ax, by - ay);
            let len_sq = dx * dx + dy * dy;
            if len_sq <= 0.0 {
                continue;
            }
            let raw = ((x - ax) * dx + (y - ay) * dy) / len_sq;
            if k == 0 && raw < 0.0 {
                before_first = true;
            }
            if k == STEPS - 1 && raw > 1.0 {
                past_last = true;
            }
            let u = raw.clamp(0.0, 1.0);
            let d = (ax + dx * u - x).powi(2) + (ay + dy * u - y).powi(2);
            if d < away_sq {
                away_sq = d;
                along = self.far[k] + (self.far[k + 1] - self.far[k]) * u;
            }
        }
        let (p, side, ..) = self.at(along);
        let beside = (x - p[0]) * side[0] + (y - p[1]) * side[1];
        (along, beside, away_sq.sqrt(), before_first && best == 0, past_last && best == STEPS)
    }
}

/// One guide of a form: its line (shared) and its live speed.
#[derive(Debug, Clone)]
pub(super) struct Guide {
    line: Arc<Line>,
    /// Index in the form's original `arrows` array.
    pub arrow_index: usize,
    /// Signed arc-length speed (painting widths per second) along the listed points.
    speed: f32,
    /// Arc length added so a live speed edit never jumps: `went = speed * t + phase`.
    phase: f64,
    /// A swirl's Arrow `size: [multiplier]` (constant profile); `None` refuses live edits.
    pub width: Option<f32>,
    /// A swirl (only a swirl may be previewed live).
    swirl: bool,
}

impl Guide {
    /// Live speed and width at engine moment `t`, keeping the distance gone.
    pub(super) fn preview(&mut self, speed: f32, width: f32, t: f64) {
        self.phase += t * (f64::from(self.speed) - f64::from(speed));
        self.speed = speed;
        self.width = Some(width);
    }

    pub(super) fn previewable(&self, arrow_index: usize) -> bool {
        self.swirl && self.arrow_index == arrow_index && self.width.is_some()
    }

    fn still(&self) -> bool {
        self.speed == 0.0 && self.phase == 0.0
    }
}

/// Where one painted dot rides.
#[derive(Debug, Clone, Copy)]
struct Seat {
    guide: u16,
    /// Held in a spiral's eye: never moves, takes the swirl's width.
    eye: bool,
    along: f32,
    beside: f32,
    /// Distance from the eye at the painted place (spirals; for easing the offset).
    eye_at: f32,
}

/// A form's local streams.
#[derive(Debug, Clone)]
pub(super) struct Streams {
    pub guides: Vec<Guide>,
    seats: Arc<[Seat]>,
}

/// Where a streamed dot is now.
#[derive(Debug, Clone, Copy)]
pub(super) struct Streamed {
    pub x: f32,
    pub y: f32,
    /// Unit way it goes (painting units); `None` in an eye.
    pub dir: Option<[f32; 2]>,
    /// Signed curvature (per painting width) of the dot's own offset line in the travel
    /// direction: the 2D cross of the tangent with its turn, positive clockwise in y-down.
    /// Capped finite; zero when there is no `dir`.
    pub curvature: f32,
    /// Fade at the open ends (1 away from them).
    pub alpha: f32,
    /// The swirl's width multiplier (1 when unsaid or a path).
    pub width: f32,
}

fn finite(v: Option<&Value>) -> Option<f32> {
    let v = v?.as_f64()? as f32;
    v.is_finite().then_some(v)
}

/// The web `spiral()` points (round, in painting widths).
fn spiral_points(sw: &Map<String, Value>) -> Option<(Vec<[f32; 2]>, [f32; 2], f32, bool)> {
    let raw = super::schema::RawSwirl::from_map(sw);
    let at = raw.at.and_then(Value::as_array);
    let ax = at.and_then(|a| finite(a.first())).unwrap_or(0.0);
    let ay = at.and_then(|a| finite(a.get(1))).unwrap_or(0.0);
    let size = raw.size.map_or(Some(0.16), |v| finite(Some(v)))?;
    let turns = raw.turns.map_or(Some(1.75), |v| finite(Some(v)))?;
    let inward = raw.inward.map_or(Some(true), Value::as_bool)?;
    if !(size > 0.0 && turns > 0.0 && turns <= 64.0) {
        return None;
    }
    let points = (0..=SPIRAL_POINTS)
        .map(|i| {
            let f = i as f32 / SPIRAL_POINTS as f32;
            let r = size * if inward { 1.0 - 0.85 * f } else { EYE_SHARE + 0.85 * f };
            let a = std::f32::consts::TAU * turns * f;
            [ax + r * a.cos(), ay - r * a.sin()]
        })
        .collect();
    Some((points, [ax, ay], size * EYE_SHARE, inward))
}

fn path_points(raw: &[Value]) -> Option<Vec<[f32; 2]>> {
    raw.iter()
        .map(|p| {
            let pair = p.as_array().filter(|a| a.len() == 2)?;
            Some([finite(pair.first())?, finite(pair.get(1))?])
        })
        .collect()
}

/// Decodes an Arrow `size` written as a single positive finite value `[multiplier]`.
pub(super) fn width_of(value: Option<&Value>) -> Option<f32> {
    let [v] = value?.as_array()?.as_slice() else { return None };
    let m = v.as_f64()? as f32;
    (m.is_finite() && m > 0.0).then_some(m)
}

impl Streams {
    /// A form's streams over its painting's dots `(ux, uy)`, or `None` when the form has no
    /// valid swirl or limited-reach path. `ordinary` is false for a painting of authored strokes (nothing is seated).
    pub(super) fn from_arrows(arrows: &[Value], ux: &[f32], uy: &[f32], ordinary: bool) -> Option<Self> {
        let objs = || arrows.iter().enumerate().filter_map(|(i, a)| Some((i, a.as_object()?)));
        let mut guides = Vec::new();
        let mut reaches = Vec::new();
        for (arrow_index, ar) in objs() {
            let raw = super::schema::RawArrow::from_map(ar);
            // A said but invalid reach is no guide (never unlimited).
            let reach = match raw.reach {
                None => None,
                Some(v) => match finite(Some(v)).filter(|r| *r >= 0.0) {
                    Some(r) => Some(r),
                    None => continue,
                },
            };
            let swirl = raw.swirl.and_then(Value::as_object);
            let speed = match raw.speed {
                None => 0.02,
                Some(v) => match finite(Some(v)) {
                    Some(s) => s,
                    // A limited-reach path said with a bad speed, or returning, is no stream.
                    None if swirl.is_none() => continue,
                    None => 0.02,
                },
            };
            if swirl.is_none() && raw.returns.and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let line = match swirl {
                Some(sw) => spiral_points(sw).and_then(|(pts, c, eye_r, inward)| {
                    Line::smooth(&pts, Some((c, eye_r)), inward)
                }),
                // Only a limited-reach path is a local stream (a full-width one is a `FlowPath`).
                None if reach.is_some() => raw
                    .path
                    .and_then(Value::as_array)
                    .and_then(|raw_pts| path_points(raw_pts))
                    .and_then(|pts| Line::smooth(&pts, None, false)),
                None => None,
            };
            let Some(line) = line else { continue };
            if guides.len() >= usize::from(NONE) {
                break;
            }
            guides.push(Guide {
                line: Arc::new(line),
                arrow_index,
                speed,
                phase: 0.0,
                width: if swirl.is_some() { width_of(raw.size) } else { None },
                swirl: swirl.is_some(),
            });
            reaches.push(reach);
        }
        if guides.is_empty() {
            return None;
        }

        let unseated = Seat { guide: NONE, eye: false, along: 0.0, beside: 0.0, eye_at: 0.0 };
        let seats: Arc<[Seat]> = ux
            .iter()
            .zip(uy)
            .map(|(&x, &y)| {
                if !ordinary {
                    return unseated;
                }
                let mut seat = unseated;
                let mut nearest = f32::INFINITY;
                for (g, (guide, reach)) in guides.iter().zip(&reaches).enumerate() {
                    let line = &guide.line;
                    let (along, beside, away, before, past) = line.nearest(x, y);
                    if reach.is_some_and(|r| away > r) || away >= nearest {
                        continue;
                    }
                    if before || past {
                        // Past the inner end, within the eye: held there.
                        let at_eye = line.eye.is_some_and(|(c, r)| {
                            past == line.eye_last && (x - c[0]).hypot(y - c[1]) <= r
                        });
                        if at_eye {
                            nearest = away;
                            seat = Seat { guide: g as u16, eye: true, ..unseated };
                        }
                        continue;
                    }
                    nearest = away;
                    seat = Seat { guide: g as u16, eye: false, along, beside, eye_at: line.eye_distance(along) };
                }
                seat
            })
            .collect();
        Some(Self { guides, seats })
    }

    /// The dot `i` painted at `(x, y)`, at `moment`; `seed` sets its pace share. `None` for a dot
    /// no guide carries (left where it is, as before).
    pub(super) fn flow(&self, i: usize, x: f32, y: f32, moment: f64, seed: u8) -> Option<Streamed> {
        let seat = self.seats.get(i).filter(|s| s.guide != NONE)?;
        let guide = &self.guides[usize::from(seat.guide)];
        let width = guide.width.unwrap_or(1.0);
        if seat.eye {
            return Some(Streamed { x, y, dir: None, curvature: 0.0, alpha: 1.0, width });
        }
        let line = &guide.line;
        let pace = 1.0 + PACE_SPREAD * (f32::from(seed) / 127.5 - 1.0);
        let length = f64::from(line.length);
        let went = (f64::from(guide.speed) * moment + guide.phase) * f64::from(pace);
        // Whole rounds dropped in f64, so a long session never loses the fraction.
        let s = (f64::from(seat.along) + went).rem_euclid(length);
        let s = if s.is_finite() { s as f32 } else { seat.along };

        let eased = |s: f32| {
            if line.eye.is_some() && seat.eye_at > 1e-6 {
                seat.beside * (line.eye_distance(s) / seat.eye_at).min(1.0)
            } else {
                seat.beside
            }
        };
        let (p0, side0, ..) = line.at(seat.along);
        let (p, side, tangent, kappa) = line.at(s);
        let b = eased(s);
        // Measured from the dot's own painted place: at rest it is exactly there.
        let nx = x + (p[0] + side[0] * b) - (p0[0] + side0[0] * seat.beside);
        let ny = y + (p[1] + side[1] * b) - (p0[1] + side0[1] * seat.beside);
        if !(nx.is_finite() && ny.is_finite()) {
            return Some(Streamed { x, y, dir: None, curvature: 0.0, alpha: 1.0, width });
        }
        let sign = if guide.speed < 0.0 { -1.0 } else { 1.0 };
        // The dot rides `b` toward the side, where the centre of turn lies at `1 / kappa`: its own
        // line turns at `kappa / (1 - kappa * b)`. Capped (and finite) at or past the centre.
        let shrink = 1.0 - kappa * b;
        let ridden = if shrink > kappa.abs() / MAX_CURVATURE { kappa / shrink } else { kappa.signum() * MAX_CURVATURE };
        let curvature = if ridden.is_finite() { ridden.clamp(-MAX_CURVATURE, MAX_CURVATURE) * sign } else { 0.0 };
        let alpha = if guide.still() {
            1.0
        } else {
            let fade = (FADE.min(line.length * FADE_SHARE)).max(1e-6);
            let u = (s.min(line.length - s) / fade).clamp(0.0, 1.0);
            u * u * (3.0 - 2.0 * u)
        };
        Some(Streamed { x: nx, y: ny, dir: Some([tangent[0] * sign, tangent[1] * sign]), curvature, alpha, width })
    }
}
