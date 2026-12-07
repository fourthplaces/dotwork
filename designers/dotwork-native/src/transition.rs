//! How a change moves from one value to the next: a cubic Bézier over a duration, or a spring
//! that settles by the end of its duration. Both are the engine's own curves, so a graph of
//! [`Transition::eval`] is exactly what the canvas plays.
//!
//! It keeps both shapes, so switching between Easing and Spring brings back the last edits.

use dotwork_player_ffi::Curve;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Easing,
    Spring,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    pub kind: Kind,
    /// CSS `cubic-bezier(x1, y1, x2, y2)`.
    pub ease: [f64; 4],
    /// 0 (none) to [`MAX_BOUNCE`].
    pub bounce: f64,
    pub duration: f64,
}

/// The engine's spring takes no more bounce than this.
pub const MAX_BOUNCE: f64 = 0.9;
/// The shortest and longest a transition can last, in seconds.
pub const DURATION: (f64, f64) = (0.1, 2.0);
/// How far a handle may pull the curve above 1 or below 0.
pub const EASE_Y: (f64, f64) = (-1.0, 2.0);
/// Ease numbers keep two decimals: times this, rounded, divided back.
pub const EASE_ROUND: f64 = 100.;

/// A new transition's easing: the CSS `ease` curve.
const DEFAULT_EASE: [f64; 4] = [0.25, 0.1, 0.25, 1.0];
/// A new transition's spring bounce.
const DEFAULT_BOUNCE: f64 = 0.2;
/// A new transition's duration, in seconds.
const DEFAULT_DURATION: f64 = 0.55;

impl Default for Transition {
    fn default() -> Self {
        Self { kind: Kind::Spring, ease: DEFAULT_EASE, bounce: DEFAULT_BOUNCE, duration: DEFAULT_DURATION }
    }
}

impl Transition {
    pub fn curve(self) -> Curve {
        match self.kind {
            Kind::Easing => {
                let [a, b, c, d] = self.ease;
                Curve::Cubic(a, b, c, d)
            }
            Kind::Spring => Curve::Spring { bounce: self.bounce },
        }
    }

    /// Progress at 0-1 time; a spring or a handle above 1 overshoots on the way.
    pub fn eval(self, t: f64) -> f64 {
        self.curve().eval(t)
    }

    /// The four Bézier numbers as typed: `0.25, 0.1, 0.25, 1`.
    pub fn ease_text(self) -> String {
        self.ease.map(|v| format!("{}", (v * EASE_ROUND).round() / EASE_ROUND)).join(", ")
    }
}

/// Four numbers, commas or spaces between: x values must be 0-1, y values are held to
/// [`EASE_Y`]. Anything else is `None`.
pub fn parse_ease(text: &str) -> Option<[f64; 4]> {
    let n: Vec<f64> = text
        .trim()
        .trim_start_matches("cubic-bezier(")
        .trim_end_matches(')')
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    let [x1, y1, x2, y2] = n[..] else { return None };
    if !(0.0..=1.0).contains(&x1) || !(0.0..=1.0).contains(&x2) || !n.iter().all(|v| v.is_finite()) {
        return None;
    }
    Some([x1, y1.clamp(EASE_Y.0, EASE_Y.1), x2, y2.clamp(EASE_Y.0, EASE_Y.1)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_typed_eases() {
        assert_eq!(parse_ease("0.25, 0.1, 0.25, 1"), Some([0.25, 0.1, 0.25, 1.]));
        assert_eq!(parse_ease("cubic-bezier(.4 0 .2 1)"), Some([0.4, 0., 0.2, 1.]));
        assert_eq!(parse_ease("0, 3, 1, -2"), Some([0., 2., 1., -1.]));
        assert_eq!(parse_ease("1.2, 0, 0, 1"), None);
        assert_eq!(parse_ease("0, 0, 1"), None);
        assert_eq!(parse_ease("a, b, c, d"), None);
    }

    #[test]
    fn writes_what_it_reads() {
        let t = Transition { kind: Kind::Easing, ease: [1., -0.4, 0.5, 1.], ..Default::default() };
        assert_eq!(t.ease_text(), "1, -0.4, 0.5, 1");
        assert_eq!(parse_ease(&t.ease_text()), Some(t.ease));
    }
}
