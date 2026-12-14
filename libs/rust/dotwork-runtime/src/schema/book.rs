//! Brushwork painterly books: `BookDocument` (libs/stage-protocol/src/protocol.ts) and the per-node
//! Enter / Change / Exit transition overrides stored on its entities and holds (`NodeTransitionConfig`
//! in libs/stage-protocol/src/schema.ts; docs/dotwork-transitions-and-natural-motion.md, section 4).
//!
//! A book is a cast of entities and a list of scenes; each scene holds some of the entities (where they
//! sit, how big, on what), and holds nest. A transition override on an entity applies in every scene;
//! on a hold, only in that scene. Every object keeps the keys this build doesn't know: the TypeScript
//! types are open (`[key: string]: unknown`), and books carry engine data this crate doesn't read.
//! Objects keyed by id keep their written order ([`KeyedList`]).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::schema::decode::SchemaError;
use crate::schema::document::PublicInterface;
use crate::schema::keyed::KeyedList;

/// A painterly book (`BookDocument`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BookDocument {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<Map<String, Value>>,
    /// Optional public consumer interface (exposed params, color roles, scenes, cues, drivers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface: Option<PublicInterface>,
    /// The cast, by id, in the order the book lists them.
    pub entities: KeyedList<BookEntity>,
    pub scenes: Vec<BookScene>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backplates: Option<Vec<BookBackplate>>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl BookDocument {
    /// Reads a book straight from its text, so entities and holds keep their order.
    pub fn from_json(text: &str) -> Result<BookDocument, SchemaError> {
        #[cfg(feature = "legacy-codecs")]
        {
            Ok(serde_json::from_str(text)?)
        }
        #[cfg(not(feature = "legacy-codecs"))]
        {
            crate::schema::decode::typed(crate::schema::decode::parse(text)?)
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn entity(&self, id: &str) -> Option<&BookEntity> {
        self.entities.get(id)
    }

    /// The transition for an entity in a scene: the hold's override (found at any depth), else the
    /// entity's own, else `None` (inherit the canvas's).
    pub fn transition_for(&self, scene: usize, entity: &str) -> Option<&NodeTransitionConfig> {
        let from_hold = self.scenes.get(scene).and_then(|scene| scene.hold(entity)).and_then(|hold| hold.transition.as_ref());
        from_hold.or_else(|| self.entity(entity).and_then(|entity| entity.transition.as_ref()))
    }
}

/// One member of the cast (`BookEntity`, an open record). Only its transition override is typed.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BookEntity {
    /// Its Enter / Change / Exit override in every scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<NodeTransitionConfig>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// A scene (`BookScene`): the entities it holds, by id.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BookScene {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holds: Option<KeyedList<BookHold>>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl BookScene {
    /// The hold for an entity, at any depth.
    pub fn hold(&self, entity: &str) -> Option<&BookHold> {
        self.holds.as_ref().and_then(|holds| find_hold(holds, entity))
    }
}

fn find_hold<'a>(holds: &'a KeyedList<BookHold>, entity: &str) -> Option<&'a BookHold> {
    if let Some(hold) = holds.get(entity) {
        return Some(hold);
    }
    holds.iter().find_map(|(_, hold)| hold.children.as_ref().and_then(|children| find_hold(children, entity)))
}

/// Where a scene holds an entity (`BookHold`): position `[x, y]`, size, what it sits on, held children,
/// and a palette (an object of named colours, or a list).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BookHold {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
    #[serde(rename = "as", default, skip_serializing_if = "Option::is_none")]
    pub as_form: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<KeyedList<BookHold>>,
    /// `Record<string, unknown> | string[]`, kept as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<Value>,
    /// Its Enter / Change / Exit override in this scene only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<NodeTransitionConfig>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// A painted backdrop layer (`BookBackplate`). `pixels` (decoded RGBA8) only exists in memory; a file
/// that has one keeps it as written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookBackplate {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    pub depth: f64,
    pub size: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallax: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallax_duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drift: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sway: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pulse: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    /// `[x, y, width, height]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bbox: Option<[f64; 4]>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// A node's Enter / Change / Exit override (`NodeTransitionConfig`). A missing phase inherits from its
/// parent (the hold's from the entity's, the entity's from the canvas's).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct NodeTransitionConfig {
    /// Absent in the scene before, present in this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enter: Option<PhaseTransitionOverride>,
    /// Present before, absent now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<PhaseTransitionOverride>,
    /// Whether the author split Enter and Exit into separate controls (UI state, kept).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<bool>,
    /// Present in both scenes and changing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<ChangeTransition>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

open_enum! {
    /// How a node enters or exits (`PhaseTransitionKind`).
    pub enum PhaseTransitionKind {
        Inherit => "inherit",
        Fade => "fade",
        Cut => "cut",
        Wind => "wind",
    }
}

open_enum! {
    /// The fluid field a `wind` phase blows with.
    pub enum WindMode {
        Starry => "starry",
        Vortices => "vortices",
        Tide => "tide",
        Trade => "trade",
        Gather => "gather",
        Still => "still",
    }
}

/// One phase's override (`PhaseTransitionOverride`). `duration` missing means inherit the parent's;
/// `delay` missing means 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhaseTransitionOverride {
    pub kind: PhaseTransitionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind_mode: Option<WindMode>,
    /// Seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    /// Seconds before it starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay: Option<f64>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl PhaseTransitionOverride {
    pub fn new(kind: PhaseTransitionKind) -> PhaseTransitionOverride {
        PhaseTransitionOverride { kind, wind_mode: None, duration: None, delay: None, unknown: Map::new() }
    }
}

/// How a node that stays changes: a registered transition family (`River`, `Whirl`, ...) and its
/// property values (numbers, strings, bools).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangeTransition {
    pub kind: String,
    #[serde(default)]
    pub values: Map<String, Value>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}
