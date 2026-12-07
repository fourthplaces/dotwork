//! The timeline: a shelf along the bottom of the canvas area where dials move over time.
//!
//! Each row is a clip, after DialKit's: one dial going from one value to another, starting at
//! a time, over a length, with one curve. Drag a clip to move it, drag its ends to trim it,
//! click it to edit its curve and values. Press the ruler or an empty lane to scrub, which
//! pauses playback until you let go. Cmd-scroll or pinch zooms on the pointer; scrolling
//! sideways pans once zoomed.
//!
//! The timeline sends its values straight to the engine as time moves. They aren't hand
//! changes, so they leave no undo steps and no overrides behind.
//!
//! | File             | What's in it                                                  |
//! |------------------|---------------------------------------------------------------|
//! | `mod.rs`         | a clip, a timeline, and each dial's value at a time           |
//! | `playback.rs`    | playing, scrubbing, zooming, and adding, moving, removing clips |
//! | `shelf.rs`       | the drawer: header, ruler, rows of bars, the playhead         |
//! | `clip_editor.rs` | the editor that opens over a clip's bar                       |

mod clip_editor;
mod playback;
mod shelf;

use std::collections::HashMap;
use std::time::Instant;

use self::shelf::MAJOR_GAP;
use crate::plane::Board;
use crate::transition::Transition;

/// Each animated dial's value at the playhead on canvas `board`, for the inspector to show.
pub fn animated(board: &Board) -> HashMap<String, f64> {
    board.timeline.values(board.timeline.time).into_iter().collect()
}

/// How tall the shelf is when it first opens.
pub const DEFAULT_HEIGHT: f32 = 236.;
/// The shortest the shelf can be dragged.
pub const MIN_HEIGHT: f32 = 140.;
/// The shortest a clip can be, in seconds.
const MIN_CLIP: f64 = 0.05;
/// A clip's length is read as at least this many seconds, so a clip with no length still has
/// one to divide by.
const LEAST_LENGTH: f64 = 1e-6;
/// Every timeline can zoom in at least this far.
const LEAST_MAX_ZOOM: f64 = 8.;
/// The finest ticks, in seconds, that the deepest zoom spreads a major gap apart.
const FINEST_TICKS: f64 = 0.01;

/// One dial moving from `from` to `to`, starting at `at` seconds, over `length` seconds.
#[derive(Clone, Debug)]
pub struct Clip {
    /// Its own for as long as it lives. Rows shift when a clip is removed, so anything that
    /// outlasts a frame (an open editor, a drag, a value being typed) names the clip by this.
    pub id: u64,
    pub dial: String,
    pub at: f64,
    pub length: f64,
    pub from: f64,
    pub to: f64,
    /// Its curve. The clip's length is its duration.
    pub transition: Transition,
}

impl Clip {
    fn value(&self, t: f64) -> f64 {
        let p = ((t - self.at) / self.length.max(LEAST_LENGTH)).clamp(0., 1.);
        self.from + (self.to - self.from) * self.transition.eval(p)
    }
}

pub struct Timeline {
    pub clips: Vec<Clip>,
    /// How many seconds it spans.
    pub length: f64,
    pub time: f64,
    pub playing: bool,
    /// 1 shows the whole length; more shows less of it, from `start`.
    zoom: f64,
    start: f64,
    tick: Option<Instant>,
    /// While scrubbing: whether it was playing, to carry on when the scrub ends.
    resume: Option<bool>,
    /// The clip whose editor is open, by id.
    open: Option<u64>,
    next_clip: u64,
}

/// How long a new timeline runs, in seconds.
const DEFAULT_LENGTH: f64 = 5.;
/// A new clip's length, and how far it moves its dial: this share of the dial's range.
const NEW_CLIP_LENGTH: f64 = 1.;
const NEW_CLIP_TRAVEL: f64 = 0.25;

impl Default for Timeline {
    fn default() -> Self {
        Self {
            clips: Vec::new(),
            length: DEFAULT_LENGTH,
            time: 0.,
            playing: false,
            zoom: 1.,
            start: 0.,
            tick: None,
            resume: None,
            open: None,
            next_clip: 0,
        }
    }
}

impl Timeline {
    /// Stop where it is, as when its canvas stops being the selected one: only the selected
    /// canvas's timeline is stepped, so one left playing would jump ahead on coming back.
    pub fn leave(&mut self) {
        self.playing = false;
        self.resume = None;
        self.tick = None;
    }

    fn clip_mut(&mut self, id: u64) -> Option<&mut Clip> {
        self.clips.iter_mut().find(|c| c.id == id)
    }

    /// Whether any clip moves `dial`.
    fn animates(&self, dial: &str) -> bool {
        self.clips.iter().any(|c| c.dial == dial)
    }

    /// Each animated dial's value at `t`: before its first clip it holds that clip's start; after
    /// that, the latest clip to have started sets it.
    pub fn values(&self, t: f64) -> Vec<(String, f64)> {
        let mut by_dial: HashMap<&str, Vec<&Clip>> = HashMap::new();
        for c in &self.clips {
            by_dial.entry(c.dial.as_str()).or_default().push(c);
        }
        let mut out: Vec<(String, f64)> = by_dial
            .into_iter()
            .map(|(dial, mut clips)| {
                clips.sort_by(|a, b| a.at.total_cmp(&b.at));
                let v = match clips.iter().rev().find(|c| c.at <= t) {
                    Some(c) => c.value(t),
                    None => clips[0].from,
                };
                (dial.to_owned(), v)
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    fn max_zoom(&self, lane: f32) -> f64 {
        // Deep enough that 10 ms ticks sit a major gap apart.
        LEAST_MAX_ZOOM.max(MAJOR_GAP * self.length / (FINEST_TICKS * lane.max(1.) as f64))
    }

    fn clamp_view(&mut self, lane: f32) {
        self.zoom = self.zoom.clamp(1., self.max_zoom(lane));
        self.start = self.start.clamp(0., (self.length - self.length / self.zoom).max(0.));
    }

    /// Points per second across a lane `lane` wide.
    fn pps(&self, lane: f32) -> f64 {
        lane.max(1.) as f64 * self.zoom / self.length
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.).round() / 100.
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transition::Kind;

    fn clip(at: f64, length: f64, from: f64, to: f64) -> Clip {
        Clip { id: 0, dial: "x".into(), at, length, from, to, transition: Transition { kind: Kind::Easing, ease: [0., 0., 1., 1.], bounce: 0., duration: length } }
    }

    #[test]
    fn values_hold_before_and_after() {
        let tl = Timeline { clips: vec![clip(1., 2., 0., 10.)], ..Default::default() };
        assert_eq!(tl.values(0.)[0].1, 0.);
        assert!((tl.values(2.)[0].1 - 5.).abs() < 1e-6);
        assert_eq!(tl.values(4.)[0].1, 10.);
    }

    #[test]
    fn the_latest_clip_to_start_wins() {
        let tl = Timeline { clips: vec![clip(0., 1., 0., 10.), clip(2., 1., 10., 0.)], ..Default::default() };
        assert_eq!(tl.values(1.5)[0].1, 10.);
        assert_eq!(tl.values(3.)[0].1, 0.);
    }

    #[test]
    fn leaving_a_timeline_stops_it_where_it_is() {
        let mut tl = Timeline { clips: vec![clip(0., 1., 0., 10.)], time: 0.4, playing: true, resume: Some(true), tick: Some(Instant::now()), ..Default::default() };
        tl.leave();
        assert!(!tl.playing && tl.resume.is_none() && tl.tick.is_none());
        assert_eq!(tl.time, 0.4);
    }

    #[test]
    fn a_timeline_knows_which_dials_it_moves() {
        let tl = Timeline { clips: vec![clip(0., 1., 0., 10.)], ..Default::default() };
        assert!(tl.animates("x"));
        assert!(!tl.animates("y"));
    }
}
