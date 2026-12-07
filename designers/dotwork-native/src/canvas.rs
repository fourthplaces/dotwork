//! A GPUI element that hosts an NSView backed by a `CAMetalLayer`, beneath GPUI's own view.
//!
//! NativeGPUI places native views at an element's bounds each frame (`NativeHost::place`). With
//! `Layer::Below`, GPUI's transparent window paints its chrome over the canvas and keeps input.

use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

use gpui::{
    App, Bounds, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Style, Window,
};
use native_gpui::{Layer, NativeHost, element_key};
use objc2::rc::Retained;
use objc2::{MainThreadOnly, msg_send};
use objc2_app_kit::NSView;
use objc2_foundation::{NSRect, NSSize};
use objc2_quartz_core::CAMetalLayer;

use crate::stage::Stage;

/// The fewest pixels per world point a canvas draws at, however far out the plane is zoomed.
const MIN_DENSITY: f64 = 0.25;
/// The most a canvas draws at when zoomed in, as a multiple of the screen's pixels per point.
const MAX_OVERSAMPLE: f64 = 2.0;
/// Steps per whole pixel that the density moves in: 4 makes quarter steps.
const DENSITY_STEPS: f64 = 4.0;

/// `world` is the artboard's own size in points. The look always lays out at that size, so
/// zooming the plane scales the art rather than reflowing it; only the pixel density follows zoom.
pub fn metal_canvas(id: impl Into<ElementId>, stage: Rc<RefCell<Stage>>, world: (f64, f64)) -> MetalCanvas {
    MetalCanvas { id: id.into(), stage, world }
}

pub struct MetalCanvas {
    id: ElementId,
    stage: Rc<RefCell<Stage>>,
    world: (f64, f64),
}

/// Pixels per world point for a zoom, in quarter steps so a pinch doesn't rebuild the
/// swapchain on every event.
fn density(screen_scale: f64, zoom: f64) -> f64 {
    let raw = (screen_scale * zoom).clamp(MIN_DENSITY, screen_scale * MAX_OVERSAMPLE);
    (raw * DENSITY_STEPS).ceil() / DENSITY_STEPS
}

fn layer_of(view: &NSView) -> Option<Retained<CAMetalLayer>> {
    let layer = view.layer()?;
    layer.downcast::<CAMetalLayer>().ok()
}

impl gpui::Element for MetalCanvas {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style { size: gpui::Size::full(), ..Default::default() };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let mask = window.content_mask().bounds;
        let view = NativeHost::get(window, cx).place(element_key(id), Layer::Below, bounds, mask, |mtm, _| {
            let view: Retained<NSView> =
                unsafe { msg_send![NSView::alloc(mtm), initWithFrame: NSRect::ZERO] };
            let layer = CAMetalLayer::new();
            // Layer-hosting: set the layer before asking for one.
            view.setLayer(Some(&layer));
            view.setWantsLayer(true);
            view
        });

        let scale = window.scale_factor() as f64;
        let (w, h) = self.world;
        let zoom = f64::from(bounds.size.width) / w.max(1.0);
        let mut stage = self.stage.borrow_mut();
        let Some(layer) = layer_of(&view) else { return };
        let ptr = Retained::as_ptr(&layer) as *mut c_void;
        if stage.was_refused(ptr) {
            return;
        }
        if !stage.is_attached_to(ptr) {
            // A new view after time off screen means a new layer: attach to it. wgpu's surface
            // retains the layer it draws into, so the old one can't dangle.
            if let Err(e) = unsafe { stage.attach(ptr) } {
                eprintln!("canvas: {e}");
                return;
            }
        }
        layer.setContentsScale(scale);
        stage.resize(w, h, density(scale, zoom));
        let (pw, ph) = stage.drawable_size();
        layer.setDrawableSize(NSSize::new(pw as f64, ph as f64));
    }
}

impl IntoElement for MetalCanvas {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}
