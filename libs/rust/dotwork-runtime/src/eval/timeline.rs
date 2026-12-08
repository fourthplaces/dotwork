//! A project's sequence of canvases as a timeline: `evaluate_project_timeline(&[SequenceItem],
//! t_secs) -> SequenceFrame`, the wire shapes of libs/render-host/src/runtime/types.ts
//! (`SequenceItem`, `TimelineSegment`, `SequenceActive`, `SequenceFrame`).
//!
//! Canvases play one after another: each holds for `hold_secs`, then transitions into the next over
//! its `transition_out.duration_secs` (the last canvas's transition is never played, and a `cut`
//! has no transition time). `t_secs` is clamped to the sequence; the end shows the last canvas
//! fully held.
//!
//! At a boundary, as the original runtime reported it: the exact end of a hold followed by a played
//! transition is still that hold, fully progressed (the transition starts just after); the exact
//! end of a transition, and the exact end of a hold followed by a cut or a zero-length transition,
//! is the next canvas.

use serde_json::{json, Value};

use crate::eval::curves::Curve;
use crate::eval::num::{clamp01, swift_max, swift_min};
use crate::eval::spec::SpecError;
use crate::eval::value::{from_f64, get_array, get_f64, get_object, get_str};

/// How one canvas hands over to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum TransitionMode {
    #[default]
    Auto,
    NativeEngine,
    CrossDissolve,
    Cut,
}

impl TransitionMode {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "auto" => Self::Auto,
            "native_engine" => Self::NativeEngine,
            "cross_dissolve" => Self::CrossDissolve,
            "cut" => Self::Cut,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::NativeEngine => "native_engine",
            Self::CrossDissolve => "cross_dissolve",
            Self::Cut => "cut",
        }
    }
}

/// `CanvasTransition`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CanvasTransition {
    pub duration_secs: f64,
    pub mode: TransitionMode,
    /// A curve name (`Curve::parse_transition`); `None` is the natural default, `spring(0)`.
    pub curve: Option<String>,
}

impl CanvasTransition {
    /// The eased-progress curve. Unknown names are linear, as in the state machine.
    pub fn curve(&self) -> Curve {
        match self.curve.as_deref() {
            None => Curve::Spring { bounce: 0.0 },
            Some(text) => Curve::parse_transition(text).unwrap_or_default(),
        }
    }
}

/// `CanvasPart`: a named moment in a canvas's hold.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasPart {
    pub id: String,
    pub label: String,
    pub at_fraction: f64,
}

/// `SequenceItem`, with the canvas's title when the caller knows it.
#[derive(Clone, Debug, PartialEq)]
pub struct SequenceItem {
    pub canvas_id: String,
    /// Shown on the timeline; the canvas id when missing.
    pub title: Option<String>,
    pub hold_secs: f64,
    pub transition_out: CanvasTransition,
    pub parts: Vec<CanvasPart>,
}

impl SequenceItem {
    pub fn new(canvas_id: impl Into<String>, hold_secs: f64) -> Self {
        Self {
            canvas_id: canvas_id.into(),
            title: None,
            hold_secs,
            transition_out: CanvasTransition::default(),
            parts: Vec::new(),
        }
    }

    pub fn from_value(value: &Value) -> Result<Self, SpecError> {
        let o = value.as_object().ok_or_else(|| SpecError::new("a sequence item must be an object"))?;
        let canvas_id = get_str(o, "canvas_id")
            .ok_or_else(|| SpecError::new("a sequence item has no canvas_id"))?
            .to_owned();
        let transition_out = get_object(o, "transition_out")
            .map(|t| CanvasTransition {
                duration_secs: get_f64(t, "duration_secs").unwrap_or(0.0),
                mode: get_str(t, "mode").and_then(TransitionMode::parse).unwrap_or_default(),
                curve: get_str(t, "curve").map(str::to_owned),
            })
            .unwrap_or_default();
        let parts = get_array(o, "parts")
            .map(|parts| {
                parts
                    .iter()
                    .filter_map(Value::as_object)
                    .filter_map(|p| {
                        let id = get_str(p, "id")?.to_owned();
                        Some(CanvasPart {
                            label: get_str(p, "label").map_or_else(|| id.clone(), str::to_owned),
                            at_fraction: get_f64(p, "at_fraction").unwrap_or(0.0),
                            id,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self {
            title: get_str(o, "title").map(str::to_owned),
            hold_secs: get_f64(o, "hold_secs").unwrap_or(0.0),
            canvas_id,
            transition_out,
            parts,
        })
    }

    /// A list of items: a JSON array, or a `ProjectSequence` (`{ "items": [...] }`).
    pub fn list_from_value(value: &Value) -> Result<Vec<Self>, SpecError> {
        let items = match value {
            Value::Array(items) => items,
            Value::Object(o) => get_array(o, "items").ok_or_else(|| SpecError::new("a sequence has no items"))?,
            _ => return Err(SpecError::new("a sequence must be an array or an object with items")),
        };
        items.iter().map(Self::from_value).collect()
    }
}

/// `TimelinePartMarker`.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelinePartMarker {
    pub id: String,
    pub label: String,
    pub at_fraction: f64,
    pub at_secs: f64,
}

/// `TimelineSegment`: one canvas's place on the timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineSegment {
    pub index: usize,
    pub canvas_id: String,
    pub title: String,
    pub start_secs: f64,
    pub hold_end_secs: f64,
    pub transition_end_secs: f64,
    pub parts: Vec<TimelinePartMarker>,
}

/// `SequenceActive`: what shows at the evaluated time.
#[derive(Clone, Debug, PartialEq)]
pub enum SequenceActive {
    Empty,
    Hold {
        canvas_index: usize,
        canvas_id: String,
        local_secs: f64,
        remaining_secs: f64,
        progress: f64,
        active_part: Option<String>,
    },
    Transition {
        from_index: usize,
        from_canvas_id: String,
        to_index: usize,
        to_canvas_id: String,
        raw_progress: f64,
        eased_progress: f64,
        duration_secs: f64,
        mode: TransitionMode,
    },
}

/// `SequenceFrame`.
#[derive(Clone, Debug, PartialEq)]
pub struct SequenceFrame {
    pub total_secs: f64,
    pub t_secs: f64,
    pub segments: Vec<TimelineSegment>,
    pub active: SequenceActive,
}

/// A non-negative finite duration (NaN and negatives are 0).
fn duration(x: f64) -> f64 {
    let x = swift_max(0.0, x);
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

/// The transition time actually played after item `index`.
fn played_transition(items: &[SequenceItem], index: usize) -> f64 {
    let item = &items[index];
    if index + 1 >= items.len() || item.transition_out.mode == TransitionMode::Cut {
        0.0
    } else {
        duration(item.transition_out.duration_secs)
    }
}

/// Where each canvas sits on the timeline.
pub fn layout(items: &[SequenceItem]) -> Vec<TimelineSegment> {
    let mut segments = Vec::with_capacity(items.len());
    let mut start = 0.0;
    for (index, item) in items.iter().enumerate() {
        let hold = duration(item.hold_secs);
        let hold_end = start + hold;
        let transition_end = hold_end + played_transition(items, index);
        segments.push(TimelineSegment {
            index,
            canvas_id: item.canvas_id.clone(),
            title: item.title.clone().unwrap_or_else(|| item.canvas_id.clone()),
            start_secs: start,
            hold_end_secs: hold_end,
            transition_end_secs: transition_end,
            parts: item
                .parts
                .iter()
                .map(|p| TimelinePartMarker {
                    id: p.id.clone(),
                    label: p.label.clone(),
                    at_fraction: p.at_fraction,
                    at_secs: start + clamp01(p.at_fraction) * hold,
                })
                .collect(),
        });
        start = transition_end;
    }
    segments
}

/// The sequence at `t_secs`.
pub fn evaluate_project_timeline(items: &[SequenceItem], t_secs: f64) -> SequenceFrame {
    let segments = layout(items);
    let total = segments.last().map_or(0.0, |s| s.transition_end_secs);
    let t = swift_min(total, swift_max(0.0, t_secs));
    let mut active = SequenceActive::Empty;
    for (index, segment) in segments.iter().enumerate() {
        let last = index + 1 == segments.len();
        // The exact hold end stays in the hold only when a transition is played after it.
        let holding_at_end = t == segment.hold_end_secs && segment.transition_end_secs > segment.hold_end_secs;
        if t < segment.hold_end_secs || holding_at_end || last {
            let hold = segment.hold_end_secs - segment.start_secs;
            let local = swift_min(hold, swift_max(0.0, t - segment.start_secs));
            let progress = if hold > 0.0 { clamp01(local / hold) } else { 1.0 };
            // The latest part reached; among equal fractions, the later one listed.
            let mut active_part: Option<(&TimelinePartMarker, f64)> = None;
            for part in &segment.parts {
                let at = clamp01(part.at_fraction);
                if at <= progress && active_part.map_or(true, |(_, best)| at >= best) {
                    active_part = Some((part, at));
                }
            }
            active = SequenceActive::Hold {
                canvas_index: index,
                canvas_id: segment.canvas_id.clone(),
                local_secs: local,
                remaining_secs: swift_max(0.0, segment.hold_end_secs - t),
                progress,
                active_part: active_part.map(|(p, _)| p.id.clone()),
            };
            break;
        }
        if t < segment.transition_end_secs {
            let transition = &items[index].transition_out;
            let span = segment.transition_end_secs - segment.hold_end_secs;
            let raw = clamp01((t - segment.hold_end_secs) / span);
            active = SequenceActive::Transition {
                from_index: index,
                from_canvas_id: segment.canvas_id.clone(),
                to_index: index + 1,
                to_canvas_id: segments[index + 1].canvas_id.clone(),
                raw_progress: raw,
                eased_progress: transition.curve().eval(raw),
                duration_secs: span,
                mode: transition.mode,
            };
            break;
        }
    }
    SequenceFrame { total_secs: total, t_secs: t, segments, active }
}

/// `evaluateProjectTimelineJson`: items as JSON (an array or `{items}`) to a `SequenceFrame` as JSON.
pub fn evaluate_project_timeline_json(items: &Value, t_secs: f64) -> Result<Value, SpecError> {
    let items = SequenceItem::list_from_value(items)?;
    Ok(evaluate_project_timeline(&items, t_secs).to_value())
}

impl TimelineSegment {
    pub fn to_value(&self) -> Value {
        json!({
            "index": self.index,
            "canvas_id": self.canvas_id,
            "title": self.title,
            "start_secs": from_f64(self.start_secs),
            "hold_end_secs": from_f64(self.hold_end_secs),
            "transition_end_secs": from_f64(self.transition_end_secs),
            "parts": self.parts.iter().map(|p| json!({
                "id": p.id,
                "label": p.label,
                "at_fraction": from_f64(p.at_fraction),
                "at_secs": from_f64(p.at_secs),
            })).collect::<Vec<Value>>(),
        })
    }
}

impl SequenceActive {
    pub fn to_value(&self) -> Value {
        match self {
            Self::Empty => json!({ "phase": "empty" }),
            Self::Hold { canvas_index, canvas_id, local_secs, remaining_secs, progress, active_part } => json!({
                "phase": "hold",
                "canvas_index": canvas_index,
                "canvas_id": canvas_id,
                "local_secs": from_f64(*local_secs),
                "remaining_secs": from_f64(*remaining_secs),
                "progress": from_f64(*progress),
                "active_part": active_part,
            }),
            Self::Transition {
                from_index,
                from_canvas_id,
                to_index,
                to_canvas_id,
                raw_progress,
                eased_progress,
                duration_secs,
                mode,
            } => json!({
                "phase": "transition",
                "from_index": from_index,
                "from_canvas_id": from_canvas_id,
                "to_index": to_index,
                "to_canvas_id": to_canvas_id,
                "raw_progress": from_f64(*raw_progress),
                "eased_progress": from_f64(*eased_progress),
                "duration_secs": from_f64(*duration_secs),
                "mode": mode.as_str(),
            }),
        }
    }
}

impl SequenceFrame {
    pub fn to_value(&self) -> Value {
        json!({
            "total_secs": from_f64(self.total_secs),
            "t_secs": from_f64(self.t_secs),
            "segments": self.segments.iter().map(TimelineSegment::to_value).collect::<Vec<Value>>(),
            "active": self.active.to_value(),
        })
    }
}
