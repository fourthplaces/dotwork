//! Text sizes, in points. They're the macOS text styles' sizes (Human Interface Guidelines,
//! Typography), named by style, so a row's text is picked by its role and not by a number.

/// Title 3: a canvas's name at the top of the inspector, the empty plane's message.
pub const TITLE: f32 = 15.;
/// Body: values, the thread with Claude, a section's heading.
pub const BODY: f32 = 13.;
/// Callout: a row's name and the value boxes.
pub const CALLOUT: f32 = 12.;
/// Subheadline: secondary lines, like a canvas's frame size.
pub const SUBHEAD: f32 = 11.;
/// Footnote: the smallest system style, for a tag on a staged look.
pub const FOOTNOTE: f32 = 10.;
/// Smaller than any system style, for the timeline's tick and bar labels, which have to fit
/// between ticks.
pub const TICK: f32 = 9.5;
