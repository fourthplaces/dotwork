//! The infinite plane: artboards placed in world points, seen through a pan and a zoom.

use std::cell::RefCell;
use std::rc::Rc;

use crate::stage::Stage;

/// One artboard: a canvas running a look, at a place and size on the plane.
pub struct Board {
    /// Stable for the canvas's life; indexes shift when canvases are deleted.
    pub id: u64,
    pub title: String,
    pub symbol: &'static str,
    /// What the canvas runs. An empty canvas has no stage, the default look and no bundle.
    pub stage: Option<Rc<RefCell<Stage>>>,
    pub look: Rc<crate::model::Look>,
    /// The bundle it was loaded from, so a duplicate can load the same project.
    pub bundle: Option<Rc<str>>,
    /// Why the last load failed, shown on the canvas.
    pub problem: Option<String>,
    /// x, y, width, height in world points.
    pub world: [f32; 4],
    pub station: usize,
    /// Each state layer's state and each driver's value, in the look's order.
    pub states: Vec<usize>,
    pub calm: bool,
    pub drivers: Vec<f64>,
    /// Dials changed by hand, which hold their value across stations.
    pub overrides: std::collections::HashMap<String, serde_json::Value>,
    /// Its conversation with Claude and the looks waiting to be tried.
    pub assist: crate::assist::Assist,
    /// Dials moving over time.
    pub timeline: crate::timeline::Timeline,
}

/// Room above each artboard for its title.
pub const TITLE_ROOM: f32 = 24.;
/// How far out and how far in the plane zooms.
pub const MIN_ZOOM: f32 = 0.02;
pub const MAX_ZOOM: f32 = 4.;
/// Room left around the canvases when the view fits them.
const FIT_MARGIN: f32 = 48.;
/// Zoom levels for the zoom buttons and ⌘= / ⌘−. Pinch zooms freely between them.
pub const LADDER: &[f32] = &[MIN_ZOOM, 0.05, 0.1, 0.25, 0.33, 0.5, 0.67, 1., 1.5, 2., 3., MAX_ZOOM];
/// Two zooms closer than this are the same rung.
const SAME_ZOOM: f32 = 1e-4;

/// The next rung of the zoom ladder strictly above (`up`) or below `zoom`, if there is one.
pub fn ladder_step(zoom: f32, up: bool) -> Option<f32> {
    if up {
        LADDER.iter().copied().find(|&r| r > zoom + SAME_ZOOM)
    } else {
        LADDER.iter().rev().copied().find(|&r| r < zoom - SAME_ZOOM)
    }
}

/// What part of the plane the window shows: the world point at the view's top-left, and scale.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub origin: (f32, f32),
    pub zoom: f32,
}

impl View {
    /// World rect to view-space rect (relative to the plane's top-left).
    pub fn to_screen(&self, r: [f32; 4]) -> [f32; 4] {
        [(r[0] - self.origin.0) * self.zoom, (r[1] - self.origin.1) * self.zoom, r[2] * self.zoom, r[3] * self.zoom]
    }

    /// Pan by a view-space delta, as two-finger scrolling does.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.origin.0 -= dx / self.zoom;
        self.origin.1 -= dy / self.zoom;
    }

    /// Zoom by a factor, keeping the world point under `at` (view space) still.
    pub fn zoom_by(&mut self, factor: f32, at: (f32, f32)) {
        let next = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let world = (self.origin.0 + at.0 / self.zoom, self.origin.1 + at.1 / self.zoom);
        self.origin = (world.0 - at.0 / next, world.1 - at.1 / next);
        self.zoom = next;
    }

    /// Fit `rect` (world) into a view of `size`, leaving `insets` (top, bottom) clear for the
    /// toolbar and the playback bar. Never zooms past 100%.
    pub fn fit(rect: [f32; 4], size: (f32, f32), insets: (f32, f32)) -> Self {
        let pad = FIT_MARGIN;
        let avail = ((size.0 - 2. * pad).max(1.), (size.1 - insets.0 - insets.1 - 2. * pad).max(1.));
        let zoom = (avail.0 / rect[2]).min(avail.1 / rect[3]).clamp(MIN_ZOOM, 1.);
        let origin = (
            rect[0] - (size.0 / zoom - rect[2]) / 2.,
            rect[1] - (insets.0 + pad) / zoom - (avail.1 / zoom - rect[3]) / 2.,
        );
        Self { origin, zoom }
    }
}

/// Everything on the plane, titles included.
pub fn extent(boards: &[Board]) -> [f32; 4] {
    let mut min = (f32::MAX, f32::MAX);
    let mut max = (f32::MIN, f32::MIN);
    for b in boards {
        min = (min.0.min(b.world[0]), min.1.min(b.world[1] - TITLE_ROOM));
        max = (max.0.max(b.world[0] + b.world[2]), max.1.max(b.world[1] + b.world[3]));
    }
    [min.0, min.1, max.0 - min.0, max.1 - min.1]
}

pub fn intersects(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer_still() {
        let mut view = View { origin: (10., -20.), zoom: 0.5 };
        let at = (300., 200.);
        let before = (view.origin.0 + at.0 / view.zoom, view.origin.1 + at.1 / view.zoom);
        view.zoom_by(1.7, at);
        let after = (view.origin.0 + at.0 / view.zoom, view.origin.1 + at.1 / view.zoom);
        assert!(near(before.0, after.0) && near(before.1, after.1));
    }

    #[test]
    fn zoom_stays_within_its_limits() {
        let mut view = View { origin: (0., 0.), zoom: 1. };
        view.zoom_by(1000., (0., 0.));
        assert_eq!(view.zoom, MAX_ZOOM);
        view.zoom_by(1e-6, (0., 0.));
        assert_eq!(view.zoom, MIN_ZOOM);
    }

    #[test]
    fn panning_moves_by_the_same_distance_at_any_zoom() {
        let mut view = View { origin: (0., 0.), zoom: 2. };
        view.pan(100., -50.);
        assert_eq!(view.origin, (-50., 25.));
    }

    #[test]
    fn fitting_centres_the_canvases_and_never_enlarges_them() {
        // A small canvas in a big window stays at 100%, in the middle of the room left.
        let view = View::fit([0., 0., 100., 100.], (1000., 800.), (50., 60.));
        assert_eq!(view.zoom, 1.);
        let r = view.to_screen([0., 0., 100., 100.]);
        assert!(near(r[0] + r[2] / 2., 500.));
        // A big one shrinks to fit between the insets and the margin.
        let view = View::fit([0., 0., 4000., 1000.], (1000., 800.), (50., 60.));
        let r = view.to_screen([0., 0., 4000., 1000.]);
        assert!(r[0] >= FIT_MARGIN - 1e-3 && r[0] + r[2] <= 1000. - FIT_MARGIN + 1e-3);
        assert!(r[1] >= 50. + FIT_MARGIN - 1e-3 && r[1] + r[3] <= 800. - 60. - FIT_MARGIN + 1e-3);
    }

    #[test]
    fn the_ladder_runs_between_the_zoom_limits() {
        assert_eq!(LADDER.first(), Some(&MIN_ZOOM));
        assert_eq!(LADDER.last(), Some(&MAX_ZOOM));
        assert!(LADDER.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(ladder_step(1., true), Some(1.5));
        assert_eq!(ladder_step(1., false), Some(0.67));
        assert_eq!(ladder_step(0.8, true), Some(1.));
        assert_eq!(ladder_step(MAX_ZOOM, true), None);
        assert_eq!(ladder_step(MIN_ZOOM, false), None);
    }

    #[test]
    fn rects_that_only_touch_do_not_intersect() {
        assert!(intersects([0., 0., 10., 10.], [5., 5., 10., 10.]));
        assert!(!intersects([0., 0., 10., 10.], [10., 0., 10., 10.]));
    }
}
