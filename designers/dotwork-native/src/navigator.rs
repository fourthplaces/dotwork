//! The navigator: a map of the whole plane at the foot of the sidebar. Every canvas in its own
//! shape, the selected one outlined, and a box for what's on screen. Drag the box to pan, click
//! to jump there, pinch on the map to zoom.
//!
//! Native, in the sidebar's bottom accessory (macOS 26), so it sits in the sidebar's glass. GPUI
//! draws beneath the sidebar and couldn't show through it.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityImageRole, NSAnimatablePropertyContainer, NSBezierPath, NSColor, NSCursor, NSEvent, NSResponder,
    NSSplitViewController, NSSplitViewItemAccessoryViewController, NSView, NSWindow,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSPoint, NSRect, NSSize, NSString};

/// The card's height, and the margin from its edge to the plane's extent.
const HEIGHT: f64 = 120.;
const PAD: f64 = 8.;
/// Room under the card. AppKit insets the accessory 10 pt at the sides but leaves the card on the
/// glass's bottom edge, so this makes the bottom match the sides.
const FOOT: f64 = 9.;
/// The sidebar glass's corner (about 18 pt, measured) less the 10 pt inset, so the corners nest.
const RADIUS: f64 = 8.;
/// The map's width when it's made. AppKit then sizes it to the sidebar.
const START_WIDTH: f64 = 200.;
/// The margin around everything the map shows, as a share of the longer side.
const REACH_MARGIN: f32 = 0.04;
/// The smallest a canvas draws, and its corners.
const MIN_SHAPE: f64 = 2.;
const SHAPE_RADIUS: f64 = 2.;
/// The line the selection's ring and the box are stroked with.
const LINE: f64 = 1.5;
/// The selection's ring: how far outside its canvas the line's middle runs, and its corners.
const RING_OUTSET: f64 = 1.5;
const RING_RADIUS: f64 = 3.;
/// The box for what's on screen: its corners, and how strongly it's filled with the label colour.
const BOX_RADIUS: f64 = 4.;
const BOX_FILL_OPACITY: f64 = 0.08;

/// One canvas on the map.
#[derive(Clone, Copy, PartialEq)]
pub struct Shape {
    pub world: [f32; 4],
    /// Whether it runs a look; empty canvases are fainter.
    pub filled: bool,
    pub selected: bool,
}

/// What the map shows: the canvases, the part of the plane on screen, and whether the window is
/// key (the selection is accent only then, as on the plane).
#[derive(Clone, PartialEq, Default)]
pub struct Picture {
    pub shapes: Vec<Shape>,
    pub viewport: [f32; 4],
    pub active: bool,
}

/// What someone did on the map.
#[derive(Clone, Copy)]
pub enum Move {
    /// Put the plane's top-left at this world point.
    To((f32, f32)),
    /// Zoom by this factor around the middle of the plane.
    Zoom(f32),
}

/// World to map: the world point at `at`, and points per world unit.
#[derive(Clone, Copy)]
struct Frame {
    world: (f64, f64),
    scale: f64,
    at: (f64, f64),
}

impl Frame {
    /// `world` (x, y, w, h) fit and centred in `area`.
    fn fit(area: NSRect, world: [f32; 4]) -> Self {
        let (w, h) = (f64::from(world[2].max(1.)), f64::from(world[3].max(1.)));
        let scale = (area.size.width / w).min(area.size.height / h);
        let at = (
            area.origin.x + (area.size.width - w * scale) / 2.,
            area.origin.y + (area.size.height - h * scale) / 2.,
        );
        Self { world: (f64::from(world[0]), f64::from(world[1])), scale, at }
    }

    fn rect(&self, r: [f32; 4]) -> NSRect {
        NSRect::new(
            NSPoint::new(
                self.at.0 + (f64::from(r[0]) - self.world.0) * self.scale,
                self.at.1 + (f64::from(r[1]) - self.world.1) * self.scale,
            ),
            NSSize::new(f64::from(r[2]) * self.scale, f64::from(r[3]) * self.scale),
        )
    }

    fn point(&self, p: NSPoint) -> (f32, f32) {
        (((p.x - self.at.0) / self.scale + self.world.0) as f32, ((p.y - self.at.1) / self.scale + self.world.1) as f32)
    }
}

/// Every canvas and the box, with a margin, so the box never leaves the map.
fn reach(p: &Picture) -> [f32; 4] {
    let v = p.viewport;
    let (mut min, mut max) = ((v[0], v[1]), (v[0] + v[2], v[1] + v[3]));
    for s in &p.shapes {
        let r = s.world;
        min = (min.0.min(r[0]), min.1.min(r[1]));
        max = (max.0.max(r[0] + r[2]), max.1.max(r[1] + r[3]));
    }
    let pad = REACH_MARGIN * (max.0 - min.0).max(max.1 - min.1);
    [min.0 - pad, min.1 - pad, max.0 - min.0 + 2. * pad, max.1 - min.1 + 2. * pad]
}

fn grow(r: NSRect, by: f64) -> NSRect {
    NSRect::new(
        NSPoint::new(r.origin.x - by, r.origin.y - by),
        NSSize::new(r.size.width + 2. * by, r.size.height + 2. * by),
    )
}

fn contains(r: NSRect, p: NSPoint) -> bool {
    p.x >= r.origin.x && p.x <= r.origin.x + r.size.width && p.y >= r.origin.y && p.y <= r.origin.y + r.size.height
}

fn rounded(r: NSRect, radius: f64) -> Retained<NSBezierPath> {
    let radius = radius.min(r.size.width / 2.).min(r.size.height / 2.);
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, radius, radius)
}

/// A drag in progress: the map holds still under it, and the box keeps its grip.
#[derive(Clone, Copy)]
struct Drag {
    frame: Frame,
    grab: (f32, f32),
}

pub struct Ivars {
    picture: RefCell<Picture>,
    drag: Cell<Option<Drag>>,
    on_move: Box<dyn Fn(Move)>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DotworkNavigatorMap"]
    #[ivars = Ivars]
    pub struct Map;

    impl Map {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            self.draw();
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let p = self.convertPoint_fromView(event.locationInWindow(), None);
            let picture = self.ivars().picture.borrow().clone();
            if picture.shapes.is_empty() {
                return;
            }
            let frame = self.frame_for(&picture);
            let v = picture.viewport;
            // Grabbing the box keeps the grip; anywhere else, the box jumps to centre there.
            let inside = contains(frame.rect(v), p);
            let world = frame.point(p);
            let grab = if inside { (world.0 - v[0], world.1 - v[1]) } else { (v[2] / 2., v[3] / 2.) };
            self.ivars().drag.set(Some(Drag { frame, grab }));
            NSCursor::closedHandCursor().set();
            if !inside {
                self.move_box(world, grab);
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let Some(drag) = self.ivars().drag.get() else { return };
            let p = self.convertPoint_fromView(event.locationInWindow(), None);
            self.move_box(drag.frame.point(p), drag.grab);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _: &NSEvent) {
            self.ivars().drag.set(None);
            self.setNeedsDisplay(true);
            self.refresh_cursor();
        }

        #[unsafe(method(magnifyWithEvent:))]
        fn magnify(&self, event: &NSEvent) {
            (self.ivars().on_move)(Move::Zoom(1. + event.magnification() as f32));
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            let picture = self.ivars().picture.borrow();
            if picture.shapes.is_empty() {
                return;
            }
            let frame = self.frame_for(&picture);
            self.addCursorRect_cursor(frame.rect(picture.viewport), &NSCursor::openHandCursor());
        }
    }
);

impl Map {
    /// The card: the view less the room under it.
    fn card(&self) -> NSRect {
        let b = self.bounds();
        NSRect::new(b.origin, NSSize::new(b.size.width, (b.size.height - FOOT).max(0.)))
    }

    /// The map area: the card less its margin.
    fn area(&self) -> NSRect {
        grow(self.card(), -PAD)
    }

    /// The frozen frame mid-drag, so the map doesn't rescale under the pointer; else a fresh fit.
    fn frame_for(&self, picture: &Picture) -> Frame {
        match self.ivars().drag.get() {
            Some(drag) => drag.frame,
            None => Frame::fit(self.area(), reach(picture)),
        }
    }

    /// Put the box's grip under `world`, here at once and on the plane by the next frame.
    fn move_box(&self, world: (f32, f32), grab: (f32, f32)) {
        let origin = (world.0 - grab.0, world.1 - grab.1);
        {
            let mut picture = self.ivars().picture.borrow_mut();
            picture.viewport[0] = origin.0;
            picture.viewport[1] = origin.1;
        }
        self.setNeedsDisplay(true);
        (self.ivars().on_move)(Move::To(origin));
    }

    fn refresh_cursor(&self) {
        if let Some(window) = self.window() {
            window.invalidateCursorRectsForView(self);
        }
    }

    fn draw(&self) {
        let well = rounded(self.card(), RADIUS);
        NSColor::quaternarySystemFillColor().setFill();
        well.fill();
        well.addClip();

        let picture = self.ivars().picture.borrow();
        if picture.shapes.is_empty() {
            return;
        }
        let frame = self.frame_for(&picture);
        for s in &picture.shapes {
            let mut r = frame.rect(s.world);
            // Never smaller than a dot, however far the plane reaches.
            r.size.width = r.size.width.max(MIN_SHAPE);
            r.size.height = r.size.height.max(MIN_SHAPE);
            let fill = if s.filled { NSColor::tertiaryLabelColor() } else { NSColor::quaternaryLabelColor() };
            fill.setFill();
            rounded(r, SHAPE_RADIUS).fill();
        }
        // Rings after the shapes, so a neighbour can't cover them.
        for s in picture.shapes.iter().filter(|s| s.selected) {
            let ring = rounded(grow(frame.rect(s.world), RING_OUTSET), RING_RADIUS);
            ring.setLineWidth(LINE);
            let color = if picture.active { NSColor::controlAccentColor() } else { NSColor::secondaryLabelColor() };
            color.setStroke();
            ring.stroke();
        }
        // The stroke sits inside the box, so the box's edge is the screen's edge.
        let b = rounded(grow(frame.rect(picture.viewport), -LINE / 2.), BOX_RADIUS);
        NSColor::labelColor().colorWithAlphaComponent(BOX_FILL_OPACITY).setFill();
        b.fill();
        b.setLineWidth(LINE);
        NSColor::labelColor().setStroke();
        b.stroke();
    }
}

/// The map, installed in a window's sidebar.
pub struct Navigator {
    map: Retained<Map>,
    accessory: Retained<NSSplitViewItemAccessoryViewController>,
}

impl Navigator {
    /// Add the map to the foot of `window`'s sidebar, the first item of its split view.
    pub fn install(window: &NSWindow, on_move: impl Fn(Move) + 'static) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let split = window.contentViewController()?.downcast::<NSSplitViewController>().ok()?;
        let sidebar = split.splitViewItems().firstObject()?;
        let map = Map::alloc(mtm).set_ivars(Ivars {
            picture: RefCell::new(Picture::default()),
            drag: Cell::new(None),
            on_move: Box::new(on_move),
        });
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(START_WIDTH, HEIGHT + FOOT));
        let map: Retained<Map> = unsafe { msg_send![super(map), initWithFrame: frame] };
        // AppKit sizes the accessory by Auto Layout, so the height is a constraint.
        map.heightAnchor().constraintEqualToConstant(HEIGHT + FOOT).setActive(true);
        map.setAccessibilityElement(true);
        map.setAccessibilityRole(Some(unsafe { NSAccessibilityImageRole }));
        map.setAccessibilityLabel(Some(&NSString::from_str("Navigator")));
        let accessory: Retained<NSSplitViewItemAccessoryViewController> =
            unsafe { msg_send![NSSplitViewItemAccessoryViewController::alloc(mtm), init] };
        accessory.setView(&map);
        sidebar.addBottomAlignedAccessoryViewController(&accessory);
        Some(Self { map, accessory })
    }

    /// Show `picture`, redrawing only when it changed. Hidden while the plane is empty.
    pub fn show(&self, picture: Picture) {
        let hidden = picture.shapes.is_empty();
        if self.accessory.isHidden() != hidden {
            // Through the animator: set directly, AppKit parks it below the window and leaves it.
            self.accessory.animator().setHidden(hidden);
        }
        let changed = {
            let mut current = self.map.ivars().picture.borrow_mut();
            let changed = *current != picture;
            if changed {
                *current = picture;
            }
            changed
        };
        if changed {
            self.map.setNeedsDisplay(true);
            if self.map.ivars().drag.get().is_none() {
                self.map.refresh_cursor();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_round_trips_and_keeps_the_box_in_view() {
        let picture = Picture {
            shapes: vec![Shape { world: [0., 0., 960., 540.], filled: true, selected: true }],
            viewport: [2000., 100., 400., 300.],
            active: true,
        };
        let world = reach(&picture);
        // The box is far right of the canvas, and still inside what the map shows.
        assert!(world[0] < 0. && world[0] + world[2] > 2400.);
        let area = NSRect::new(NSPoint::new(8., 8.), NSSize::new(204., 104.));
        let frame = Frame::fit(area, world);
        let r = frame.rect(picture.viewport);
        let back = frame.point(r.origin);
        assert!((back.0 - 2000.).abs() < 0.01 && (back.1 - 100.).abs() < 0.01);
        assert!(r.origin.x + r.size.width <= 212.01 && r.origin.y >= 7.99);
    }
}
