//! `dotwork compile`: a `.dotwork` plus overrides in, the same type out (docs/export-and-player-api.md,
//! sections 1.1 and 1.2).
//!
//! [`compile`] applies a [`Remix`] to the bundle's `config` (each override checked against the skin),
//! then walks the skin's stages in dependency order. Each stage's **input hash** covers the stage
//! itself, the slots it reads, the resolved values of the params it reads, the hashes of the stages it
//! runs after and the manifests of the modules it bakes for; the shader stage adds the platforms (and,
//! for a package skin, what its recipe's `wgsl` passes compile from: entries, libs, feedback, outputs,
//! the params and texture inputs that make each pass's layout), the poster stage the whole config.
//! Each output also carries a **runner hash**: the hash of the
//! runner's [`StageRunner::fingerprint`] (its version and tools, and the files it reads: for shaders
//! the WGSL with every spice it links). An output is kept when its input hash matches and, if this
//! compile was given its runner, its runner hash matches too; so a knob that no stage reads re-runs
//! nothing, while an edited shader, spice or runner re-runs its stage. Any other stage runs through its
//! runner; when none was given the compile fails with [`ExportError::NoRunner`] rather than keep a
//! stale output or invent one. Assets only the replaced outputs used are dropped, `skinHash` is
//! recomputed, and the result carries a [`RenderReceipt`] (`inputHashes` has `<stage>` and
//! `runner:<stage>` for each stage, `slot:<id>` for each slot). The bundle that comes out has no
//! [`DotworkBundle::problems`].
//!
//! Input hashes, runner hashes, `skinHash` and receipt slot hashes are StableJSON hashes
//! ([`crate::export::hash::stable_value_hash`], docs/skin-dsl-and-springs.md section 7, crack 7): a param a few
//! ULPs off keeps its stage, a change a person could see re-runs it. Integers, strings and bytes are
//! exact in it, and what is payload rather than taste stays exact: a JSON slot's data and the
//! compiled shaders enter an input as their exact hash. A bundle written before stable hashing
//! carries the exact (unversioned) hashes ([`legacy_stage_input_hash`], and the exact hash of a
//! fingerprint); an output whose hashes match either is current, and a kept output is restamped with
//! the stable ones (its runner hash only when this compile has its runner).
//!
//! Two runners are built in. [`ShaderStage`] (`dotwork/shaders`) compiles every `wgsl` pass of a
//! package skin's recipe and every other WGSL module with dotwork-shader's [`compile_pass`] for the
//! bundle's platforms (`--targets web,ios,android`), keeping each compile's packed layout, frame
//! layout, binding map and pass metadata beside its targets: WGSL and GLSL ES 3.00 for
//! the web, MSL for iOS and macOS, SPIR-V and GLSL ES 3.00 (high precision) for Android. Only the
//! targets the platforms need are written, plus the WGSL itself, which is what a later compile
//! recompiles from; SPIR-V goes into a little-endian `application/spirv` asset. [`PosterStage`]
//! (`dotwork/poster`) encodes a frame a [`PosterRenderer`] actually rendered as lossless WebP
//! (`poster.webp`); this crate has no renderer of its own and never draws a stand-in.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};

use dotwork_runtime::schema::{
    Backend, BakedOutput, CompiledShaderBundle, DotworkBundle, ModuleManifest, ParamType, Platform, Preload,
    RenderReceipt, SlotInputValue, SlotKind, SpirvAsset, SpirvTarget, StageSpec, POSTER_RUNNER, SHADERS_RUNNER,
    SPIRV_MIME_TYPE,
};
use dotwork_runtime::schema::skin::{split_port, Pass as SkinPass, PassKind, Skin as SkinRecipe};
use crate::shader::{
    assemble_wgsl, compile_pass, InputView, ModuleView, ParamView, ShaderPass, SourceFiles, TargetSet, WgslInput,
    WgslMode, GLSL_PRECISION, MSL_VERSION, SPIRV_VERSION,
};
use image::{ExtendedColorType, ImageEncoder};
use serde_json::{json, Map, Value};

use crate::export::container::{PackedBundle, POSTER_MIME_TYPE};
use crate::export::error::{ExportError, Result};
use crate::export::hash::{content_hash, stable_value_hash, value_hash};

/// What a remix puts in a slot.
#[derive(Debug, Clone, PartialEq)]
pub enum SlotFill {
    Text(String),
    /// Image, mask or mesh bytes. They become a content-addressed asset.
    Asset { mime_type: String, bytes: Vec<u8> },
    Json(Value),
    /// Back to the slot's fallback.
    Clear,
}

/// The overrides of one compile. Everything left out keeps the bundle's saved `config`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Remix {
    pub slots: BTreeMap<String, SlotFill>,
    /// By public param id, or `node/param` for a param the interface doesn't expose.
    pub params: BTreeMap<String, Value>,
    pub roles: BTreeMap<String, String>,
    pub scene: Option<String>,
    /// By node, then layer.
    pub states: BTreeMap<String, BTreeMap<String, String>>,
    pub seed: Option<String>,
    /// `--targets`: the platforms to compile shaders for. `None` keeps the bundle's.
    pub platforms: Option<Vec<Platform>>,
}

/// `--targets web,ios,android`: platform names separated by commas, in the order given, without
/// repeats.
pub fn parse_platforms(list: &str) -> Result<Vec<Platform>> {
    let mut out: Vec<Platform> = Vec::new();
    for word in list.split(',').map(str::trim).filter(|word| !word.is_empty()) {
        let platform = Platform::from(word.to_ascii_lowercase().as_str());
        if platform.shader_targets().is_none() {
            return Err(ExportError::Remix(format!(
                "No platform \"{word}\". Platforms: {}.",
                Platform::KNOWN.join(", ")
            )));
        }
        if !out.contains(&platform) {
            out.push(platform);
        }
    }
    if out.is_empty() {
        return Err(ExportError::Remix("No platforms given.".to_string()));
    }
    Ok(out)
}

/// The dotwork-shader targets the platforms need, plus WGSL (the source every target is written from).
pub fn target_set(platforms: &[Platform]) -> TargetSet {
    let mut set = TargetSet { wgsl: true, ..TargetSet::NONE };
    for platform in platforms {
        let named = match platform {
            Platform::Web => TargetSet::WEB,
            Platform::Ios => TargetSet::APPLE,
            Platform::Android => TargetSet::ANDROID,
            Platform::Other(_) => TargetSet::NONE,
        };
        set = set.union(named);
    }
    set
}

/// A new asset a stage made.
#[derive(Debug, Clone, PartialEq)]
pub struct NewAsset {
    pub mime_type: String,
    pub bytes: Vec<u8>,
    pub preload: Option<Preload>,
    pub scene: Option<String>,
}

/// What one stage run produced.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StageOutput {
    pub assets: Vec<NewAsset>,
    /// Compiled shaders by module id. A SPIR-V asset they name is one of `assets`, by content hash.
    pub shaders: BTreeMap<String, CompiledShaderBundle>,
    /// Which of `assets` is the poster.
    pub poster: Option<usize>,
    /// Milliseconds a real render took, when the runner timed one.
    pub gpu_ms: Option<f64>,
}

/// Runs one stage. `packed` is the bundle as it stands: config applied, earlier stages done.
pub trait StageRunner {
    /// Everything the runner reads besides the stage's declared inputs: its own name and version, the
    /// tools it drives, and the files it compiles or loads (shader source and spices, a model's
    /// weights). Its hash is the output's `runnerHash`; when it changes the stage runs again.
    fn fingerprint(&self, stage: &StageSpec, packed: &PackedBundle) -> Result<Value>;

    fn run(&self, stage: &StageSpec, packed: &PackedBundle) -> Result<StageOutput>;
}

/// The runners a compile may use, by the name a stage's `run` gives (its id when it has none).
#[derive(Default)]
pub struct Runners<'a> {
    runners: BTreeMap<String, &'a dyn StageRunner>,
}

impl<'a> Runners<'a> {
    pub fn new() -> Runners<'a> {
        Runners::default()
    }

    pub fn with(mut self, name: &str, runner: &'a dyn StageRunner) -> Runners<'a> {
        self.runners.insert(name.to_string(), runner);
        self
    }

    fn get(&self, name: &str) -> Option<&'a dyn StageRunner> {
        self.runners.get(name).copied()
    }
}

/// What ran and what was kept.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CompileReport {
    pub ran: Vec<String>,
    pub kept: Vec<String>,
}

/// The name of the runner a stage needs.
pub fn runner_name(stage: &StageSpec) -> &str {
    stage.run.as_deref().unwrap_or(&stage.id)
}

/// Applies `remix`, re-runs the stages it invalidated, and returns the derived bundle.
///
/// A stage is also invalid when a stage it runs `after` ran in this compile and came out different
/// from what the bundle held: other asset bytes, or other compiled shaders. Its declared inputs, and
/// so its input hash, can be the same (a new model or shader compiler behind the same inputs); what it
/// read is not, so it runs again, and needs its runner. That carries on down the stage order: a
/// dependent that runs again and comes out different invalidates its own dependents. An upstream stage
/// that runs again and makes the same bytes leaves its dependents kept. No hash changes: once the
/// dependents ran, every output is current and the next compile keeps them all.
pub fn compile(base: &PackedBundle, remix: &Remix, runners: &Runners<'_>) -> Result<(PackedBundle, CompileReport)> {
    let mut packed = base.clone();
    apply_remix(&mut packed, remix)?;
    // The stages fill in what a fresh bundle lacks (its shaders); everything is checked at the end.
    let order = stage_order(&packed.bundle.skin.stages);
    if order.len() < packed.bundle.skin.stages.len() {
        return Err(ExportError::Bundle(packed.sealed(crate::export::container::Container::Zip)?.problems()));
    }
    let shaders = ShaderStage::default();
    let mut report = CompileReport::default();
    let mut hashes: BTreeMap<String, String> = BTreeMap::new();
    // The same inputs' exact, unversioned hashes, which outputs of older bundles are stamped with.
    let mut legacy_hashes: BTreeMap<String, String> = BTreeMap::new();
    let mut gpu_ms: Option<f64> = None;
    let mut runner_hashes: BTreeMap<String, String> = BTreeMap::new();
    // What each stage's output held before this compile, and the stages that ran and came out
    // different from it.
    let before: BTreeMap<String, String> = packed
        .bundle
        .baked
        .outputs
        .iter()
        .map(|output| (output.stage.clone(), output_content(&packed.bundle, output)))
        .collect();
    let mut changed: BTreeSet<String> = BTreeSet::new();
    for stage in order {
        let input_hash = stage_input_hash(&packed.bundle, &stage, &hashes);
        let legacy_hash = legacy_stage_input_hash(&packed.bundle, &stage, &legacy_hashes);
        hashes.insert(stage.id.clone(), input_hash.clone());
        legacy_hashes.insert(stage.id.clone(), legacy_hash.clone());
        let name = runner_name(&stage);
        let runner: Option<&dyn StageRunner> = match runners.get(name) {
            Some(runner) => Some(runner),
            None if name == SHADERS_RUNNER => Some(&shaders),
            None => None,
        };
        // A fingerprint (the runner's tools and the files it reads; strings and integers, exact either
        // way) is hashed like the inputs: stable, with the exact hash older bundles carry beside it.
        let (runner_hash, legacy_runner_hash) = match runner {
            Some(runner) => {
                let fingerprint = runner.fingerprint(&stage, &packed)?;
                (Some(stable_value_hash(&fingerprint)), Some(value_hash(&fingerprint)))
            }
            None => (None, None),
        };
        // Kept when its declared inputs match (by the stable hash, or by the exact hash an older bundle
        // carries: an exact match is the same inputs) and, if this compile has its runner, so does
        // what the runner reads. Without the runner a matching output is the only one there can be.
        // A kept output is restamped with the stable hashes; without its runner its runnerHash stays.
        // Never kept when a stage it runs after came out different in this compile.
        let upstream_changed = stage.after.iter().any(|id| changed.contains(id));
        let current = packed.bundle.baked.outputs.iter_mut().find(|output| output.stage == stage.id);
        if let Some(output) = current.filter(|output| {
            !upstream_changed
                && (output.input_hash == input_hash || output.input_hash == legacy_hash)
                && (runner_hash.is_none()
                    || output.runner_hash == runner_hash
                    || output.runner_hash == legacy_runner_hash)
        }) {
            output.input_hash = input_hash;
            if runner_hash.is_some() {
                output.runner_hash = runner_hash;
            }
            if let Some(stamp) = output.runner_hash.clone() {
                runner_hashes.insert(stage.id.clone(), stamp);
            }
            report.kept.push(stage.id.clone());
            continue;
        }
        let (Some(runner), Some(runner_hash)) = (runner, runner_hash) else {
            return Err(ExportError::NoRunner { stage: stage.id.clone() });
        };
        let output = runner.run(&stage, &packed)?;
        if let Some(ms) = output.gpu_ms {
            gpu_ms = Some(gpu_ms.unwrap_or(0.0) + ms);
        }
        runner_hashes.insert(stage.id.clone(), runner_hash.clone());
        replace_output(&mut packed, &stage, input_hash, runner_hash, output)?;
        let made = packed.bundle.baked.outputs.iter().find(|output| output.stage == stage.id);
        if made.map(|output| output_content(&packed.bundle, output)).as_ref() != before.get(&stage.id) {
            changed.insert(stage.id.clone());
        }
        report.ran.push(stage.id.clone());
    }
    packed.rehash_skin();
    packed.bundle.receipt = Some(receipt(&packed, &hashes, &runner_hashes, gpu_ms));
    packed.check()?;
    Ok((packed, report))
}

/// The stages in an order where each comes after every stage it names in `after`; ties keep the
/// skin's order. (A loop is one of the bundle's problems, refused before this runs.)
fn stage_order(stages: &[StageSpec]) -> Vec<StageSpec> {
    let mut done: BTreeSet<&str> = BTreeSet::new();
    let mut out = Vec::new();
    while out.len() < stages.len() {
        let next = stages.iter().find(|stage| {
            !done.contains(stage.id.as_str()) && stage.after.iter().all(|after| done.contains(after.as_str()))
        });
        let Some(stage) = next else { break };
        done.insert(stage.id.as_str());
        out.push(stage.clone());
    }
    out
}

/// The value a node's param has under the config: the config's, else the scene's, else the node's,
/// else its preset's, else the module's default.
pub fn resolved_param(bundle: &DotworkBundle, node: &str, param: &str) -> Option<Value> {
    if let Some(value) = bundle.config.params.get(node).and_then(|values| values.get(param)) {
        return Some(value.clone());
    }
    let document = &bundle.skin.document;
    if let Some(scene) = bundle.config.scene.as_deref().and_then(|id| document.scenes.iter().find(|scene| scene.id == id)) {
        if let Some(value) = scene.body.params.get(node).and_then(|values| values.get(param)) {
            return Some(value.clone());
        }
    }
    let node = document.node(node)?;
    if let Some(value) = node.params.get(param) {
        return Some(value.clone());
    }
    let module = bundle.skin.modules.get(&node.module)?;
    if let Some(value) = node.preset.as_deref().and_then(|preset| module.presets.get(preset)).and_then(|preset| preset.values.get(param)) {
        return Some(value.clone());
    }
    module.param(param).map(|spec| spec.default.clone())
}

/// Which canonical text a hash is taken over ([`crate::export::hash`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scheme {
    /// StableJSON: decimals at 12 significant digits, behind the stable tag. What this build stamps.
    Stable,
    /// Every decimal bit for bit, untagged: the unversioned hashes of bundles before stable hashing.
    Exact,
}

impl Scheme {
    fn hash(self, value: &Value) -> String {
        match self {
            Scheme::Stable => stable_value_hash(value),
            Scheme::Exact => value_hash(value),
        }
    }
}

/// A JSON slot payload as a stable input holds it: its exact hash, under a key a serialized input
/// never has (`dataHash`, not `data`), so payloads a few ULPs apart never alias.
fn pinned_json(data: &Value) -> Value {
    json!({ "kind": "json", "dataHash": value_hash(data) })
}

/// What fills a slot now, as hashed: the config's input, else the fallback, else nothing. In the
/// stable scheme a JSON payload is pinned by its exact hash ([`pinned_json`]); text and asset keys
/// are strings, exact in both.
fn slot_value(bundle: &DotworkBundle, slot: &str, scheme: Scheme) -> Value {
    if let Some(input) = bundle.config.slots.get(slot) {
        if *input != SlotInputValue::Clear {
            if let (Scheme::Stable, SlotInputValue::Json { data }) = (scheme, input) {
                return pinned_json(data);
            }
            return serde_json::to_value(input).unwrap_or(Value::Null);
        }
    }
    match bundle.skin.slots.iter().find(|spec| spec.id == slot).and_then(|spec| spec.fallback.as_ref()) {
        Some(fallback) => json!({ "fallback": fallback }),
        None => Value::Null,
    }
}

/// The config as the poster stage's input holds it; in the stable scheme with its JSON slot payloads
/// pinned ([`pinned_json`]).
fn config_value(bundle: &DotworkBundle, scheme: Scheme) -> Value {
    let mut value = serde_json::to_value(&bundle.config).unwrap_or(Value::Null);
    if scheme == Scheme::Stable {
        if let Some(slots) = value.get_mut("slots").and_then(Value::as_object_mut) {
            for (id, input) in &bundle.config.slots {
                if let SlotInputValue::Json { data } = input {
                    slots.insert(id.clone(), pinned_json(data));
                }
            }
        }
    }
    value
}

/// The hash a stage's baked output is stamped with: the StableJSON hash of its declared inputs.
/// `upstream` holds the stable hashes of the stages it runs after.
pub fn stage_input_hash(bundle: &DotworkBundle, stage: &StageSpec, upstream: &BTreeMap<String, String>) -> String {
    Scheme::Stable.hash(&stage_input(bundle, stage, upstream, Scheme::Stable))
}

/// The exact, unversioned hash of the same inputs, byte for byte what bundles written before stable
/// hashing carry as `inputHash`; `upstream` holds the stages' hashes in this same scheme. A compile
/// keeps an output stamped with it, and stamps it anew with [`stage_input_hash`].
pub fn legacy_stage_input_hash(
    bundle: &DotworkBundle,
    stage: &StageSpec,
    upstream: &BTreeMap<String, String>,
) -> String {
    Scheme::Exact.hash(&stage_input(bundle, stage, upstream, Scheme::Exact))
}

/// A stage's declared inputs. In [`Scheme::Exact`] this is the value older builds hashed, unchanged.
fn stage_input(bundle: &DotworkBundle, stage: &StageSpec, upstream: &BTreeMap<String, String>, scheme: Scheme) -> Value {
    let slots: Map<String, Value> =
        stage.slots.iter().map(|slot| (slot.clone(), slot_value(bundle, slot, scheme))).collect();
    let params: Map<String, Value> = stage
        .params
        .iter()
        .map(|target| {
            let value = resolved_param(bundle, &target.node, &target.param).unwrap_or(Value::Null);
            (format!("{}/{}", target.node, target.param), value)
        })
        .collect();
    let after: Map<String, Value> =
        stage.after.iter().map(|id| (id.clone(), upstream.get(id).cloned().map_or(Value::Null, Value::from))).collect();
    let modules: Map<String, Value> = stage_modules(bundle, stage)
        .into_iter()
        .map(|(id, module)| (id.to_string(), Value::from(scheme.hash(&serde_json::to_value(module).unwrap_or(Value::Null)))))
        .collect();
    let mut input = json!({
        "stage": serde_json::to_value(stage).unwrap_or(Value::Null),
        "slots": slots,
        "params": params,
        "after": after,
        "modules": modules,
    });
    match runner_name(stage) {
        SHADERS_RUNNER => {
            input["platforms"] = serde_json::to_value(&bundle.baked.platforms).unwrap_or(Value::Null);
            // A package skin's passes, as the shader compile reads them. Only a skin with a recipe has
            // the key, so every module skin's hash stays what it was.
            if let Some(passes) = pass_inputs(bundle) {
                input["passes"] = Value::from(scheme.hash(&passes));
            }
        }
        POSTER_RUNNER => {
            input["config"] = config_value(bundle, scheme);
            input["document"] = Value::from(scheme.hash(&serde_json::to_value(&bundle.skin.document).unwrap_or(Value::Null)));
            // Compiled shaders are artifacts: exact in both schemes.
            input["shaders"] = Value::from(value_hash(&serde_json::to_value(&bundle.baked.shaders).unwrap_or(Value::Null)));
        }
        _ => {}
    }
    input
}

/// The modules a stage bakes for: its node's, or every module when it names no node.
fn stage_modules<'b>(bundle: &'b DotworkBundle, stage: &StageSpec) -> Vec<(&'b str, &'b ModuleManifest)> {
    let wanted = stage.node.as_deref().and_then(|node| bundle.skin.document.node(node)).map(|node| node.module.as_str());
    bundle
        .skin
        .modules
        .iter()
        .filter(|(id, _)| wanted.map_or(true, |module| module == id.as_str()))
        .map(|(id, module)| (id.as_str(), module))
        .collect()
}

/// What a baked output holds, as one exact hash (artifacts are exact): the content hash and type of
/// each asset it lists, and each compiled shader it names. Asset keys and their order don't enter it.
/// [`compile`] compares it before and after a stage runs again, to tell whether the stages after it
/// read something new.
fn output_content(bundle: &DotworkBundle, output: &BakedOutput) -> String {
    let assets: BTreeSet<(&str, &str)> = output
        .assets
        .iter()
        .map(|key| match bundle.baked.assets.get(key) {
            Some(asset) => (asset.hash.as_str(), asset.mime_type.as_str()),
            None => (key.as_str(), ""),
        })
        .collect();
    let shaders: Map<String, Value> = output
        .shaders
        .iter()
        .map(|id| {
            let shader = bundle.baked.shaders.get(id).and_then(|shader| serde_json::to_value(shader).ok());
            (id.clone(), shader.unwrap_or(Value::Null))
        })
        .collect();
    value_hash(&json!({ "assets": assets, "shaders": shaders }))
}

fn remix_error(message: String) -> ExportError {
    ExportError::Remix(message)
}

/// Writes the overrides into the config, refusing any the skin can't take.
pub fn apply_remix(packed: &mut PackedBundle, remix: &Remix) -> Result<()> {
    for (key, value) in &remix.params {
        let (node, param) = param_target(&packed.bundle, key)?;
        check_param_value(&packed.bundle, &node, &param, value)?;
        packed.bundle.config.params.entry(node).or_default().insert(param, value.clone());
    }
    for (role, colour) in &remix.roles {
        if !packed.bundle.skin.document.interface.roles.iter().any(|known| &known.role == role) {
            return Err(remix_error(format!("The skin has no colour role \"{role}\".")));
        }
        if colour.trim().is_empty() {
            return Err(remix_error(format!("Role \"{role}\" needs a colour.")));
        }
        packed.bundle.config.roles.insert(role.clone(), colour.clone());
    }
    if let Some(scene) = &remix.scene {
        if !packed.bundle.skin.document.scenes.iter().any(|known| &known.id == scene) {
            return Err(remix_error(format!("The skin has no scene \"{scene}\".")));
        }
        packed.bundle.config.scene = Some(scene.clone());
    }
    for (node, layers) in &remix.states {
        let module = node_module(&packed.bundle, node)?;
        for (layer, state) in layers {
            if !module.layers.iter().flatten().any(|known| &known.id == layer) {
                return Err(remix_error(format!("Node \"{node}\" has no state layer \"{layer}\".")));
            }
            let known = module.states.iter().flatten().any(|spec| {
                &spec.id == state && spec.layer.as_deref().map_or(true, |owner| owner == layer)
            });
            if !known {
                return Err(remix_error(format!("Layer \"{layer}\" of node \"{node}\" has no state \"{state}\".")));
            }
        }
        let saved = packed.bundle.config.states.entry(node.clone()).or_default();
        saved.extend(layers.iter().map(|(layer, state)| (layer.clone(), state.clone())));
    }
    if let Some(seed) = &remix.seed {
        packed.bundle.config.seed = Some(seed.clone());
    }
    if let Some(platforms) = &remix.platforms {
        if let Some(unknown) = platforms.iter().find(|platform| platform.shader_targets().is_none()) {
            return Err(remix_error(format!("No platform \"{unknown}\". Platforms: {}.", Platform::KNOWN.join(", "))));
        }
        packed.bundle.baked.platforms = platforms.clone();
    }
    for (slot, fill) in &remix.slots {
        fill_slot(packed, slot, fill)?;
    }
    Ok(())
}

fn node_module<'b>(bundle: &'b DotworkBundle, node: &str) -> Result<&'b ModuleManifest> {
    let found = bundle.skin.document.node(node).ok_or_else(|| remix_error(format!("The skin has no node \"{node}\".")))?;
    bundle
        .skin
        .modules
        .get(&found.module)
        .ok_or_else(|| remix_error(format!("Node \"{node}\" uses module \"{}\", which the skin doesn't include.", found.module)))
}

/// A public param id, or `node/param`.
fn param_target(bundle: &DotworkBundle, key: &str) -> Result<(String, String)> {
    if let Some(public) = bundle.skin.document.interface.params.iter().find(|param| param.id == key) {
        return Ok((public.target.node.clone(), public.target.param.clone()));
    }
    if let Some((node, param)) = key.split_once('/') {
        let module = node_module(bundle, node)?;
        if module.param(param).is_some() {
            return Ok((node.to_string(), param.to_string()));
        }
        return Err(remix_error(format!("Node \"{node}\" has no param \"{param}\".")));
    }
    Err(remix_error(format!("The skin has no public param \"{key}\"; name another param as node/param.")))
}

fn check_param_value(bundle: &DotworkBundle, node: &str, param: &str, value: &Value) -> Result<()> {
    let module = node_module(bundle, node)?;
    let Some(spec) = module.param(param) else {
        return Err(remix_error(format!("Node \"{node}\" has no param \"{param}\".")));
    };
    let name = format!("Param \"{param}\" of node \"{node}\"");
    match &spec.kind {
        ParamType::Number => {
            let Some(n) = value.as_f64() else {
                return Err(remix_error(format!("{name} is a number; {value} isn't.")));
            };
            if spec.min.is_some_and(|min| n < min) || spec.max.is_some_and(|max| n > max) {
                return Err(remix_error(format!(
                    "{name} goes from {} to {}; {value} is outside.",
                    spec.min.map_or("-inf".to_string(), |min| min.to_string()),
                    spec.max.map_or("inf".to_string(), |max| max.to_string())
                )));
            }
        }
        ParamType::Bool if !value.is_boolean() => return Err(remix_error(format!("{name} is true or false; {value} isn't."))),
        ParamType::Color if value.as_str().and_then(dotwork_runtime::schema::parse_hex).is_none() => {
            return Err(remix_error(format!("{name} is a hex colour; {value} isn't.")))
        }
        ParamType::Choice => {
            let options = spec.options.as_deref().unwrap_or(&[]);
            if !value.as_str().is_some_and(|word| options.iter().any(|option| option == word)) {
                return Err(remix_error(format!("{name} is one of {}; {value} isn't.", options.join(", "))));
            }
        }
        ParamType::Seed if !value.is_string() => return Err(remix_error(format!("{name} is a seed string; {value} isn't."))),
        _ => {}
    }
    Ok(())
}

fn fill_slot(packed: &mut PackedBundle, slot: &str, fill: &SlotFill) -> Result<()> {
    let spec = packed
        .bundle
        .skin
        .slots
        .iter()
        .find(|spec| spec.id == slot)
        .cloned()
        .ok_or_else(|| remix_error(format!("The skin has no slot \"{slot}\".")))?;
    let input = match fill {
        SlotFill::Clear => SlotInputValue::Clear,
        SlotFill::Text(text) => {
            if spec.kind != SlotKind::Text {
                return Err(remix_error(format!("Slot \"{slot}\" takes {}, not text.", spec.kind)));
            }
            let count = text.chars().count() as u32;
            if spec.min_chars.is_some_and(|min| count < min) || spec.max_chars.is_some_and(|max| count > max) {
                return Err(remix_error(format!(
                    "Slot \"{slot}\" takes {} to {} characters; this text has {count}.",
                    spec.min_chars.unwrap_or(0),
                    spec.max_chars.map_or("any number of".to_string(), |max| max.to_string())
                )));
            }
            SlotInputValue::Text { text: text.clone() }
        }
        SlotFill::Asset { mime_type, bytes } => {
            if !matches!(spec.kind, SlotKind::Image | SlotKind::Mask | SlotKind::Mesh) {
                return Err(remix_error(format!("Slot \"{slot}\" takes {}, not a file.", spec.kind)));
            }
            // `accepts` describes content (person, scene), not media types; nothing to check here.
            let key = packed.add_asset(mime_type, bytes.clone(), Some(Preload::Initial), None);
            SlotInputValue::Asset { hash: key }
        }
        SlotFill::Json(data) => {
            if matches!(spec.kind, SlotKind::Text | SlotKind::Image | SlotKind::Mask) {
                return Err(remix_error(format!("Slot \"{slot}\" takes {}, not JSON.", spec.kind)));
            }
            SlotInputValue::Json { data: data.clone() }
        }
    };
    packed.bundle.config.slots.insert(slot.to_string(), input);
    Ok(())
}

/// Every asset something still points at: outputs, the poster, slot fallbacks, slot inputs and SPIR-V
/// references.
fn referenced_assets(bundle: &DotworkBundle) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for output in &bundle.baked.outputs {
        out.extend(output.assets.iter().cloned());
    }
    out.extend(bundle.baked.poster.iter().cloned());
    for slot in &bundle.skin.slots {
        if matches!(slot.kind, SlotKind::Image | SlotKind::Mask) {
            out.extend(slot.fallback.iter().cloned());
        }
    }
    for input in bundle.config.slots.values() {
        if let SlotInputValue::Asset { hash } = input {
            out.insert(hash.clone());
        }
    }
    for shader in bundle.baked.shaders.values() {
        if let Some(SpirvTarget::Asset(reference)) = &shader.targets.spirv {
            out.insert(reference.asset.clone());
        }
    }
    out
}

/// Swaps a stage's old output for the new one.
fn replace_output(
    packed: &mut PackedBundle,
    stage: &StageSpec,
    input_hash: String,
    runner_hash: String,
    output: StageOutput,
) -> Result<()> {
    let mut stale: BTreeSet<String> = BTreeSet::new();
    packed.bundle.baked.outputs.retain(|old| {
        if old.stage == stage.id {
            stale.extend(old.assets.iter().cloned());
            false
        } else {
            true
        }
    });
    let mut keys = Vec::new();
    for asset in &output.assets {
        keys.push(packed.add_asset(&asset.mime_type, asset.bytes.clone(), asset.preload.clone(), asset.scene.clone()));
    }
    for (module, shader) in &output.shaders {
        if let Some(SpirvTarget::Asset(reference)) = &shader.targets.spirv {
            if !keys.contains(&reference.asset) {
                return Err(ExportError::Stage {
                    stage: stage.id.clone(),
                    message: format!("Module \"{module}\"'s SPIR-V names asset \"{}\", which the stage didn't make.", reference.asset),
                });
            }
        }
        packed.bundle.baked.shaders.insert(module.clone(), shader.clone());
    }
    if let Some(index) = output.poster {
        let key = keys.get(index).ok_or_else(|| ExportError::Stage {
            stage: stage.id.clone(),
            message: format!("The poster is asset {index}, and the stage made {}.", keys.len()),
        })?;
        packed.bundle.baked.poster = Some(key.clone());
    }
    let mut assets = keys.clone();
    assets.sort();
    assets.dedup();
    packed.bundle.baked.outputs.push(BakedOutput {
        id: stage.id.clone(),
        stage: stage.id.clone(),
        input_hash,
        runner_hash: Some(runner_hash),
        assets,
        shaders: output.shaders.keys().cloned().collect(),
        unknown: Map::new(),
    });
    let still = referenced_assets(&packed.bundle);
    for key in stale.difference(&still) {
        packed.bundle.baked.assets.remove(key);
        packed.assets.remove(key);
    }
    Ok(())
}

fn receipt(
    packed: &PackedBundle,
    stages: &BTreeMap<String, String>,
    runners: &BTreeMap<String, String>,
    gpu_ms: Option<f64>,
) -> RenderReceipt {
    let bundle = &packed.bundle;
    let mut input_hashes = stages.clone();
    for (stage, hash) in runners {
        input_hashes.insert(format!("runner:{stage}"), hash.clone());
    }
    for slot in &bundle.skin.slots {
        input_hashes.insert(format!("slot:{}", slot.id), Scheme::Stable.hash(&slot_value(bundle, &slot.id, Scheme::Stable)));
    }
    let mut shader_hashes: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (module, shader) in &bundle.baked.shaders {
        let targets = &shader.targets;
        let mut hashes = BTreeMap::new();
        for (name, text) in [("wgsl", &targets.wgsl), ("glsl_es300", &targets.glsl_es300), ("metal_msl", &targets.metal_msl)] {
            if let Some(text) = text {
                hashes.insert(name.to_string(), content_hash(text.as_bytes()));
            }
        }
        match &targets.spirv {
            Some(SpirvTarget::Asset(reference)) => {
                if let Some(asset) = bundle.baked.assets.get(&reference.asset) {
                    hashes.insert("spirv".to_string(), asset.hash.clone());
                }
            }
            Some(SpirvTarget::Words(words)) => {
                hashes.insert("spirv".to_string(), content_hash(&SpirvTarget::words_to_bytes(words)));
            }
            _ => {}
        }
        shader_hashes.insert(module.clone(), hashes);
    }
    RenderReceipt {
        seed: bundle.config.seed.clone(),
        dice_ledger: BTreeMap::new(),
        skin_hash: bundle.skin_hash.clone(),
        input_hashes,
        shader_hashes,
        platforms: bundle.baked.platforms.clone(),
        gpu_ms,
        unknown: Map::new(),
    }
}

/// `dotwork/shaders`: every `wgsl` pass of a package skin's recipe ([`RECIPE_KEY`]) and every other
/// module with a `wgsl` target, each compiled by dotwork-shader ([`compile_pass`]) for the bundle's
/// platforms.
///
/// A recipe pass is compiled against the host layout its params and inputs make: the skin's params
/// (hidden ones too, in order), a texture input for each DAG edge into the pass (another pass's
/// output is a `surface`, a slot its kind; the only pass of a skin with no edges reads every slot),
/// and `prev` when it has `feedback`. Its shader goes into `baked.shaders` under the package module
/// that runs it (the module named after the pass, else the one whose `wgsl` entry is the pass's,
/// else, for the pass the skin outputs, the one `wgsl` module no other pass claims), or under the
/// pass id.
///
/// Each baked shader is [`CompiledShader::to_shader_bundle_json`]: the targets, and in its `unknown`
/// the `frame_layout`, `packed_layout` and `binding_map` of that same compile, plus for a recipe pass
/// `pass` ([`PASS_KEY`]: the recipe's pass id, its output's id, format, scale and colour space, and
/// whether it has feedback; the recipe stays the one description of the skin). Keys a bundle's shader
/// carried that this stage doesn't write are kept when it compiles again.
///
/// A unit's source is the [`ShaderSource`] given for its key (`sources`), else the WGSL the bundle
/// already carries, which is complete (prelude, libs and entry points assembled in) and compiles to
/// the same shader.
///
/// [`CompiledShader::to_shader_bundle_json`]: crate::shader::CompiledShader::to_shader_bundle_json
#[derive(Debug, Clone, Default)]
pub struct ShaderStage {
    pub spices_dir: Option<PathBuf>,
    /// By shader key: a module id, or a recipe pass's key ([`skin_shader_keys`]).
    pub sources: BTreeMap<String, ShaderSource>,
}

/// The key of a package skin's `unknown` that holds its full canonical `skin.json` (the
/// `dotwork.skin/v1` recipe), as dotwork-schema's `bundle_skin_from_json` writes it.
pub const RECIPE_KEY: &str = "recipe";

/// The key of a baked shader's `unknown` that describes the recipe pass it runs.
pub const PASS_KEY: &str = "pass";

/// Where the shader stage reads one module's or pass's WGSL. The caller names every path: a manifest
/// or skin only ever names an entry inside its own folder, so an untrusted one can't point the
/// exporter at other files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShaderSource {
    /// A module's source folder (the manifest's `wgsl` entry, default `shader.wgsl`, with the
    /// manifest's libs) or a skin folder (the pass's `entry`, with its `uses`): read only from inside
    /// the folder, the libs linked from the folder's `spices/wgsl/` or the drawer (`spices_dir`).
    Folder(PathBuf),
    /// A complete WGSL file with its libs already linked in, compiled as it is (no libs, no spices):
    /// the render host keeps `assets/modules/<id>/module.json` apart from the first-party
    /// `assets/compiled/<id>/shader.wgsl` ([`crate::export::render_host_module`]).
    Compiled(PathBuf),
}

/// What the shader stage is and drives: part of its fingerprint, so a different compiler or a
/// different output convention compiles again.
pub const SHADER_TOOL: &str = concat!("dotwork-export ", env!("CARGO_PKG_VERSION"), " with dotwork-shader on naga 24");

/// One `wgsl` pass of a package skin's recipe, as the shader stage compiles it.
#[derive(Debug, Clone)]
struct PassPlan {
    /// Where its shader goes in `baked.shaders` (see [`ShaderStage`]).
    key: String,
    pass: SkinPass,
    /// Its params and texture inputs in the module manifest's representation.
    view: ModuleView,
    /// What fills each input, by input id, in input order: `"pass.port"` or a slot id.
    sources: Vec<(String, String)>,
}

impl PassPlan {
    /// What the baked shader records about the pass it runs ([`PASS_KEY`]), in the shader bundle's
    /// snake_case: the recipe's pass id and what its output texture is (id, format, scale, colour
    /// space) and whether it is double-buffered. Everything else stays in the recipe; the texture
    /// inputs are the binding map's.
    fn to_json(&self) -> Value {
        let pass = &self.pass;
        json!({
            "id": pass.id,
            "output": {
                "id": pass.output_id(),
                "format": pass.output_format().as_str(),
                "scale": pass.output_scale(),
                "color_space": pass.effective_color_space().as_str(),
            },
            "feedback": pass.has_feedback(),
        })
    }

    /// Everything about the pass the shader compile reads, for the stage's input hash: the key, the
    /// record above, the entry and libs, what fills each input, and the params and input kinds the
    /// host layout is made from.
    fn hash_json(&self) -> Value {
        let params: Vec<Value> =
            self.view.params.iter().map(|param| json!([param.id, param.kind, param.hidden])).collect();
        let inputs: Vec<Value> = self
            .view
            .inputs
            .iter()
            .zip(&self.sources)
            .map(|(input, (_, from))| json!([input.id, input.kind, from]))
            .collect();
        json!({
            "key": self.key,
            "pass": self.to_json(),
            "entry": self.pass.entry,
            "uses": self.pass.uses.clone().unwrap_or_default(),
            "params": params,
            "inputs": inputs,
        })
    }
}

/// What the shader stage compiles: a module manifest's `wgsl` target, or a package skin's pass (planned
/// once per fingerprint or run, [`pass_plans`], and lent to its unit).
enum ShaderUnit<'b> {
    Module { id: &'b str, module: &'b ModuleManifest },
    Pass(&'b PassPlan),
}

impl ShaderUnit<'_> {
    fn key(&self) -> &str {
        match self {
            ShaderUnit::Module { id, .. } => id,
            ShaderUnit::Pass(plan) => plan.key.as_str(),
        }
    }

    /// `Module "glow"` or `Pass "main"`, for messages.
    fn name(&self) -> String {
        match self {
            ShaderUnit::Module { id, .. } => format!("Module \"{id}\""),
            ShaderUnit::Pass(plan) => format!("Pass \"{}\"", plan.pass.id),
        }
    }
}

/// The recipe a package skin carries ([`RECIPE_KEY`]), read strictly; `None` for a skin built from
/// a module manifest.
pub fn skin_recipe(bundle: &DotworkBundle) -> Result<Option<SkinRecipe>> {
    match bundle.skin.recipe.as_ref().or_else(|| bundle.skin.unknown.get(RECIPE_KEY)) {
        None => Ok(None),
        Some(value) => Ok(Some(SkinRecipe::from_value(value.clone())?)),
    }
}

/// The keys the recipe's `wgsl` passes compile under, in pass order (see [`ShaderStage`]); empty for
/// a skin without a recipe.
pub fn skin_shader_keys(bundle: &DotworkBundle) -> Result<Vec<String>> {
    Ok(pass_plans(bundle).map_err(ExportError::Refused)?.into_iter().map(|plan| plan.key).collect())
}

/// Each `wgsl` pass compiles against the params of the package module it runs as (a composed
/// sub-skin's pass against its own skin's params, as its WGSL names them), else the recipe's.
fn pass_plans(bundle: &DotworkBundle) -> Result<Vec<PassPlan>, String> {
    let Some(recipe) = skin_recipe(bundle).map_err(|error| format!("The skin's recipe doesn't read: {error}"))? else {
        return Ok(Vec::new());
    };
    let recipe_params: Vec<ParamView> = recipe
        .params
        .iter()
        .map(|param| ParamView {
            id: param.id.clone(),
            kind: param.kind.as_str().to_string(),
            hidden: param.hidden.unwrap_or(false),
        })
        .collect();
    let passes: Vec<&SkinPass> = recipe.passes.iter().filter(|pass| pass.kind == PassKind::Wgsl).collect();
    let modules = pass_modules(bundle, &recipe, &passes);
    let mut plans: Vec<PassPlan> = Vec::new();
    for (pass, module) in passes.iter().zip(modules) {
        let mut sources: Vec<(String, String)> = recipe
            .edges
            .iter()
            .filter_map(|edge| {
                let (to, port) = split_port(&edge.to)?;
                (to == pass.id).then(|| (port.to_string(), edge.from.clone()))
            })
            .collect();
        if sources.is_empty() && recipe.passes.len() == 1 {
            // The single-pass shorthand: the only pass reads every slot.
            sources = recipe.slots.iter().map(|slot| (slot.id.clone(), slot.id.clone())).collect();
        }
        let inputs = sources
            .iter()
            .map(|(input, from)| InputView { id: input.clone(), kind: Some(input_kind(&recipe, from)), port: None })
            .collect();
        let params = match module.as_ref().and_then(|id| bundle.skin.modules.get(id)) {
            Some(manifest) => ModuleView::from_manifest(manifest).params,
            None => recipe_params.clone(),
        };
        let view = ModuleView { id: Some(pass.id.clone()), schema: None, params, inputs, targets: Vec::new() };
        let key = module.unwrap_or_else(|| pass.id.clone());
        if let Some(other) = plans.iter().find(|plan| plan.key == key) {
            return Err(format!("Passes \"{}\" and \"{}\" would both be shader \"{key}\".", other.pass.id, pass.id));
        }
        plans.push(PassPlan { key, pass: (*pass).clone(), view, sources });
    }
    Ok(plans)
}

/// What a pass's input takes: another pass's output is a `surface`; a slot, the slot's kind.
fn input_kind(recipe: &SkinRecipe, from: &str) -> String {
    if split_port(from).is_some_and(|(pass, _)| recipe.pass(pass).is_some()) {
        return "surface".to_string();
    }
    recipe.slot(from).map_or_else(|| "surface".to_string(), |slot| slot.kind.as_str().to_string())
}

/// The package module each `wgsl` pass runs as, in pass order: the `wgsl` module of the document
/// node named after the pass (the lowering draws each pass as that node), else the `wgsl` module
/// named after the pass, else the one whose `wgsl` entry is the pass's. Then, when exactly one
/// `wgsl` module is left unclaimed, it is the pass the skin outputs (a one-module package of a
/// one-pass skin, or of a multi-pass one whose legacy player shows the output), so every `wgsl`
/// module gets its shader.
fn pass_modules(bundle: &DotworkBundle, recipe: &SkinRecipe, passes: &[&SkinPass]) -> Vec<Option<String>> {
    let modules: Vec<(&String, &ModuleManifest)> = ShaderStage::modules(bundle).collect();
    let entry = |module: &ModuleManifest| module.target(&Backend::Wgsl).and_then(|target| target.entry.clone());
    let mut keys: Vec<Option<String>> = passes
        .iter()
        .map(|pass| {
            let drawn_by = bundle.skin.document.node(&pass.id).map(|node| node.module.as_str());
            if let Some(module) = drawn_by.filter(|module| modules.iter().any(|(id, _)| id.as_str() == *module)) {
                return Some(module.to_string());
            }
            if modules.iter().any(|(id, _)| **id == pass.id) {
                return Some(pass.id.clone());
            }
            let same_entry: Vec<&String> = modules
                .iter()
                .filter(|(_, module)| pass.entry.is_some() && entry(module) == pass.entry)
                .map(|(id, _)| *id)
                .collect();
            match same_entry.as_slice() {
                [id] => Some((*id).clone()),
                _ => None,
            }
        })
        .collect();
    let unclaimed: Vec<&String> = modules
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| !keys.iter().flatten().any(|key| key == *id))
        .collect();
    let output = recipe.output_port().map(|(pass, _)| pass);
    if let ([module], Some(output)) = (unclaimed.as_slice(), output) {
        if let Some(index) = passes.iter().position(|pass| pass.id == output) {
            if keys[index].is_none() {
                keys[index] = Some((*module).clone());
            }
        }
    }
    keys
}

/// The recipe's `wgsl` passes as the shaders stage's input hash takes them; `None` for a skin without
/// a recipe, so a module skin's hash is what it always was.
fn pass_inputs(bundle: &DotworkBundle) -> Option<Value> {
    let recipe = bundle.skin.recipe.as_ref().or_else(|| bundle.skin.unknown.get(RECIPE_KEY))?;
    Some(match pass_plans(bundle) {
        Ok(plans) => Value::from(plans.iter().map(PassPlan::hash_json).collect::<Vec<_>>()),
        // The stage refuses it; until then the recipe itself is the input.
        Err(_) => recipe.clone(),
    })
}

/// One unit's WGSL as the shader stage reads it, with what compiling it needs.
struct ModuleSource {
    text: String,
    label: String,
    dir: Option<PathBuf>,
    /// The libs for a folder's source; none for compiled or the bundle's WGSL, which has them linked in.
    libs: Vec<String>,
    view: ModuleView,
    feedback: bool,
}

impl ModuleSource {
    fn pass<'s>(
        &'s self,
        spices_dir: Option<&'s Path>,
        files: Option<SourceFiles<'s>>,
        targets: TargetSet,
    ) -> ShaderPass<'s> {
        ShaderPass {
            view: &self.view,
            source: &self.text,
            label: &self.label,
            libs: &self.libs,
            feedback: self.feedback,
            module_dir: self.dir.as_deref(),
            spices_dir,
            files,
            targets,
        }
    }
}

/// A caller's reader: a file's bytes by absolute path ([`crate::export::bundle_from_skin_source`]).
pub(crate) type ReadFile<'r> = &'r dyn Fn(&Path) -> Result<Vec<u8>>;

/// Where the shader stage reads the files its [`ShaderSource`]s name, and the spices they link: the
/// filesystem, or a caller's reader (then nothing is read from the filesystem).
#[derive(Clone, Copy)]
enum Files<'r> {
    Disk,
    Read(ReadFile<'r>),
}

impl Files<'_> {
    /// A source file's text.
    fn text(self, path: &Path) -> Result<String, String> {
        let bytes = match self {
            Files::Disk => std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?,
            Files::Read(read) => read(path).map_err(|error| error.to_string())?,
        };
        String::from_utf8(bytes).map_err(|_| format!("{}: The file isn't UTF-8 text.", path.display()))
    }

    /// A spice's text for dotwork-shader ([`SourceFiles`]). The reader can't tell a missing file from
    /// one it won't read, so a spice it doesn't give is taken as absent: the skin's own
    /// `spices/wgsl/` is looked in first, then the drawer, as on disk.
    fn spice(self, path: &Path) -> Result<Option<String>, String> {
        match self {
            Files::Disk => Ok(None),
            Files::Read(read) => match read(path) {
                Ok(bytes) => String::from_utf8(bytes).map(Some).map_err(|_| "The file isn't UTF-8 text.".to_string()),
                Err(_) => Ok(None),
            },
        }
    }
}

/// The shader stage reading through a caller's reader: [`ShaderStage`]'s sources and spices, every
/// file asked of `read` by its absolute path.
pub(crate) struct ReadShaders<'r> {
    pub(crate) stage: ShaderStage,
    pub(crate) read: ReadFile<'r>,
}

impl StageRunner for ReadShaders<'_> {
    fn fingerprint(&self, stage: &StageSpec, packed: &PackedBundle) -> Result<Value> {
        self.stage.fingerprint_from(stage, packed, Files::Read(self.read))
    }

    fn run(&self, stage: &StageSpec, packed: &PackedBundle) -> Result<StageOutput> {
        self.stage.run_from(stage, packed, Files::Read(self.read))
    }
}

impl ShaderStage {
    /// Every unit the stage compiles: the recipe's `wgsl` passes (`plans`, from [`pass_plans`]), and
    /// each `wgsl` module no pass runs.
    fn units<'b>(bundle: &'b DotworkBundle, plans: &'b [PassPlan]) -> Vec<ShaderUnit<'b>> {
        let mut units: Vec<ShaderUnit<'b>> = ShaderStage::modules(bundle)
            .filter(|(id, _)| !plans.iter().any(|plan| &plan.key == *id))
            .map(|(id, module)| ShaderUnit::Module { id: id.as_str(), module })
            .collect();
        units.extend(plans.iter().map(ShaderUnit::Pass));
        units
    }

    /// The unit's source: from its [`ShaderSource`] when one was given (read once through `files`; a
    /// folder's entry only from inside the folder), else the WGSL the bundle carries (already
    /// complete, its libs linked in).
    fn source(&self, unit: &ShaderUnit<'_>, bundle: &DotworkBundle, files: Files<'_>) -> Result<ModuleSource, String> {
        let key = unit.key();
        let name = unit.name();
        let (view, feedback, entry, libs) = match unit {
            ShaderUnit::Module { module, .. } => {
                let view = ModuleView::from_manifest(module);
                let entry =
                    module.target(&Backend::Wgsl).and_then(|target| target.entry.clone()).unwrap_or("shader.wgsl".into());
                let libs = view.wgsl_target().map(|target| target.libs.clone()).unwrap_or_default();
                (view, false, Some(entry), libs)
            }
            ShaderUnit::Pass(plan) => (
                plan.view.clone(),
                plan.pass.has_feedback(),
                plan.pass.entry.clone(),
                plan.pass.uses.clone().unwrap_or_default(),
            ),
        };
        match self.sources.get(key) {
            Some(ShaderSource::Folder(dir)) => {
                let Some(entry) = entry else {
                    return Err(format!("{name} names no entry to compile."));
                };
                if !crate::export::container::is_safe_entry_path(&entry) {
                    return Err(format!("{name}'s wgsl entry \"{entry}\" isn't a path inside its folder."));
                }
                let path = match files {
                    Files::Disk => crate::export::files::file_inside(dir, &dir.join(&entry)).map_err(|error| error.to_string())?,
                    // The reader keeps its own grants; it is only asked for a path inside the folder.
                    Files::Read(_) => dir.join(&entry),
                };
                let text = files.text(&path)?;
                Ok(ModuleSource { text, label: entry, dir: Some(dir.clone()), libs, view, feedback })
            }
            Some(ShaderSource::Compiled(path)) => {
                if matches!(files, Files::Disk) && !path.is_file() {
                    return Err(format!("{name}'s compiled WGSL {} isn't a file.", path.display()));
                }
                let text = files.text(path)?;
                let label = path.file_name().and_then(|name| name.to_str()).unwrap_or("shader.wgsl").to_string();
                Ok(ModuleSource { text, label, dir: None, libs: Vec::new(), view, feedback })
            }
            None => match bundle.baked.shaders.get(key).and_then(|shader| shader.targets.wgsl.clone()) {
                Some(text) => {
                    Ok(ModuleSource { text, label: format!("{key}.wgsl"), dir: None, libs: Vec::new(), view, feedback })
                }
                None => Err(format!(
                    "{name} has no WGSL to compile: give its source folder or compiled WGSL, or a bundle that \
                     carries its wgsl."
                )),
            },
        }
    }

    /// The modules with a `wgsl` target.
    fn modules(bundle: &DotworkBundle) -> impl Iterator<Item = (&String, &ModuleManifest)> {
        bundle.skin.modules.iter().filter(|(_, module)| module.target(&Backend::Wgsl).is_some())
    }

    /// [`StageRunner::fingerprint`], reading through `files`.
    fn fingerprint_from(&self, stage: &StageSpec, packed: &PackedBundle, files: Files<'_>) -> Result<Value> {
        let bundle = &packed.bundle;
        let failed = |message: String| ExportError::Stage { stage: stage.id.clone(), message };
        let targets = target_set(&bundle.baked.platforms);
        let spice = |path: &Path| files.spice(path);
        let spices = matches!(files, Files::Read(_)).then_some(SourceFiles(&spice));
        let mut sources = Map::new();
        let plans = pass_plans(bundle).map_err(failed)?;
        for unit in ShaderStage::units(bundle, &plans) {
            let name = unit.name();
            let source = self.source(&unit, bundle, files).map_err(failed)?;
            let pass = source.pass(self.spices_dir.as_deref(), spices, targets);
            let host = pass.layout().map_err(|error| failed(format!("{name}: {error}")))?;
            let input = WgslInput {
                source: pass.source,
                label: pass.label,
                libs: pass.libs,
                host: Some(&host),
                module_dir: pass.module_dir,
                spices_dir: pass.spices_dir,
                files: pass.files,
                mode: WgslMode::Auto,
                targets,
            };
            // The assembled WGSL is exactly what compiles and what the bundle keeps as `wgsl`, so a
            // module or pass reached through its folder and through the bundle hashes the same when
            // nothing changed.
            let (_, assembled, _) = assemble_wgsl(&input).map_err(|error| failed(format!("{name}: {error}")))?;
            sources.insert(unit.key().to_string(), Value::from(content_hash(assembled.source.as_bytes())));
        }
        Ok(json!({
            "tool": SHADER_TOOL,
            "targets": target_set(&bundle.baked.platforms).names(),
            "msl": [MSL_VERSION.0, MSL_VERSION.1],
            "spirv": [SPIRV_VERSION.0, SPIRV_VERSION.1],
            "glsl_precision": GLSL_PRECISION,
            "spirv_asset": SPIRV_MIME_TYPE,
            "sources": sources,
        }))
    }

    /// [`StageRunner::run`], reading through `files`.
    fn run_from(&self, stage: &StageSpec, packed: &PackedBundle, files: Files<'_>) -> Result<StageOutput> {
        let bundle = &packed.bundle;
        let platforms = &bundle.baked.platforms;
        let targets = target_set(platforms);
        let failed = |message: String| ExportError::Stage { stage: stage.id.clone(), message };
        let spice = |path: &Path| files.spice(path);
        let spices = matches!(files, Files::Read(_)).then_some(SourceFiles(&spice));
        let mut out = StageOutput::default();
        let plans = pass_plans(bundle).map_err(failed)?;
        for unit in ShaderStage::units(bundle, &plans) {
            let id = unit.key().to_string();
            let name = unit.name();
            let source = self.source(&unit, bundle, files).map_err(failed)?;
            let compiled = compile_pass(&source.pass(self.spices_dir.as_deref(), spices, targets))
                .map_err(|error| failed(format!("{name}: {error}")))?;
            // The targets, with the frame layout, packed layout and binding map of this same compile.
            let mut shader: CompiledShaderBundle = serde_json::from_value(compiled.to_shader_bundle_json())
                .map_err(|error| failed(format!("{name}: {error}")))?;
            if let ShaderUnit::Pass(plan) = &unit {
                shader.unknown.remove(PASS_KEY);
                shader.pass = Some(plan.to_json());
            }
            // What else the bundle's shader carried (another tool's additions) stays.
            if let Some(previous) = bundle.baked.shaders.get(&id) {
                for (key, value) in &previous.unknown {
                    shader.unknown.entry(key.clone()).or_insert_with(|| value.clone());
                }
            }
            if let Some(words) = &compiled.spirv {
                let bytes = SpirvTarget::words_to_bytes(words);
                SpirvTarget::check_words(words).map_err(|problem| failed(format!("{name}: {problem}")))?;
                let key = content_hash(&bytes);
                shader.targets.spirv = Some(SpirvTarget::Asset(SpirvAsset {
                    asset: key,
                    words: Some(words.len() as u64),
                    unknown: Map::new(),
                }));
                out.assets.push(NewAsset { mime_type: SPIRV_MIME_TYPE.to_string(), bytes, preload: None, scene: None });
            }
            for platform in platforms {
                for target in platform.shader_targets().unwrap_or(&[]) {
                    if !target.is_in(&shader.targets) {
                        return Err(failed(format!(
                            "{name} compiled without {target}, which the {platform} platform needs."
                        )));
                    }
                }
            }
            out.shaders.insert(id.clone(), shader);
        }
        Ok(out)
    }
}

impl StageRunner for ShaderStage {
    /// The tool, the targets and their conventions, and for each module the hash of the WGSL that
    /// would be compiled: the entry file with the host prelude and every lib it links (from the
    /// module's `spices/wgsl/` or the drawer) assembled in, so an edit to the source or to a spice
    /// compiles again.
    fn fingerprint(&self, stage: &StageSpec, packed: &PackedBundle) -> Result<Value> {
        self.fingerprint_from(stage, packed, Files::Disk)
    }

    fn run(&self, stage: &StageSpec, packed: &PackedBundle) -> Result<StageOutput> {
        self.run_from(stage, packed, Files::Disk)
    }
}

/// An RGBA frame a renderer drew: 8 bits a channel, rows top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Milliseconds the render took on the GPU, when it was timed.
    pub gpu_ms: Option<f64>,
}

/// Something that really draws a bundle's first frame (the Metal or WebGPU host, headless). This
/// crate has none: posters come only from one of these.
pub trait PosterRenderer {
    /// The renderer's name and version (and anything else that changes its pixels), so a different
    /// renderer draws the poster again.
    fn fingerprint(&self) -> String;

    fn render(&self, packed: &PackedBundle, width: u32, height: u32) -> Result<RenderedFrame>;
}

/// `dotwork/poster`: the frame a [`PosterRenderer`] draws, encoded as lossless WebP. The bundle's
/// `baked.poster` names it, and a ZIP `.dotwork` stores it as the entry `poster.webp`, so a player
/// shows it on frame zero (fourthplaces/dotwork#1).
pub struct PosterStage<'a> {
    pub renderer: &'a dyn PosterRenderer,
    pub width: u32,
    pub height: u32,
}

impl StageRunner for PosterStage<'_> {
    fn fingerprint(&self, _: &StageSpec, _: &PackedBundle) -> Result<Value> {
        Ok(json!({
            "renderer": self.renderer.fingerprint(),
            "size": [self.width, self.height],
            "encoding": "image/webp lossless (image 0.25)",
        }))
    }

    fn run(&self, stage: &StageSpec, packed: &PackedBundle) -> Result<StageOutput> {
        let frame = self.renderer.render(packed, self.width, self.height)?;
        if (frame.width, frame.height) != (self.width, self.height) {
            return Err(ExportError::Stage {
                stage: stage.id.clone(),
                message: format!(
                    "The renderer drew {}x{}; the poster is {}x{}.",
                    frame.width, frame.height, self.width, self.height
                ),
            });
        }
        let webp = encode_webp(&frame).map_err(|message| ExportError::Stage { stage: stage.id.clone(), message })?;
        Ok(StageOutput {
            assets: vec![NewAsset {
                mime_type: POSTER_MIME_TYPE.to_string(),
                bytes: webp,
                preload: Some(Preload::Initial),
                scene: None,
            }],
            shaders: BTreeMap::new(),
            poster: Some(0),
            gpu_ms: frame.gpu_ms,
        })
    }
}

fn check_frame(frame: &RenderedFrame) -> Result<(), String> {
    let expected = u64::from(frame.width) * u64::from(frame.height) * 4;
    if frame.width == 0 || frame.height == 0 {
        return Err(format!("A {}x{} frame has no pixels.", frame.width, frame.height));
    }
    if frame.rgba.len() as u64 != expected {
        return Err(format!(
            "A {}x{} RGBA frame is {expected} bytes; this one is {}.",
            frame.width,
            frame.height,
            frame.rgba.len()
        ));
    }
    Ok(())
}

/// A frame as PNG bytes (the Metal export's `reference.png`).
pub fn encode_png(frame: &RenderedFrame) -> Result<Vec<u8>, String> {
    check_frame(frame)?;
    let mut bytes = Cursor::new(Vec::new());
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&frame.rgba, frame.width, frame.height, ExtendedColorType::Rgba8)
        .map_err(|error| format!("Couldn't encode the PNG: {error}."))?;
    Ok(bytes.into_inner())
}

/// A frame as lossless WebP bytes (the poster).
pub fn encode_webp(frame: &RenderedFrame) -> Result<Vec<u8>, String> {
    check_frame(frame)?;
    let mut bytes = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut bytes)
        .write_image(&frame.rgba, frame.width, frame.height, ExtendedColorType::Rgba8)
        .map_err(|error| format!("Couldn't encode the WebP: {error}."))?;
    Ok(bytes)
}
