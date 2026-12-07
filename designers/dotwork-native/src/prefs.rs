//! What the app remembers between launches, in its defaults (`NSUserDefaults`): every key it
//! uses is named here, and each value is checked as it's read, so a stale or hand-edited
//! default can't put the app somewhere it can't draw.

use std::path::PathBuf;

use objc2_foundation::{NSArray, NSString, NSUserDefaults};

use crate::canvases::FRAMES;
use crate::inspector::{DEFAULT_WIDTH, MAX_WIDTH, MIN_WIDTH};
use crate::playbar::CAPS;

const INSPECTOR_WIDTH: &str = "InspectorWidth";
const NEW_CANVAS_FRAME: &str = "NewCanvasFrame";
const FRAME_RATE: &str = "FrameRate";
const RECENT_PROJECTS: &str = "RecentProjects";

fn defaults() -> objc2::rc::Retained<NSUserDefaults> {
    NSUserDefaults::standardUserDefaults()
}

/// An index into a list `count` long; anything else reads as the first.
fn index(key: &str, count: usize) -> usize {
    let n = defaults().integerForKey(&NSString::from_str(key));
    usize::try_from(n).ok().filter(|&n| n < count).unwrap_or(0)
}

fn set_index(key: &str, value: usize) {
    defaults().setInteger_forKey(value as isize, &NSString::from_str(key));
}

/// The inspector width someone last dragged to, or the default.
pub fn inspector_width() -> f32 {
    let v = defaults().doubleForKey(&NSString::from_str(INSPECTOR_WIDTH)) as f32;
    if (MIN_WIDTH..=MAX_WIDTH).contains(&v) { v } else { DEFAULT_WIDTH }
}

pub fn set_inspector_width(width: f32) {
    defaults().setDouble_forKey(width as f64, &NSString::from_str(INSPECTOR_WIDTH));
}

/// The size the New Canvas sheet starts on, as an index into `FRAMES`.
pub fn new_canvas_frame() -> usize {
    index(NEW_CANVAS_FRAME, FRAMES.len())
}

pub fn set_new_canvas_frame(frame: usize) {
    set_index(NEW_CANVAS_FRAME, frame);
}

/// The frame rate a new window starts at, as an index into `CAPS`.
pub fn frame_rate() -> usize {
    index(FRAME_RATE, CAPS.len())
}

pub fn set_frame_rate(rate: usize) {
    set_index(FRAME_RATE, rate);
}

/// The projects opened lately, as saved: newest first.
pub fn recent_projects() -> Vec<PathBuf> {
    let Some(paths) = defaults().stringArrayForKey(&NSString::from_str(RECENT_PROJECTS)) else {
        return Vec::new();
    };
    paths.iter().map(|p| PathBuf::from(p.to_string())).collect()
}

pub fn set_recent_projects(paths: &[PathBuf]) {
    let strings: Vec<_> = paths.iter().map(|p| NSString::from_str(&p.to_string_lossy())).collect();
    let array = NSArray::from_retained_slice(&strings);
    // SAFETY: an array of strings is a property list, which is all defaults can hold.
    unsafe { defaults().setObject_forKey(Some(&array), &NSString::from_str(RECENT_PROJECTS)) };
}
