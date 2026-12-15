//! Unified spatial fields (all 8 authored `Flow` ops), material response profiles, post-field
//! root pin constraints, procedural painting synthesis, and live 3D `Thread` curve evaluation.
//!
//! Pure, zero-I/O, `#![forbid(unsafe_code)]`, zero per-frame allocations in evaluation paths.

use std::f64::consts::TAU;

use serde_json::{Map, Value};

/// Three-train deep-water Gerstner wave spectrum (matches web `page.js` `SEA`).
const SEA: [(f64, f64, f64); 3] = [(1.0, 1.0, 0.0), (0.5, 1.37, 0.31), (0.35, 0.73, 0.77)];
const SEA_HIGHEST: f64 = 1.85;

/// The 8 composable spatial flow operations authored via Paperclip `Flow(...)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FlowKind {
    Orbit = 1,
    Torus = 2,
    Wander = 3,
    Wave = 4,
    Twist = 5,
    Pulse = 6,
    Swell = 7,
    Curl = 8,
}

/// One decoded spatial flow op (`forms[*].flows[*]`).
#[derive(Debug, Clone, Copy)]
pub(super) struct FlowOp {
    pub(super) kind: FlowKind,
    pub(super) axis: [f32; 3],
    pub(super) by: [f32; 4],
}

impl FlowOp {
    pub(super) fn decode(obj: &Map<String, Value>) -> Option<Self> {
        let kind_str = obj.get("kind").and_then(Value::as_str)?;
        let kind = match kind_str {
            "orbit" => FlowKind::Orbit,
            "torus" => FlowKind::Torus,
            "wander" => FlowKind::Wander,
            "wave" => FlowKind::Wave,
            "twist" => FlowKind::Twist,
            "pulse" => FlowKind::Pulse,
            "swell" => FlowKind::Swell,
            "curl" => FlowKind::Curl,
            _ => return None,
        };
        let duration = match obj.get("duration") {
            None | Some(Value::Null) => 4.0,
            Some(v) => v.as_f64().filter(|n| n.is_finite() && *n > 0.0)?,
        };
        let reverse = match obj.get("reverse") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => {
                if !matches!(kind, FlowKind::Orbit | FlowKind::Torus) {
                    return None;
                }
                *b
            }
            Some(_) => return None,
        };
        let rate = ((if reverse { -1.0 } else { 1.0 }) / duration) as f32;
        let num = |k: &str, def: f32| -> Option<f32> {
            match obj.get(k) {
                None | Some(Value::Null) => Some(def),
                Some(v) => v.as_f64().filter(|n| n.is_finite()).map(|n| n as f32),
            }
        };
        let default_axis = match kind {
            FlowKind::Torus => [0.0, 0.0, 1.0],
            FlowKind::Curl => [1.0, 0.0, 0.0],
            _ => [0.0, 1.0, 0.0],
        };
        let axis_val = if kind == FlowKind::Wave {
            obj.get("moves")
        } else {
            obj.get("axis")
        };
        let axis = match axis_val {
            None | Some(Value::Null) => default_axis,
            Some(v) => parse_way(v)?,
        };
        let by = match kind {
            FlowKind::Orbit => [rate, num("inner", 1.0)?, num("foot", 1.0)?, 0.0],
            FlowKind::Torus => [
                rate,
                num("ring", 0.25)?,
                num("winds", 1.0)?,
                num("loops", 1.0)?,
            ],
            FlowKind::Wander => [
                num("far", 0.05)?,
                rate,
                num("grain", 1.0)?,
                num("loose", 0.0)?,
            ],
            FlowKind::Wave => {
                let along = match obj.get("along") {
                    None | Some(Value::Null) => 0.0,
                    Some(Value::String(s)) => match s.as_str() {
                        "across" => 0.0,
                        "upright" => 1.0,
                        "depth" => 2.0,
                        _ => return None,
                    },
                    Some(_) => return None,
                };
                [num("far", 0.05)?, rate, num("waves", 1.0)?, along]
            }
            FlowKind::Twist => [num("angle", 0.4)?, rate, num("waves", 1.0)?, 0.0],
            FlowKind::Pulse => [num("far", 0.06)?, rate, num("waves", 1.0)?, 0.0],
            FlowKind::Swell => [num("far", 0.05)?, rate, num("waves", 1.0)?, 0.0],
            FlowKind::Curl => [
                num("far", 0.05)?,
                rate,
                num("grain", 1.0)?,
                num("gust", 0.0)?,
            ],
        };
        Some(Self { kind, axis, by })
    }

    /// Exact closed-world set of keys decoded by [`FlowOp::decode`] for `kind` (matching JS `flows.js`).
    pub(super) fn allowed_keys(kind: FlowKind) -> &'static [&'static str] {
        match kind {
            FlowKind::Orbit => &["kind", "duration", "reverse", "axis", "inner", "foot"],
            FlowKind::Torus => &["kind", "duration", "reverse", "axis", "ring", "winds", "loops"],
            FlowKind::Wander => &["kind", "duration", "axis", "far", "grain", "loose"],
            FlowKind::Wave => &["kind", "duration", "moves", "along", "far", "waves"],
            FlowKind::Twist => &["kind", "duration", "axis", "angle", "waves"],
            FlowKind::Pulse => &["kind", "duration", "axis", "far", "waves"],
            FlowKind::Swell => &["kind", "duration", "axis", "far", "waves"],
            FlowKind::Curl => &["kind", "duration", "axis", "far", "grain", "gust"],
        }
    }
}

fn parse_way(val: &Value) -> Option<[f32; 3]> {
    if let Some(s) = val.as_str() {
        return match s {
            "across" | "x" => Some([1.0, 0.0, 0.0]),
            "upright" | "y" => Some([0.0, 1.0, 0.0]),
            "depth" | "z" => Some([0.0, 0.0, 1.0]),
            _ => None,
        };
    }
    let arr = val.as_array()?;
    if arr.len() != 3 {
        return None;
    }
    let x = arr[0].as_f64()? as f32;
    let y = arr[1].as_f64()? as f32;
    let z = arr[2].as_f64()? as f32;
    let len = (x * x + y * y + z * z).sqrt();
    if len > 1e-6 && len.is_finite() {
        Some([x / len, y / len, z / len])
    } else {
        None
    }
}

fn turn_about_origin(p: &mut [f32; 3], a: [f32; 3], angle: f32) {
    let (s, c) = angle.sin_cos();
    let along = (a[0] * p[0] + a[1] * p[1] + a[2] * p[2]) * (1.0 - c);
    let x = p[0] * c + (a[1] * p[2] - a[2] * p[1]) * s + a[0] * along;
    let y = p[1] * c + (a[2] * p[0] - a[0] * p[2]) * s + a[1] * along;
    let z = p[2] * c + (a[0] * p[1] - a[1] * p[0]) * s + a[2] * along;
    p[0] = x;
    p[1] = y;
    p[2] = z;
}

/// Evaluates a slice of [`FlowOp`] in order on a painting-local 3D point `p` using `f64` phase math.
pub(super) fn apply_flows(
    flows: &[FlowOp],
    p: &mut [f32; 3],
    moment: f64,
    own: f32,
    gain: f32,
) {
    if flows.is_empty() || gain <= 0.0 {
        return;
    }
    let orig = *p;
    for op in flows {
        let a = op.axis;
        let by = op.by;
        let h = a[0] * p[0] + a[1] * p[1] + a[2] * p[2];
        match op.kind {
            FlowKind::Orbit => {
                let rx = p[0] - h * a[0];
                let ry = p[1] - h * a[1];
                let rz = p[2] - h * a[2];
                let out = ((rx * rx + ry * ry + rz * rz).sqrt() / 0.5).min(1.0);
                let rate = f64::from(by[0])
                    * (1.0 + f64::from(by[1] - 1.0) * f64::from((1.0 - out) * (1.0 - out)))
                    * (1.0 + f64::from(by[2] - 1.0) * f64::from((h + 0.5).clamp(0.0, 1.0)));
                let angle = (TAU * ((moment * rate) % 1.0)) as f32;
                turn_about_origin(p, a, angle);
            }
            FlowKind::Torus => {
                let mut e = [p[0] - h * a[0], p[1] - h * a[1], p[2] - h * a[2]];
                let far = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt();
                if far > 1e-6 {
                    let pass = (TAU * ((moment * f64::from(by[0])) % 1.0)) as f32;
                    let (s, c) = (by[3] * pass).sin_cos();
                    let u = far - by[1];
                    let out = by[1] + u * c - h * s;
                    let up = u * s + h * c;
                    e[0] /= far;
                    e[1] /= far;
                    e[2] /= far;
                    turn_about_origin(&mut e, a, by[2] * pass);
                    p[0] = e[0] * out + a[0] * up;
                    p[1] = e[1] * out + a[1] * up;
                    p[2] = e[2] * out + a[2] * up;
                }
            }
            FlowKind::Wander => {
                let s = (TAU * ((moment * f64::from(by[1]) + f64::from(own * by[3])) % 1.0)) as f32;
                let g = by[2] * std::f32::consts::TAU;
                let (x, y, z) = (p[0] * g, p[1] * g, p[2] * g);
                let far = by[0] * 0.5;
                p[0] += far * ((y * 1.3 + s).sin() + (z * 2.1 - s * 0.7).sin());
                p[1] += far * ((z * 1.1 + s * 0.8).sin() + (x * 1.9 + s).sin());
                p[2] += far * ((x * 1.5 - s).sin() + (y * 2.7 + s * 0.6).sin());
            }
            FlowKind::Wave => {
                let idx = (by[3] as usize).min(2);
                let phase = (TAU * ((moment * f64::from(by[1]) - f64::from(p[idx] * by[2])) % 1.0)) as f32;
                let far = by[0] * phase.sin();
                p[0] += a[0] * far;
                p[1] += a[1] * far;
                p[2] += a[2] * far;
            }
            FlowKind::Twist => {
                let phase = (TAU * ((moment * f64::from(by[1]) - f64::from(h * by[2])) % 1.0)) as f32;
                turn_about_origin(p, a, by[0] * phase.sin());
            }
            FlowKind::Pulse => {
                let rad = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
                let phase = (TAU * ((moment * f64::from(by[1]) - f64::from(rad * by[2])) % 1.0)) as f32;
                let swell = 1.0 + by[0] * phase.sin();
                p[0] *= swell;
                p[1] *= swell;
                p[2] *= swell;
            }
            FlowKind::Swell => {
                let across = f64::from(p[0]);
                let way = if by[2] < 0.0 { -1.0_f64 } else { 1.0_f64 };
                for &(high, quick, begins) in &SEA {
                    let long = quick * quick * f64::from(by[2]);
                    let at = long * across - quick * moment * f64::from(by[1]) - begins;
                    let round = TAU * (at - at.floor());
                    let ring = (f64::from(by[0]) * high) / SEA_HIGHEST;
                    p[0] -= (way * ring * round.sin()) as f32;
                    p[1] -= (ring * round.cos()) as f32;
                }
            }
            FlowKind::Curl => {
                let ph = (TAU * ((moment * f64::from(by[1]) + f64::from(own) * 0.12) % 1.0)) as f32;
                let g = by[2] * std::f32::consts::TAU;
                let (x, y) = (p[0] * g, p[1] * g);
                let a1 = x + 0.7 * y - ph;
                let a2 = 1.7 * x - 1.3 * y + ph * 0.7;
                let cx = 0.7 * a1.cos() + 0.715 * a2.sin();
                let cy = -a1.cos() + 0.935 * a2.sin();
                let cz = 0.35 * (x - y + ph * 0.8).sin();
                let gust = by[3] * (0.45 + 0.55 * (x * 0.65 - ph * 0.85).sin());
                let f = by[0] * 0.45;
                p[0] += f * cx + by[0] * gust * a[0];
                p[1] += f * cy + by[0] * gust * a[1];
                p[2] += f * cz + by[0] * gust * a[2];
            }
        }
    }
    if (gain - 1.0).abs() > 1e-4 {
        p[0] = orig[0] + (p[0] - orig[0]) * gain;
        p[1] = orig[1] + (p[1] - orig[1]) * gain;
        p[2] = orig[2] + (p[2] - orig[2]) * gain;
    }
}

/// Composable material response profile (Primitive 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MaterialKind {
    /// Rigid architecture, stone, hulls: short solid dabs, minimal field drift.
    Solid = 0,
    /// Grass, trees, sails, hair: rooted flex, bends smoothly with breeze, zero root drift.
    Flex = 1,
    /// Water, currents, sky swirls, wind ribbons: long curved trajectory strokes.
    Flow = 2,
    /// Petals, embers, snow, stars, sparks: independent drifting particles.
    Loose = 3,
    /// Clouds, mist, soft foliage clusters: cohesive volumetric puffs.
    SoftCluster = 4,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct MaterialProfile {
    pub(super) kind: MaterialKind,
    pub(super) field_gain: f32,
    pub(super) wake_gain: f32,
    /// If true, anchors dots at the painting bottom (`ly >= aspect * 0.5 - 0.02`) with 0.0 px drift.
    pub(super) pin_bottom: bool,
    pub(super) tail_taper: u8,
    pub(super) softness: u8,
    pub(super) bristle: u8,
    pub(super) impasto: u8,
    pub(super) glow_mul: u8,
}

impl MaterialProfile {
    pub(super) fn from_kind(kind: MaterialKind) -> Self {
        match kind {
            MaterialKind::Solid => Self {
                kind,
                field_gain: 0.2,
                wake_gain: 0.15,
                pin_bottom: false,
                tail_taper: 40,
                softness: 45,
                bristle: 190,
                impasto: 220,
                glow_mul: 110,
            },
            MaterialKind::Flex => Self {
                kind,
                field_gain: 1.0,
                wake_gain: 0.85,
                pin_bottom: true,
                tail_taper: 145,
                softness: 75,
                bristle: 165,
                impasto: 160,
                glow_mul: 128,
            },
            MaterialKind::Flow => Self {
                kind,
                field_gain: 1.0,
                wake_gain: 1.15,
                pin_bottom: false,
                tail_taper: 190,
                softness: 110,
                bristle: 150,
                impasto: 150,
                glow_mul: 160,
            },
            MaterialKind::Loose => Self {
                kind,
                field_gain: 1.25,
                wake_gain: 1.35,
                pin_bottom: false,
                tail_taper: 120,
                softness: 135,
                bristle: 90,
                impasto: 100,
                glow_mul: 200,
            },
            MaterialKind::SoftCluster => Self {
                kind,
                field_gain: 0.7,
                wake_gain: 0.75,
                pin_bottom: false,
                tail_taper: 70,
                softness: 185,
                bristle: 110,
                impasto: 130,
                glow_mul: 140,
            },
        }
    }

    pub(super) fn decode(entity_obj: &Map<String, Value>, form_obj: &Map<String, Value>) -> Self {
        let name = form_obj
            .get("material")
            .or_else(|| entity_obj.get("material"))
            .and_then(Value::as_str);
        let mut profile = match name {
            Some("solid") => Self::from_kind(MaterialKind::Solid),
            Some("flex") => Self::from_kind(MaterialKind::Flex),
            Some("flow") => Self::from_kind(MaterialKind::Flow),
            Some("loose") => Self::from_kind(MaterialKind::Loose),
            Some("soft" | "soft-cluster" | "softCluster") => {
                Self::from_kind(MaterialKind::SoftCluster)
            }
            _ => {
                if form_obj.get("solid").and_then(Value::as_bool) == Some(true)
                    || entity_obj.get("solid").and_then(Value::as_bool) == Some(true)
                {
                    Self::from_kind(MaterialKind::Solid)
                } else {
                    Self {
                        kind: MaterialKind::Flow,
                        field_gain: 1.0,
                        wake_gain: 1.0,
                        pin_bottom: false,
                        tail_taper: 128,
                        softness: 96,
                        bristle: 155,
                        impasto: 165,
                        glow_mul: 128,
                    }
                }
            }
        };
        if let Some(pin) = form_obj
            .get("pinBottom")
            .or_else(|| entity_obj.get("pinBottom"))
            .and_then(Value::as_bool)
        {
            profile.pin_bottom = pin;
        }
        profile
    }
}

/// Post-field root pin constraint (Primitive 3): preserves 0.0 px drift at the root anchor
/// (`base_y >= aspect * 0.5 - 0.02`) while letting the upper stem/canopy flex smoothly.
pub(super) fn apply_root_pin(
    base_x: f32,
    base_y: f32,
    cur_x: &mut f32,
    cur_y: &mut f32,
    aspect: f32,
) {
    let half_h = (aspect * 0.5).max(0.05);
    // `h_norm` is 0.0 at the bottom root (`base_y == +half_h`) and 1.0 at the top (`base_y == -half_h`).
    let h_norm = ((half_h - base_y) / (2.0 * half_h)).clamp(0.0, 1.0);
    // Smooth quadratic stiffness curve: zero displacement and zero slope at the root!
    let flex = h_norm * h_norm;
    *cur_x = base_x + (*cur_x - base_x) * flex;
    *cur_y = base_y + (*cur_y - base_y) * flex;
}

/// Live 3D `Thread` specification (`forms[*].thread` + `hold.follows`).
#[derive(Debug, Clone)]
pub(super) struct ThreadSpec {
    pub(super) dot_count: usize,
    pub(super) speed: f32,
    pub(super) shimmer: f32,
    pub(super) width: f32,
    pub(super) sparks: bool,
    pub(super) color: [u8; 3],
}

impl ThreadSpec {
    pub(super) fn decode(
        entity_obj: &Map<String, Value>,
        form_obj: &Map<String, Value>,
        parse_hex: fn(&str) -> [f32; 3],
    ) -> Option<Self> {
        let tobj = form_obj.get("thread")?.as_object()?;
        let raw_th = super::schema::from_map::<super::schema::RawThread>(tobj)?;
        let dots = entity_obj
            .get("dots")
            .and_then(Value::as_u64)
            .map(|d| d as usize)
            .unwrap_or(240)
            .clamp(24, 4096);
        let speed = raw_th
            .speed
            .as_ref()
            .and_then(Value::as_f64)
            .unwrap_or(0.05) as f32;
        let shimmer = raw_th
            .shimmer
            .as_ref()
            .and_then(Value::as_f64)
            .unwrap_or(0.5) as f32;
        let width = raw_th
            .width
            .as_ref()
            .and_then(Value::as_f64)
            .unwrap_or(0.004) as f32;
        let sparks = raw_th
            .sparks
            .as_ref()
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let rgb = raw_th
            .color
            .as_ref()
            .or(raw_th.colour.as_ref())
            .and_then(Value::as_str)
            .map(parse_hex)
            .unwrap_or([0.96, 0.84, 0.52]);
        Some(Self {
            dot_count: dots,
            speed,
            shimmer,
            width,
            sparks,
            color: [
                (rgb[0] * 255.0).round().clamp(0.0, 255.0) as u8,
                (rgb[1] * 255.0).round().clamp(0.0, 255.0) as u8,
                (rgb[2] * 255.0).round().clamp(0.0, 255.0) as u8,
            ],
        })
    }
}

/// Evaluates a centripetal Catmull-Rom point and tangent along `anchors` at normalized `u in [0, 1]`.
pub(super) fn sample_catmull_rom(anchors: &[[f32; 3]], u: f32) -> ([f32; 3], [f32; 2]) {
    if anchors.is_empty() {
        return ([0.0; 3], [1.0, 0.0]);
    }
    if anchors.len() == 1 {
        return (anchors[0], [1.0, 0.0]);
    }
    let segs = anchors.len() - 1;
    let scaled = u.clamp(0.0, 1.0) * segs as f32;
    let seg = (scaled.floor() as usize).min(segs - 1);
    let t = (scaled - seg as f32).clamp(0.0, 1.0);
    let p0 = anchors[seg.saturating_sub(1)];
    let p1 = anchors[seg];
    let p2 = anchors[(seg + 1).min(segs)];
    let p3 = anchors[(seg + 2).min(segs)];

    let t2 = t * t;
    let t3 = t2 * t;
    let mut pos = [0.0_f32; 3];
    let mut tan = [0.0_f32; 2];
    for axis in 0..3 {
        let a = 2.0 * p1[axis];
        let b = -p0[axis] + p2[axis];
        let c = 2.0 * p0[axis] - 5.0 * p1[axis] + 4.0 * p2[axis] - p3[axis];
        let d = -p0[axis] + 3.0 * p1[axis] - 3.0 * p2[axis] + p3[axis];
        pos[axis] = 0.5 * (a + b * t + c * t2 + d * t3);
        if axis < 2 {
            tan[axis] = 0.5 * (b + 2.0 * c * t + 3.0 * d * t2);
        }
    }
    let len = tan[0].hypot(tan[1]);
    if len > 1e-6 {
        tan[0] /= len;
        tan[1] /= len;
    } else {
        tan = [1.0, 0.0];
    }
    (pos, tan)
}

/// Deterministic procedural painting synthesis for inline `{ shape: "..." }` paintings.
pub(super) struct ProceduralCloud {
    pub(super) aspect: f32,
    pub(super) ux: Vec<f32>,
    pub(super) uy: Vec<f32>,
    pub(super) uz: Vec<f32>,
    pub(super) r: Vec<u8>,
    pub(super) g: Vec<u8>,
    pub(super) b: Vec<u8>,
    pub(super) a: Vec<u8>,
    pub(super) angle_byte: Vec<u8>,
    pub(super) elong_byte: Vec<u8>,
    pub(super) size_scale: Vec<f32>,
    pub(super) seed_byte: Vec<u8>,
    pub(super) colour_idx: Vec<u16>,
}

/// Canonicalizes a known Paperclip/Brushwork procedural shape alias into the single shared
/// procedural shape name (`ball`, `ring`, `torus`, `torus knot`, `double helix`, `galaxy`,
/// `whirlwind`, `atom`, `flock`, `shell`, or JS-only `earth`/`maple`/`curve`/`surface`).
///
/// Returns `None` for non-procedural semantic kinds (e.g. `landscape`, `character`, `Hold`)
/// so Paperclip lowering never fabricates an invalid procedural shape from a semantic kind.
pub fn canonical_procedural_shape(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "ball" | "sphere" | "orb" | "disc" | "circle" => Some("ball"),
        "ring" | "halo" => Some("ring"),
        "torus" => Some("torus"),
        "torus knot" | "torus_knot" => Some("torus knot"),
        "double helix" | "double_helix" | "helix" => Some("double helix"),
        "galaxy" => Some("galaxy"),
        "whirlwind" => Some("whirlwind"),
        "atom" | "star" | "spark" => Some("atom"),
        "flock" | "wave" | "ribbon" | "leaf" | "cloud" => Some("flock"),
        "shell" => Some("shell"),
        "earth" => Some("earth"),
        "maple" => Some("maple"),
        "curve" => Some("curve"),
        "surface" => Some("surface"),
        _ => None,
    }
}

/// Complete single-source list of procedural shape parameters accepted by Paperclip shorthand
/// lowering (union of native Rust `synthesize_procedural_cloud` + JS `described.js` params).
pub const ALL_PROCEDURAL_PARAM_KEYS: &[&str] = &[
    "size", "thick", "winds", "loops", "turns", "radius", "height", "arms", "twist", "r", "inner",
    "outer", "seed", "spread", "bend", "tall", "cord", "rungs", "wound", "petals",
];

/// Exact per-shape numeric parameters actually consumed by [`synthesize_procedural_cloud`].
/// Any extra parameter on an inline procedural painting object is honestly flagged by
/// `native_gaps()` instead of silently ignored.
pub(super) fn native_shape_param_keys(shape: &str) -> &'static [&'static str] {
    match shape.trim().to_ascii_lowercase().as_str() {
        "ball" | "sphere" => &["size"],
        "ring" | "torus" => &["size", "thick"],
        "torus knot" | "torus_knot" => &["winds", "loops", "size", "thick"],
        "double helix" | "double_helix" | "helix" => &["turns", "radius", "height"],
        "galaxy" => &["arms", "twist", "size"],
        "whirlwind" | "shell" => &["turns"],
        _ => &[],
    }
}

/// Single-source predicate for procedural shapes synthesized natively in Rust (`brushwork-gpu`).
pub(super) fn is_native_procedural_shape(shape: &str) -> bool {
    matches!(
        shape.trim().to_ascii_lowercase().as_str(),
        "circle"
            | "disc"
            | "orb"
            | "ball"
            | "sphere"
            | "ring"
            | "torus"
            | "torus knot"
            | "torus_knot"
            | "double helix"
            | "double_helix"
            | "helix"
            | "galaxy"
            | "whirlwind"
            | "atom"
            | "flock"
            | "shell"
            | "star"
            | "spark"
            | "wave"
            | "ribbon"
            | "leaf"
            | "cloud"
    )
}

/// Known procedural shapes supported only by `@dotwork/particle-shapes` (`brushwork-js`),
/// distinct from invalid/typo shape names (which must fail closed at export time).
pub(super) fn is_js_only_procedural_shape(shape: &str) -> bool {
    matches!(
        shape.trim().to_ascii_lowercase().as_str(),
        "earth" | "maple" | "curve" | "surface"
    )
}

pub(super) fn synthesize_procedural_cloud(
    spec: &Map<String, Value>,
    default_dots: usize,
    parse_hex: fn(&str) -> [f32; 3],
) -> Result<Option<ProceduralCloud>, String> {
    let Some(shape) = spec.get("shape").and_then(Value::as_str) else {
        return Ok(None);
    };
    let shape_norm = shape.trim().to_ascii_lowercase();
    if !is_native_procedural_shape(&shape_norm) {
        return Err(format!(
            "Unsupported procedural Brushwork shape `{shape}` in Rust runtime (bake complex formula/organic shapes to `.dwpt` at compile time or use a supported primitive)."
        ));
    }
    let n = spec
        .get("dots")
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_f64().filter(|f| f.is_finite() && *f >= 1.0).map(|f| f.round() as u64))
        })
        .map(|d| d as usize)
        .unwrap_or(default_dots)
        .clamp(32, 8192);
    let palette_rgb: Vec<[f32; 3]> = spec
        .get("colours")
        .or_else(|| spec.get("colors"))
        .or_else(|| spec.get("palette"))
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).map(parse_hex).collect())
        .filter(|v: &Vec<[f32; 3]>| !v.is_empty())
        .unwrap_or_else(|| vec![[0.92, 0.86, 0.72]]);

    let mut ux = Vec::with_capacity(n);
    let mut uy = Vec::with_capacity(n);
    let mut uz = Vec::with_capacity(n);
    let mut r_arr = Vec::with_capacity(n);
    let mut g_arr = Vec::with_capacity(n);
    let mut b_arr = Vec::with_capacity(n);
    let mut a_arr = Vec::with_capacity(n);
    let mut angle_byte = Vec::with_capacity(n);
    let mut elong_byte = Vec::with_capacity(n);
    let mut size_scale = Vec::with_capacity(n);
    let mut seed_byte = Vec::with_capacity(n);
    let mut colour_idx = Vec::with_capacity(n);

    const GOLDEN_ANGLE: f32 = 2.399_963_1;
    let tau = std::f32::consts::TAU;
    let spec_f32 = |k: &str, default: f32| -> f32 {
        spec.get(k).and_then(Value::as_f64).map(|v| v as f32).unwrap_or(default)
    };
    let aspect = match shape_norm.as_str() {
        "wave" | "cloud" | "ribbon" => 0.45_f32,
        "leaf" => 0.75_f32,
        _ => 1.0_f32,
    };

    for i in 0..n {
        let u = (i as f32 + 0.5) / n as f32;
        let h = (i as u32).wrapping_mul(2_654_435_761);
        let h2 = h.rotate_left(13).wrapping_mul(1_597_334_677);
        let s_byte = ((h >> 24) & 0xFF) as u8;
        let r1 = ((h >> 12) & 0xFFF) as f32 / 4095.0;
        let r2 = ((h2 >> 12) & 0xFFF) as f32 / 4095.0;
        let jitter = r1 - 0.5;
        let theta = i as f32 * GOLDEN_ANGLE;

        let (x, y, z, ang_rad, elong, sz) = match shape_norm.as_str() {
            "ball" | "sphere" => {
                let down = 1.0 - 2.0 * u;
                let level = (1.0 - down * down).max(0.0).sqrt();
                let rad = spec_f32("size", 0.8).clamp(0.1, 1.0) * 0.5;
                (
                    level * theta.cos() * rad,
                    down * rad,
                    level * theta.sin() * rad,
                    0.0_f32,
                    110u8,
                    1.0_f32,
                )
            }
            "ring" => {
                let major = spec_f32("size", 0.85).clamp(0.1, 1.0) * 0.46;
                let thick = spec_f32("thick", 0.03).clamp(0.005, 0.25) * 0.5;
                let tube = r2 * tau;
                let rad = major + thick * tube.cos();
                (
                    rad * theta.cos(),
                    thick * tube.sin(),
                    rad * theta.sin(),
                    theta + std::f32::consts::FRAC_PI_2,
                    160u8,
                    0.95_f32,
                )
            }
            "torus" => {
                let major = spec_f32("size", 0.62).clamp(0.15, 0.9) * 0.5;
                let thick = spec_f32("thick", 0.26).clamp(0.04, 0.45) * 0.5;
                let round = u * tau;
                let tube = r2 * tau;
                let out = major + thick * tube.cos();
                (
                    round.cos() * out,
                    thick * tube.sin(),
                    round.sin() * out,
                    round + std::f32::consts::FRAC_PI_2,
                    155u8,
                    0.95_f32,
                )
            }
            "torus knot" | "torus_knot" => {
                let p = spec_f32("winds", 2.0).clamp(1.0, 9.0);
                let q = spec_f32("loops", 3.0).clamp(1.0, 12.0);
                let scale = spec_f32("size", 0.52).clamp(0.15, 0.9) * 0.5;
                let thick = spec_f32("thick", 0.09).clamp(0.01, 0.25) * 0.5;
                let t = u * tau;
                let rr = 2.0 + (q * t).cos();
                let cx = rr * (p * t).cos() * (scale / 3.0);
                let cy = (q * t).sin() * (scale / 1.5);
                let cz = rr * (p * t).sin() * (scale / 3.0);
                let ox = jitter * thick;
                let oy = (r2 - 0.5) * thick;
                let dt = 0.01_f32;
                let rr2 = 2.0 + (q * (t + dt)).cos();
                let dx = rr2 * (p * (t + dt)).cos() * (scale / 3.0) - cx;
                let dy = (q * (t + dt)).sin() * (scale / 1.5) - cy;
                (cx + ox, cy + oy, cz, dy.atan2(dx), 185u8, 0.95_f32)
            }
            "double helix" | "double_helix" | "helix" => {
                let turns = spec_f32("turns", 2.5).clamp(0.5, 8.0);
                let rad = spec_f32("radius", 0.24).clamp(0.05, 0.45);
                let height = spec_f32("height", 0.85).clamp(0.2, 1.0);
                let t = u * tau * turns;
                let y = (u - 0.5) * height;
                if i % 5 == 0 {
                    // Base-pair rung spanning across the two strands.
                    let frac = (r2 - 0.5) * 2.0;
                    let sx = t.cos() * rad * frac;
                    let sz = t.sin() * rad * frac;
                    (sx, y, sz, 0.0_f32, 175u8, 0.85_f32)
                } else {
                    let phase = if i % 2 == 0 { 0.0_f32 } else { std::f32::consts::PI };
                    let a = t + phase;
                    let spread = jitter * 0.03;
                    (
                        a.cos() * (rad + spread),
                        y + (r2 - 0.5) * 0.02,
                        a.sin() * (rad + spread),
                        a + std::f32::consts::FRAC_PI_2,
                        165u8,
                        0.95_f32,
                    )
                }
            }
            "galaxy" => {
                let arms = spec_f32("arms", 3.0).clamp(1.0, 8.0).round();
                let twist = spec_f32("twist", 3.4).clamp(0.5, 8.0);
                let scale = spec_f32("size", 0.9).clamp(0.2, 1.0) * 0.48;
                let rad = u.powf(0.75) * scale;
                let arm_idx = (i as f32) % arms;
                let angle = (arm_idx / arms) * tau + (rad / scale.max(0.05)) * twist + jitter * 0.55;
                let bulge = (1.0 - (rad / scale.max(0.05))).powi(2) * 0.08;
                (
                    rad * angle.cos(),
                    (r2 - 0.5) * (0.02 + bulge),
                    rad * angle.sin(),
                    angle + std::f32::consts::FRAC_PI_2,
                    175u8,
                    0.90_f32,
                )
            }
            "whirlwind" => {
                let turns = spec_f32("turns", 4.5).clamp(1.0, 10.0);
                let y = (0.5 - u) * 0.88;
                let funnel = 0.05 + u.powf(1.35) * 0.36;
                let a = u * tau * turns + jitter * 0.45;
                (
                    funnel * a.cos(),
                    y,
                    funnel * a.sin(),
                    a + std::f32::consts::FRAC_PI_2,
                    190u8,
                    0.95_f32,
                )
            }
            "atom" => {
                // Matches JS `described.js` `atom`: compact spherical nucleus + horizontal XZ orbital rings
                // (individual rings are tilted/swung via per-part `swing`/`turn` transforms).
                if i % 4 == 0 {
                    let down = 1.0 - 2.0 * r1;
                    let level = (1.0 - down * down).max(0.0).sqrt();
                    let rad = 0.038 * r2.cbrt();
                    (
                        level * theta.cos() * rad,
                        down * rad,
                        level * theta.sin() * rad,
                        0.0_f32,
                        95u8,
                        1.05_f32,
                    )
                } else {
                    let a = u * tau * 3.0;
                    let rad = 0.425 + jitter * 0.01;
                    let lx = rad * a.cos();
                    let ly = (r2 - 0.5) * 0.008;
                    let lz = rad * a.sin();
                    (lx, ly, lz, a + std::f32::consts::FRAC_PI_2, 175u8, 0.85_f32)
                }
            }
            "flock" => {
                let t = u * tau;
                let ribbon = (t * 2.0).sin() * 0.16;
                let x = (u - 0.5) * 0.85 + jitter * 0.14;
                let y = ribbon + (r2 - 0.5) * 0.22;
                let z = (t * 1.5).cos() * 0.20 + jitter * 0.12;
                let slope = (t * 2.0).cos() * 0.32;
                (x, y, z, slope.atan(), 170u8, 0.85_f32)
            }
            "shell" => {
                let turns = spec_f32("turns", 3.0).clamp(1.0, 6.0);
                let a = u * tau * turns;
                let rad = 0.03 + 0.40 * u.powf(1.25);
                let tube = r2 * tau;
                let tube_r = rad * 0.28;
                let x = (rad + tube_r * tube.cos()) * a.cos();
                let y = (rad + tube_r * tube.cos()) * a.sin();
                let z = tube_r * tube.sin() + (u - 0.5) * 0.18;
                (x, y, z, a + std::f32::consts::FRAC_PI_2, 160u8, 0.95_f32)
            }
            "star" | "spark" => {
                let arm = (theta * 2.5).cos().abs();
                let rad = u.sqrt() * (0.20 + 0.28 * arm);
                (rad * theta.cos(), rad * theta.sin(), 0.0_f32, theta, 140u8, 0.85_f32)
            }
            "wave" | "ribbon" => {
                let x = u - 0.5;
                let y = (x * tau * 1.5).sin() * 0.12 + jitter * 0.14;
                let slope = (x * tau * 1.5).cos() * 0.12 * tau * 1.5;
                (x, y, 0.0_f32, slope.atan(), 195u8, 1.05_f32)
            }
            "leaf" => {
                let x = (u - 0.5) * 0.9;
                let env = (1.0 - (x * 2.1).powi(2)).max(0.0).sqrt();
                let y = jitter * env * 0.52;
                (x, y, 0.0_f32, (y * 0.6).atan2(1.0), 145u8, 0.95_f32)
            }
            "cloud" => {
                let rad = u.sqrt() * 0.48;
                (
                    rad * theta.cos(),
                    rad * theta.sin() * aspect,
                    0.0_f32,
                    0.0,
                    90u8,
                    1.25_f32,
                )
            }
            "circle" | "disc" | "orb" => {
                let rad = u.sqrt() * 0.46;
                (
                    rad * theta.cos(),
                    rad * theta.sin(),
                    0.0_f32,
                    theta + std::f32::consts::FRAC_PI_2,
                    115u8,
                    1.0_f32,
                )
            }
            _ => unreachable!(),
        };

        let ci = ((u * palette_rgb.len() as f32) as usize).min(palette_rgb.len() - 1);
        let rgb = palette_rgb[ci];
        ux.push(x);
        uy.push(y);
        uz.push(z);
        colour_idx.push(ci as u16);
        r_arr.push((rgb[0] * 255.0).round().clamp(0.0, 255.0) as u8);
        g_arr.push((rgb[1] * 255.0).round().clamp(0.0, 255.0) as u8);
        b_arr.push((rgb[2] * 255.0).round().clamp(0.0, 255.0) as u8);
        a_arr.push(232);
        let norm_ang = ang_rad.rem_euclid(std::f32::consts::PI) / std::f32::consts::PI;
        angle_byte.push((norm_ang * 255.0).round().clamp(0.0, 255.0) as u8);
        elong_byte.push(elong);
        size_scale.push(sz);
        seed_byte.push(s_byte);
    }

    Ok(Some(ProceduralCloud {
        aspect,
        ux,
        uy,
        uz,
        r: r_arr,
        g: g_arr,
        b: b_arr,
        a: a_arr,
        angle_byte,
        elong_byte,
        size_scale,
        seed_byte,
        colour_idx,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn root_pin_guarantees_zero_drift_at_base_and_full_flex_at_tip() {
        let aspect = 1.0_f32;
        let mut bx = 0.1_f32;
        let mut by = 0.5_f32; // bottom root
        let (orig_x, orig_y) = (bx, by);
        bx += 0.25;
        by -= 0.10;
        apply_root_pin(orig_x, orig_y, &mut bx, &mut by, aspect);
        assert_eq!(bx, orig_x, "root anchor must have 0.0 px horizontal drift");
        assert_eq!(by, orig_y, "root anchor must have 0.0 px vertical drift");

        let mut tx = 0.1_f32;
        let mut ty = -0.5_f32; // top tip
        tx += 0.25;
        ty -= 0.10;
        apply_root_pin(0.1, -0.5, &mut tx, &mut ty, aspect);
        assert!((tx - 0.35).abs() < 1e-6);
        assert!((ty - -0.60).abs() < 1e-6);
    }

    #[test]
    fn all_eight_flow_ops_decode_and_evaluate_finitely() {
        for kind in ["orbit", "torus", "wander", "wave", "twist", "pulse", "swell", "curl"] {
            let val = json!({ "kind": kind, "duration": 3.0, "far": 0.08, "ring": 0.25, "angle": 0.4 });
            let op = FlowOp::decode(val.as_object().unwrap()).expect("decode flow op");
            let mut p = [0.2_f32, -0.1, 0.05];
            apply_flows(&[op], &mut p, 1.25, 0.37, 1.0);
            assert!(p.iter().all(|v| v.is_finite()), "{kind} produced non-finite {p:?}");
        }
    }

    #[test]
    fn catmull_rom_interpolates_endpoints_and_unit_tangents() {
        let anchors = [[0.0_f32, 0.0, 0.0], [0.5, 0.2, 0.1], [1.0, 0.0, 0.2]];
        let (start, t0) = sample_catmull_rom(&anchors, 0.0);
        let (end, t1) = sample_catmull_rom(&anchors, 1.0);
        assert!((start[0] - 0.0).abs() < 1e-5 && (start[1] - 0.0).abs() < 1e-5);
        assert!((end[0] - 1.0).abs() < 1e-5 && (end[1] - 0.0).abs() < 1e-5);
        assert!((t0[0].hypot(t0[1]) - 1.0).abs() < 1e-5);
        assert!((t1[0].hypot(t1[1]) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn all_named_3d_procedural_shapes_synthesize_finitely_and_unknowns_fail_closed() {
        let parse_hex = |_: &str| [0.5_f32, 0.6, 0.9];
        for shape in [
            "ball",
            "sphere",
            "ring",
            "torus",
            "torus knot",
            "double helix",
            "galaxy",
            "whirlwind",
            "atom",
            "flock",
            "shell",
            "star",
            "wave",
            "leaf",
            "cloud",
        ] {
            let val = json!({ "shape": shape, "dots": 128 });
            let cloud = synthesize_procedural_cloud(val.as_object().unwrap(), 128, parse_hex)
                .unwrap_or_else(|e| panic!("shape {shape} failed: {e}"))
                .expect("procedural cloud");
            assert_eq!(cloud.ux.len(), 128, "{shape} dot count");
            assert!(cloud.ux.iter().all(|v| v.is_finite()), "{shape} ux finite");
            assert!(cloud.uy.iter().all(|v| v.is_finite()), "{shape} uy finite");
            assert!(cloud.uz.iter().all(|v| v.is_finite()), "{shape} uz finite");
        }
        // Complex organic/formula shapes stay fail-closed until baked to `.dwpt`.
        for unsupported in ["earth", "maple", "curve", "surface", "hyperbolic_klein_bottle"] {
            let val = json!({ "shape": unsupported, "dots": 64 });
            assert!(
                synthesize_procedural_cloud(val.as_object().unwrap(), 64, parse_hex).is_err(),
                "expected `{unsupported}` to fail closed"
            );
        }
    }
}
