//! The small languages inside look files: hex colours, transition curves and `when` conditions.
//!
//! Only reading lives here (the validator needs it, and every crate must agree on it); what a curve
//! or condition does at run time belongs to `dotwork-eval`.

/// Swift's `CharacterSet.whitespaces`: spaces and tabs, not line breaks.
pub(crate) fn trim_spaces(text: &str) -> &str {
    text.trim_matches(|c: char| {
        c == '\t' || (c.is_whitespace() && !matches!(c, '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'))
    })
}

/// The one way to write a colour: `#` then 6 or 8 lowercase hex digits. `None` when it isn't one.
/// The `#` may be left out and spaces around it are ignored; signs and other characters may not.
pub fn canonical_hex(hex: &str) -> Option<String> {
    let trimmed = trim_spaces(hex);
    let digits = trimmed.strip_prefix('#').unwrap_or(trimmed);
    let count = digits.chars().count();
    if (count == 6 || count == 8) && digits.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{}", digits.to_ascii_lowercase()))
    } else {
        None
    }
}

/// `#rrggbb` or `#rrggbbaa` as 0-1 `[r, g, b, a]`; alpha is 1 for six digits.
pub fn parse_hex(hex: &str) -> Option<[f64; 4]> {
    let canonical = canonical_hex(hex)?;
    let digits = &canonical[1..];
    let v = u64::from_str_radix(digits, 16).ok()?;
    let channel = |shift: u32| ((v >> shift) & 0xff) as f64 / 255.0;
    if digits.len() == 6 {
        Some([channel(16), channel(8), channel(0), 1.0])
    } else {
        Some([channel(24), channel(16), channel(8), channel(0)])
    }
}

/// A transition's `curve`: maps 0-1 time to 0-1 progress. `linear`, `easeIn`, `easeOut`,
/// `easeInOut` (the CSS curves), `cubic(x1, y1, x2, y2)` (CSS cubic-bezier) and `spring` or
/// `spring(bounce)` with bounce 0 (none) to 0.9.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curve {
    Linear,
    Cubic(f64, f64, f64, f64),
    Spring { bounce: f64 },
}

impl Curve {
    /// The curve a name means, or `None` for a name this doesn't know. Empty means linear; spaces
    /// anywhere are ignored (`"ease In"` is `easeIn`).
    pub fn parse(text: &str) -> Option<Curve> {
        let text = text.replace(' ', "");
        match text.as_str() {
            "" | "linear" => Some(Curve::Linear),
            "easeIn" => Some(Curve::Cubic(0.42, 0.0, 1.0, 1.0)),
            "easeOut" => Some(Curve::Cubic(0.0, 0.0, 0.58, 1.0)),
            "easeInOut" => Some(Curve::Cubic(0.42, 0.0, 0.58, 1.0)),
            "spring" => Some(Curve::Spring { bounce: 0.0 }),
            _ => {
                let args = curve_arguments(&text);
                if text.starts_with("cubic(") && args.len() == 4 {
                    return Some(Curve::Cubic(unit(args[0]), args[1], unit(args[2]), args[3]));
                }
                if text.starts_with("spring(") && args.len() == 1 {
                    return Some(Curve::Spring { bounce: 0.9f64.min(0f64.max(args[0])) });
                }
                None
            }
        }
    }

    /// What the state machine runs: an unknown name is linear.
    pub fn parse_or_linear(text: Option<&str>) -> Curve {
        Curve::parse(text.unwrap_or("")).unwrap_or(Curve::Linear)
    }
}

/// Clamped to 0-1 the way Swift's `min(1, max(0, x))` clamps (NaN reads as 0).
fn unit(x: f64) -> f64 {
    1f64.min(0f64.max(x))
}

/// The numbers between the first `(` and a final `)`, or none when any of them isn't a number.
fn curve_arguments(text: &str) -> Vec<f64> {
    let Some(open) = text.find('(') else { return Vec::new() };
    if !text.ends_with(')') {
        return Vec::new();
    }
    let inner = &text[open + 1..text.len() - 1];
    let parsed: Option<Vec<f64>> = inner.split(',').map(|part| part.parse::<f64>().ok()).collect();
    parsed.unwrap_or_default()
}

/// The comparison in a `when` condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompareOp {
    Equal,
    NotEqual,
    LessOrEqual,
    GreaterOrEqual,
    Less,
    Greater,
}

impl CompareOp {
    /// In the order a condition is searched for them, so `<=` wins over `<`.
    const SEARCH: [CompareOp; 6] = [
        CompareOp::Equal,
        CompareOp::NotEqual,
        CompareOp::LessOrEqual,
        CompareOp::GreaterOrEqual,
        CompareOp::Less,
        CompareOp::Greater,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            CompareOp::Equal => "==",
            CompareOp::NotEqual => "!=",
            CompareOp::LessOrEqual => "<=",
            CompareOp::GreaterOrEqual => ">=",
            CompareOp::Less => "<",
            CompareOp::Greater => ">",
        }
    }
}

/// The value a condition compares with.
#[derive(Debug, Clone, PartialEq)]
pub enum ConditionValue {
    Number(f64),
    Bool(bool),
    /// A word, quoted or not.
    Text(String),
}

/// A transition's `when`: an input name (a trigger firing, or any other input being truthy), or
/// `<input> <op> <value>` with `==`, `!=`, `<`, `<=`, `>`, `>=`. Values are numbers, `true`/`false`, or
/// words, quoted or not: `theme == purple`, `scroll > 0.5`.
#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    pub input: String,
    pub op: Option<CompareOp>,
    pub value: Option<ConditionValue>,
}

impl Condition {
    /// `None` when the text can't be read: an operator with nothing on one side, or a bare name with a space in it.
    pub fn parse(text: &str) -> Option<Condition> {
        for op in CompareOp::SEARCH {
            let Some(at) = text.find(op.as_str()) else { continue };
            let name = trim_spaces(&text[..at]);
            let raw = trim_spaces(&text[at + op.as_str().len()..]);
            if name.is_empty() || raw.is_empty() {
                return None;
            }
            let mut chars = raw.chars();
            let first = chars.next();
            let last = chars.next_back();
            let value = match (first, last) {
                (Some(q @ ('"' | '\'')), Some(end)) if end == q => {
                    ConditionValue::Text(raw[1..raw.len() - 1].to_string())
                }
                _ => {
                    if let Ok(n) = raw.parse::<f64>() {
                        ConditionValue::Number(n)
                    } else if raw == "true" || raw == "false" {
                        ConditionValue::Bool(raw == "true")
                    } else {
                        ConditionValue::Text(raw.to_string())
                    }
                }
            };
            return Some(Condition { input: name.to_string(), op: Some(op), value: Some(value) });
        }
        let name = trim_spaces(text);
        if name.is_empty() || name.contains(' ') {
            return None;
        }
        Some(Condition { input: name.to_string(), op: None, value: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_have_one_spelling() {
        assert_eq!(canonical_hex(" #FF48B0 ").as_deref(), Some("#ff48b0"));
        assert_eq!(canonical_hex("00a95c").as_deref(), Some("#00a95c"));
        assert_eq!(canonical_hex("#1d3fbb80").as_deref(), Some("#1d3fbb80"));
        assert_eq!(canonical_hex("#zzzzzz"), None);
        assert_eq!(canonical_hex("#fff"), None);
        assert_eq!(canonical_hex("+12345"), None);
        assert_eq!(parse_hex("#ff0000"), Some([1.0, 0.0, 0.0, 1.0]));
        assert_eq!(parse_hex("#00000000"), Some([0.0, 0.0, 0.0, 0.0]));
    }

    #[test]
    fn conditions_read_like_the_state_machine() {
        let theme = Condition::parse("theme == purple").unwrap();
        assert_eq!(theme.input, "theme");
        assert_eq!(theme.op, Some(CompareOp::Equal));
        assert_eq!(theme.value, Some(ConditionValue::Text("purple".into())));
        assert_eq!(Condition::parse("scroll <= 0.5").unwrap().value, Some(ConditionValue::Number(0.5)));
        assert_eq!(Condition::parse("scroll<0.5").unwrap().op, Some(CompareOp::Less));
        assert_eq!(Condition::parse("on != true").unwrap().value, Some(ConditionValue::Bool(true)));
        assert_eq!(Condition::parse("mood == 'calm down'").unwrap().value, Some(ConditionValue::Text("calm down".into())));
        assert_eq!(Condition::parse(" tap ").unwrap(), Condition { input: "tap".into(), op: None, value: None });
        assert_eq!(Condition::parse("two words"), None);
        assert_eq!(Condition::parse("== x"), None);
        assert_eq!(Condition::parse("x =="), None);
    }
}
