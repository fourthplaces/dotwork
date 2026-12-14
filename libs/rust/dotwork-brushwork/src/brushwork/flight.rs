//! The flight stroke: how a dot in a real, continuous scene change is laid down.
//!
//! While paint travels (a routed transition, or a shared hold gliding to a new place or size),
//! each stroke follows the way its head actually went on screen: the step between this frame's
//! final head and the last one (local motion, wind and projection all included). At low speed it
//! is the dot's own local look (painted dab or guide stroke); as speed builds it turns smoothly
//! onto the flight tangent, lengthens to a bounded painterly stroke and bends with the turn of
//! its heading. Allocation-free: the per-dot headings are reserved at load.

/// Longest flight stroke, in stroke radii (approached gently, never a long line).
const MAX_RADII: f32 = 3.5;
/// Smoothing of the heading: share of the new step taken per 1/60 s (rescaled by the real gap).
const RESPONSE: f32 = 0.5;
/// Reference frame for speeds: every step is measured in screen px per 1/60 s, so 30, 60 and
/// 120 Hz playback draw the same strokes.
const REF_FRAME_SECONDS: f64 = 1.0 / 60.0;
/// Shortest gap trusted for rescaling (a faster clock would blow tiny jitters up).
const MIN_GAP_SECONDS: f64 = 1.0 / 480.0;
/// Speeds (px per 1/60 s) over which flight takes over from the local look. Fixed in screen px,
/// not radii, so wide dabs point along their travel just as early as fine ones.
const TAKEOVER_START: f32 = 0.35;
const TAKEOVER_FULL: f32 = 1.3;
/// Soft length term: at `TAKEOVER_FULL` the stroke is ~1.3 radii (`x / (1 + x)` of the cap).
const LENGTH_GAIN: f32 = 0.4545;
/// Band (px) over which a dab's drawn stroke turns from its painted angle onto the flight, just
/// past the shader's 0.35 px stroke line and below the shortest full-speed stroke (0.65 px).
const TURN_BAND: (f32, f32) = (0.35, 0.6);
/// Largest real-time gap between two consecutive flight frames.
const MAX_GAP_SECONDS: f64 = 0.12;
/// Largest scene-position step between two consecutive flight frames.
const MAX_SCENE_STEP: f32 = 0.08;

/// Per (instance, painting) flight history: for each sampled dot the previous smoothed heading
/// and the last frame's own scaled step (screen px per 1/60 s), plus that frame's smoothing
/// response, so its smoothed heading is rebuilt exactly (see `smoothed`). Only flight frames ever
/// read or keep it.
#[derive(Debug, Clone)]
pub(super) struct FlightTrack {
    headings: Vec<[f32; 4]>,
    /// Response of the frame that wrote `headings`.
    response: f32,
    /// Response of the frame being drawn; becomes `response` on `finish`.
    pending: f32,
    len: usize,
    stride: usize,
    time: f64,
    scene: f32,
}

/// Whether this frame may read the last one: `history` when it directly follows it, `same` when
/// it is that very frame again (a re-render), so nothing advances.
#[derive(Debug, Clone, Copy)]
pub(super) struct FlightFrame {
    pub history: bool,
    pub same: bool,
    /// Factor turning this frame's head step into px per 1/60 s.
    scale: f32,
    /// Share of the new step the smoothed heading takes this frame.
    response: f32,
}

/// The dot's own look without flight: its unit guide direction (if it flows), that stroke's
/// length and bend, and its painted angle.
#[derive(Debug, Clone, Copy)]
pub(super) struct LocalLook {
    pub dir: Option<[f32; 2]>,
    pub seg: f32,
    pub bend: f32,
    pub painted_angle: f32,
}

impl FlightTrack {
    pub fn new(count: usize) -> Self {
        Self {
            headings: vec![[0.0; 4]; count],
            response: 0.0,
            pending: 0.0,
            len: 0,
            stride: 0,
            time: 0.0,
            scene: 0.0,
        }
    }

    pub fn forget(&mut self) {
        self.len = 0;
    }

    /// Checks the kept history against this frame (count, stride, time and scene position).
    pub fn begin(&self, count: usize, stride: usize, time: f64, scene: f32) -> FlightFrame {
        let gap = time - self.time;
        let step = scene - self.scene;
        let history = self.len == count
            && count <= self.headings.len()
            && self.stride == stride
            && gap.is_finite()
            && (0.0..=MAX_GAP_SECONDS).contains(&gap)
            && step.is_finite()
            && step.abs() <= MAX_SCENE_STEP;
        // A paused clock with the board still moving (or a zero gap) counts as one 60 Hz frame.
        let span = if history && gap > 0.0 { gap.max(MIN_GAP_SECONDS) } else { REF_FRAME_SECONDS };
        let frames = (span / REF_FRAME_SECONDS) as f32;
        FlightFrame {
            history,
            same: history && gap == 0.0 && step == 0.0,
            scale: 1.0 / frames,
            response: 1.0 - (1.0 - RESPONSE).powf(frames),
        }
    }

    /// Records the frame just drawn; `len` 0 when it was not a flight frame.
    pub fn finish(&mut self, len: usize, stride: usize, time: f64, scene: f32) {
        // A re-render never sets `pending`, so the kept response stands.
        self.response = self.pending;
        self.len = len;
        self.stride = stride;
        self.time = time;
        self.scene = scene;
    }

    /// Lays down sampled dot `n`: its tail `p0` and signed bend (px, along the left normal of
    /// `head - p0`), from its final `head` and (with history) its last head `old`.
    #[allow(clippy::too_many_arguments)]
    pub fn stroke(
        &mut self,
        n: usize,
        frame: FlightFrame,
        head: [f32; 2],
        old: [f32; 2],
        radius: f32,
        rendered_radius: f32,
        jump: f32,
        local: LocalLook,
    ) -> ([f32; 2], f32) {
        let r = radius.max(0.5);
        let rr = rendered_radius.max(1.0);
        let kept = if frame.history { self.headings[n] } else { [0.0; 4] };
        // `now` is the smoothed heading, `raw` this frame's own step; both px per 1/60 s.
        let kept_prev = [kept[0], kept[1]];
        let kept_raw = [kept[2], kept[3]];
        let (prev, now, raw) = if frame.same {
            // The very frame again: rebuild exactly what it drew.
            (kept_prev, smoothed(kept_prev, kept_raw, self.response), kept_raw)
        } else {
            self.pending = frame.response;
            let last = smoothed(kept_prev, kept_raw, self.response);
            let v = [head[0] - old[0], head[1] - old[1]];
            let step = v[0].hypot(v[1]);
            if !frame.history || !step.is_finite() || step > jump {
                // A wrap, seek or first frame: no velocity, the dot's own look.
                ([0.0; 2], [0.0; 2], [0.0; 2])
            } else {
                let vs = [v[0] * frame.scale, v[1] * frame.scale];
                let fresh = last[0] == 0.0 && last[1] == 0.0;
                // Past a right angle the old heading is stale, not lagging: restart from the step.
                let reversed = last[0] * vs[0] + last[1] * vs[1] < 0.0;
                if fresh || reversed {
                    ([0.0; 2], vs, vs)
                } else {
                    let k = frame.response;
                    (last, [mix(last[0], vs[0], k), mix(last[1], vs[1], k)], vs)
                }
            }
        };
        self.headings[n] = [prev[0], prev[1], raw[0], raw[1]];

        let lseg = if local.dir.is_some() { local.seg } else { 0.0 };
        let mut lbend = if local.dir.is_some() { local.bend } else { 0.0 };
        let speed = now[0].hypot(now[1]);
        let raw_speed = raw[0].hypot(raw[1]);
        // Takes over at once with the real step, eases off with the smoothed heading.
        let drive = speed.max(raw_speed);
        let w = smoothstep(TAKEOVER_START, TAKEOVER_FULL, drive);
        if w <= 0.0 {
            return match local.dir {
                Some(d) => ([head[0] - d[0] * lseg, head[1] - d[1] * lseg], lbend),
                None => (head, 0.0),
            };
        }
        // Point along where the head actually went this frame; the smoothed heading only
        // stands in when it did not move (a re-render, or a pause).
        let fdir = if raw_speed > 1e-6 {
            [raw[0] / raw_speed, raw[1] / raw_speed]
        } else {
            [now[0] / speed, now[1] / speed]
        };

        // Soft, bounded painterly length: ~1.3 radii at full takeover, toward `MAX_RADII`.
        let cap = MAX_RADII * r;
        let x = drive * LENGTH_GAIN;
        let flen = cap * x / (1.0 + x);
        // A guide keeps its own stroke through the handoff unless the flight runs longer.
        let seg = lseg + (flen - lseg).max(0.0) * w;
        // A dab only turns once it is drawn as a stroke, so crossing the shader's 0.35 px line
        // starts at its painted angle; it has fully turned by every full-speed length.
        let turn_share = if local.dir.is_some() { w } else { w * smoothstep(TURN_BAND.0, TURN_BAND.1, seg) };
        let dir = if turn_share >= 1.0 {
            fdir
        } else {
            let mut ldir = match local.dir {
                Some(d) => d,
                None => [local.painted_angle.cos(), local.painted_angle.sin()],
            };
            // A painted dab is an axis, not a heading: take the end that faces the flight.
            if local.dir.is_none() && ldir[0] * fdir[0] + ldir[1] * fdir[1] < 0.0 {
                ldir = [-ldir[0], -ldir[1]];
                lbend = -lbend;
            }
            let delta =
                (ldir[0] * fdir[1] - ldir[1] * fdir[0]).atan2(ldir[0] * fdir[0] + ldir[1] * fdir[1]);
            let (s, c) = (delta * turn_share).sin_cos();
            [ldir[0] * c - ldir[1] * s, ldir[0] * s + ldir[1] * c]
        };

        // Signed curvature from the turn of the smoothed heading over this frame's travel
        // (1/px); only trusted once both headings are well under way. `2·tan(θ/2)` stands in
        // for the angle (headings never differ by a right angle: reversals restart).
        let prev_speed = prev[0].hypot(prev[1]);
        let flight_bend = if prev_speed > 1e-6 && speed > 1e-6 {
            let cross = prev[0] * now[1] - prev[1] * now[0];
            let dot = prev[0] * now[0] + prev[1] * now[1];
            let turn = 2.0 * cross / (dot + prev_speed * speed).max(1e-6);
            let k = turn / speed.max(r);
            let trust = smoothstep(0.5 * r, 1.5 * r, speed.min(prev_speed));
            (0.5 * k * seg * seg).clamp(-0.6 * rr, 0.6 * rr) * trust
        } else {
            0.0
        };
        let bend = mix(lbend, flight_bend, w).clamp(-rr, rr);
        let bend = if bend.is_finite() { bend } else { 0.0 };
        ([head[0] - dir[0] * seg, head[1] - dir[1] * seg], bend)
    }
}

/// The smoothed heading a frame drew from its previous smoothed heading and its own step: the
/// step itself on a fresh start (no previous heading), else eased toward it by `response`.
fn smoothed(prev: [f32; 2], raw: [f32; 2], response: f32) -> [f32; 2] {
    if prev[0] == 0.0 && prev[1] == 0.0 {
        raw
    } else {
        [mix(prev[0], raw[0], response), mix(prev[1], raw[1], response)]
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: LocalLook = LocalLook { dir: None, seg: 0.0, bend: 0.0, painted_angle: 0.0 };

    fn draw(t: &mut FlightTrack, time: f64, head: [f32; 2], old: [f32; 2]) -> ([f32; 2], f32) {
        let frame = t.begin(1, 1, time, 0.0);
        let out = t.stroke(0, frame, head, old, 2.0, 2.0, 1e6, LOOK);
        t.finish(1, 1, time, 0.0);
        out
    }

    #[test]
    fn re_render_repeats_the_stroke_and_leaves_the_next_frame_alone() {
        // An accelerating, turning path with uneven gaps (so responses differ per frame).
        let path = [([0.0, 0.0], 0.0), ([2.0, 0.5], 1.0 / 60.0), ([6.0, 2.0], 2.5 / 60.0), ([12.0, 5.0], 3.5 / 60.0)];
        let mut a = FlightTrack::new(1);
        draw(&mut a, path[0].1, path[0].0, path[0].0);
        draw(&mut a, path[1].1, path[1].0, path[0].0);
        let first = draw(&mut a, path[2].1, path[2].0, path[1].0);
        let mut b = a.clone();
        // The same clock and board again, even with a stale `old`: identical stroke.
        assert_eq!(draw(&mut a, path[2].1, path[2].0, path[2].0), first);
        assert_eq!(draw(&mut a, path[2].1, path[2].0, path[1].0), first);
        // The following frame is exactly what it would have been without the re-renders.
        let next_a = draw(&mut a, path[3].1, path[3].0, path[2].0);
        let next_b = draw(&mut b, path[3].1, path[3].0, path[2].0);
        assert_eq!(next_a, next_b);
        assert!(next_a.1 != 0.0 || next_a.0 != path[3].0, "flight should be under way");
    }
}
