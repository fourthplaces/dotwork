//! The `.dotwork` bundle (docs/export-and-player-api.md, section 1): one closed, pure-data type that is
//! at once what the designer exports, what a player plays and what `dotwork compile` remixes.
//!
//! - `skin`: the reusable recipe. A `render-document/v2` DAG of module nodes (a node's output surface
//!   can feed the next node's slot), every module it uses, the medium slots a host can fill, and the
//!   pipeline stages (`prepare`, then `rebake`) with what each depends on.
//! - `config`: the saved creative direction: tuned params, colour roles, scene, layer states, a
//!   transition override, locks, seed and the current slot inputs.
//! - `baked`: content-hashed outputs for the current inputs, each stamped with the stage that made it
//!   and the hash of what went in, plus compiled shaders and assets (inline, or as relative chunks).
//!
//! No player code ever travels in a bundle. [`DotworkBundle::problems`] checks that a bundle is closed:
//! every reference resolves inside it, the node graph and the stages are acyclic, stages only depend on
//! earlier tiers, and a `sandboxed-gpu` or `brushwork` bundle carries no scripts or pages.
//!
//! A bundle declares what a player must be able to run in its top-level `capabilities`
//! ([`CAPABILITIES_KEY`]; docs/skin-dsl-and-springs.md, section 7, crack 1).
//! [`DotworkBundle::required_capabilities`] reads that list together with what the recipe and the
//! runtime class need, so a bundle from before the declaration still says what it needs.
//!
//! Top-level keys are camelCase (`runtimeClass`, `skinHash`); the embedded document, modules and
//! shaders keep their own snake_case wire keys.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::schema::decode::{self, SchemaError};
use crate::schema::document::{
    CompiledShaderBundle, ParamTarget, ParamValue, PortRef, RenderDocument, ShaderTargets, SlotKind,
};
#[cfg(feature = "legacy-codecs")]
use crate::schema::document::{SpirvTarget, SPIRV_MIME_TYPE};
use crate::schema::module::{Backend, CostTier, ModuleManifest};
use crate::schema::skin::{Capability, Skin as Recipe, RECIPE_KEY};

pub const DOTWORK_FORMAT: &str = "dotwork.bundle";
pub const DOTWORK_EXTENSION: &str = "dotwork";
/// The newest bundle version this build reads.
pub const DOTWORK_VERSION: i64 = 1;

fn dotwork_format() -> String {
    DOTWORK_FORMAT.to_string()
}

open_enum! {
    /// How a player may run the bundle: `sandboxed-gpu` (validated shaders and the declarative state
    /// machine only), `brushwork`, and `portable-gpu` mount directly on native/GPU renderers;
    /// `web-frame` runs only inside a sandboxed frame.
    pub enum RuntimeClass {
        SandboxedGpu => "sandboxed-gpu",
        Brushwork => "brushwork",
        WebFrame => "web-frame",
        PortableGpu => "portable-gpu",
    }
}

open_enum! {
    /// A platform a bundle is compiled for (fourthplaces/dotwork#1, the mobile addendum). Each needs
    /// some shader targets for every module written in WGSL; see [`Platform::shader_targets`].
    pub enum Platform {
        Web => "web",
        Ios => "ios",
        Android => "android",
    }
}

open_enum! {
    /// One compiled form of a module's shader, by its key in `targets`.
    pub enum ShaderTarget {
        Wgsl => "wgsl",
        GlslEs300 => "glsl_es300",
        MetalMsl => "metal_msl",
        Spirv => "spirv",
    }
}

impl Platform {
    /// What its player loads: web, `wgsl` (WebGPU) and `glsl_es300` (WebGL2); iOS and macOS,
    /// `metal_msl`; Android, `spirv` (Vulkan) and `glsl_es300` (the OpenGL ES 3.0 fallback). `None` for
    /// a platform this build doesn't know.
    pub fn shader_targets(&self) -> Option<&'static [ShaderTarget]> {
        match self {
            Platform::Web => Some(&[ShaderTarget::Wgsl, ShaderTarget::GlslEs300]),
            Platform::Ios => Some(&[ShaderTarget::MetalMsl]),
            Platform::Android => Some(&[ShaderTarget::Spirv, ShaderTarget::GlslEs300]),
            Platform::Other(_) => None,
        }
    }
}

impl ShaderTarget {
    /// Whether `targets` has this one.
    pub fn is_in(&self, targets: &ShaderTargets) -> bool {
        match self {
            ShaderTarget::Wgsl => targets.wgsl.is_some(),
            ShaderTarget::GlslEs300 => targets.glsl_es300.is_some(),
            ShaderTarget::MetalMsl => targets.metal_msl.is_some(),
            ShaderTarget::Spirv => targets.spirv.is_some(),
            ShaderTarget::Other(key) => targets.unknown.contains_key(key),
        }
    }
}

/// The precision lines an Android GLSL ES 3.00 shader must declare: Adreno and Mali GPUs otherwise
/// run hashes at `mediump` and corrupt them (fourthplaces/dotwork#1).
pub const ANDROID_GLSL_PRECISION: [&str; 2] = ["precision highp float;", "precision highp int;"];

open_enum! {
    /// When an asset loads: with the first frame, on demand (prefetched for the next scene), or all up front.
    pub enum Preload {
        Initial => "initial",
        Lazy => "lazy",
        All => "all",
    }
}

/// The top-level key under which a `.dotwork` lists the capabilities a player must have (section 7,
/// crack 1): `wgsl`, `brushwork-gpu`, `brushwork-js`, `web-frame`. The list lives in
/// [`DotworkBundle::unknown`], so bundles and builders from before it are unchanged.
/// [`DotworkBundle::set_capabilities`] writes it and [`DotworkBundle::required_capabilities`] reads it.
pub const CAPABILITIES_KEY: &str = "capabilities";

/// The capabilities a player must have to play a bundle ([`DotworkBundle::required_capabilities`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequiredCapabilities {
    /// Each capability once: the known ones in [`Capability::KNOWN`]'s order, then any word this
    /// build doesn't know, in the order written.
    pub capabilities: Vec<Capability>,
    /// Whether the bundle declares its capabilities in a well-formed top-level list. A bundle from
    /// before the declaration has them worked out from its recipe and runtime class.
    pub declared: bool,
}

impl RequiredCapabilities {
    /// The capabilities here that a host with only `supported` lacks, in the same order. The list is
    /// empty when the host can play the bundle. A word this build doesn't know counts as missing
    /// unless `supported` names it.
    pub fn missing(&self, supported: &[Capability]) -> Vec<Capability> {
        self.capabilities
            .iter()
            .filter(|needed| !supported.iter().any(|host| host.as_str() == needed.as_str()))
            .cloned()
            .collect()
    }
}

open_enum! {
    /// Role of a bundled [`ScriptArtifact`] carried inside a `.dotwork` bundle.
    pub enum ScriptRole {
        /// Portable zero-DOM behavior script (`behavior.js`, runs in Web JS & Apple JavaScriptCore).
        Behavior => "behavior",
        /// Zero-DOM `portable-gpu` engine script (runs in Web JS & Apple JavaScriptCore alongside WGSL/MSL passes).
        GpuEngine => "gpu-engine",
        /// Web-only `web-dom` engine script (`web-frame` bundle for browser `@dotwork/player`).
        WebEngine => "web-engine",
    }
}

/// A content-hashed script artifact carried inside a `.dotwork` bundle (unified across
/// `behavior.js`, `portable-gpu` custom engines, and `web-dom` engines).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptArtifact {
    pub role: ScriptRole,
    /// Relative ZIP entry path or identifier (e.g. `"behavior.js"` or `"engines/watercolor/engine.js"`).
    #[serde(alias = "path")]
    pub entry: String,
    /// Content hash (`sha256:<hex>`) over the compiled JS bytes.
    pub sha256: String,
    /// Optional bundler version tag (e.g. `"oxc-0.x"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundler_version: Option<String>,
    /// Optional inline JS text for inline JSON `.dotwork` bundles; absent when stored as a ZIP entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotworkBundle {
    #[serde(default = "dotwork_format")]
    pub format: String,
    #[serde(default = "decode::first_version")]
    pub version: i64,
    pub runtime_class: RuntimeClass,
    /// Explicit capabilities a player must support (kept as optional Value so malformed declarations
    /// deserialize cleanly and are reported with friendly diagnostics by [`declared_capabilities`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Value>,
    /// The content hash of `skin`, so a remix can tell which skin version a config was tuned on.
    #[serde(default)]
    pub skin_hash: String,
    #[serde(default)]
    pub skin: Skin,
    /// Compiled `portable-gpu` engine profile & pass pipeline (present when `runtimeClass == "portable-gpu"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portable_gpu: Option<Value>,
    #[serde(default)]
    pub config: SkinConfig,
    #[serde(default)]
    pub baked: Baked,
    /// Content-hashed script artifacts (`behavior`, `gpu-engine`, `web-engine`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<ScriptArtifact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<RenderReceipt>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// The reusable recipe.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skin {
    /// Module nodes, the edges between them, the output, the public interface, scenes, cues, drivers.
    pub document: RenderDocument,
    /// Every module a node uses, by id: a bundle never points outside itself.
    #[serde(default)]
    pub modules: BTreeMap<String, ModuleManifest>,
    /// The medium a host can pass in (Stage 0).
    #[serde(default)]
    pub slots: Vec<SlotSpec>,
    /// What runs when inputs change (Stage 1 `prepare`, Stage 2 `rebake`).
    #[serde(default)]
    pub stages: Vec<StageSpec>,
    /// Canonical `dotwork.skin/v1` recipe (same wire key `"recipe"`, promoted from `unknown`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<Value>,
    /// Lowered Brushwork `BookDocument` JSON (same wire key `"book"`, promoted from `unknown`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book: Option<Value>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// A medium slot, with what a publishing press needs to match content to it before compiling.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotSpec {
    pub id: String,
    pub kind: SlotKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The node input this slot feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<PortRef>,
    /// What content suits it: `person`, `scene`, ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepts: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires_cutout: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_chars: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_chars: Option<u32>,
    /// Text for a text slot, or an asset key in `baked.assets` for an image or mask slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_estimate: Option<CostEstimate>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// What filling a slot costs: the stage it re-runs, and roughly how long.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CostEstimate {
    pub tier: CostTier,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<f64>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// One pipeline step. It re-runs when a slot it reads, a param it reads or a stage it runs after changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageSpec {
    pub id: String,
    /// `prepare` (AI/ML), `rebake` (CPU/GPU bakes). A stage may only run after stages of its own or
    /// an earlier tier.
    pub tier: CostTier,
    /// The node it bakes for, when it belongs to one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(default)]
    pub after: Vec<String>,
    #[serde(default)]
    pub slots: Vec<String>,
    #[serde(default)]
    pub params: Vec<ParamTarget>,
    /// What runs it: `dotwork/shaders` (compile every WGSL module for the bundle's platforms),
    /// `dotwork/poster` (render the first frame), or a name a compiler is given a runner for (an AI or
    /// ML step). Absent in bundles from before it; such a stage needs a runner named by its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// The stage runner that compiles every WGSL module for the bundle's platforms.
pub const SHADERS_RUNNER: &str = "dotwork/shaders";
/// The stage runner that renders the poster: the first frame of the configured skin.
pub const POSTER_RUNNER: &str = "dotwork/poster";

/// Saved taste: everything a remix carries over onto new inputs or a newer skin.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinConfig {
    /// Tuned values, by node then param.
    #[serde(default)]
    pub params: BTreeMap<String, Map<String, Value>>,
    /// Colour roles (`ink`, `paper`) to colours.
    #[serde(default)]
    pub roles: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    /// The active state of each layer, by node then layer.
    #[serde(default)]
    pub states: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<TransitionOverride>,
    #[serde(default)]
    pub locks: Vec<ParamTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<String>,
    /// The medium the baked outputs were made from, by slot id.
    #[serde(default)]
    pub slots: BTreeMap<String, SlotInputValue>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransitionOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// What fills a slot (`SlotInputValue`): text, an asset by content hash, JSON data, or nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SlotInputValue {
    Text { text: String },
    Asset { hash: String },
    Json { data: Value },
    Clear,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Baked {
    #[serde(default)]
    pub outputs: Vec<BakedOutput>,
    /// Compiled shaders, by module id.
    #[serde(default)]
    pub shaders: BTreeMap<String, CompiledShaderBundle>,
    #[serde(default)]
    pub assets: BTreeMap<String, BundleAsset>,
    /// The asset shown before the first frame: a really rendered frame zero, `image/webp` (the ZIP
    /// entry `poster.webp`). Bundles from before WebP posters name an `image/png` asset; they still
    /// read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poster: Option<String>,
    /// The platforms the shaders were compiled for: every module written in WGSL has each shader
    /// target these need ([`Platform::shader_targets`]). Empty in bundles from before platforms.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<Platform>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// What one stage produced for the current inputs, stamped with the hash of those inputs and knobs, so
/// a remix whose hash matches can skip the stage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BakedOutput {
    pub id: String,
    pub stage: String,
    /// The hash of the stage's declared inputs: its spec, slots, params, upstream stages, modules.
    pub input_hash: String,
    /// The hash of what the runner read besides those: its version and tools, and the files it
    /// compiled or ran (shader source and spices, a model). A compiler given that runner re-runs the
    /// stage when this differs. Absent in bundles from before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner_hash: Option<String>,
    #[serde(default)]
    pub assets: Vec<String>,
    #[serde(default)]
    pub shaders: Vec<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// Bytes, inline (`dataBase64`, for small JSON bundles) or as a chunk: a relative path to a ZIP entry
/// or a content-hashed sibling file (`<name>.dotwork.assets/<hash>.webp`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleAsset {
    pub mime_type: String,
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_base64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chunk: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preload: Option<Preload>,
    /// The scene that first needs it, so a player can prefetch it one scene ahead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// Exactly which values made a picture: emitted by `dotwork compile --receipt` and `getSnapshot()`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderReceipt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<String>,
    /// Rolled values by node then param.
    #[serde(default)]
    pub dice_ledger: BTreeMap<String, BTreeMap<String, DiceRoll>>,
    pub skin_hash: String,
    #[serde(default)]
    pub input_hashes: BTreeMap<String, String>,
    /// The content hash of each compiled shader, by module then target (`wgsl`, `glsl_es300`,
    /// `metal_msl`: the UTF-8 text; `spirv`: the little-endian words).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub shader_hashes: BTreeMap<String, BTreeMap<String, String>>,
    /// The platforms the bundle was compiled for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<Platform>,
    /// Milliseconds a real render took, when one was timed. Never estimated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu_ms: Option<f64>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// One rolled value, as the render plan's dice ledger writes it (snake_case).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiceRoll {
    pub param: String,
    pub value: ParamValue,
    #[serde(default)]
    pub explored_outside_sweet: bool,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl DotworkBundle {
    /// Reads a JSON `.dotwork` straight from its text (presets keep their order).
    pub fn from_json(text: &str) -> Result<DotworkBundle, SchemaError> {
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

    /// The capabilities the bundle declares at its top level ([`CAPABILITIES_KEY`]), each once, in
    /// the order [`RequiredCapabilities::capabilities`] uses. Returns `None` when the bundle declares
    /// none: the key is absent or `null`, as in bundles from before the declaration. A word this
    /// build doesn't know is kept as [`Capability::Other`]. A declaration that isn't a list of
    /// non-empty words is refused.
    pub fn declared_capabilities(&self) -> Result<Option<Vec<Capability>>, SchemaError> {
        let raw = self.capabilities.as_ref().or_else(|| self.unknown.get(CAPABILITIES_KEY));
        let items = match raw {
            None | Some(Value::Null) => return Ok(None),
            Some(Value::Array(items)) => items,
            Some(other) => return Err(malformed_capabilities(&format!("are {}, not a list", json_kind(other)))),
        };
        let mut words = Vec::with_capacity(items.len());
        for item in items {
            match item.as_str() {
                Some(word) if !word.is_empty() => words.push(Capability::from(word)),
                _ => return Err(malformed_capabilities(&format!("include {}, which isn't a capability", json_kind(item)))),
            }
        }
        Ok(Some(canonical_capabilities(words)))
    }

    /// The capabilities a player must have to play the bundle (section 7, crack 1). This is the
    /// union of three sources, so a declaration that leaves something out never lets a player run a
    /// bundle it can't:
    /// - the bundle's own declaration ([`DotworkBundle::declared_capabilities`]);
    /// - the recipe ([`RECIPE_KEY`]): the capabilities its skin lists, plus what its passes need for
    ///   certain ([`Recipe::needed_capabilities`]: `wgsl` for a wgsl pass, `web-frame` for a
    ///   web-frame pass);
    /// - the runtime class: `sandboxed-gpu` needs `wgsl` and `web-frame` needs `web-frame`.
    ///
    /// A brushwork pass or a `brushwork` bundle needs `brushwork-gpu` or `brushwork-js`. Only a
    /// declaration, the bundle's or its skin's, says which, so neither one adds anything here.
    ///
    /// A bundle from before the declaration gets its capabilities from the recipe and runtime class
    /// alone. A malformed declaration is refused, and so is a recipe that doesn't read.
    pub fn required_capabilities(&self) -> Result<RequiredCapabilities, SchemaError> {
        let declared = self.declared_capabilities()?;
        let mut words = declared.clone().unwrap_or_default();
        match &self.runtime_class {
            RuntimeClass::SandboxedGpu => words.push(Capability::Wgsl),
            RuntimeClass::WebFrame => words.push(Capability::WebFrame),
            RuntimeClass::PortableGpu => words.push(Capability::PortableGpu),
            RuntimeClass::Brushwork | RuntimeClass::Other(_) => {}
        }
        if let Some(recipe) = self.skin.recipe.as_ref().or_else(|| self.skin.unknown.get(RECIPE_KEY)) {
            let recipe = Recipe::from_value(recipe.clone())
                .map_err(|e| SchemaError::Invalid(format!("The skin's recipe doesn't read: {e}")))?;
            words.extend(recipe.capabilities.iter().flatten().cloned());
            words.extend(recipe.needed_capabilities());
        }
        for script in &self.scripts {
            match script.role {
                ScriptRole::Behavior => words.push(Capability::BehaviorJs),
                ScriptRole::GpuEngine => words.push(Capability::PortableGpu),
                ScriptRole::WebEngine => words.push(Capability::WebFrame),
                ScriptRole::Other(_) => {}
            }
        }
        Ok(RequiredCapabilities { capabilities: canonical_capabilities(words), declared: declared.is_some() })
    }

    /// Declares the capabilities a player must have ([`CAPABILITIES_KEY`]), each once and in
    /// canonical order. This replaces any earlier declaration. An exporter declares what the bundle
    /// needs once its skin and runtime class are set: pass this the `capabilities` from
    /// [`DotworkBundle::required_capabilities`].
    pub fn set_capabilities(&mut self, capabilities: &[Capability]) {
        let words = canonical_capabilities(capabilities.iter().cloned()).iter().map(|c| Value::from(c.as_str())).collect();
        self.unknown.remove(CAPABILITIES_KEY);
        self.capabilities = Some(Value::Array(words));
    }

    /// Everything that keeps the bundle from being closed and playable, one sentence each; empty when
    /// it is.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.format != DOTWORK_FORMAT {
            out.push(format!("The bundle's format is \"{}\"; a .dotwork bundle says \"{DOTWORK_FORMAT}\".", self.format));
        }
        if self.version > DOTWORK_VERSION {
            out.push(format!(
                "This bundle was written by a newer Dotwork (bundle version {}). This build reads version {DOTWORK_VERSION}.",
                self.version
            ));
        }
        if let RuntimeClass::Other(class) = &self.runtime_class {
            out.push(format!(
                "Runtime class \"{class}\" isn't one this build can run; use {}.",
                RuntimeClass::KNOWN.join(", ")
            ));
        }
        if let Err(problem) = self.declared_capabilities() {
            out.push(problem.to_string());
        }
        if self.runtime_class == RuntimeClass::PortableGpu {
            let valid_pgpu = self
                .portable_gpu
                .as_ref()
                .and_then(Value::as_object)
                .and_then(|o| o.get("passes"))
                .and_then(Value::as_array)
                .is_some();
            if !valid_pgpu {
                out.push(
                    "A portable-gpu bundle must carry a portableGpu object with a passes array."
                        .to_string(),
                );
            }
            return out;
        }
        if self.skin_hash.trim().is_empty() {
            out.push("The bundle has no skinHash.".to_string());
        }
        out.extend(self.graph_problems());
        out.extend(self.runtime_problems());
        out.extend(self.slot_problems());
        #[cfg(feature = "legacy-codecs")]
        out.extend(self.stage_problems());
        out.extend(self.config_problems());
        out.extend(self.baked_problems());
        #[cfg(feature = "legacy-codecs")]
        out.extend(self.platform_problems());
        out
    }

    /// Every declared platform has every shader target it needs, for every module written in WGSL; a
    /// SPIR-V reference names a SPIR-V asset; an Android GLSL shader declares high precision.
    #[cfg(feature = "legacy-codecs")]
    fn platform_problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let baked = &self.baked;
        for (module, shader) in &baked.shaders {
            if let Some(SpirvTarget::Asset(reference)) = &shader.targets.spirv {
                match baked.assets.get(&reference.asset) {
                    None => out.push(format!(
                        "Module \"{module}\"'s spirv is asset \"{}\", which isn't in baked.assets.",
                        reference.asset
                    )),
                    Some(asset) if asset.mime_type != SPIRV_MIME_TYPE => out.push(format!(
                        "Module \"{module}\"'s spirv asset \"{}\" is {}; a SPIR-V asset is {SPIRV_MIME_TYPE}.",
                        reference.asset, asset.mime_type
                    )),
                    Some(_) => {}
                }
            }
            if let Some(SpirvTarget::Words(words)) = &shader.targets.spirv {
                if let Err(problem) = SpirvTarget::check_words(words) {
                    out.push(format!("Module \"{module}\"'s spirv: {problem}"));
                }
            }
        }
        for platform in &baked.platforms {
            let Some(needed) = platform.shader_targets() else {
                out.push(format!(
                    "Platform \"{platform}\" isn't one this build compiles for; use {}.",
                    Platform::KNOWN.join(", ")
                ));
                continue;
            };
            for (id, module) in &self.skin.modules {
                if !module.targets.iter().any(|target| target.backend == Backend::Wgsl) {
                    continue;
                }
                let targets = baked.shaders.get(id).map(|shader| &shader.targets);
                for target in needed {
                    if !targets.is_some_and(|targets| target.is_in(targets)) {
                        out.push(format!(
                            "Module \"{id}\" has no {target} shader, which the {platform} platform needs."
                        ));
                    }
                }
                if *platform == Platform::Android {
                    if let Some(glsl) = targets.and_then(|targets: &ShaderTargets| targets.glsl_es300.as_deref()) {
                        for line in ANDROID_GLSL_PRECISION {
                            if !glsl.contains(line) {
                                out.push(format!(
                                    "Module \"{id}\"'s glsl_es300 doesn't declare `{line}`, which the android platform needs."
                                ));
                            }
                        }
                    }
                }
            }
        }
        out
    }

    fn book_value(&self) -> Option<&Value> {
        self.skin.book.as_ref().or_else(|| self.skin.unknown.get("book"))
    }

    fn is_book_bundle(&self) -> bool {
        self.runtime_class == RuntimeClass::Brushwork
            && self.skin.document.nodes.is_empty()
            && self.book_value().and_then(Value::as_object).is_some()
    }

    fn node_ids(&self) -> BTreeSet<&str> {
        self.skin.document.nodes.iter().map(|node| node.id.as_str()).collect()
    }

    /// `None` when the node exists and its module has that param; otherwise why not.
    fn target_problem(&self, what: &str, target: &ParamTarget) -> Option<String> {
        if self.is_book_bundle() && target.node == "book" {
            return None;
        }
        let Some(node) = self.skin.document.node(&target.node) else {
            return Some(format!("{what} points at node \"{}\", which isn't in the skin.", target.node));
        };
        let module = self.skin.modules.get(&node.module)?;
        if module.param(&target.param).is_none() {
            return Some(format!(
                "{what} points at \"{}\" on node \"{}\", which module \"{}\" doesn't have.",
                target.param, target.node, node.module
            ));
        }
        None
    }

    fn graph_problems(&self) -> Vec<String> {
        if self.is_book_bundle() {
            let mut out = Vec::new();
            let has_entities = self
                .book_value()
                .and_then(|b| b.get("entities"))
                .is_some_and(Value::is_object);
            if !has_entities {
                out.push("The brushwork bundle's book has no entities map.".to_string());
            }
            return out;
        }
        let document = &self.skin.document;
        let mut out = duplicates(document.nodes.iter().map(|node| node.id.as_str()), "Node id");
        let ids = self.node_ids();
        for node in &document.nodes {
            if !self.skin.modules.contains_key(&node.module) {
                out.push(format!("Node \"{}\" uses module \"{}\", which the skin doesn't include.", node.id, node.module));
            }
        }
        for edge in &document.edges {
            let missing: BTreeSet<&str> = [edge.from.node.as_str(), edge.to.node.as_str()]
                .into_iter()
                .filter(|end| !ids.contains(end))
                .collect();
            for end in missing {
                out.push(format!(
                    "Edge from \"{}\" to \"{}\": there's no node \"{end}\".",
                    edge.from.node, edge.to.node
                ));
            }
        }
        let edges = document.edges.iter().map(|edge| (edge.from.node.as_str(), edge.to.node.as_str()));
        let looped = in_cycles(&ids, edges);
        if !looped.is_empty() {
            out.push(format!("The skin's nodes form a loop through {}; a skin is a DAG.", quoted_list(&looped)));
        }
        if !ids.contains(document.output.node.as_str()) {
            out.push(format!("The skin's output is node \"{}\", which isn't in the skin.", document.output.node));
        }
        for param in &document.interface.params {
            out.extend(self.target_problem(&format!("Public param \"{}\"", param.id), &param.target));
        }
        for role in &document.interface.roles {
            for target in &role.targets {
                out.extend(self.target_problem(&format!("Role \"{}\"", role.role), target));
            }
        }
        for slot in &document.interface.slots {
            if !ids.contains(slot.target.node.as_str()) {
                out.push(format!(
                    "Public slot \"{}\" points at node \"{}\", which isn't in the skin.",
                    slot.id, slot.target.node
                ));
            }
        }
        for driver in &document.drivers {
            out.extend(self.target_problem(&format!("Driver \"{}\"", driver.id), &driver.target));
        }
        out
    }

    /// The security boundary: only a `web-frame` bundle runs code.
    fn runtime_problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.runtime_class == RuntimeClass::WebFrame {
            return out;
        }
        if self.runtime_class == RuntimeClass::SandboxedGpu {
            for (id, module) in &self.skin.modules {
                if !module.targets.iter().any(|target| target.backend == Backend::Wgsl) {
                    out.push(format!(
                        "Module \"{id}\" has no wgsl target, so a sandboxed-gpu bundle can't run it; use runtimeClass web-frame."
                    ));
                }
            }
        }
        for (key, asset) in &self.baked.assets {
            if is_code(&asset.mime_type) {
                out.push(format!(
                    "Asset \"{key}\" is {}; only a web-frame bundle may carry scripts or pages.",
                    asset.mime_type
                ));
            }
        }
        out
    }

    fn slot_ids(&self) -> BTreeSet<&str> {
        self.skin.slots.iter().map(|slot| slot.id.as_str()).collect()
    }

    fn slot_problems(&self) -> Vec<String> {
        let mut out = duplicates(self.skin.slots.iter().map(|slot| slot.id.as_str()), "Slot id");
        let ids = self.node_ids();
        for slot in &self.skin.slots {
            if let Some(target) = &slot.target {
                if !ids.contains(target.node.as_str()) {
                    out.push(format!("Slot \"{}\" feeds node \"{}\", which isn't in the skin.", slot.id, target.node));
                }
            }
            if let (Some(min), Some(max)) = (slot.min_chars, slot.max_chars) {
                if min > max {
                    out.push(format!("Slot \"{}\": minChars {min} is above maxChars {max}.", slot.id));
                }
            }
        }
        out
    }

    #[cfg(feature = "legacy-codecs")]
    fn stage_problems(&self) -> Vec<String> {
        let stages = &self.skin.stages;
        let mut out = duplicates(stages.iter().map(|stage| stage.id.as_str()), "Stage id");
        let nodes = self.node_ids();
        let slots = self.slot_ids();
        let mut tiers: BTreeMap<&str, &CostTier> = BTreeMap::new();
        for stage in stages {
            tiers.entry(stage.id.as_str()).or_insert(&stage.tier);
        }
        for stage in stages {
            let name = format!("Stage \"{}\"", stage.id);
            if tier_rank(&stage.tier).is_none() {
                out.push(format!("{name} has tier \"{}\"; use prepare, rebake or live.", stage.tier));
            }
            if let Some(node) = &stage.node {
                if !nodes.contains(node.as_str()) {
                    out.push(format!("{name} bakes for node \"{node}\", which isn't in the skin."));
                }
            }
            for after in &stage.after {
                match tiers.get(after.as_str()) {
                    None => out.push(format!("{name} runs after \"{after}\", which isn't a stage.")),
                    Some(tier) => {
                        if let (Some(mine), Some(theirs)) = (tier_rank(&stage.tier), tier_rank(tier)) {
                            if theirs > mine {
                                out.push(format!(
                                    "{name} ({}) runs after \"{after}\" ({tier}), a later stage of the pipeline.",
                                    stage.tier
                                ));
                            }
                        }
                    }
                }
            }
            for slot in &stage.slots {
                if !slots.contains(slot.as_str()) {
                    out.push(format!("{name} reads slot \"{slot}\", which isn't a slot."));
                }
            }
            for target in &stage.params {
                out.extend(self.target_problem(&name, target));
            }
        }
        let ids: BTreeSet<&str> = tiers.keys().copied().collect();
        let edges = stages.iter().flat_map(|stage| stage.after.iter().map(move |after| (after.as_str(), stage.id.as_str())));
        let looped = in_cycles(&ids, edges);
        if !looped.is_empty() {
            out.push(format!("The skin's stages form a loop through {}.", quoted_list(&looped)));
        }
        out
    }

    fn config_problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let config = &self.config;
        for (node, values) in &config.params {
            for param in values.keys() {
                out.extend(self.target_problem("The config", &ParamTarget::new(node.as_str(), param.as_str())));
            }
        }
        for target in &config.locks {
            out.extend(self.target_problem("A config lock", target));
        }
        if let Some(scene) = &config.scene {
            if !self.skin.document.scenes.iter().any(|known| &known.id == scene) {
                out.push(format!("The config's scene \"{scene}\" isn't a scene of the skin."));
            }
        }
        let nodes = self.node_ids();
        for node in config.states.keys() {
            if !nodes.contains(node.as_str()) {
                out.push(format!("The config sets states on node \"{node}\", which isn't in the skin."));
            }
        }
        let roles: BTreeSet<&str> = self.skin.document.interface.roles.iter().map(|role| role.role.as_str()).collect();
        for role in config.roles.keys() {
            if !roles.contains(role.as_str()) {
                out.push(format!("The config sets role \"{role}\", which the skin's interface doesn't declare."));
            }
        }
        let slots = self.slot_ids();
        for slot in config.slots.keys() {
            if !slots.contains(slot.as_str()) {
                out.push(format!("The config fills slot \"{slot}\", which isn't a slot."));
            }
        }
        out
    }

    fn baked_problems(&self) -> Vec<String> {
        let baked = &self.baked;
        let mut out = duplicates(baked.outputs.iter().map(|output| output.id.as_str()), "Baked output id");
        let stages: BTreeSet<&str> = self.skin.stages.iter().map(|stage| stage.id.as_str()).collect();
        for output in &baked.outputs {
            let name = format!("Baked output \"{}\"", output.id);
            if !stages.contains(output.stage.as_str()) {
                out.push(format!("{name} comes from stage \"{}\", which isn't a stage.", output.stage));
            }
            if output.input_hash.trim().is_empty() {
                out.push(format!("{name} has no inputHash."));
            }
            for asset in &output.assets {
                if !baked.assets.contains_key(asset) {
                    out.push(format!("{name} lists asset \"{asset}\", which isn't in baked.assets."));
                }
            }
            for shader in &output.shaders {
                if !baked.shaders.contains_key(shader) {
                    out.push(format!("{name} lists shader \"{shader}\", which isn't in baked.shaders."));
                }
            }
        }
        if let Some(poster) = &baked.poster {
            if !baked.assets.contains_key(poster) {
                out.push(format!("The poster \"{poster}\" isn't in baked.assets."));
            }
        }
        for (key, asset) in &baked.assets {
            let name = format!("Asset \"{key}\"");
            if asset.data_base64.is_some() == asset.chunk.is_some() {
                out.push(format!("{name} needs exactly one of dataBase64 or chunk."));
            }
            if let Some(chunk) = &asset.chunk {
                if !is_relative_inside(chunk) {
                    out.push(format!("{name} has chunk \"{chunk}\"; a chunk is a relative path inside the bundle."));
                }
            }
            if asset.hash.trim().is_empty() {
                out.push(format!("{name} has no hash."));
            }
        }
        for slot in &self.skin.slots {
            if matches!(slot.kind, SlotKind::Image | SlotKind::Mask) {
                if let Some(fallback) = &slot.fallback {
                    if !baked.assets.contains_key(fallback) {
                        out.push(format!(
                            "Slot \"{}\" falls back to asset \"{fallback}\", which isn't in baked.assets.",
                            slot.id
                        ));
                    }
                }
            }
        }
        out
    }
}

/// Pipeline order: `prepare` runs before `rebake`, which runs before `live`.
#[cfg(feature = "legacy-codecs")]
fn tier_rank(tier: &CostTier) -> Option<u8> {
    match tier {
        CostTier::Prepare => Some(1),
        CostTier::Rebake => Some(2),
        CostTier::Live => Some(3),
        CostTier::Other(_) => None,
    }
}

/// Scripts, pages and anything else that can run code (SVG can hold script): what only a sandboxed
/// frame may load.
fn is_code(mime_type: &str) -> bool {
    let mime = mime_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    matches!(
        mime.as_str(),
        "text/javascript"
            | "application/javascript"
            | "application/x-javascript"
            | "text/ecmascript"
            | "application/ecmascript"
            | "text/html"
            | "application/xhtml+xml"
            | "image/svg+xml"
            | "application/wasm"
    )
}

/// Each capability once, the known ones in [`Capability::KNOWN`]'s order and then the rest as first
/// written. Each word is read again, so `Other("wgsl")` counts as `wgsl`, and empty words are
/// dropped.
fn canonical_capabilities(words: impl IntoIterator<Item = Capability>) -> Vec<Capability> {
    let mut out: Vec<Capability> = Vec::new();
    for word in words {
        let word = Capability::from(word.as_str());
        if !word.as_str().is_empty() && !out.contains(&word) {
            out.push(word);
        }
    }
    // A stable sort, so words this build doesn't know keep the order they were written in.
    out.sort_by_key(|word| {
        Capability::KNOWN.iter().position(|known| *known == word.as_str()).unwrap_or(Capability::KNOWN.len())
    });
    out
}

fn malformed_capabilities(what: &str) -> SchemaError {
    SchemaError::Invalid(format!(
        "The bundle's capabilities {what}: list the words a player must run ({}).",
        Capability::KNOWN.join(", ")
    ))
}

/// What a JSON value is, for a sentence.
fn json_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(text) if text.is_empty() => "an empty word",
        Value::String(_) => "a word",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

/// A path that stays inside the bundle: relative, no `..`, no backslashes or drive letters.
fn is_relative_inside(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains(':')
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

pub(crate) fn duplicates<'a>(ids: impl IntoIterator<Item = &'a str>, kind: &str) -> Vec<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for id in ids {
        *counts.entry(id).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(id, count)| format!("{kind} \"{id}\" is used {count} times; ids must be unique."))
        .collect()
}

/// The ids that can't be put in order: what's left after repeatedly removing ids with no edge into
/// them (Kahn). Edges to unknown ids are ignored; a self edge is a loop.
pub(crate) fn in_cycles<'a>(ids: &BTreeSet<&'a str>, edges: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<&'a str> {
    let mut incoming: BTreeMap<&str, usize> = ids.iter().map(|id| (*id, 0)).collect();
    let mut outgoing: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (from, to) in edges {
        if ids.contains(from) && ids.contains(to) {
            outgoing.entry(from).or_default().push(to);
            *incoming.entry(to).or_insert(0) += 1;
        }
    }
    let mut ready: Vec<&str> = incoming.iter().filter(|(_, count)| **count == 0).map(|(id, _)| *id).collect();
    while let Some(id) = ready.pop() {
        incoming.remove(id);
        for next in outgoing.get(id).map(Vec::as_slice).unwrap_or(&[]).iter().copied() {
            if let Some(count) = incoming.get_mut(next) {
                *count -= 1;
                if *count == 0 {
                    ready.push(next);
                }
            }
        }
    }
    incoming.into_keys().collect()
}

pub(crate) fn quoted_list(ids: &[&str]) -> String {
    ids.iter().map(|id| format!("\"{id}\"")).collect::<Vec<_>>().join(", ")
}
