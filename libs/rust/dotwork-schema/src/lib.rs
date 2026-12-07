//! `dotwork-schema`: every file format the Dotwork editor core reads and writes, decoded at the edge
//! into one typed model.
//!
//! - `look.json` ([`Look`]), `*.dotwork-board` boards ([`Board`], written byte for byte the
//!   way the macOS app writes them by [`format_board_json`]) and `graph.json` ([`GraphSpec`]).
//! - Dotwork: `render-module/v2` ([`ModuleManifest`]), `render-document/v2` ([`RenderDocument`]),
//!   [`StudioDocument`], `render-bundle/v2` ([`PublishedBundle`]), [`RenderProject`] and the closed,
//!   pure-data `.dotwork` bundle ([`DotworkBundle`]: skin, config and baked outputs).
//! - `dotwork.skin/v1` ([`skin::Skin`]): the canonical skin IR, read strictly from `skin.json` and
//!   checked by [`skin::Skin::validate`]. The crate-root [`Skin`] stays the `.dotwork` envelope's.
//! - Brushwork: painterly books ([`BookDocument`]) with per-node Enter / Change / Exit overrides
//!   ([`NodeTransitionConfig`]), as libs/stage-protocol types them.
//! - [`LookValidator`] and [`look_check`] / [`detect_unknown_keys`], with the same sentences as
//!   `LookValidator.swift` and `LookCheck` in `Commands.swift`.
//! - [`upgrade_legacy_module_json`] (Dotwork `look.json` or `render-module/v1` to
//!   `render-module/v2`) and [`upgrade_project_json`] (`render-project/v2`, or a `dotwork.board`
//!   as a project), each matching the runtime's old upgrade (`upgradeLegacyModuleJson`,
//!   `upgradeProjectJson`) key for key: their JSON goes through [`module_wire_value`] /
//!   [`project_wire_value`], which write the lists and `null`s the old upgrade always wrote. The typed
//!   codecs themselves write a file back as it was read.
//!
//! Raw JSON is always [`serde_json::Value`]: integers keep their exact `u64`/`i64` value and decimals
//! read back bit for bit (serde_json's `float_roundtrip`). Every object type keeps the keys this build
//! doesn't know in an `unknown` map (`#[serde(flatten)]`), so reading and writing a file never drops
//! what a newer build or a person put there.

#![forbid(unsafe_code)]

/// A closed set of words that a newer file may extend: known words become variants, any other word
/// is kept as `Other` with its text, so it reads, writes back unchanged and can be named in a message.
macro_rules! open_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $( $(#[$vmeta:meta])* $variant:ident => $text:literal, )+
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub enum $name {
            $( $(#[$vmeta])* $variant, )+
            /// A word this build doesn't know, kept exactly as written.
            Other(String),
        }

        impl $name {
            /// Every word this build knows, in declaration order.
            pub const KNOWN: &'static [&'static str] = &[$($text),+];

            /// The word as files write it.
            pub fn as_str(&self) -> &str {
                match self {
                    $( $name::$variant => $text, )+
                    $name::Other(text) => text.as_str(),
                }
            }
        }

        impl From<&str> for $name {
            fn from(text: &str) -> Self {
                match text {
                    $( $text => $name::$variant, )+
                    other => $name::Other(other.to_string()),
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = <String as serde::Deserialize>::deserialize(deserializer)?;
                Ok($name::from(text.as_str()))
            }
        }
    };
}

mod decode;
mod json;

pub mod board;
pub mod book;
pub mod bundle;
pub mod control;
pub mod document;
pub mod graph;
pub mod keyed;
pub mod look;
pub mod module;
pub mod parse;
pub mod skin;
pub mod upgrade;
pub mod validate;
pub mod wire;

pub use board::{
    format_board_json, Board, CanvasSpec, PageSpec, Viewport, BOARD_EXTENSION, BOARD_FORMAT, BOARD_VERSION,
    BUNDLE_LOOK_PREFIX,
};
pub use book::{
    BookBackplate, BookDocument, BookEntity, BookHold, BookScene, ChangeTransition, NodeTransitionConfig,
    PhaseTransitionKind, PhaseTransitionOverride, WindMode,
};
pub use bundle::{
    Baked, BakedOutput, BundleAsset, CostEstimate, DiceRoll, DotworkBundle, Platform, Preload, RenderReceipt,
    RuntimeClass, ShaderTarget, Skin, SkinConfig, SlotInputValue, SlotSpec, StageSpec, TransitionOverride,
    ANDROID_GLSL_PRECISION, DOTWORK_EXTENSION, DOTWORK_FORMAT, DOTWORK_VERSION, POSTER_RUNNER, SHADERS_RUNNER,
};
pub use control::{Control, ControlRollMode, ControlSceneTransition, ControlSurface};
pub use decode::SchemaError;
pub use document::{
    Annotation, AnnotationAnchor, AnnotationMessage, BundledAsset, Candidate, CanvasPart, CanvasTransition,
    CompiledShaderBundle, Cue, CueAction, CueCrossing, DocumentEdge, DocumentNode, DriverBinding, DriverFilter, Origin,
    ParamTarget, ParamValue, PortRef, ProjectCanvas, ProjectSequence, ProjectViewport, PublicCue, PublicDriver,
    PublicInterface, PublicParam, PublicRole, PublicSlot, PublishedBundle, ReadingBinding, ReadingProjection,
    RenderDocument, RenderProject, Scene, SceneBody, SceneTransitionMode, SequenceItem, ShaderTargets, SketchGeometry,
    SketchMark, SlotKind, SpirvAsset, SpirvTarget, StudioDocument, PUBLISHED_BUNDLE_SCHEMA, RENDER_DOCUMENT_SCHEMA,
    RENDER_PROJECT_SCHEMA, SPIRV_MAGIC, SPIRV_MIME_TYPE,
};
pub use graph::{GraphNode, GraphSpec, GraphWire, LayoutMetrics, GRAPH_FILE, GRAPH_FORMAT};
pub use json::{format_number, stable_number, stable_text, KeyOrder, ELEMENT as STABLE_ELEMENT};
pub use keyed::KeyedList;
pub use look::{
    label_from_id, BlendSpec, DialSpec, DialType, InputKind, InputSpec, LayerSpec, Look, LookOutput, OutputKind,
    SizePreset, StateSpec, TransitionSpec, LOOK_FILE, LOOK_FORMAT,
};
pub use module::{
    Backend, BlendStop, BlendStopAt, CostTier, EngineTarget, MediaSlotSpec, ModuleBlend, ModuleInput, ModuleLayer,
    ModuleManifest, ModuleOutput, ParamCost, ParamSpec, ParamType, PresetSpec, PressKind, PressPolicy, SizingSpec,
    Temporal, LEGACY_MODULE_SCHEMA, MODULE_SCHEMA,
};
pub use parse::{canonical_hex, parse_hex, CompareOp, Condition, ConditionValue, Curve};
pub use upgrade::{
    upgrade_legacy_module, upgrade_legacy_module_json, upgrade_project, upgrade_project_file, upgrade_project_json,
    BOARD_PROJECT_TITLE, UNRECOGNIZED_PROJECT,
};
pub use validate::{detect_unknown_keys, look_check, LookValidator};
pub use wire::{module_wire_value, project_wire_value};

/// The `.dotwork` package skin of any skin source: an authored `skin.json`, a `look.json`, a
/// `render-module/v1` or `v2` manifest, a `dotwork.board` or a brushwork book, read as a canonical
/// skin ([`skin::decode_skin`]) and lowered ([`skin::Skin::lower`]): every node, edge, module, scene,
/// param, state, slot and stage, with the whole canonical skin under `unknown.recipe`
/// ([`skin::RECIPE_KEY`]). A skin with problems is refused with [`SchemaError::Invalid`], the problems
/// joined; warnings don't refuse ([`skin_warnings_json`] gives them). A board's looks aren't loaded:
/// their nodes name the look and the package doesn't carry it (see [`bundle_skin_from_json_with`]).
pub fn bundle_skin_from_json(raw: &str) -> Result<Skin, SchemaError> {
    skin::decode_skin(raw)?.lower()
}

/// [`bundle_skin_from_json`], with `resolve` finding the module a `skin` pass's `ref` (a board canvas's
/// look) names, so the package carries it. The caller does any reading.
pub fn bundle_skin_from_json_with(
    raw: &str,
    resolve: &dyn Fn(&str) -> Option<ModuleManifest>,
) -> Result<Skin, SchemaError> {
    skin::decode_skin(raw)?.lower_with(resolve)
}

/// The warnings of any skin source ([`bundle_skin_from_json`] reads the same ones): a default or sweet
/// bound off its param's step. A skin with problems is refused with [`SchemaError::Invalid`], the
/// problems joined.
pub fn skin_warnings_json(raw: &str) -> Result<Vec<String>, SchemaError> {
    let checked = skin::decode_skin(raw)?.validate();
    if checked.is_ok() {
        Ok(checked.warnings)
    } else {
        Err(SchemaError::Invalid(checked.problems.join(" ")))
    }
}
