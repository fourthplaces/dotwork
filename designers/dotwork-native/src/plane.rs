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
pub const MIN_ZOOM: f32 = 0.02;
pub const MAX_ZOOM: f32 = 4.;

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
        let pad = 48.;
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
