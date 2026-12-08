//! Canonical runtime [`Control`] vocabulary shared across Dotwork's core player
//! (`dotwork-player-ffi`), Web Player (`@dotwork/player`), Studio hosts (`@dotwork/stage-protocol`),
//! and native Swift/Kotlin bindings.
//!
//! Zero Paperclip, zero HTML/CSS, zero DOM/WebGL coupling: colors cross this boundary as
//! canonical `#rrggbb` / `#rrggbbaa` hex strings, never CSS custom property expressions.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::schema::{Curve, SlotInputValue};

/// Deterministic variation roll range mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlRollMode {
    #[default]
    SweetOnly,
    Explore15,
    FullRange,
}

/// Optional transition descriptor accompanying a [`Control::Scene`] change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlSceneTransition {
    #[serde(default = "default_transition_secs")]
    pub duration_secs: f64,
    /// Canonical curve expression (`"spring(0)"`, `"easeOut"`, `"cubic(0.4, 0, 0.2, 1)"`, `"linear"`).
    #[serde(default = "default_transition_curve")]
    pub curve: String,
    /// `"auto"`, `"native_engine"`, `"cross_dissolve"`, or `"cut"`.
    #[serde(default = "default_transition_mode")]
    pub mode: String,
}

fn default_transition_secs() -> f64 {
    0.55
}

fn default_transition_curve() -> String {
    "spring(0)".to_owned()
}

fn default_transition_mode() -> String {
    "auto".to_owned()
}

impl Default for ControlSceneTransition {
    fn default() -> Self {
        Self {
            duration_secs: default_transition_secs(),
            curve: default_transition_curve(),
            mode: default_transition_mode(),
        }
    }
}

impl ControlSceneTransition {
    pub fn parsed_curve(&self) -> Curve {
        Curve::parse(&self.curve).unwrap_or(Curve::Spring { bounce: 0.0 })
    }
}

/// Logical surface dimensions and physical density handed to a playing engine.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlSurface {
    pub width: f64,
    pub height: f64,
    #[serde(default = "default_backing_scale")]
    pub backing_scale: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mm_per_px: Option<f64>,
}

fn default_backing_scale() -> f64 {
    1.0
}

impl Default for ControlSurface {
    fn default() -> Self {
        Self {
            width: 0.0,
            height: 0.0,
            backing_scale: 1.0,
            mm_per_px: None,
        }
    }
}

/// One canonical host control command directed at any Dotwork playback engine or mounted surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Control {
    Param {
        id: String,
        value: Value,
    },
    ClearParam {
        id: String,
    },
    Role {
        role: String,
        colour: String,
    },
    Slot {
        id: String,
        value: SlotInputValue,
    },
    Scene {
        id: String,
        #[serde(default)]
        request: ControlSceneTransition,
    },
    States {
        pins: Vec<(String, String)>,
    },
    Cue {
        id: String,
    },
    Driver {
        id: String,
        value: f64,
    },
    Roll {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seed: Option<String>,
        #[serde(default)]
        mode: ControlRollMode,
    },
    Playing {
        playing: bool,
    },
    Calm {
        calm: bool,
    },
    Surface {
        surface: ControlSurface,
    },
}

impl Control {
    /// Canonical list of all `Control` discriminant names for cross-engine parity tests.
    pub const ALL_KINDS: &'static [&'static str] = &[
        "param",
        "clearParam",
        "role",
        "slot",
        "scene",
        "states",
        "cue",
        "driver",
        "roll",
        "playing",
        "calm",
        "surface",
    ];
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn control_roundtrips_every_variant_deterministically() {
        let samples = vec![
            Control::Param {
                id: "flow".into(),
                value: json!(0.35),
            },
            Control::ClearParam { id: "flow".into() },
            Control::Role {
                role: "ink".into(),
                colour: "#c9a3eaff".into(),
            },
            Control::Slot {
                id: "headline".into(),
                value: SlotInputValue::Text {
                    text: "Mothership".into(),
                },
            },
            Control::Scene {
                id: "calm".into(),
                request: ControlSceneTransition::default(),
            },
            Control::States {
                pins: vec![("water".into(), "stirred".into())],
            },
            Control::Cue { id: "tap".into() },
            Control::Driver {
                id: "scroll".into(),
                value: 0.42,
            },
            Control::Roll {
                seed: Some("story-1".into()),
                mode: ControlRollMode::Explore15,
            },
            Control::Playing { playing: true },
            Control::Calm { calm: false },
            Control::Surface {
                surface: ControlSurface {
                    width: 640.0,
                    height: 360.0,
                    backing_scale: 2.0,
                    mm_per_px: Some(0.11),
                },
            },
        ];

        assert_eq!(samples.len(), Control::ALL_KINDS.len());
        for (sample, expected_kind) in samples.iter().zip(Control::ALL_KINDS.iter()) {
            let val = serde_json::to_value(sample).expect("serialize Control");
            assert_eq!(val["kind"], json!(*expected_kind));
            let decoded: Control = serde_json::from_value(val).expect("deserialize Control");
            assert_eq!(&decoded, sample);
        }
    }
}
