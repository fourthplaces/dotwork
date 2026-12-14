//! Direct scene passages: the authored Paperclip transition styles, compiled once at load.
//!
//! A passage goes straight from one scene to another (Boat to Galaxy, say), never through the
//! scenes numbered between them. Its look comes from what the compiled book already says:
//!
//! - the destination `Scene.change`, else `Book.change`, names a preset in the book's `changes`
//!   (or is a bare river / mode name); its `river` (or `mode` / `windMode`) picks the route and its
//!   `duration` (seconds, default 4) the passage's length;
//! - each hold's `transition` (`NodeTransitionConfig`), over its definition's, refines its own
//!   phase: the source's `exit` for paint that leaves, the destination's `enter` for paint that
//!   arrives and the destination's `change` for paint both scenes hold. Lowered through
//!   [`TransitionSlots::from_brushwork`], so `inherit`, `cut`, `fade`, `wind` (with its
//!   `windMode`), `delay` and `duration` mean what they mean everywhere else.
//!
//! A hold's own timing runs on the passage clock (seconds) and may outlast the preset; the
//! passage then lasts as long as its longest hold. Nothing here runs per frame but [`Rule::local`].

use serde_json::{Map, Value};

use dotwork_runtime::eval::motion::{FluidField, MotionSpec, Phase, TransitionSlots};
use dotwork_runtime::schema::{NodeTransitionConfig, PhaseTransitionKind};

use super::transition::{TransitionMode, TransitionSettings, WindField};

/// A passage's length when its preset says none.
pub(super) const DEFAULT_SECONDS: f32 = 4.0;

/// Which transition [`super::BrushworkEngine`] honours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    /// Nothing chosen: legacy `step` keeps the historic morph, `step_between` the authored styles.
    Unset,
    /// A live `set_transition` preview: it alone moves every hold.
    Explicit,
    /// `set_transition("paperclip", ..)`: the authored styles drive every direct passage.
    Authored,
}

/// How one hold's paint moves in one phase of a passage (or how a whole passage moves).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Rule {
    pub mode: TransitionMode,
    /// Jumps at `delay` instead of moving.
    pub cut: bool,
    /// Seconds into the passage before it starts.
    pub delay: f32,
    /// Seconds it takes; `None` takes the passage preset's.
    pub duration: Option<f32>,
}

impl Rule {
    /// A passage nothing authored: the historic morph over the default length.
    pub const DEFAULT: Rule = Rule {
        mode: TransitionMode::Original,
        cut: false,
        delay: 0.0,
        duration: Some(DEFAULT_SECONDS),
    };

    /// The preset's own length (seconds).
    pub fn seconds(&self) -> f32 {
        self.duration.unwrap_or(DEFAULT_SECONDS)
    }

    /// Seconds this rule needs within a passage whose preset lasts `base`.
    pub fn span(&self, base: f32) -> f32 {
        self.delay + if self.cut { 0.0 } else { self.duration.unwrap_or(base) }
    }

    /// Its own progress (`0..=1`) `t` seconds into a passage whose preset lasts `base`.
    #[inline]
    pub fn local(&self, t: f32, base: f32) -> f32 {
        let dur = self.duration.unwrap_or(base);
        let p = if self.cut || dur.is_nan() || dur <= 0.0 {
            // Jumps once `delay` is reached (even exactly at a passage's end), never at t = 0.
            if t > 0.0 && t >= self.delay { 1.0 } else { 0.0 }
        } else {
            (t - self.delay) / dur
        };
        if p.is_finite() { p.clamp(0.0, 1.0) } else { 0.0 }
    }

    /// One phase of a lowered Brushwork transition; `None` inherits.
    fn from_spec(spec: &MotionSpec) -> Option<Self> {
        let MotionSpec::Fluid { field, duration, delay } = spec else {
            return matches!(spec, MotionSpec::Cut).then_some(Self { cut: true, ..Self::flowing(TransitionMode::Dissolve) });
        };
        let mut rule = match field {
            FluidField::Phase { kind, wind_mode } => match kind {
                PhaseTransitionKind::Fade => Self::flowing(TransitionMode::Dissolve),
                PhaseTransitionKind::Wind => {
                    let field = wind_mode.as_ref().and_then(|m| named(m.as_str())).filter(|r| r.mode.is_field());
                    field.unwrap_or(Self::flowing(TransitionMode::Wind))
                }
                PhaseTransitionKind::Other(name) => named(name).unwrap_or(Self::flowing(TransitionMode::Dissolve)),
                PhaseTransitionKind::Inherit | PhaseTransitionKind::Cut => return None,
            },
            FluidField::Change(change) => {
                let mut rule = styled(&change.values).or_else(|| named(&change.kind)).unwrap_or(Self::flowing(TransitionMode::Wind));
                rule.delay = seconds(change.values.get("delay")).unwrap_or(0.0);
                rule.duration = seconds(change.values.get("duration"));
                rule
            }
        };
        if let FluidField::Phase { .. } = field {
            rule.delay = finite_secs(*delay).unwrap_or(0.0);
            rule.duration = duration.and_then(finite_secs);
        }
        Some(rule)
    }

    fn flowing(mode: TransitionMode) -> Self {
        Self { mode, cut: false, delay: 0.0, duration: None }
    }
}

/// A hold's `[enter, change, exit]` rules (index by [`slot`]); `None` takes the passage preset.
pub(super) type HoldRules = [Option<Rule>; 3];

/// Where `phase` sits in [`HoldRules`].
#[inline]
pub(super) fn slot(phase: Phase) -> usize {
    match phase {
        Phase::Enter => 0,
        Phase::Change => 1,
        Phase::Exit => 2,
    }
}

/// A hold's rules from its own `transition` over its definition's, phase by phase. A hold phase
/// that says no duration takes its definition's. A broken record is as if unsaid.
pub(super) fn hold_rules(hold: Option<&Value>, def: Option<&Value>) -> HoldRules {
    let slots = |v: Option<&Value>| {
        let config: NodeTransitionConfig = serde_json::from_value(v?.clone()).ok()?;
        let slots = TransitionSlots::from_brushwork(&config);
        Some((config, slots))
    };
    let (own, base) = (slots(hold), slots(def));
    let rule = |s: &Option<(NodeTransitionConfig, TransitionSlots)>, phase: Phase| {
        let (config, slots) = s.as_ref()?;
        let mut rule = Rule::from_spec(slots.get(phase))?;
        if rule.cut {
            // `MotionSpec::Cut` carries no timing; the authored phase still says when to jump.
            let authored = match phase {
                Phase::Enter => config.enter.as_ref(),
                Phase::Exit => config.exit.as_ref(),
                Phase::Change => None,
            };
            rule.delay = authored.and_then(|p| p.delay).and_then(finite_secs).unwrap_or(0.0);
        }
        Some(rule)
    };
    [Phase::Enter, Phase::Change, Phase::Exit].map(|phase| match (rule(&own, phase), rule(&base, phase)) {
        (Some(mut r), Some(b)) => {
            r.duration = r.duration.or(b.duration);
            Some(r)
        }
        (r, b) => r.or(b),
    })
}

/// A `Book.change` / `Scene.change`: a key into the book's `changes`, an inline preset, or a bare
/// river / mode name. `None` when unsaid.
pub(super) fn change_of(val: Option<&Value>, changes: Option<&Map<String, Value>>) -> Option<Rule> {
    match val? {
        Value::String(key) => Some(preset_of(changes.and_then(|c| c.get(key)).unwrap_or(&Value::String(key.clone())))),
        preset @ Value::Object(_) => Some(preset_of(preset)),
        _ => None,
    }
}

fn preset_of(preset: &Value) -> Rule {
    let rule = match preset {
        Value::Object(map) => styled(map),
        Value::String(name) => named(name),
        _ => None,
    };
    let duration = preset.get("duration").and_then(|v| seconds(Some(v))).filter(|d| *d > 0.0);
    Rule { duration: Some(duration.unwrap_or(DEFAULT_SECONDS)), ..rule.unwrap_or(Rule::flowing(TransitionMode::Wind)) }
}

/// A preset's route: its fluid `windMode`, else its `mode`, else its `river`, else its `kind`.
fn styled(map: &Map<String, Value>) -> Option<Rule> {
    let said = |k: &str| map.get(k).and_then(Value::as_str);
    said("windMode")
        .and_then(named)
        .filter(|r| r.mode.is_field())
        .or_else(|| said("mode").and_then(named))
        .or_else(|| said("river").map(|river| named(river).unwrap_or(Rule::flowing(TransitionMode::Wind))))
        .or_else(|| said("kind").and_then(named))
}

/// A route by name: `cut`; `wind` / `chance` stream; `fade` / `dissolve`; or any live transition
/// mode (`loops`, `swirl`, `original`, the fluid winds). `None` for a name it doesn't know.
fn named(name: &str) -> Option<Rule> {
    let lower = name.trim().to_ascii_lowercase();
    let mode = match lower.as_str() {
        "cut" => return Some(Rule { cut: true, ..Rule::flowing(TransitionMode::Dissolve) }),
        "wind" | "chance" => TransitionMode::Wind,
        "fade" | "dissolve" => TransitionMode::Dissolve,
        other => TransitionMode::parse(other)?,
    };
    Some(Rule::flowing(mode))
}

fn seconds(val: Option<&Value>) -> Option<f32> {
    finite_secs(val?.as_f64()?)
}

fn finite_secs(v: f64) -> Option<f32> {
    let v = v as f32;
    (v.is_finite() && v >= 0.0).then_some(v)
}

/// The book's passage table: its default change, one baked wind per fluid mode any rule names,
/// and the authored mode's strength / fade / seed.
#[derive(Debug)]
pub(super) struct Passages {
    book: Option<Rule>,
    fields: Vec<(TransitionMode, WindField)>,
    strength: f32,
    fade: f32,
    seed: u32,
}

impl Passages {
    /// Bakes one wind per distinct fluid mode in `modes` (allocation happens here, never per frame).
    pub fn new(book: Option<Rule>, modes: impl Iterator<Item = TransitionMode>) -> Self {
        let mut out = Self { book, fields: Vec::new(), strength: 1.0, fade: 0.0, seed: 0 };
        for mode in modes.chain(book.map(|r| r.mode)) {
            if mode.is_field() && out.fields.iter().all(|(m, _)| *m != mode) {
                out.fields.push((mode, WindField::new()));
            }
        }
        out.rebake();
        out
    }

    /// The preset of a passage into a scene whose own change is `scene`.
    pub fn preset(&self, scene: Option<Rule>) -> Rule {
        scene.or(self.book).unwrap_or(Rule::DEFAULT)
    }

    /// The live settings `rule` moves its paint with.
    #[inline]
    pub fn settings(&self, rule: &Rule) -> TransitionSettings {
        TransitionSettings::new(rule.mode, self.strength, self.fade, self.seed)
    }

    /// The baked wind of a fluid mode.
    #[inline]
    pub fn field(&self, mode: TransitionMode) -> Option<&WindField> {
        self.fields.iter().find(|(m, _)| *m == mode).map(|(_, f)| f)
    }

    /// Sets the authored strength, fade and seed (already clamped); `true` when anything changed.
    pub fn tune(&mut self, strength: f32, fade: f32, seed: u32) -> bool {
        let changed = (strength, fade, seed) != (self.strength, self.fade, self.seed);
        (self.strength, self.fade, self.seed) = (strength, fade, seed);
        if changed {
            self.rebake();
        }
        changed
    }

    fn rebake(&mut self) {
        let (strength, fade, seed) = (self.strength, self.fade, self.seed);
        for (mode, field) in &mut self.fields {
            field.bake(&TransitionSettings::new(*mode, strength, fade, seed));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn named_preset_falls_back_to_kind() {
        let changes = json!({ "soft": { "kind": "fade", "duration": 2.5 } });
        let rule = change_of(Some(&json!("soft")), changes.as_object()).unwrap();
        assert_eq!((rule.mode, rule.cut, rule.duration), (TransitionMode::Dissolve, false, Some(2.5)));
    }

    #[test]
    fn cut_keeps_authored_delay_and_jumps_at_it() {
        let hold = json!({ "exit": { "kind": "cut", "delay": 1.5 } });
        let exit = hold_rules(Some(&hold), None)[slot(Phase::Exit)].unwrap();
        assert!(exit.cut);
        assert_eq!(exit.delay, 1.5);
        assert_eq!(exit.local(1.4, 4.0), 0.0);
        assert_eq!(exit.local(1.5, 4.0), 1.0, "jumps exactly at its delay / passage end");
        assert_eq!(exit.span(4.0), 1.5);

        let instant = hold_rules(Some(&json!({ "enter": { "kind": "cut" } })), None)[slot(Phase::Enter)].unwrap();
        assert_eq!(instant.local(0.0, 4.0), 0.0, "p = 0 still shows the source");
        assert_eq!(instant.local(0.01, 4.0), 1.0);
    }
}
