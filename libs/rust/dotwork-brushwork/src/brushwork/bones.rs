//! Articulated bone chains and planar swing kinematics for Brushwork entities.

use std::f64::consts::TAU;

use serde_json::{Map, Value};

use super::loader::{finite_f32, is_said, num_f32, pair_f32, said_f32};

#[derive(Debug, Clone)]
pub(super) struct SwingMotion {
    pub(super) part_index: i32, // -1 means whole entity
    pub(super) about_x: f32,
    pub(super) about_y: f32,
    pub(super) angle: f32,
    pub(super) duration: f32,
    pub(super) phase: f32,
    pub(super) lag: f32,
    /// Bones (`hinge` / `joints` / `set`), web `painted.js` `chainOf`. `None`: the legacy planar plate.
    pub(super) chain: Option<BoneChain>,
}

/// Most joints a boned swing carries: its own place plus at most two more (web `shape-at.js` `JOINTS`).
const BONE_JOINTS: usize = 3;

/// One joint of a limb, in painting-width units (web `chainOf` with `wide = 1`).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct BoneJoint {
    /// Rest place the joint turns about.
    x: f32,
    y: f32,
    /// Unit direction the limb comes into this joint from the previous one (zero for the root).
    dx: f32,
    dy: f32,
    /// How far it bends each way (radians), the middle of its bend (radians), and how late (rounds).
    pub(super) angle: f32,
    set: f32,
    late: f32,
    /// How long the bend is along the limb (always > 0).
    pub(super) soft: f32,
}

/// A part that swings as a limb (web `shape-at.js` "BONES"): every joint turns all beyond it about
/// one shared line through where that joint is *now*; a dot bends by where it lies along the limb.
/// Timing is the web's: `pace = 1 / (2 * duration)` rounds per second, `phase` / `late` in rounds,
/// and the uneven `power` stroke.
#[derive(Debug, Clone)]
pub(super) struct BoneChain {
    /// The one line every joint turns about: `[0, 0, 1]` (on the painting) or a unit `hinge` in it.
    axis: [f32; 3],
    pub(super) joints: [BoneJoint; BONE_JOINTS],
    pub(super) len: usize,
    pace: f64,
    pub(super) phase: f64,
    power: f64,
    /// Per-moment joint places (across, down, deep) and turn angles, refreshed once per entity per
    /// frame by [`BoneChain::bones_at`] (pre-sized: zero per-dot work or allocation).
    now: [[f32; 4]; BONE_JOINTS],
}

impl BoneChain {
    /// Decodes the bones of a swing, matching web `said.js` validation: only a named part has bones,
    /// with no `lag`, a finite `about` / `angle` / `set`, a positive `duration`, `power` in (-1, 1),
    /// a non-zero `hinge`, and at most two `joints`, each placed, finite and soft. `None` when any is
    /// broken: the caller then leaves the whole swing out rather than guess.
    fn decode(sw: &Map<String, Value>, part_index: i32, set: f32) -> Option<Self> {
        if part_index < 0 || said_f32(sw.get("lag"), 0.0)? != 0.0 {
            return None;
        }
        let about = pair_f32(sw.get("about"))?;
        let angle = finite_f32(sw.get("angle")?)?;
        let duration = finite_f32(sw.get("duration")?)?;
        let phase = said_f32(sw.get("phase"), 0.0)?;
        let power = said_f32(sw.get("power"), 0.0)?;
        if duration <= 0.0 || power <= -1.0 || power >= 1.0 {
            return None;
        }
        let axis = if is_said(sw.get("hinge")) {
            let [hx, hy] = pair_f32(sw.get("hinge"))?;
            let long = hx.hypot(hy);
            if !(long > 0.0 && long.is_finite()) {
                return None;
            }
            [hx / long, hy / long, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        };
        let listed: &[Value] = match sw.get("joints") {
            None | Some(Value::Null) => &[],
            Some(Value::Array(list)) => list,
            Some(one @ Value::Object(_)) => std::slice::from_ref(one),
            Some(_) => return None,
        };
        if listed.len() > BONE_JOINTS - 1 {
            return None;
        }
        let mut chain = Self {
            axis,
            joints: [BoneJoint::default(); BONE_JOINTS],
            len: 1,
            pace: 0.5 / f64::from(duration),
            phase: f64::from(phase),
            power: f64::from(power),
            now: [[0.0; 4]; BONE_JOINTS],
        };
        chain.joints[0] = BoneJoint {
            x: about[0],
            y: about[1],
            angle,
            set,
            soft: 1.0,
            ..BoneJoint::default()
        };
        for raw in listed {
            let joint = raw.as_object()?;
            let at = pair_f32(joint.get("about"))?;
            let soft = said_f32(joint.get("soft"), 0.06)?;
            if soft <= 0.0 {
                return None;
            }
            let from = chain.joints[chain.len - 1];
            let (fx, fy) = (at[0] - from.x, at[1] - from.y);
            let far = match fx.hypot(fy) {
                d if d > 0.0 && d.is_finite() => d,
                _ => 1.0,
            };
            chain.joints[chain.len] = BoneJoint {
                x: at[0],
                y: at[1],
                dx: fx / far,
                dy: fy / far,
                angle: finite_f32(joint.get("angle")?)?,
                set: said_f32(joint.get("set"), 0.0)?,
                late: said_f32(joint.get("late"), 0.0)?,
                soft,
            };
            chain.len += 1;
        }
        Some(chain)
    }

    /// Where each joint is at `moment`, and how far it is turned (web `bonesAt`): each joint is
    /// carried by every joint before it, turned by that joint's whole angle.
    pub(super) fn bones_at(&mut self, moment: f64) {
        for k in 0..self.len {
            let joint = self.joints[k];
            let turn = self.pace * moment + self.phase - f64::from(joint.late);
            let round = TAU * (turn - turn.floor());
            let mut place = [joint.x, joint.y, 0.0];
            for q in 0..k {
                let [x, y, z, angle] = self.now[q];
                turned_about(&mut place, self.axis, [x, y, z], angle);
            }
            let swung = (round + self.power * round.sin()).sin() as f32;
            self.now[k] = [place[0], place[1], place[2], joint.set + joint.angle * swung];
        }
    }

    /// Where a dot painted at `(x, y)` is now (web `bent`): across, down, and how far out of its
    /// painting. The root turns it wholly; each later joint by a smoothstep share of how far past
    /// that joint the dot lies along the limb (`soft` long, centred on the joint).
    pub(super) fn bent(&self, x: f32, y: f32) -> [f32; 3] {
        let mut out = [x, y, 0.0];
        for k in 0..self.len {
            let joint = &self.joints[k];
            let share = if k == 0 {
                1.0
            } else {
                let past = ((x - joint.x) * joint.dx + (y - joint.y) * joint.dy) / joint.soft + 0.5;
                let t = past.clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            };
            if share > 0.0 {
                let [jx, jy, jz, angle] = self.now[k];
                turned_about(&mut out, self.axis, [jx, jy, jz], share * angle);
            }
        }
        out
    }
}

/// Turns `p` by `angle` about the unit line `axis` through `center` (Rodrigues; web `turnedAbout`).
/// With `axis = [0, 0, 1]` this is exactly the planar `(dx·c − dy·s, dx·s + dy·c)` turn.
fn turned_about(p: &mut [f32; 3], axis: [f32; 3], center: [f32; 3], angle: f32) {
    let (s, c) = angle.sin_cos();
    let [ax, ay, az] = axis;
    let (ex, ey, ez) = (p[0] - center[0], p[1] - center[1], p[2] - center[2]);
    let along = (ax * ex + ay * ey + az * ez) * (1.0 - c);
    p[0] = center[0] + ex * c + (ay * ez - az * ey) * s + ax * along;
    p[1] = center[1] + ey * c + (az * ex - ax * ez) * s + ay * along;
    p[2] = center[2] + ez * c + (ax * ey - ay * ex) * s + az * along;
}

pub(super) fn decode_swing(sw: &Map<String, Value>, parts: Option<&[String]>) -> Option<SwingMotion> {
    let raw = super::schema::from_map::<super::schema::RawSwing>(sw)?;
    let part_index = match raw.part.as_ref() {
        None | Some(Value::Null) => -1,
        Some(Value::String(name)) => {
            let idx = parts?.iter().position(|p| p.as_str() == name.as_str())?;
            i32::from(i16::try_from(idx).ok()?)
        }
        Some(_) => return None,
    };
    let about = raw.about.as_ref().and_then(Value::as_array);
    let set = said_f32(raw.set.as_ref(), 0.0);
    let boned = is_said(raw.hinge.as_ref()) || is_said(raw.joints.as_ref()) || set != Some(0.0);
    let chain = if boned {
        Some(BoneChain::decode(sw, part_index, set?)?)
    } else {
        None
    };
    Some(SwingMotion {
        part_index,
        about_x: about.and_then(|a| a.first()).and_then(Value::as_f64).unwrap_or(0.0) as f32,
        about_y: about.and_then(|a| a.get(1)).and_then(Value::as_f64).unwrap_or(0.0) as f32,
        angle: num_f32(raw.angle.as_ref(), 0.05),
        duration: num_f32(raw.duration.as_ref(), 2.5).max(0.2),
        phase: num_f32(raw.phase.as_ref(), 0.0),
        lag: num_f32(raw.lag.as_ref(), 0.0),
        chain,
    })
}
