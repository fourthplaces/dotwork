//! The canvases' clock: a display link on the window's view, so they step once per screen refresh.
//!
//! A GPUI timer can be held back by whatever else the main thread is doing, and macOS delays an idle
//! app's timers (measured: gaps of 200 ms to a second). A display link fires every refresh in the
//! run loop's common modes, scrolling included, and pauses by itself while the window is hidden.

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::NSView;
use objc2_foundation::{MainThreadMarker, NSRunLoop, NSRunLoopCommonModes};
use objc2_quartz_core::CADisplayLink;

pub struct Ivars {
    on_frame: Box<dyn Fn()>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DotworkFrameClock"]
    #[ivars = Ivars]
    pub struct FrameClock;

    impl FrameClock {
        #[unsafe(method(frame:))]
        fn frame(&self, _link: &CADisplayLink) {
            (self.ivars().on_frame)();
        }
    }
);

/// Keeps the link and its target alive; dropping it stops the clock.
pub struct Running {
    link: Retained<CADisplayLink>,
    _clock: Retained<FrameClock>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.link.invalidate();
    }
}

/// Call `on_frame` once per refresh of the display `view` is on.
pub fn start(view: &NSView, on_frame: impl Fn() + 'static) -> Running {
    let mtm = MainThreadMarker::new().expect("the clock runs on the main thread");
    let clock = FrameClock::alloc(mtm).set_ivars(Ivars { on_frame: Box::new(on_frame) });
    let clock: Retained<FrameClock> = unsafe { msg_send![super(clock), init] };
    let link = unsafe { view.displayLinkWithTarget_selector(&clock, sel!(frame:)) };
    unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
    Running { link, _clock: clock }
}
