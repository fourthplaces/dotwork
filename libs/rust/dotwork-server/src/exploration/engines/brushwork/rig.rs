//! Brushwork particle rig extraction.
//!
//! Reads a full-frame painting made by `ingest::image_to_brushwork_painting` (`width`, `height`,
//! `x`, `y`, `c`, `palette`, `a`, `w`, …) of ONE isolated actor, derives a skeleton from where its
//! brushstroke samples actually lie (silhouette rows and runs, mirror symmetry, principal axes and
//! palette colour), writes `parts` + per-dot `p` onto the painting, and returns the raw book
//! `form.swing` entries that move those parts. No dot is moved, added or dropped: the original
//! brushstroke samples are kept as painted, and only named parts swing (no flows, no wander, no
//! swing of the whole thing).
//!
//! Units, verified against `libs/particle-shapes` (said.js, painted.js, shape-at.js):
//! - `about` (and each joint's `about`) is `[across, down]` from the painting's MIDDLE in shares of
//!   its WIDTH (`aboutX = about[0] * wide`, `tall = wide * height / width`).
//! - `angle`, `set` (swing and joint) are RADIANS: shape-at.js feeds them straight into
//!   `Math.sin`/`Math.cos` (`turnedAbout`, `bonesAt`). Only a dot's brush lie `a` is in degrees.
//! - `duration` is seconds from one side to the other; `phase` and joint `late` are rounds.
//! - joint `soft` is a share of the painting's width.
//! - The card renders at most 4 swings per shape (card-scene.js `SWINGS`), a part has at most two
//!   joints (said.js), and a boned swing (`joints`/`hinge`/`set`) must name a part and carry no
//!   `lag`. Every entry produced here obeys those rules.
//!
//! Kinds: `tree` (whole isolated oak: fixed trunk, leaf clusters on bending branch chains),
//! `trunk` (bare tree: fixed trunk, separately swaying branches), `canopy` (leaves only, anchored
//! at the bottom middle where it meets its trunk), `character` (isolated traveler: legs fixed at
//! the feet; torso, head, arms and cloak moving together), `bird` and `butterfly` (static body,
//! hinged wings, from the front/top or from the side). Inadequate data returns `None` and leaves
//! the painting untouched.

use std::f32::consts::{PI, TAU};

use serde_json::{json, Map, Value};

type Pt = [f32; 2];

/// card-scene.js `SWINGS`: more than this and the card throws.
const MAX_SWINGS: usize = 4;
/// said.js: "A part has two joints at the most".
const MAX_JOINTS: usize = 2;
/// Fewer samples than this cannot carry a silhouette worth rigging.
const MIN_DOTS: usize = 150;

/// Rig one isolated actor painting. `kind` is `tree`, `trunk`, `canopy`, `character`, `bird` or
/// `butterfly`; `wind` is the scene wind (≈0.25..2.5, 1 nominal). On success the painting gains
/// `parts` and `p` and the raw `form.swing` entries are returned; on inadequate data `None`.
pub(super) fn rig_painting(kind: &str, painting: &mut Value, wind: f32) -> Option<Vec<Value>> {
    let kind = Kind::parse(kind)?;
    let cloud = Cloud::read(painting)?;
    let grid = Grid::build(&cloud)?;
    let wind = Wind::new(wind);
    let rig = match kind {
        Kind::Tree => rig_tree(&cloud, &grid, wind, true),
        Kind::Trunk => rig_tree(&cloud, &grid, wind, false),
        Kind::Canopy => rig_canopy(&cloud, &grid, wind),
        Kind::Character => rig_character(&cloud, &grid, wind),
        Kind::Bird => rig_winged(&cloud, &grid, wind, false),
        Kind::Butterfly => rig_winged(&cloud, &grid, wind, true),
    }?;
    rig.apply(painting, &cloud)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Tree,
    Trunk,
    Canopy,
    Character,
    Bird,
    Butterfly,
}

impl Kind {
    fn parse(kind: &str) -> Option<Self> {
        match kind.trim().to_ascii_lowercase().as_str() {
            "tree" => Some(Self::Tree),
            "trunk" => Some(Self::Trunk),
            "canopy" => Some(Self::Canopy),
            "character" => Some(Self::Character),
            "bird" => Some(Self::Bird),
            "butterfly" => Some(Self::Butterfly),
            _ => None,
        }
    }
}

/// Wind as amplitude and tempo scales (1.0 at nominal wind 1).
#[derive(Clone, Copy, Debug)]
struct Wind {
    amp: f32,
    pace: f32,
}

impl Wind {
    fn new(wind: f32) -> Self {
        let w = if wind.is_finite() { wind.clamp(0.0, 2.5) } else { 1.0 };
        Self { amp: 0.45 + 0.55 * w, pace: 0.8 + 0.2 * w }
    }
}

// ---------------------------------------------------------------------------------------------
// Small geometry helpers.

fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: Pt, b: Pt) -> Pt {
    [a[0] + b[0], a[1] + b[1]]
}
fn mul(a: Pt, k: f32) -> Pt {
    [a[0] * k, a[1] * k]
}
fn dot(a: Pt, b: Pt) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
fn norm(a: Pt) -> f32 {
    a[0].hypot(a[1])
}
fn unit(a: Pt, fallback: Pt) -> Pt {
    let l = norm(a);
    if l > 1e-4 {
        mul(a, 1.0 / l)
    } else {
        fallback
    }
}
fn frac(x: f32) -> f32 {
    x - x.floor()
}
fn r4(x: f32) -> f64 {
    (f64::from(x) * 10_000.0).round() / 10_000.0
}
fn mean_pt(points: impl IntoIterator<Item = Pt>) -> Option<Pt> {
    let (mut s, mut n) = ([0.0f32; 2], 0usize);
    for p in points {
        s = add(s, p);
        n += 1;
    }
    (n > 0).then(|| mul(s, 1.0 / n as f32))
}
/// The `q` quantile (0..=1) of the finite values, or `None` when there are none.
fn pct(values: impl IntoIterator<Item = f32>, q: f32) -> Option<f32> {
    let mut v: Vec<f32> = values.into_iter().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(f32::total_cmp);
    let i = ((v.len() - 1) as f32 * q.clamp(0.0, 1.0)).round() as usize;
    Some(v[i])
}
fn median(values: impl IntoIterator<Item = f32>) -> Option<f32> {
    pct(values, 0.5)
}
/// `rgb` in 0..1 from `#rrggbb`.
fn hex_rgb(s: &str) -> Option<[f32; 3]> {
    let h = s.trim().trim_start_matches('#');
    let byte = |i: usize| {
        h.get(i..i + 2)
            .and_then(|b| u8::from_str_radix(b, 16).ok())
            .map(|b| f32::from(b) / 255.0)
    };
    Some([byte(0)?, byte(2)?, byte(4)?])
}
/// Bark and bare wood: browns and greys, never foliage green.
fn is_wood(rgb: [f32; 3]) -> bool {
    let [r, g, b] = rgb;
    let lum = 0.299 * r + 0.587 * g + 0.114 * b;
    let greenish = g > r * 1.04 && g > b * 1.08;
    !greenish && lum < 0.62 && r >= b * 0.9
}

// ---------------------------------------------------------------------------------------------
// The painting as read.

struct Cloud {
    w: f32,
    h: f32,
    pts: Vec<Pt>,
    rgb: Vec<[f32; 3]>,
}

impl Cloud {
    fn read(painting: &Value) -> Option<Self> {
        let w = painting.get("width")?.as_f64()? as f32;
        let h = painting.get("height")?.as_f64()? as f32;
        if !(w.is_finite() && h.is_finite() && w >= 16.0 && h >= 16.0) {
            return None;
        }
        let xs = painting.get("x")?.as_array()?;
        let ys = painting.get("y")?.as_array()?;
        if xs.len() != ys.len() || xs.len() < MIN_DOTS {
            return None;
        }
        let cs = painting.get("c").and_then(Value::as_array);
        if cs.is_some_and(|c| c.len() != xs.len()) {
            return None;
        }
        let palette: Vec<[f32; 3]> = painting
            .get("palette")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|v| v.as_str().and_then(hex_rgb).unwrap_or([0.5; 3])).collect())
            .unwrap_or_default();
        let mut pts = Vec::with_capacity(xs.len());
        for (x, y) in xs.iter().zip(ys) {
            let p = [x.as_f64()? as f32, y.as_f64()? as f32];
            if !(p[0].is_finite() && p[1].is_finite()) {
                return None;
            }
            pts.push(p);
        }
        let rgb = (0..pts.len())
            .map(|i| {
                cs.and_then(|c| c[i].as_u64())
                    .and_then(|k| palette.get(k as usize).copied())
                    .unwrap_or([0.5; 3])
            })
            .collect();
        Some(Self { w, h, pts, rgb })
    }

    /// A painted place as a book `about`: from the middle, in shares of the width.
    fn about(&self, p: Pt) -> [f64; 2] {
        [r4(p[0] / self.w - 0.5), r4((p[1] - 0.5 * self.h) / self.w)]
    }
}

// ---------------------------------------------------------------------------------------------
// The silhouette: which cells of a coarse grid over the painted box hold paint.

struct Grid {
    x0: f32,
    y0: f32,
    cell: f32,
    cols: usize,
    rows: usize,
    occ: Vec<bool>,
    /// The painted box (0.5%..99.5% of the samples), in painting pixels.
    bx0: f32,
    bx1: f32,
    by0: f32,
    by1: f32,
}

impl Grid {
    fn build(cloud: &Cloud) -> Option<Self> {
        let n = cloud.pts.len();
        let xs = || cloud.pts.iter().map(|p| p[0]);
        let ys = || cloud.pts.iter().map(|p| p[1]);
        let (bx0, bx1) = (pct(xs(), 0.005)?, pct(xs(), 0.995)?);
        let (by0, by1) = (pct(ys(), 0.005)?, pct(ys(), 0.995)?);
        let (bw, bh) = (bx1 - bx0, by1 - by0);
        if bw < 0.04 * cloud.w || bh < 0.04 * cloud.h {
            return None;
        }
        // About 1.6 sample spacings of the painted box: a few samples per cell inside the actor.
        let cell = ((bw * bh / n as f32).sqrt() * 1.6).clamp(2.5, 40.0);
        let cols = (bw / cell).ceil() as usize + 3;
        let rows = (bh / cell).ceil() as usize + 3;
        if cols * rows > 400_000 {
            return None;
        }
        let mut grid = Self {
            x0: bx0 - cell,
            y0: by0 - cell,
            cell,
            cols,
            rows,
            occ: vec![false; cols * rows],
            bx0,
            bx1,
            by0,
            by1,
        };
        for p in &cloud.pts {
            let (c, r) = (grid.col(p[0]), grid.row(p[1]));
            grid.occ[r * cols + c] = true;
        }
        // Fill pinholes (sampling gaps), never one-cell slits that run on: a gap between legs or
        // between an arm and the body stays open.
        let raw = grid.occ.clone();
        for r in 1..rows - 1 {
            for c in 1..cols - 1 {
                let at = |cc: usize, rr: usize| raw[rr * cols + cc];
                if !at(c, r) && at(c - 1, r) && at(c + 1, r) && at(c, r - 1) && at(c, r + 1) {
                    grid.occ[r * cols + c] = true;
                }
            }
        }
        // Paint edge to edge and solid: a backdrop was never removed. Not an isolated actor.
        if bw >= 0.92 * cloud.w && bh >= 0.92 * cloud.h && grid.fill() >= 0.85 {
            return None;
        }
        Some(grid)
    }

    fn col(&self, x: f32) -> usize {
        (((x - self.x0) / self.cell).floor().max(0.0) as usize).min(self.cols - 1)
    }
    fn row(&self, y: f32) -> usize {
        (((y - self.y0) / self.cell).floor().max(0.0) as usize).min(self.rows - 1)
    }
    fn cx(&self, c: usize) -> f32 {
        self.x0 + (c as f32 + 0.5) * self.cell
    }
    fn cy(&self, r: usize) -> f32 {
        self.y0 + (r as f32 + 0.5) * self.cell
    }
    fn at(&self, c: usize, r: usize) -> bool {
        self.occ[r * self.cols + c]
    }
    /// Share of the painted box's cells that hold paint.
    fn fill(&self) -> f32 {
        let (c0, c1, r0, r1) = (self.col(self.bx0), self.col(self.bx1), self.row(self.by0), self.row(self.by1));
        let total = (c1 + 1 - c0) * (r1 + 1 - r0);
        let held = (r0..=r1).flat_map(|r| (c0..=c1).map(move |c| (c, r))).filter(|&(c, r)| self.at(c, r)).count();
        held as f32 / total.max(1) as f32
    }
    /// First and last rows holding paint.
    fn row_span(&self) -> Option<(usize, usize)> {
        let held = |r: &usize| (0..self.cols).any(|c| self.at(c, *r));
        Some(((0..self.rows).find(held)?, (0..self.rows).rev().find(held)?))
    }
    /// Contiguous painted runs of a row, as inclusive column ranges.
    fn runs(&self, r: usize) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut start = None;
        for c in 0..self.cols {
            match (self.at(c, r), start) {
                (true, None) => start = Some(c),
                (false, Some(s)) => {
                    out.push((s, c - 1));
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(s) = start {
            out.push((s, self.cols - 1));
        }
        out
    }
    /// The run of a row holding `x`, else the nearest one.
    fn axis_run(&self, r: usize, x: f32) -> Option<(usize, usize)> {
        let c = self.col(x);
        self.runs(r).into_iter().min_by_key(|&(a, b)| {
            if c < a {
                a - c
            } else if c > b {
                c - b
            } else {
                0
            }
        })
    }
    fn run_width(&self, run: (usize, usize)) -> f32 {
        (run.1 + 1 - run.0) as f32 * self.cell
    }
    /// Painted extent of a row, first run to last, in cells.
    fn extent(&self, r: usize) -> f32 {
        let runs = self.runs(r);
        match (runs.first(), runs.last()) {
            (Some(a), Some(b)) => (b.1 + 1 - a.0) as f32,
            _ => 0.0,
        }
    }
    /// Row centres (pixels) lying between two heights.
    fn rows_between(&self, y_a: f32, y_b: f32) -> Vec<f32> {
        (0..self.rows).map(|r| self.cy(r)).filter(|&y| y >= y_a && y <= y_b).collect()
    }
    /// Painted area over the area of its convex hull: near 1 for a plain blob, lower where lobes
    /// (wings, limbs) stand out.
    fn solidity(&self) -> f32 {
        let mut corners = Vec::new();
        let mut held = 0usize;
        for r in 0..self.rows {
            for c in 0..self.cols {
                if self.at(c, r) {
                    held += 1;
                    let (x, y) = (c as f32, r as f32);
                    corners.extend([[x, y], [x + 1.0, y], [x, y + 1.0], [x + 1.0, y + 1.0]]);
                }
            }
        }
        let area = hull_area(corners);
        if area > 0.0 {
            held as f32 / area
        } else {
            1.0
        }
    }
}

/// Area of the convex hull (monotone chain).
fn hull_area(mut pts: Vec<Pt>) -> f32 {
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    pts.dedup();
    if pts.len() < 3 {
        return 0.0;
    }
    let cross = |o: Pt, a: Pt, b: Pt| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut hull: Vec<Pt> = Vec::with_capacity(pts.len() * 2);
    for pass in 0..2 {
        let start = hull.len();
        let ordered: Box<dyn Iterator<Item = &Pt>> =
            if pass == 0 { Box::new(pts.iter()) } else { Box::new(pts.iter().rev()) };
        for &p in ordered {
            while hull.len() >= start + 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0 {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    let mut area = 0.0;
    for (k, a) in hull.iter().enumerate() {
        let b = hull[(k + 1) % hull.len()];
        area += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * area.abs()
}

// ---------------------------------------------------------------------------------------------
// What a part does: one raw book swing.

/// One joint further out along a limb.
struct Bend {
    at: Pt,
    angle: f32,
    set: f32,
    late: f32,
    /// Pixels along the limb.
    soft: f32,
}

/// One swing of one part (before it is named).
struct Limb {
    about: Pt,
    angle: f32,
    set: f32,
    duration: f32,
    phase: f32,
    power: f32,
    hinge: Option<Pt>,
    answers: Option<f32>,
    joints: Vec<Bend>,
}

impl Limb {
    fn json(&self, cloud: &Cloud, part: &str) -> Value {
        let mut m = Map::new();
        m.insert("part".into(), json!(part));
        m.insert("about".into(), json!(cloud.about(self.about)));
        m.insert("angle".into(), json!(r4(self.angle)));
        if self.set != 0.0 {
            m.insert("set".into(), json!(r4(self.set)));
        }
        m.insert("duration".into(), json!(r4(self.duration.max(0.05))));
        m.insert("phase".into(), json!(r4(frac(self.phase))));
        if self.power != 0.0 {
            m.insert("power".into(), json!(r4(self.power.clamp(-0.9, 0.9))));
        }
        if let Some(h) = self.hinge {
            m.insert("hinge".into(), json!([r4(h[0]), r4(h[1])]));
        }
        if let Some(a) = self.answers {
            m.insert("answers".into(), json!(r4(a)));
        }
        if !self.joints.is_empty() {
            let joints: Vec<Value> = self
                .joints
                .iter()
                .take(MAX_JOINTS)
                .map(|j| {
                    json!({
                        "about": cloud.about(j.at),
                        "angle": r4(j.angle),
                        "set": r4(j.set),
                        "late": r4(j.late),
                        "soft": r4((j.soft / cloud.w).clamp(0.01, 0.3)),
                    })
                })
                .collect();
            m.insert("joints".into(), Value::Array(joints));
        }
        Value::Object(m)
    }
}

/// Parts by name, a part per dot, and which part each swing moves.
struct Rig {
    names: Vec<String>,
    p: Vec<usize>,
    limbs: Vec<(usize, Limb)>,
}

impl Rig {
    /// Drop parts holding no dot, check the card's limits, then write `parts`/`p`.
    fn apply(self, painting: &mut Value, cloud: &Cloud) -> Option<Vec<Value>> {
        let Rig { names, p, limbs } = self;
        if p.len() != cloud.pts.len() || limbs.is_empty() || limbs.len() > MAX_SWINGS {
            return None;
        }
        let mut used = vec![false; names.len()];
        for &k in &p {
            *used.get_mut(k)? = true;
        }
        let mut swung = vec![false; names.len()];
        for (k, limb) in &limbs {
            // Every swung part holds dots, swings once, and has no more joints than the card.
            if !*used.get(*k)? || std::mem::replace(&mut swung[*k], true) || limb.joints.len() > MAX_JOINTS {
                return None;
            }
        }
        let mut remap = vec![usize::MAX; names.len()];
        let mut kept = Vec::new();
        for (k, name) in names.into_iter().enumerate() {
            if used[k] {
                remap[k] = kept.len();
                kept.push(name);
            }
        }
        let swings: Vec<Value> = limbs.iter().map(|(k, limb)| limb.json(cloud, &kept[remap[*k]])).collect();
        let p: Vec<usize> = p.into_iter().map(|k| remap[k]).collect();
        let obj = painting.as_object_mut()?;
        obj.insert("parts".into(), json!(kept));
        obj.insert("p".into(), json!(p));
        Some(swings)
    }
}

/// Angle sign that carries a limb's tip downwind (+x) at the top of its beat: an upright limb
/// turns positive, a hanging one negative (painting y runs down).
fn downwind(u: Pt) -> f32 {
    if u[1] <= 0.0 {
        1.0
    } else {
        -1.0
    }
}

// ---------------------------------------------------------------------------------------------
// Trees: a fixed trunk and the crown above it.

struct Trunk {
    /// Where the crown (or the fork) begins: above it nothing is trunk but wood-coloured strokes
    /// right over the trunk.
    crown_y: f32,
    /// Below this the root flare and ground are fixed.
    flare_y: f32,
    /// The trunk's top on its axis: the crown's anchor.
    top: Pt,
    top_half: f32,
    /// `(row centre y, axis x, half width)`, top to bottom.
    rows: Vec<(f32, f32, f32)>,
}

impl Trunk {
    fn at(&self, y: f32) -> (f32, f32) {
        self.rows
            .iter()
            .min_by(|a, b| (a.0 - y).abs().total_cmp(&(b.0 - y).abs()))
            .map_or((self.top[0], self.top_half), |r| (r.1, r.2))
    }

    /// The trunk is the narrow column the actor stands on: measured just above its root flare,
    /// followed upward run by run until the silhouette widens into a crown or forks.
    fn find(cloud: &Cloud, g: &Grid) -> Option<Self> {
        let (rt, rb) = g.row_span()?;
        let nrows = rb + 1 - rt;
        if nrows < 10 {
            return None;
        }
        let (bw, bh) = (g.bx1 - g.bx0, g.by1 - g.by0);
        let ext: Vec<f32> = (0..g.rows).map(|r| g.extent(r)).collect();
        let s = |r: usize| {
            let (lo, hi) = (r.saturating_sub(1).max(rt), (r + 1).min(rb));
            (lo..=hi).map(|k| ext[k]).sum::<f32>() / (hi + 1 - lo) as f32
        };
        let maxw = (rt..=rb).map(s).fold(0.0, f32::max);
        let flare = ((0.06 * nrows as f32).round() as usize).max(1);
        let low = rb.saturating_sub(flare).max(rt);
        let flare_y = g.cy(low) + 0.5 * g.cell;
        let base_x = median(cloud.pts.iter().filter(|p| p[1] >= g.by1 - 0.15 * bh).map(|p| p[0]))?;
        let probe = ((0.12 * nrows as f32).round() as usize).max(2);
        let tw = median(
            (low.saturating_sub(probe).max(rt)..=low)
                .filter_map(|r| g.axis_run(r, base_x))
                .map(|run| (run.1 + 1 - run.0) as f32),
        )?;
        let need = (2.2 * tw).max(0.3 * maxw);
        let crown_r = (need <= 0.95 * maxw)
            .then(|| {
                (rt..=low).rev().find(|&r| s(r) >= need && (1..=2).all(|k| r < rt + k || s(r - k) >= 0.9 * need))
            })
            .flatten()
            .filter(|&r| low > r && (low - r) as f32 >= (0.08 * nrows as f32).max(2.0));

        let Some(cr) = crown_r else {
            // No narrow trunk shows (a bush, or a crown down to the ground): the bottom middle
            // holds, and the crown is anchored just above it.
            let half = (0.06 * bw).max(g.cell);
            let crown_y = g.by1 - 0.22 * bh;
            return Some(Self {
                crown_y,
                flare_y: flare_y.max(crown_y),
                top: [base_x, crown_y],
                top_half: half,
                rows: vec![(crown_y, base_x, half), (g.by1, base_x, half)],
            });
        };
        let cap = 0.75 * tw * g.cell;
        let mut ax = base_x;
        let mut rows = Vec::new();
        for r in (cr + 1..=rb).rev() {
            let Some(run) = g.axis_run(r, ax) else { continue };
            let width = (run.1 + 1 - run.0) as f32;
            // A run much wider than the trunk is foliage or flare touching it: keep the axis.
            let mid = if width <= 1.5 * tw { 0.5 * (g.cx(run.0) + g.cx(run.1)) } else { ax };
            if r <= low {
                ax = mid;
            }
            rows.push((g.cy(r), mid, (0.5 * width * g.cell).min(cap)));
        }
        rows.reverse();
        let crown_y = g.cy(cr) + 0.5 * g.cell;
        let top_x = rows.first().map_or(base_x, |r| r.1);
        Some(Self { crown_y, flare_y, top: [top_x, crown_y], top_half: 0.5 * tw * g.cell, rows })
    }
}

fn rig_tree(cloud: &Cloud, g: &Grid, wind: Wind, leafy: bool) -> Option<Rig> {
    let trunk = Trunk::find(cloud, g)?;
    let n = cloud.pts.len();
    let bh = g.by1 - g.by0;
    let is_trunk: Vec<bool> = cloud
        .pts
        .iter()
        .zip(&cloud.rgb)
        .map(|(p, &rgb)| {
            if p[1] >= trunk.flare_y {
                true
            } else if p[1] >= trunk.crown_y {
                let (ax, half) = trunk.at(p[1]);
                (p[0] - ax).abs() <= 1.6 * half + g.cell
            } else {
                // Bark showing through the crown right over the trunk stays with the trunk.
                leafy
                    && p[1] >= trunk.crown_y - 0.15 * bh
                    && (p[0] - trunk.top[0]).abs() <= trunk.top_half + 0.5 * g.cell
                    && is_wood(rgb)
            }
        })
        .collect();
    let crown: Vec<usize> = (0..n).filter(|&i| !is_trunk[i]).collect();
    let need = ((if leafy { 0.12 } else { 0.06 }) * n as f32).max(40.0) as usize;
    if crown.len() < need {
        return None;
    }
    let (core, clusters) = crown_limbs(cloud, g.cell, &crown, trunk.top, leafy, wind)?;
    let mut names = vec!["trunk".to_string()];
    let core_id = if leafy {
        names.push("crown".into());
        1
    } else {
        0
    };
    let mut p = vec![0usize; n];
    for &i in &core {
        p[i] = core_id;
    }
    let prefix = if leafy { "leaves" } else { "branch" };
    let mut limbs = Vec::new();
    for (j, (dots, limb)) in clusters.into_iter().enumerate() {
        let id = names.len();
        names.push(format!("{prefix}_{j}"));
        for &i in &dots {
            p[i] = id;
        }
        limbs.push((id, limb));
    }
    Some(Rig { names, p, limbs })
}

fn rig_canopy(cloud: &Cloud, g: &Grid, wind: Wind) -> Option<Rig> {
    let bh = g.by1 - g.by0;
    let rows = g.row_span().map_or(0, |(a, b)| b + 1 - a);
    if rows < 8 {
        return None;
    }
    // Leaves alone hang from where their trunk meets them: the middle of their underside.
    let base_x = median(cloud.pts.iter().filter(|p| p[1] >= g.by1 - 0.12 * bh).map(|p| p[0]))?;
    let anchor = [base_x, g.by0 + 0.88 * bh];
    let all: Vec<usize> = (0..cloud.pts.len()).collect();
    let (_core, clusters) = crown_limbs(cloud, g.cell, &all, anchor, true, wind)?;
    let mut names = vec!["core".to_string()];
    let mut p = vec![0usize; cloud.pts.len()];
    let mut limbs = Vec::new();
    for (j, (dots, limb)) in clusters.into_iter().enumerate() {
        let id = names.len();
        names.push(format!("leaves_{j}"));
        for &i in &dots {
            p[i] = id;
        }
        limbs.push((id, limb));
    }
    Some(Rig { names, p, limbs })
}

/// Split a crown (leaves or bare branches) about its anchor: a fixed core round the anchor, and
/// up to four localized clusters, each a limb rooted at the anchor that bends at two joints.
fn crown_limbs(
    cloud: &Cloud,
    cell: f32,
    members: &[usize],
    anchor: Pt,
    leafy: bool,
    wind: Wind,
) -> Option<(Vec<usize>, Vec<(Vec<usize>, Limb)>)> {
    let pts = &cloud.pts;
    let dist = |i: usize| norm(sub(pts[i], anchor));
    let extent = pct(members.iter().map(|&i| dist(i)), 0.9)?;
    if extent < 3.0 * cell {
        return None;
    }
    let core_r = extent * if leafy { 0.16 } else { 0.12 };
    let (core, outer): (Vec<usize>, Vec<usize>) = members.iter().copied().partition(|&i| dist(i) < core_r);
    if outer.len() < 40 {
        return None;
    }
    // Leaf clusters all lean the same way (the whole crown's downwind sense): neighbours swinging
    // opposite ways about one anchor shear apart and open straight gaps between them.
    let lean = if leafy {
        let centre = mean_pt(outer.iter().map(|&i| pts[i]))?;
        Some(downwind(unit(sub(centre, anchor), [0.0, -1.0])))
    } else {
        None
    };
    // Direction from the anchor: 0 straight up, positive to the right.
    let phi = |i: usize| {
        let v = sub(pts[i], anchor);
        v[0].atan2(-v[1])
    };
    let phis: Vec<f32> = outer.iter().map(|&i| phi(i)).collect();
    let n = outer.len();
    let (feats, init): (Vec<Pt>, Vec<Pt>) = if leafy {
        // Leaves: compact clusters in the painting, seeded round the anchor.
        let feats: Vec<Pt> = outer.iter().map(|&i| pts[i]).collect();
        let mut k: usize = if n >= 480 {
            4
        } else if n >= 240 {
            3
        } else if n >= 90 {
            2
        } else {
            1
        };
        let spread = pct(phis.iter().copied(), 0.95)? - pct(phis.iter().copied(), 0.05)?;
        if spread < 0.2 {
            k = 1;
        } else if spread < 0.45 {
            k = k.min(2);
        }
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| phis[a].total_cmp(&phis[b]));
        let init = (0..k)
            .filter_map(|j| {
                let (lo, hi) = (j * n / k, ((j + 1) * n / k).max(j * n / k + 1));
                mean_pt(order[lo..hi.min(n)].iter().map(|&o| feats[o]))
            })
            .collect();
        (feats, init)
    } else {
        // Bare branches: one cluster per direction the wood actually takes from the fork.
        let feats = phis.iter().map(|f| [f.sin() * extent, -f.cos() * extent]).collect();
        let init = angular_modes(&phis, MAX_SWINGS).iter().map(|f| [f.sin() * extent, -f.cos() * extent]).collect();
        (feats, init)
    };
    if init.is_empty() {
        return None;
    }
    let min_size = ((0.05 * n as f32) as usize).max(12);
    let mut groups: Vec<Vec<usize>> = cluster(&feats, init, min_size)
        .into_iter()
        .map(|g| g.into_iter().map(|o| outer[o]).collect())
        .collect();
    let mean_phi = |g: &Vec<usize>| g.iter().map(|&i| phi(i)).sum::<f32>() / g.len().max(1) as f32;
    groups.sort_by(|a, b| mean_phi(a).total_cmp(&mean_phi(b)));
    groups.truncate(MAX_SWINGS);
    let limbs = groups
        .into_iter()
        .enumerate()
        .map(|(j, dots)| crown_limb(cloud, cell, &dots, anchor, lean, wind, j).map(|limb| (dots, limb)))
        .collect::<Option<Vec<_>>>()?;
    Some((core, limbs))
}

/// One crown cluster as a bending chain: rooted near the anchor, bending at mid-branch and again
/// where its leaves (or twigs) are, each joint a little later so the motion runs outward.
///
/// `lean` is `Some(crown sign)` for leaves and `None` for bare wood. Leaf clusters touch their
/// neighbours, so they share one base tempo, one swing sense and nearly one phase (no straight
/// gaps open between them); only their tips differ a little in amplitude and delay. Bare branches
/// stand apart and keep their own tempo, phase and downwind sense.
fn crown_limb(cloud: &Cloud, cell: f32, dots: &[usize], anchor: Pt, lean: Option<f32>, wind: Wind, j: usize) -> Option<Limb> {
    let leafy = lean.is_some();
    let pts = &cloud.pts;
    let centre = mean_pt(dots.iter().map(|&i| pts[i]))?;
    let u = unit(sub(centre, anchor), [0.0, -1.0]);
    let reach = pct(dots.iter().map(|&i| dot(sub(pts[i], anchor), u)), 0.92)?.max(2.0 * cell);
    let (r0, r1, r2) = if leafy { (0.1, 0.5, 0.8) } else { (0.04, 0.45, 0.75) };
    let jf = j as f32;
    // A per-cluster share in 0..1: small differences at the tips keep clusters independent.
    let h = frac(0.618 * (jf + 1.0));
    let (mut a0, mut a1, mut a2) =
        if leafy { (0.006, 0.009, 0.013 * (0.85 + 0.3 * h)) } else { (0.012, 0.016, 0.022) };
    // Bound the tip's travel to a plausible share of the painting at this wind.
    let est = (a0 * (1.0 - r0) + a1 * (1.0 - r1) + a2 * (1.0 - r2)) * reach * wind.amp;
    let cap = (if leafy { 0.006 } else { 0.012 }) * cloud.w * wind.amp.min(1.6);
    let k = wind.amp * (cap / est.max(1e-3)).min(1.0);
    let (m0, m12) = if leafy { (0.02, 0.03) } else { (0.06, 0.09) };
    a0 = (a0 * k).min(m0);
    a1 = (a1 * k).min(m12);
    a2 = (a2 * k).min(m12);
    let sign = lean.unwrap_or_else(|| downwind(u));
    let (late1, late2) = if leafy { (0.07, 0.15 + 0.04 * h) } else { (0.05, 0.11) };
    let (duration, phase) = if leafy {
        // One base tempo for the whole crown; neighbours a few hundredths of a round apart.
        (1.9 / wind.pace, frac(0.137 + 0.03 * jf))
    } else {
        // Each branch keeps its own tempo and place in its round.
        (2.8 * (0.85 + 0.3 * h) / wind.pace, frac(0.137 + 0.382 * jf))
    };
    Some(Limb {
        about: add(anchor, mul(u, r0 * reach)),
        angle: sign * a0,
        set: 0.0,
        duration,
        phase,
        power: if leafy { 0.16 } else { 0.06 },
        hinge: None,
        answers: None,
        joints: vec![
            Bend { at: add(anchor, mul(u, r1 * reach)), angle: sign * a1, set: 0.0, late: late1, soft: 0.35 * reach },
            Bend { at: add(anchor, mul(u, r2 * reach)), angle: sign * a2, set: 0.0, late: late2, soft: 0.25 * reach },
        ],
    })
}

/// Lloyd's k-means from the given seeds; clusters smaller than `min_size` are folded into their
/// neighbours. Returns the members of each cluster (indices into `feats`).
fn cluster(feats: &[Pt], mut centres: Vec<Pt>, min_size: usize) -> Vec<Vec<usize>> {
    let nearest = |centres: &[Pt], f: Pt| {
        (0..centres.len())
            .min_by(|&a, &b| norm(sub(f, centres[a])).total_cmp(&norm(sub(f, centres[b]))))
            .unwrap_or(0)
    };
    let mut assign = vec![0usize; feats.len()];
    loop {
        for _ in 0..16 {
            for (a, &f) in assign.iter_mut().zip(feats) {
                *a = nearest(&centres, f);
            }
            for (j, c) in centres.iter_mut().enumerate() {
                if let Some(m) = mean_pt(feats.iter().zip(&assign).filter(|(_, &a)| a == j).map(|(&f, _)| f)) {
                    *c = m;
                }
            }
        }
        let mut counts = vec![0usize; centres.len()];
        for &a in &assign {
            counts[a] += 1;
        }
        match (0..centres.len()).min_by_key(|&j| counts[j]) {
            Some(j) if centres.len() > 1 && counts[j] < min_size => {
                centres.remove(j);
            }
            _ => break,
        }
    }
    let mut groups = vec![Vec::new(); centres.len()];
    for (i, &a) in assign.iter().enumerate() {
        groups[a].push(i);
    }
    groups.retain(|g| !g.is_empty());
    groups
}

/// The distinct directions (radians) a crown takes from its anchor: peaks of the smoothed angle
/// histogram that a clear valley separates; the strongest `most` of them.
fn angular_modes(phis: &[f32], most: usize) -> Vec<f32> {
    const BINS: usize = 48;
    let width = TAU / BINS as f32;
    let mut hist = [0.0f32; BINS];
    for &f in phis {
        hist[(((f + PI) / width).max(0.0) as usize).min(BINS - 1)] += 1.0;
    }
    let kernel = [1.0, 2.0, 3.0, 2.0, 1.0];
    let smooth: Vec<f32> = (0..BINS)
        .map(|b| {
            kernel
                .iter()
                .enumerate()
                .filter_map(|(k, w)| (b + k).checked_sub(2).filter(|&j| j < BINS).map(|j| w * hist[j]))
                .sum::<f32>()
                / 9.0
        })
        .collect();
    let total: f32 = smooth.iter().sum();
    let at = |b: Option<usize>| b.and_then(|b| smooth.get(b).copied()).unwrap_or(0.0);
    let mut peaks: Vec<usize> = (0..BINS)
        .filter(|&b| smooth[b] > at(b.checked_sub(1)) && smooth[b] >= at(Some(b + 1)) && smooth[b] >= 0.04 * total)
        .collect();
    let mut i = 0;
    while i + 1 < peaks.len() {
        let (a, b) = (peaks[i], peaks[i + 1]);
        let valley = smooth[a..=b].iter().copied().fold(f32::MAX, f32::min);
        if valley > 0.6 * smooth[a].min(smooth[b]) {
            peaks.remove(if smooth[a] >= smooth[b] { i + 1 } else { i });
        } else {
            i += 1;
        }
    }
    peaks.sort_by(|&a, &b| smooth[b].total_cmp(&smooth[a]));
    peaks.truncate(most);
    peaks.sort_unstable();
    if peaks.is_empty() {
        return median(phis.iter().copied()).into_iter().collect();
    }
    peaks.into_iter().map(|b| -PI + (b as f32 + 0.5) * width).collect()
}

// ---------------------------------------------------------------------------------------------
// Characters: feet planted, the rest moving together.

fn rig_character(cloud: &Cloud, g: &Grid, wind: Wind) -> Option<Rig> {
    let pts = &cloud.pts;
    let n = pts.len();
    let (by0, by1) = (g.by0, g.by1);
    let (bw, bh) = (g.bx1 - g.bx0, by1 - by0);
    let (rt, rb) = g.row_span()?;
    if rb + 1 - rt < 12 || bh < 0.8 * bw {
        return None;
    }
    let y_at = |f: f32| by0 + f * bh;
    // The body's axis, from the middle of the head to the middle of the feet (it may lean).
    let x_feet = median(pts.iter().filter(|p| p[1] >= y_at(0.9)).map(|p| p[0]))?;
    let x_head = median(pts.iter().filter(|p| p[1] <= y_at(0.12)).map(|p| p[0]))?;
    let axis = |y: f32| x_head + (x_feet - x_head) * ((y - by0) / bh).clamp(0.0, 1.0);
    let width_at = |y: f32| g.axis_run(g.row(y), axis(y)).map_or(0.0, |run| g.run_width(run));
    let smooth_w = |y: f32| (width_at(y - g.cell) + width_at(y) + width_at(y + g.cell)) / 3.0;

    // Neck: the narrowest place under the head.
    let (neck_guess, neck_w) = g
        .rows_between(y_at(0.08), y_at(0.34))
        .into_iter()
        .map(|y| (y, smooth_w(y)))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    let shoulder_w = g.rows_between(neck_guess, y_at(0.45)).into_iter().map(width_at).fold(0.0, f32::max);
    let neck_y = if neck_w <= 0.85 * shoulder_w { neck_guess } else { y_at(0.17) };
    let head_w = g.rows_between(by0, neck_y).into_iter().map(width_at).fold(g.cell, f32::max);

    // Legs apart: a gap on the axis between paint on both sides, rising from near the feet.
    let gap_at = |y: f32| {
        let r = g.row(y);
        let ca = g.col(axis(y));
        let reach = (1.3 * head_w / g.cell).ceil() as usize + 1;
        !g.at(ca, r)
            && (1..=reach).any(|k| ca >= k && g.at(ca - k, r))
            && (1..=reach).any(|k| ca + k < g.cols && g.at(ca + k, r))
    };
    let lower_rows: Vec<f32> = g.rows_between(y_at(0.4), y_at(0.97)).into_iter().rev().collect();
    let first_gap = lower_rows.iter().position(|&y| y >= y_at(0.7) && gap_at(y));
    let crotch = first_gap.map(|k| {
        let bottom = lower_rows[k];
        let top = lower_rows[k..].iter().copied().take_while(|&y| gap_at(y)).last().unwrap_or(bottom);
        (top, bottom - top)
    });
    let legs_apart = crotch.is_some_and(|(_, tall)| tall >= 0.08 * bh);
    let hip_y = match crotch {
        Some((top, _)) if legs_apart => (top - 0.04 * bh).clamp(y_at(0.4), y_at(0.72)),
        _ => {
            // The waist: the lowest of the narrowest rows before a robe or legs widen.
            let band: Vec<(f32, f32)> =
                g.rows_between(y_at(0.42), y_at(0.66)).into_iter().map(|y| (y, smooth_w(y))).collect();
            let least = band.iter().map(|b| b.1).fold(f32::MAX, f32::min);
            band.iter().filter(|b| b.1 <= 1.05 * least).map(|b| b.0).fold(y_at(0.55), f32::max).min(y_at(0.66))
        }
    };
    let shoulder_y = (neck_y + 0.05 * bh).min(hip_y - 0.12 * bh).max(neck_y);
    let feet_y = by1 - 0.07 * bh;
    let hip_w = width_at(hip_y).max(g.cell);

    // Arms: paint standing off the torso, as separate runs if the drawing shows them so, else
    // well beyond the breadth the head's width gives the shoulders.
    let torso_rows = g.rows_between(shoulder_y + 0.03 * bh, hip_y);
    let side_bound = |left: bool| -> (f32, bool) {
        let edges: Vec<f32> = torso_rows
            .iter()
            .filter_map(|&y| {
                let r = g.row(y);
                let run = g.axis_run(r, axis(y))?;
                let side = g.runs(r).into_iter().any(|o| if left { o.1 < run.0 } else { o.0 > run.1 });
                side.then(|| {
                    if left {
                        axis(y) - (g.cx(run.0) - 0.5 * g.cell)
                    } else {
                        g.cx(run.1) + 0.5 * g.cell - axis(y)
                    }
                })
            })
            .collect();
        if !torso_rows.is_empty() && edges.len() as f32 >= 0.3 * torso_rows.len() as f32 {
            (median(edges).unwrap_or(0.9 * head_w), true)
        } else {
            (0.9 * head_w, false)
        }
    };
    let arm_top = shoulder_y - 0.02 * bh;
    let arm_bottom = hip_y + 0.12 * bh;
    // Below the hip only a sleeve standing apart (its own run) is arm: paint joined to the body's
    // run there is a flared robe or the legs.
    let on_body_run = |q: Pt| {
        let c = g.col(q[0]);
        g.axis_run(g.row(q[1]), axis(q[1])).is_some_and(|run| run.0 <= c && c <= run.1)
    };

    // A windblown cloak: on one side the paint joined to the body sweeps far beyond the head's
    // breadth through the mid body, while the other side keeps to the body's own width. That side
    // is cloak (rooted at its shoulder), not an arm; head, torso and planted legs stay as they are.
    let windblown: Option<(bool, f32, Vec<usize>)> = {
        let mid = g.rows_between(shoulder_y, y_at(0.8));
        // (left reach, right reach) of the body's own run where the axis lies inside it.
        let reaches: Vec<(f32, f32)> = mid
            .iter()
            .filter_map(|&y| {
                let ca = g.col(axis(y));
                let run = g.axis_run(g.row(y), axis(y)).filter(|run| run.0 <= ca && ca <= run.1)?;
                Some((axis(y) - (g.cx(run.0) - 0.5 * g.cell), g.cx(run.1) + 0.5 * g.cell - axis(y)))
            })
            .collect();
        let far = (1.6 * head_w).max(3.0 * g.cell);
        // For one side: the other side's reach on every row where this side flares.
        let flare_rows = |left: bool| -> Vec<f32> {
            reaches
                .iter()
                .map(|&(l, r)| if left { (l, r) } else { (r, l) })
                .filter(|&(s, o)| s >= far && s >= 2.0 * o)
                .map(|(_, o)| o)
                .collect()
        };
        let (fl, fr) = (flare_rows(true), flare_rows(false));
        let (left, other) = if fl.len() >= fr.len() { (true, fl) } else { (false, fr) };
        let broad = !mid.is_empty()
            && other.len() as f32 >= 0.2 * mid.len() as f32
            && other.len() as f32 * g.cell >= 0.1 * bh;
        broad
            .then(|| median(other).unwrap_or(0.5 * head_w).clamp(0.4 * head_w, 1.2 * head_w))
            .and_then(|half| {
                let s = if left { -1.0 } else { 1.0 };
                let dots: Vec<usize> = (0..n)
                    .filter(|&i| {
                        let q = pts[i];
                        q[1] >= arm_top && q[1] < feet_y && s * (q[0] - axis(q[1])) > half + 0.5 * g.cell
                    })
                    .collect();
                (dots.len() as f32 >= 0.06 * n as f32).then_some((left, half, dots))
            })
    };

    let arm_dots = |left: bool| -> Option<(Vec<usize>, f32)> {
        if windblown.as_ref().is_some_and(|w| w.0 == left) {
            return None;
        }
        let (bound, separate) = side_bound(left);
        let edge = bound + 0.25 * g.cell;
        let dots: Vec<usize> = (0..n)
            .filter(|&i| {
                let p = pts[i];
                let dx = p[0] - axis(p[1]);
                p[1] >= arm_top
                    && p[1] <= arm_bottom
                    && p[1] < feet_y
                    && (if left { -dx > edge } else { dx > edge })
                    && (p[1] <= hip_y || !on_body_run(p))
            })
            .collect();
        let reach = pct(dots.iter().map(|&i| (pts[i][0] - axis(pts[i][1])).abs() - bound), 0.9).unwrap_or(0.0);
        let enough = dots.len() as f32 >= (0.02 * n as f32).max(10.0);
        (enough && (separate || (dots.len() as f32 >= 0.04 * n as f32 && reach >= 0.4 * head_w))).then_some((dots, bound))
    };
    let arm_l = arm_dots(true);
    let arm_r = arm_dots(false);

    // A cloak or robe: the legs do not part and the body widens below the waist.
    let lower_w = median(g.rows_between(hip_y + 0.08 * bh, y_at(0.9)).into_iter().map(smooth_w)).unwrap_or(0.0);
    let flared = lower_w >= 1.08 * hip_w || lower_w >= 1.9 * head_w;
    let lower_count = pts.iter().filter(|p| p[1] > hip_y && p[1] < feet_y).count();
    let robe = windblown.is_none() && !legs_apart && flared && lower_count as f32 >= 0.06 * n as f32;
    let cloak = robe || windblown.is_some();

    // Parts. The head swings by itself only while the card has room; else it rides the torso's
    // neck joint.
    let swings_wanted = 1 + usize::from(arm_l.is_some()) + usize::from(arm_r.is_some()) + usize::from(cloak);
    let head_apart = swings_wanted < MAX_SWINGS;
    let mut names: Vec<String> = vec!["legs".into(), "torso".into()];
    let mut id = |name: &str| {
        names.push(name.into());
        names.len() - 1
    };
    let (legs, torso) = (0usize, 1usize);
    let head = if head_apart { id("head") } else { torso };
    let arm_l_id = arm_l.as_ref().map(|_| id("arm_l"));
    let arm_r_id = arm_r.as_ref().map(|_| id("arm_r"));
    let cloak_id = cloak.then(|| id("cloak"));

    let mut p = vec![legs; n];
    for (i, q) in pts.iter().enumerate() {
        p[i] = if q[1] >= feet_y {
            legs
        } else if q[1] < neck_y {
            head
        } else if q[1] <= hip_y {
            torso
        } else if robe {
            cloak_id.unwrap_or(legs)
        } else {
            legs
        };
    }
    if let (Some((_, _, dots)), Some(k)) = (&windblown, cloak_id) {
        for &i in dots {
            p[i] = k;
        }
    }
    for (arm, arm_id) in [(&arm_l, arm_l_id), (&arm_r, arm_r_id)] {
        if let (Some((dots, _)), Some(k)) = (arm, arm_id) {
            for &i in dots {
                p[i] = k;
            }
        }
    }
    let count = |k: usize| p.iter().filter(|&&q| q == k).count() as f32;
    if count(head) < 0.015 * n as f32 || count(torso) < 0.05 * n as f32 {
        return None;
    }

    // Motion: one slow breath-and-sway tempo shared by everything, each part a little later.
    let amp = wind.amp.min(1.6);
    let tempo = (3.4 / wind.pace).clamp(2.4, 5.0);
    let at_axis = |y: f32| [axis(y), y];
    let mut joints = vec![Bend {
        at: at_axis(shoulder_y),
        angle: 0.008 * amp,
        set: 0.0,
        late: 0.06,
        soft: (0.35 * (hip_y - shoulder_y)).max(g.cell),
    }];
    if !head_apart {
        joints.push(Bend { at: at_axis(neck_y), angle: 0.016 * amp, set: 0.0, late: 0.14, soft: (0.08 * bh).max(g.cell) });
    }
    let mut limbs = vec![(
        torso,
        Limb {
            about: at_axis(hip_y),
            angle: 0.005 * amp,
            set: 0.0,
            duration: tempo,
            phase: 0.0,
            power: 0.0,
            hinge: None,
            answers: None,
            joints,
        },
    )];
    if head_apart {
        limbs.push((
            head,
            Limb {
                about: at_axis(neck_y + 0.01 * bh),
                angle: (0.02 * amp).min(0.035),
                set: 0.0,
                duration: tempo,
                phase: 0.12,
                power: 0.0,
                hinge: None,
                answers: None,
                joints: Vec::new(),
            },
        ));
    }
    for (left, arm, arm_id) in [(true, &arm_l, arm_l_id), (false, &arm_r, arm_r_id)] {
        let (Some((dots, bound)), Some(k)) = (arm, arm_id) else { continue };
        let shoulder = [axis(shoulder_y) + if left { -bound } else { *bound }, shoulder_y];
        let centre = mean_pt(dots.iter().map(|&i| pts[i]))?;
        let u = unit(sub(centre, shoulder), [0.0, 1.0]);
        let reach = pct(dots.iter().map(|&i| dot(sub(pts[i], shoulder), u)), 0.92)?.max(2.0 * g.cell);
        let sign = downwind(u);
        limbs.push((
            k,
            Limb {
                about: shoulder,
                angle: sign * (0.02 * amp).min(0.04),
                set: 0.0,
                duration: tempo,
                phase: if left { 0.08 } else { 0.1 },
                power: 0.0,
                hinge: None,
                answers: None,
                joints: vec![Bend {
                    at: add(shoulder, mul(u, 0.5 * reach)),
                    angle: sign * (0.025 * amp).min(0.045),
                    set: 0.0,
                    late: 0.1,
                    soft: 0.25 * reach,
                }],
            },
        ));
    }
    if let Some(k) = cloak_id {
        let dots: Vec<usize> = (0..n).filter(|&i| p[i] == k).collect();
        // A robe hangs from the hip; a windblown cloak streams from its shoulder.
        let hip = match &windblown {
            Some((left, half, _)) => [axis(shoulder_y) + if *left { -half } else { *half }, shoulder_y],
            None => at_axis(hip_y),
        };
        let centre = mean_pt(dots.iter().map(|&i| pts[i]))?;
        let u = unit(sub(centre, hip), [0.0, 1.0]);
        let reach = pct(dots.iter().map(|&i| dot(sub(pts[i], hip), u)), 0.95)?.max(2.0 * g.cell);
        let sign = downwind(u);
        let (mut a0, mut a1, mut a2) = (0.008 * amp, 0.014 * amp, 0.022 * amp);
        let est = (a0 + a1 * 0.55 + a2 * 0.2) * reach;
        let k_cap = (0.018 * cloud.w * amp / est.max(1e-3)).min(1.0);
        a0 *= k_cap;
        a1 *= k_cap;
        a2 *= k_cap;
        limbs.push((
            k,
            Limb {
                about: hip,
                angle: sign * a0,
                set: 0.0,
                duration: (2.3 / wind.pace).clamp(1.6, 3.6),
                phase: 0.2,
                power: 0.18,
                hinge: None,
                answers: None,
                joints: vec![
                    Bend { at: add(hip, mul(u, 0.45 * reach)), angle: sign * a1, set: 0.0, late: 0.1, soft: 0.3 * reach },
                    Bend { at: add(hip, mul(u, 0.8 * reach)), angle: sign * a2, set: 0.0, late: 0.2, soft: 0.2 * reach },
                ],
            },
        ));
    }
    Some(Rig { names, p, limbs })
}

// ---------------------------------------------------------------------------------------------
// Birds and butterflies: a static body and hinged wings.

fn rig_winged(cloud: &Cloud, g: &Grid, wind: Wind, butterfly: bool) -> Option<Rig> {
    let (rt, rb) = g.row_span()?;
    if rb + 1 - rt < 8 {
        return None;
    }
    // A plain convex blob shows no wing standing off a body.
    if g.solidity() >= 0.9 {
        return None;
    }
    // A raised wing over a side-on body can mirror well enough to pass for a spread pair: look
    // for that shape first.
    rig_wing_over_body(cloud, g, wind, butterfly)
        .or_else(|| rig_wings_spread(cloud, g, wind, butterfly))
        .or_else(|| rig_wing_side(cloud, g, wind, butterfly))
}

/// Unit principal axis of `pts` about `m`, pointing right.
fn principal(pts: impl IntoIterator<Item = Pt>, m: Pt) -> Pt {
    let (mut cxx, mut cyy, mut cxy) = (0.0f32, 0.0f32, 0.0f32);
    for q in pts {
        let d = sub(q, m);
        cxx += d[0] * d[0];
        cyy += d[1] * d[1];
        cxy += d[0] * d[1];
    }
    let theta = 0.5 * (2.0 * cxy).atan2(cxx - cyy);
    let u = [theta.cos(), theta.sin()];
    if u[0] < 0.0 {
        mul(u, -1.0)
    } else {
        u
    }
}

/// Seen from the side with the wing raised: a short, wide body band at the bottom of the
/// silhouette and a tall, narrow lobe standing up off it. The wing hinges on the body's own
/// (near horizontal) line, never on the principal axis of body and wing together, which the
/// raised wing tilts toward upright.
fn rig_wing_over_body(cloud: &Cloud, g: &Grid, wind: Wind, butterfly: bool) -> Option<Rig> {
    let pts = &cloud.pts;
    let (rt, rb) = g.row_span()?;
    let nrows = rb + 1 - rt;
    let ext: Vec<f32> = (rt..=rb).map(|r| g.extent(r)).collect();
    let widest = ext.iter().copied().fold(0.0, f32::max);
    if nrows < 8 || widest < 4.0 {
        return None;
    }
    // The widest row (`max_by` keeps the last, lowest, of equals) and the wide band round it.
    let k = (0..nrows).max_by(|&a, &b| ext[a].total_cmp(&ext[b]))?;
    let wide = |k: usize| ext[k] >= 0.5 * widest;
    let (mut top, mut bot) = (k, k);
    while top > 0 && wide(top - 1) {
        top -= 1;
    }
    while bot + 1 < nrows && wide(bot + 1) {
        bot += 1;
    }
    let band = bot + 1 - top;
    // The band is low, short and lies flat (much wider than tall).
    if (top as f32) < 0.4 * nrows as f32 || band as f32 > 0.4 * nrows as f32 || widest < 2.5 * band as f32 {
        return None;
    }
    // Above it one tall lobe: painted on nearly every row and far narrower than the body.
    let above = &ext[..top];
    if (above.iter().filter(|&&e| e > 0.0).count() as f32) < 0.85 * top as f32
        || above.iter().any(|&e| e > 0.6 * widest)
    {
        return None;
    }
    let band_y = g.cy(rt + top) - 0.5 * g.cell;
    let body: Vec<Pt> = pts.iter().copied().filter(|q| q[1] >= band_y).collect();
    let m = mean_pt(body.iter().copied())?;
    let u = principal(body.iter().copied(), m);
    let u = if u[1].abs() <= 0.35 { u } else { [1.0, 0.0] };
    let nrm = [-u[1], u[0]];
    let lobe = mean_pt(pts.iter().copied().filter(|q| q[1] < band_y))?;
    let side = if dot(sub(lobe, m), nrm) >= 0.0 { 1.0 } else { -1.0 };
    // The wing begins at the body's upper edge on the lobe's side.
    let r0 = pct(body.iter().map(|&q| dot(sub(q, m), nrm) * side).filter(|&v| v > 0.0), 0.85)?;
    wing_on_line(cloud, g, wind, butterfly, m, u, side, r0)
}

/// Wing beat parameters: (root angle, joints as (share of span, angle, set, late, soft share)),
/// duration, power, answers.
struct Beat {
    angle: f32,
    joints: &'static [(f32, f32, f32, f32, f32)],
    duration: f32,
    power: f32,
    answers: f32,
}

fn beat(butterfly: bool, wind: Wind) -> Beat {
    let lift = (0.92 + 0.08 * wind.amp).min(1.06);
    let tempo = 0.95 + 0.05 * wind.pace;
    if butterfly {
        Beat { angle: 0.9 * lift, joints: &[(0.6, 0.14, 0.0, 0.06, 0.2)], duration: 0.42 / tempo, power: 0.12, answers: 0.018 }
    } else {
        Beat {
            angle: 0.52 * lift,
            joints: &[(0.45, 0.26, 0.05, 0.12, 0.12), (0.78, 0.2, 0.04, 0.2, 0.1)],
            duration: 0.85 / tempo,
            power: 0.28,
            answers: 0.012,
        }
    }
}

/// Seen from the front or above: a mirror-symmetric silhouette, a narrow body on the mirror line,
/// a wing each side hinged on it.
fn rig_wings_spread(cloud: &Cloud, g: &Grid, wind: Wind, butterfly: bool) -> Option<Rig> {
    let pts = &cloud.pts;
    let n = pts.len();
    let bw = g.bx1 - g.bx0;
    let held: Vec<(usize, usize)> =
        (0..g.rows).flat_map(|r| (0..g.cols).map(move |c| (c, r))).filter(|&(c, r)| g.at(c, r)).collect();
    if held.len() < 30 {
        return None;
    }
    let cmin = held.iter().map(|h| h.0).min()?;
    let cmax = held.iter().map(|h| h.0).max()?;
    let span = (cmax - cmin) as f32;
    // Mirror line in half-cells: column `a2 / 2`.
    let lo = (2.0 * cmin as f32 + 0.6 * span) as usize;
    let hi = (2.0 * cmin as f32 + 1.4 * span) as usize;
    let (mut best, mut best_iou) = (lo, 0.0f32);
    for a2 in lo..=hi {
        let matched = held
            .iter()
            .filter(|&&(c, r)| a2.checked_sub(c).is_some_and(|m| m < g.cols && g.at(m, r)))
            .count();
        let iou = matched as f32 / held.len() as f32;
        if iou > best_iou {
            (best, best_iou) = (a2, iou);
        }
    }
    if best_iou < 0.62 {
        return None;
    }
    let x_s = g.x0 + (best as f32 / 2.0 + 0.5) * g.cell;
    // Body breadth: the narrow rows the mirror line crosses (head, thorax, tail), never less than a
    // slender body for the kind.
    let prior = (if butterfly { 0.05 } else { 0.09 }) * bw;
    let narrow: Vec<f32> = (0..g.rows)
        .filter_map(|r| g.axis_run(r, x_s).filter(|run| g.run_width(*run) <= 0.3 * bw))
        .map(|run| g.run_width(run))
        .collect();
    let body_half = median(narrow).map_or(prior, |w| 0.5 * w).max(0.6 * prior).clamp(0.6 * g.cell, 0.2 * bw);
    let left: Vec<usize> = (0..n).filter(|&i| pts[i][0] < x_s - body_half).collect();
    let right: Vec<usize> = (0..n).filter(|&i| pts[i][0] > x_s + body_half).collect();
    let least = 0.1 * n as f32;
    if (left.len() as f32) < least || (right.len() as f32) < least {
        return None;
    }
    // Wings of one animal are near a match in size.
    if (left.len().min(right.len()) as f32) < 0.4 * left.len().max(right.len()) as f32 {
        return None;
    }
    let b = beat(butterfly, wind);
    let wing = |dots: &[usize], out: f32, answers: Option<f32>| -> Option<Limb> {
        let root_x = x_s + out * body_half;
        let along = |i: usize| (pts[i][0] - root_x) * out;
        let reach = pct(dots.iter().map(|&i| along(i)), 0.95)?;
        if reach < 2.0 * g.cell {
            return None;
        }
        let all_y = median(dots.iter().map(|&i| pts[i][1]))?;
        let tol = (0.08 * reach).max(g.cell);
        let strip_y = |d: f32| median(dots.iter().filter(|&&i| (along(i) - d).abs() <= tol).map(|&i| pts[i][1])).unwrap_or(all_y);
        let s = -out; // left wing turns positive, right negative: both lift together.
        Some(Limb {
            about: [root_x, strip_y(0.05 * reach)],
            angle: s * b.angle,
            set: 0.0,
            duration: b.duration,
            phase: 0.0,
            power: b.power,
            hinge: Some([0.0, 1.0]),
            answers,
            joints: b
                .joints
                .iter()
                .map(|&(share, angle, set, late, soft)| Bend {
                    at: [root_x + out * share * reach, strip_y(share * reach)],
                    angle: s * angle,
                    set: s * set,
                    late,
                    soft: soft * reach,
                })
                .collect(),
        })
    };
    let wing_l = wing(&left, -1.0, Some(b.answers))?;
    let wing_r = wing(&right, 1.0, None)?;
    let mut p = vec![0usize; n];
    for &i in &left {
        p[i] = 1;
    }
    for &i in &right {
        p[i] = 2;
    }
    Some(Rig { names: vec!["body".into(), "wing_l".into(), "wing_r".into()], p, limbs: vec![(1, wing_l), (2, wing_r)] })
}

/// Seen from the side: the body lies along the principal axis, and the wing is the lobe standing
/// off one side of it, hinged on the body's line.
fn rig_wing_side(cloud: &Cloud, g: &Grid, wind: Wind, butterfly: bool) -> Option<Rig> {
    let pts = &cloud.pts;
    let m = mean_pt(pts.iter().copied())?;
    let u = principal(pts.iter().copied(), m);
    let nrm = [-u[1], u[0]];
    let t: Vec<f32> = pts.iter().map(|&q| dot(sub(q, m), nrm)).collect();
    let far_pos = pct(t.iter().copied().filter(|&v| v > 0.0), 0.9)?;
    let far_neg = pct(t.iter().copied().filter(|&v| v < 0.0).map(|v| -v), 0.9)?;
    let (side, far_w, far_o) = if far_pos >= far_neg { (1.0, far_pos, far_neg) } else { (-1.0, far_neg, far_pos) };
    if far_w < 1.5 * far_o {
        return None;
    }
    wing_on_line(cloud, g, wind, butterfly, m, u, side, 0.85 * far_o)
}

/// One wing on a body line through `m` along `u`: everything further than `r0` from it on `side`
/// of its normal is wing, hinged on that line, its joints out along the wing.
#[allow(clippy::too_many_arguments)]
fn wing_on_line(cloud: &Cloud, g: &Grid, wind: Wind, butterfly: bool, m: Pt, u: Pt, side: f32, r0: f32) -> Option<Rig> {
    let pts = &cloud.pts;
    let n = pts.len();
    let nrm = [-u[1], u[0]];
    let t: Vec<f32> = pts.iter().map(|&q| dot(sub(q, m), nrm)).collect();
    let wing: Vec<usize> = (0..n).filter(|&i| t[i] * side > r0).collect();
    let share = wing.len() as f32 / n as f32;
    if !(0.12..=0.75).contains(&share) {
        return None;
    }
    let out = mul(nrm, side);
    let s_of = |i: usize| dot(sub(pts[i], m), u);
    let s_med = median(wing.iter().map(|&i| s_of(i)))?;
    let reach = pct(wing.iter().map(|&i| t[i] * side - r0), 0.95)?;
    if reach < 2.0 * g.cell {
        return None;
    }
    let tol = (0.08 * reach).max(g.cell);
    let place = |d: f32| {
        let along =
            median(wing.iter().filter(|&&i| (t[i] * side - r0 - d).abs() <= tol).map(|&i| s_of(i))).unwrap_or(s_med);
        add(add(m, mul(u, along)), mul(out, r0 + d))
    };
    let b = beat(butterfly, wind);
    let limb = Limb {
        about: place(0.05 * reach),
        angle: b.angle,
        set: 0.0,
        duration: b.duration,
        phase: 0.0,
        power: b.power,
        hinge: Some(u),
        answers: Some(b.answers),
        joints: b
            .joints
            .iter()
            .map(|&(share, angle, set, late, soft)| Bend { at: place(share * reach), angle, set, late, soft: soft * reach })
            .collect(),
    };
    let mut p = vec![0usize; n];
    for &i in &wing {
        p[i] = 1;
    }
    Some(Rig { names: vec!["body".into(), "wing".into()], p, limbs: vec![(1, limb)] })
}

// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic `image_to_brushwork_painting`-shaped painting: a jittered lattice of samples
    /// wherever `paint` says a colour, in a `w`×`h` frame.
    fn painting(w: f32, h: f32, step: f32, paint: impl Fn(f32, f32) -> Option<usize>) -> Value {
        let (mut xs, mut ys, mut cs) = (Vec::new(), Vec::new(), Vec::new());
        let mut seed: u32 = 0x811c_9dc5;
        let mut jitter = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 16) as f32 / 65535.0 - 0.5) * 0.8 * step
        };
        let mut y = 2.0;
        while y < h - 2.0 {
            let mut x = 2.0;
            while x < w - 2.0 {
                let (jx, jy) = (jitter(), jitter());
                if let Some(c) = paint(x, y) {
                    xs.push((x + jx).clamp(2.0, w - 2.0).round() as u32);
                    ys.push((y + jy).clamp(2.0, h - 2.0).round() as u32);
                    cs.push(c);
                }
                x += step;
            }
            y += step;
        }
        let n = xs.len();
        json!({
            "picture": "test", "width": w as u32, "height": h as u32, "painted": 0.48,
            "palette": ["#3b2a1a", "#2f6b2a", "#7fb04a", "#c9a37a", "#5a3d8a", "#e0d0b0"],
            "x": xs, "y": ys, "c": cs, "a": vec![0; n], "w": vec![16; n], "rl": vec![12; n],
        })
    }

    fn in_ellipse(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> bool {
        ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) <= 1.0
    }
    fn in_rect(x: f32, y: f32, x0: f32, x1: f32, y0: f32, y1: f32) -> bool {
        x >= x0 && x <= x1 && y >= y0 && y <= y1
    }
    fn near_segment(x: f32, y: f32, a: Pt, b: Pt, r: f32) -> bool {
        let ab = sub(b, a);
        let t = (dot(sub([x, y], a), ab) / dot(ab, ab)).clamp(0.0, 1.0);
        norm(sub([x, y], add(a, mul(ab, t)))) <= r
    }

    /// Oak: trunk and a round crown, in the LEFT third of a 640×480 frame.
    fn oak() -> Value {
        painting(640.0, 480.0, 4.0, |x, y| {
            if in_ellipse(x, y, 154.0, 190.0, 120.0, 115.0) {
                Some(1)
            } else if in_rect(x, y, 140.0, 168.0, 290.0, 440.0) {
                Some(0)
            } else {
                None
            }
        })
    }

    fn parts(p: &Value) -> Vec<String> {
        p["parts"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
    }
    fn part_of(p: &Value, i: usize) -> String {
        parts(p)[p["p"][i].as_u64().unwrap() as usize].clone()
    }
    fn dots(p: &Value) -> Vec<Pt> {
        let xs = p["x"].as_array().unwrap();
        let ys = p["y"].as_array().unwrap();
        xs.iter().zip(ys).map(|(x, y)| [x.as_f64().unwrap() as f32, y.as_f64().unwrap() as f32]).collect()
    }
    fn f(v: &Value) -> f32 {
        v.as_f64().unwrap() as f32
    }
    fn swing_of<'a>(swings: &'a [Value], part: &str) -> Option<&'a Value> {
        swings.iter().find(|s| s["part"] == part)
    }

    /// Every rule said.js enforces on a swing, the card's swing limit, and sane amplitudes.
    fn assert_playable(painting: &Value, swings: &[Value]) {
        let names = parts(painting);
        let n = painting["x"].as_array().unwrap().len();
        let p = painting["p"].as_array().unwrap();
        assert_eq!(p.len(), n, "one part per dot");
        assert!(p.iter().all(|k| (k.as_u64().unwrap() as usize) < names.len()), "p indexes parts");
        assert!(!swings.is_empty() && swings.len() <= MAX_SWINGS, "1..=4 swings, got {}", swings.len());
        let mut seen = Vec::new();
        for s in swings {
            let part = s["part"].as_str().expect("every swing names its part");
            assert!(names.iter().any(|n| n == part), "swing part {part} is a painting part");
            assert!(!seen.contains(&part), "a part swings once");
            seen.push(part);
            let about = s["about"].as_array().unwrap();
            assert_eq!(about.len(), 2);
            assert!(about.iter().all(|v| f(v).is_finite() && f(v).abs() <= 1.5));
            assert!(f(&s["angle"]).is_finite() && f(&s["duration"]) > 0.0);
            assert!((0.0..1.0).contains(&f(&s["phase"])));
            if let Some(power) = s.get("power") {
                assert!(f(power) > -1.0 && f(power) < 1.0);
            }
            assert!(s.get("lag").is_none() && s.get("axis").is_none(), "boned swings carry no lag/axis");
            if let Some(h) = s.get("hinge") {
                let h = h.as_array().unwrap();
                assert!(f(&h[0]).hypot(f(&h[1])) > 0.5, "hinge is a line");
            }
            let joints = s.get("joints").and_then(Value::as_array).cloned().unwrap_or_default();
            assert!(joints.len() <= MAX_JOINTS);
            let mut total = f(&s["angle"]).abs();
            for j in &joints {
                assert_eq!(j["about"].as_array().unwrap().len(), 2);
                assert!(f(&j["soft"]) > 0.0 && f(&j["late"]).is_finite() && f(&j["set"]).is_finite());
                total += f(&j["angle"]).abs();
            }
            let limit = if s.get("hinge").is_some() { 1.3 } else { 0.25 };
            assert!(total <= limit, "bounded amplitude {total} (radians)");
        }
    }

    fn rig(kind: &str, mut p: Value, wind: f32) -> (Value, Vec<Value>) {
        let swings = rig_painting(kind, &mut p, wind).unwrap_or_else(|| panic!("{kind} should rig"));
        assert_playable(&p, &swings);
        (p, swings)
    }

    #[test]
    fn tree_rig_fixes_the_offset_trunk_and_rustles_leaf_clusters_on_chains() {
        let before = oak();
        let (p, swings) = rig("tree", before.clone(), 1.0);
        // The brushstroke samples are kept exactly as painted.
        for key in ["x", "y", "c", "a", "w", "rl", "palette", "width", "height"] {
            assert_eq!(p[key], before[key], "{key} untouched");
        }
        let names = parts(&p);
        assert_eq!(names[0], "trunk");
        assert!(swing_of(&swings, "trunk").is_none(), "the trunk is fixed");
        let leaves: Vec<&Value> = swings.iter().filter(|s| s["part"].as_str().unwrap().starts_with("leaves_")).collect();
        assert!(leaves.len() >= 2 && leaves.len() <= 4, "localized leaf clusters: {}", leaves.len());
        assert_eq!(leaves.len(), swings.len(), "only leaf clusters swing");
        // Trunk samples (well below the crown) belong to the trunk.
        for (i, d) in dots(&p).iter().enumerate() {
            if in_rect(d[0], d[1], 142.0, 166.0, 330.0, 438.0) {
                assert_eq!(part_of(&p, i), "trunk", "dot {i} at {d:?}");
            }
        }
        // Pivots follow the actual silhouette (left third), not the canvas middle.
        let trunk_x = 154.0 / 640.0 - 0.5;
        for s in &leaves {
            let about = s["about"].as_array().unwrap();
            assert!(f(&about[0]) < -0.05, "pivot in the left of the frame: {about:?}");
            let joints = s["joints"].as_array().unwrap();
            assert_eq!(joints.len(), 2, "branch elbow + leaf cluster joint");
            // Joints run outward from the root, each later than the last.
            let root = [f(&about[0]), f(&about[1])];
            let j1 = [f(&joints[0]["about"][0]), f(&joints[0]["about"][1])];
            let j2 = [f(&joints[1]["about"][0]), f(&joints[1]["about"][1])];
            let anchor = [trunk_x, root[1]];
            assert!(norm(sub(j2, anchor)) > norm(sub(j1, anchor)) && norm(sub(j1, anchor)) > norm(sub(root, anchor)));
            assert!(f(&joints[1]["late"]) > f(&joints[0]["late"]));
        }
        // The crown is anchored at the trunk's top, near the trunk's axis.
        let roots_x: Vec<f32> = leaves.iter().map(|s| f(&s["about"][0])).collect();
        let mean_x = roots_x.iter().sum::<f32>() / roots_x.len() as f32;
        assert!((mean_x - trunk_x).abs() < 0.08, "roots cluster round the trunk: {mean_x} vs {trunk_x}");
        // Clusters rustle independently: no two share both tempo and phase.
        for (a, s) in leaves.iter().enumerate() {
            for t in &leaves[a + 1..] {
                assert!(s["phase"] != t["phase"] || s["duration"] != t["duration"]);
            }
        }
        // Leaf parts are localized: each cluster's dots sit on one side more than the other.
        let pts = dots(&p);
        let centroid = |name: &str| {
            mean_pt(pts.iter().enumerate().filter(|(i, _)| part_of(&p, *i) == name).map(|(_, d)| *d)).unwrap()
        };
        let first = centroid(leaves[0]["part"].as_str().unwrap());
        let last = centroid(leaves[leaves.len() - 1]["part"].as_str().unwrap());
        assert!(first[0] < last[0] - 40.0, "clusters ordered left to right and apart");
    }

    #[test]
    fn wind_scales_amplitude_and_tempo_within_bounds() {
        let (_, calm) = rig("tree", oak(), 0.3);
        let (_, gale) = rig("tree", oak(), 2.4);
        let peak = |s: &[Value]| {
            s.iter()
                .flat_map(|w| {
                    std::iter::once(f(&w["angle"]).abs())
                        .chain(w["joints"].as_array().unwrap().iter().map(|j| f(&j["angle"]).abs()))
                })
                .fold(0.0, f32::max)
        };
        let quickest = |s: &[Value]| s.iter().map(|w| f(&w["duration"])).fold(f32::MAX, f32::min);
        assert!(peak(&gale) > 1.5 * peak(&calm), "gale {} vs calm {}", peak(&gale), peak(&calm));
        assert!(quickest(&gale) < quickest(&calm));
        assert!(peak(&gale) <= 0.09, "even a gale stays plausible: {}", peak(&gale));
        // Non-finite wind falls back to nominal rather than failing.
        assert!(rig_painting("tree", &mut oak(), f32::NAN).is_some());
    }

    #[test]
    fn bare_trunk_rig_keeps_trunk_fixed_and_swings_each_branch() {
        let fork = [410.0, 262.0];
        let tips = [[330.0, 120.0], [415.0, 80.0], [500.0, 130.0]];
        let p0 = painting(640.0, 480.0, 3.0, |x, y| {
            if in_rect(x, y, 400.0, 420.0, 255.0, 460.0) || tips.iter().any(|&t| near_segment(x, y, fork, t, 6.0)) {
                Some(0)
            } else {
                None
            }
        });
        let (p, swings) = rig("trunk", p0, 1.0);
        assert_eq!(parts(&p)[0], "trunk");
        assert!(swing_of(&swings, "trunk").is_none());
        assert_eq!(swings.len(), 3, "one swing per branch: {swings:#?}");
        let pts = dots(&p);
        for (i, d) in pts.iter().enumerate() {
            if d[1] > 300.0 {
                assert_eq!(part_of(&p, i), "trunk", "low trunk dot {d:?}");
            }
        }
        // Each branch's tip samples belong to one branch part, and different tips to different ones.
        let tip_part = |t: Pt| {
            let i = (0..pts.len()).min_by(|&a, &b| norm(sub(pts[a], t)).total_cmp(&norm(sub(pts[b], t)))).unwrap();
            part_of(&p, i)
        };
        let tp: Vec<String> = tips.iter().map(|&t| tip_part(t)).collect();
        assert!(tp.iter().all(|n| n.starts_with("branch_")), "{tp:?}");
        assert!(tp[0] != tp[1] && tp[1] != tp[2] && tp[0] != tp[2], "{tp:?}");
        // Branch roots sit at the fork, right of centre where the tree stands.
        for s in &swings {
            let about = [f(&s["about"][0]), f(&s["about"][1])];
            assert!((about[0] - (410.0 / 640.0 - 0.5)).abs() < 0.06, "root at the fork: {about:?}");
            assert_eq!(s["joints"].as_array().unwrap().len(), 2);
            assert!(f(&s["angle"]).abs() < 0.03, "bare wood sways stiffly");
        }
    }

    #[test]
    fn canopy_rig_anchors_at_its_underside_with_a_fixed_core() {
        let p0 = painting(640.0, 400.0, 4.0, |x, y| in_ellipse(x, y, 450.0, 200.0, 140.0, 90.0).then_some(2));
        let (p, swings) = rig("canopy", p0, 1.0);
        let names = parts(&p);
        assert_eq!(names[0], "core");
        assert!(swing_of(&swings, "core").is_none());
        assert!(swings.len() >= 2);
        for s in &swings {
            let about = [f(&s["about"][0]), f(&s["about"][1])];
            assert!(about[0] > 0.1 && about[0] < 0.3, "pivot under the canopy (right of centre): {about:?}");
            assert!(about[1] > 0.0, "rooted low on the canopy: {about:?}");
            assert!(s["part"].as_str().unwrap().starts_with("leaves_"));
        }
        let pts = dots(&p);
        let core_dot = (0..pts.len()).min_by(|&a, &b| norm(sub(pts[a], [450.0, 270.0])).total_cmp(&norm(sub(pts[b], [450.0, 270.0])))).unwrap();
        assert_eq!(part_of(&p, core_dot), "core");
    }

    /// A traveler in the left half of a 640×640 frame.
    fn traveler(robe: bool) -> Value {
        painting(640.0, 640.0, 3.0, move |x, y| {
            let head = in_ellipse(x, y, 180.0, 120.0, 26.0, 26.0);
            let neck = in_rect(x, y, 172.0, 188.0, 140.0, 160.0);
            let torso = in_rect(x, y, 150.0, 210.0, 158.0, 300.0);
            let arms = in_rect(x, y, 120.0, 136.0, 165.0, 305.0) || in_rect(x, y, 224.0, 240.0, 165.0, 305.0);
            let lower = if robe {
                let t = ((y - 300.0) / 160.0).clamp(0.0, 1.0);
                y >= 300.0 && y <= 460.0 && (x - 180.0).abs() <= 30.0 + 45.0 * t
            } else {
                in_rect(x, y, 150.0, 171.0, 300.0, 460.0) || in_rect(x, y, 189.0, 210.0, 300.0, 460.0)
            };
            (head || neck || torso || arms || lower).then_some(if head { 5 } else { 4 })
        })
    }

    #[test]
    fn character_rig_plants_the_feet_and_moves_torso_head_and_arms_together() {
        let (p, swings) = rig("character", traveler(false), 1.0);
        let names = parts(&p);
        for want in ["legs", "torso", "head", "arm_l", "arm_r"] {
            assert!(names.iter().any(|n| n == want), "{want} in {names:?}");
        }
        assert!(!names.iter().any(|n| n == "cloak"), "parted legs are not a cloak");
        assert!(swing_of(&swings, "legs").is_none(), "anchored at the feet");
        assert_eq!(swings.len(), 4);
        let pts = dots(&p);
        for (i, d) in pts.iter().enumerate() {
            let want = if d[1] < 108.0 {
                Some("head")
            } else if d[1] > 330.0 {
                Some("legs")
            } else if d[1] > 180.0 && d[1] < 290.0 && d[0] < 138.0 {
                Some("arm_l")
            } else if d[1] > 180.0 && d[1] < 290.0 && d[0] > 222.0 {
                Some("arm_r")
            } else if d[1] > 175.0 && d[1] < 280.0 && (d[0] - 180.0).abs() < 25.0 {
                Some("torso")
            } else {
                None
            };
            if let Some(want) = want {
                assert_eq!(part_of(&p, i), want, "dot {i} at {d:?}");
            }
        }
        let torso = swing_of(&swings, "torso").unwrap();
        let hip = [f(&torso["about"][0]), f(&torso["about"][1])];
        assert!((hip[0] - (180.0 / 640.0 - 0.5)).abs() < 0.03, "hip on the body axis: {hip:?}");
        assert!(hip[1] > (240.0 - 320.0) / 640.0 && hip[1] < (310.0 - 320.0) / 640.0, "hip height: {hip:?}");
        // Torso bends at the chest, upward from the hip.
        let chest = &torso["joints"][0]["about"];
        assert!(f(&chest[1]) < hip[1]);
        // Subtle and coordinated: one tempo, small angles, arms on their shoulders either side.
        let tempo = &torso["duration"];
        for s in &swings {
            assert_eq!(&s["duration"], tempo, "shared tempo");
            assert!(f(&s["angle"]).abs() <= 0.04);
        }
        let al = f(&swing_of(&swings, "arm_l").unwrap()["about"][0]);
        let ar = f(&swing_of(&swings, "arm_r").unwrap()["about"][0]);
        assert!(al < hip[0] && ar > hip[0], "shoulders either side of the axis: {al} {hip:?} {ar}");
        let head = swing_of(&swings, "head").unwrap();
        assert!(f(&head["about"][1]) < hip[1] && f(&head["phase"]) > 0.0, "head nods a little after");
    }

    #[test]
    fn robed_character_gets_a_cloak_and_folds_the_head_into_the_torso_chain() {
        let (p, swings) = rig("character", traveler(true), 1.2);
        let names = parts(&p);
        assert!(names.iter().any(|n| n == "cloak"), "{names:?}");
        assert!(!names.iter().any(|n| n == "head"), "four swings at most: the head rides the neck joint");
        assert_eq!(swings.len(), 4);
        let torso = swing_of(&swings, "torso").unwrap();
        assert_eq!(torso["joints"].as_array().unwrap().len(), 2, "chest + neck joints");
        let cloak = swing_of(&swings, "cloak").unwrap();
        assert_eq!(cloak["joints"].as_array().unwrap().len(), 2);
        assert!(f(&cloak["angle"]) < 0.0, "hanging cloth trails downwind");
        let pts = dots(&p);
        for (i, d) in pts.iter().enumerate() {
            if d[1] > 330.0 && d[1] < 420.0 {
                assert_eq!(part_of(&p, i), "cloak", "hem dot {d:?}");
            }
            if d[1] > 452.0 {
                assert_eq!(part_of(&p, i), "legs", "feet stay planted {d:?}");
            }
        }
    }

    /// A hillside traveler: parted, planted legs, a separate left arm, and a cloak joined to the
    /// right of the torso that sweeps far out to the right through the mid body, legs showing
    /// beneath it.
    fn windblown_traveler() -> Value {
        painting(640.0, 640.0, 3.0, |x, y| {
            let head = in_ellipse(x, y, 180.0, 120.0, 26.0, 26.0);
            let neck = in_rect(x, y, 172.0, 188.0, 140.0, 160.0);
            let torso = in_rect(x, y, 150.0, 210.0, 158.0, 300.0);
            let arm = in_rect(x, y, 120.0, 136.0, 165.0, 305.0);
            let legs = in_rect(x, y, 150.0, 171.0, 300.0, 460.0) || in_rect(x, y, 189.0, 210.0, 300.0, 460.0);
            let t = ((y - 165.0) / 195.0).clamp(0.0, 1.0);
            let cloak = (165.0..=360.0).contains(&y) && x >= 205.0 && x <= 205.0 + 30.0 + 110.0 * t;
            (head || neck || torso || arm || legs || cloak).then_some(if head { 5 } else if cloak { 4 } else { 3 })
        })
    }

    #[test]
    fn windblown_cloak_is_a_cloak_from_the_shoulder_not_an_arm() {
        let (p, swings) = rig("character", windblown_traveler(), 1.0);
        let names = parts(&p);
        for want in ["legs", "torso", "head", "arm_l", "cloak"] {
            assert!(names.iter().any(|n| n == want), "{want} in {names:?}");
        }
        assert!(!names.iter().any(|n| n == "arm_r"), "the flare is a cloak, not an arm: {names:?}");
        assert!(swing_of(&swings, "legs").is_none(), "anchored at the feet");
        let pts = dots(&p);
        for (i, d) in pts.iter().enumerate() {
            let want = if d[1] < 108.0 {
                Some("head")
            } else if d[1] > 380.0 {
                Some("legs")
            } else if d[0] > 260.0 && d[1] > 200.0 && d[1] < 355.0 {
                Some("cloak")
            } else if d[0] < 138.0 && d[1] > 180.0 && d[1] < 290.0 {
                Some("arm_l")
            } else if (d[0] - 180.0).abs() < 20.0 && d[1] > 180.0 && d[1] < 270.0 {
                Some("torso")
            } else {
                None
            };
            if let Some(want) = want {
                assert_eq!(part_of(&p, i), want, "dot {i} at {d:?}");
            }
        }
        // The cloak's chain is rooted at its shoulder, right of the axis and above the hip, and
        // streams out along two joints.
        let torso = swing_of(&swings, "torso").unwrap();
        let hip = [f(&torso["about"][0]), f(&torso["about"][1])];
        let cloak = swing_of(&swings, "cloak").unwrap();
        let root = [f(&cloak["about"][0]), f(&cloak["about"][1])];
        assert!(root[0] > hip[0] && root[1] < hip[1], "cloak rooted at the right shoulder: {root:?} vs hip {hip:?}");
        assert!(root[1] < (220.0 - 320.0) / 640.0, "shoulder height: {root:?}");
        assert_eq!(cloak["joints"].as_array().unwrap().len(), 2);
    }

    /// Butterfly from above, right of centre in a 640×480 frame.
    fn butterfly() -> Value {
        let cx = 420.0;
        painting(640.0, 480.0, 3.0, move |x, y| {
            let mx = cx - (x - cx).abs(); // fold onto the left half
            let body = in_ellipse(x, y, cx, 240.0, 7.0, 62.0);
            let fore = in_ellipse(mx, y, cx - 62.0, 205.0, 56.0, 48.0);
            let hind = in_ellipse(mx, y, cx - 45.0, 280.0, 40.0, 34.0);
            if body {
                Some(0)
            } else if fore || hind {
                Some(4)
            } else {
                None
            }
        })
    }

    #[test]
    fn butterfly_rig_hinges_mirrored_wings_on_a_still_body() {
        let (p, swings) = rig("butterfly", butterfly(), 1.0);
        assert_eq!(parts(&p), ["body", "wing_l", "wing_r"]);
        let l = swing_of(&swings, "wing_l").unwrap();
        let r = swing_of(&swings, "wing_r").unwrap();
        assert_eq!(l["hinge"], json!([0.0, 1.0]));
        assert_eq!(r["hinge"], json!([0.0, 1.0]));
        assert!(f(&l["angle"]) > 0.5 && f(&r["angle"]) < -0.5, "wide mirrored flaps");
        assert!((f(&l["angle"]) + f(&r["angle"])).abs() < 1e-6);
        assert_eq!(l["duration"], r["duration"]);
        assert_eq!(l["phase"], r["phase"]);
        assert!(l.get("answers").is_some() && r.get("answers").is_none(), "body bobs once per beat");
        // Wing roots hug the body on the mirror line, right of centre.
        let axis = 420.0 / 640.0 - 0.5;
        let (lx, rx) = (f(&l["about"][0]), f(&r["about"][0]));
        assert!(lx < axis && rx > axis && axis - lx < 0.03 && rx - axis < 0.03, "{lx} {axis} {rx}");
        // Joints lie out along each wing.
        assert!(f(&l["joints"][0]["about"][0]) < lx && f(&r["joints"][0]["about"][0]) > rx);
        let pts = dots(&p);
        for (i, d) in pts.iter().enumerate() {
            if (d[0] - 420.0).abs() <= 2.0 && (d[1] - 240.0).abs() < 50.0 {
                assert_eq!(part_of(&p, i), "body");
            }
            if d[0] < 380.0 {
                assert_eq!(part_of(&p, i), "wing_l");
            }
            if d[0] > 460.0 {
                assert_eq!(part_of(&p, i), "wing_r");
            }
        }
    }

    #[test]
    fn side_view_bird_hinges_its_wing_on_the_body_line() {
        let p0 = painting(640.0, 480.0, 3.0, |x, y| {
            let body = in_ellipse(x, y, 260.0, 320.0, 95.0, 24.0);
            let wing = near_segment(x, y, [250.0, 305.0], [300.0, 180.0], 22.0)
                || near_segment(x, y, [230.0, 305.0], [280.0, 190.0], 18.0);
            (body || wing).then_some(if body { 3 } else { 5 })
        });
        let (p, swings) = rig("bird", p0, 1.0);
        assert_eq!(parts(&p), ["body", "wing"]);
        assert_eq!(swings.len(), 1);
        let s = &swings[0];
        let hinge = s["hinge"].as_array().unwrap();
        assert!(f(&hinge[0]).abs() > 0.8, "hinge along the body: {hinge:?}");
        assert_eq!(s["joints"].as_array().unwrap().len(), 2, "bird wing bends at elbow and wrist");
        let pts = dots(&p);
        for (i, d) in pts.iter().enumerate() {
            if d[1] < 230.0 {
                assert_eq!(part_of(&p, i), "wing", "{d:?}");
            }
            if d[1] > 330.0 {
                assert_eq!(part_of(&p, i), "body", "{d:?}");
            }
        }
    }

    #[test]
    fn inadequate_data_is_declined_and_the_painting_left_untouched() {
        // Unknown kind.
        let mut p = oak();
        let before = p.clone();
        assert!(rig_painting("dragon", &mut p, 1.0).is_none());
        assert_eq!(p, before);
        // Too few samples.
        let mut sparse = painting(640.0, 480.0, 40.0, |x, y| in_ellipse(x, y, 320.0, 240.0, 100.0, 100.0).then_some(1));
        assert!(rig_painting("tree", &mut sparse, 1.0).is_none());
        // A backdrop never removed: paint edge to edge.
        let mut full = painting(640.0, 480.0, 6.0, |_, _| Some(1));
        let before = full.clone();
        for kind in ["tree", "trunk", "canopy", "character", "bird", "butterfly"] {
            assert!(rig_painting(kind, &mut full, 1.0).is_none(), "{kind} on a full frame");
        }
        assert_eq!(full, before);
        // Mismatched arrays.
        let mut broken = oak();
        broken["y"].as_array_mut().unwrap().pop();
        assert!(rig_painting("tree", &mut broken, 1.0).is_none());
        assert!(broken.get("parts").is_none() && broken.get("p").is_none());
        // A plain blob has no wings, and is far too wide to be a standing traveler.
        let mut blob = painting(640.0, 480.0, 4.0, |x, y| in_ellipse(x, y, 300.0, 240.0, 150.0, 60.0).then_some(2));
        assert!(rig_painting("bird", &mut blob, 1.0).is_none());
        assert!(rig_painting("butterfly", &mut blob, 1.0).is_none());
        assert!(rig_painting("character", &mut blob, 1.0).is_none());
        assert!(blob.get("p").is_none());
    }

    #[test]
    fn rigs_are_deterministic() {
        let (a, sa) = rig("tree", oak(), 1.0);
        let (b, sb) = rig("tree", oak(), 1.0);
        assert_eq!(a["p"], b["p"]);
        assert_eq!(sa, sb);
    }
}
