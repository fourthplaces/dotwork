//! `dotwork compile`: a `.dotwork` plus overrides in, the same type out (docs/export-and-player-api.md,
//! sections 1.1 and 1.2).
//!
//! [`compile`] applies a [`Remix`] to the bundle's `config` (each override checked against the skin),
//! then walks the skin's stages in dependency order. Each stage's **input hash** covers the stage
//! itself, the slots it reads, the resolved values of the params it reads, the hashes of the stages it
//! runs after and the manifests of the modules it bakes for; the shader stage adds the platforms, the
//! poster stage the whole config. Each output also carries a **runner hash**: the hash of the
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
//! Two runners are built in. [`ShaderStage`] (`dotwork/shaders`) compiles every WGSL module with
//! dotwork-shader for the bundle's platforms (`--targets web,ios,android`): WGSL and GLSL ES 3.00 for
//! the web, MSL for iOS and macOS, SPIR-V and GLSL ES 3.00 (high precision) for Android. Only the
//! targets the platforms need are written, plus the WGSL itself, which is what a later compile
//! recompiles from; SPIR-V goes into a little-endian `application/spirv` asset. [`PosterStage`]
//! (`dotwork/poster`) encodes a frame a [`PosterRenderer`] actually rendered as lossless WebP
//! (`poster.webp`); this crate has no renderer of its own and never draws a stand-in.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};

use dotwork_schema::{
    Backend, BakedOutput, CompiledShaderBundle, DotworkBundle, ModuleManifest, ParamType, Platform, Preload,
    RenderReceipt, SlotInputValue, SlotKind, SpirvAsset, SpirvTarget, StageSpec, POSTER_RUNNER, SHADERS_RUNNER,
    SPIRV_MIME_TYPE,
};
use dotwork_shader::{
    assemble_wgsl, compile_wgsl, HostLayout, ModuleView, TargetSet, WgslInput, WgslMode, GLSL_PRECISION, MSL_VERSION,
    SPIRV_VERSION,
};
use image::{ExtendedColorType, ImageEncoder};
use serde_json::{json, Map, Value};

use crate::container::{PackedBundle, POSTER_MIME_TYPE};
use crate::error::{ExportError, Result};
use crate::hash::{content_hash, value_hash};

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
pub fn compile(base: &PackedBundle, remix: &Remix, runners: &Runners<'_>) -> Result<(PackedBundle, CompileReport)> {
    let mut packed = base.clone();
    apply_remix(&mut packed, remix)?;
    // The stages fill in what a fresh bundle lacks (its shaders); everything is checked at the end.
    let order = stage_order(&packed.bundle.skin.stages);
    if order.len() < packed.bundle.skin.stages.len() {
        return Err(ExportError::Bundle(packed.sealed(crate::container::Container::Zip)?.problems()));
    }
    let shaders = ShaderStage::default();
    let mut report = CompileReport::default();
    let mut hashes: BTreeMap<String, String> = BTreeMap::new();
    let mut gpu_ms: Option<f64> = None;
    let mut runner_hashes: BTreeMap<String, String> = BTreeMap::new();
    for stage in order {
        let input_hash = stage_input_hash(&packed.bundle, &stage, &hashes);
        hashes.insert(stage.id.clone(), input_hash.clone());
        let name = runner_name(&stage);
        let runner: Option<&dyn StageRunner> = match runners.get(name) {
            Some(runner) => Some(runner),
            None if name == SHADERS_RUNNER => Some(&shaders),
            None => None,
        };
        let runner_hash = match runner {
            Some(runner) => Some(value_hash(&runner.fingerprint(&stage, &packed)?)),
            None => None,
        };
        let current = packed.bundle.baked.outputs.iter().find(|output| output.stage == stage.id);
        // Kept when its declared inputs match and, if this compile has its runner, so does what the
        // runner reads. Without the runner a matching output is the only one there can be.
        let keep = current.is_some_and(|output| {
            output.input_hash == input_hash && (runner_hash.is_none() || output.runner_hash == runner_hash)
        });
        if keep {
            if let Some(stamp) = current.and_then(|output| output.runner_hash.clone()) {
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

/// What fills a slot now, as hashed: the config's input, else the fallback, else nothing.
fn slot_value(bundle: &DotworkBundle, slot: &str) -> Value {
    if let Some(input) = bundle.config.slots.get(slot) {
        if *input != SlotInputValue::Clear {
            return serde_json::to_value(input).unwrap_or(Value::Null);
        }
    }
    match bundle.skin.slots.iter().find(|spec| spec.id == slot).and_then(|spec| spec.fallback.as_ref()) {
        Some(fallback) => json!({ "fallback": fallback }),
        None => Value::Null,
    }
}

/// The hash a stage's baked output is stamped with.
pub fn stage_input_hash(bundle: &DotworkBundle, stage: &StageSpec, upstream: &BTreeMap<String, String>) -> String {
    let slots: Map<String, Value> = stage.slots.iter().map(|slot| (slot.clone(), slot_value(bundle, slot))).collect();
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
        .map(|(id, module)| (id.to_string(), Value::from(value_hash(&serde_json::to_value(module).unwrap_or(Value::Null)))))
        .collect();
    let mut input = json!({
        "stage": serde_json::to_value(stage).unwrap_or(Value::Null),
        "slots": slots,
        "params": params,
        "after": after,
        "modules": modules,
    });
    match runner_name(stage) {
        SHADERS_RUNNER => input["platforms"] = serde_json::to_value(&bundle.baked.platforms).unwrap_or(Value::Null),
        POSTER_RUNNER => {
            input["config"] = serde_json::to_value(&bundle.config).unwrap_or(Value::Null);
            input["document"] = Value::from(value_hash(&serde_json::to_value(&bundle.skin.document).unwrap_or(Value::Null)));
            input["shaders"] = Value::from(value_hash(&serde_json::to_value(&bundle.baked.shaders).unwrap_or(Value::Null)));
        }
        _ => {}
    }
    value_hash(&input)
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
        ParamType::Color if value.as_str().and_then(dotwork_schema::parse_hex).is_none() => {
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
        input_hashes.insert(format!("slot:{}", slot.id), value_hash(&slot_value(bundle, &slot.id)));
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

/// `dotwork/shaders`: every module with a `wgsl` target, compiled by dotwork-shader for the bundle's
/// platforms. A module's source is the [`ShaderSource`] given for it (`sources`), else the WGSL the
/// bundle already carries.
#[derive(Debug, Clone, Default)]
pub struct ShaderStage {
    pub spices_dir: Option<PathBuf>,
    pub sources: BTreeMap<String, ShaderSource>,
}

/// Where the shader stage reads one module's WGSL. The caller names every path: a manifest only ever
/// names an entry inside its own folder, so an untrusted manifest can't point the exporter at other
/// files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShaderSource {
    /// A module's source folder: the manifest's `wgsl` entry (default `shader.wgsl`), read only from
    /// inside the folder, with the manifest's libs linked from the folder's `spices/wgsl/` or the
    /// drawer (`spices_dir`).
    Folder(PathBuf),
    /// A complete WGSL file with its libs already linked in, compiled as it is (no libs, no spices):
    /// the render host keeps `assets/modules/<id>/module.json` apart from the first-party
    /// `assets/compiled/<id>/shader.wgsl` ([`crate::render_host_module`]).
    Compiled(PathBuf),
}

/// What the shader stage is and drives: part of its fingerprint, so a different compiler or a
/// different output convention compiles again.
pub const SHADER_TOOL: &str = concat!("dotwork-export ", env!("CARGO_PKG_VERSION"), " with dotwork-shader on naga 24");

/// One module's WGSL as the shader stage reads it, with what compiling it needs.
struct ModuleSource {
    text: String,
    label: String,
    dir: Option<PathBuf>,
    /// The manifest's libs for a folder's source; none for the bundle's WGSL, which has them linked in.
    libs: Vec<String>,
    host: HostLayout,
}

impl ModuleSource {
    fn input<'s>(&'s self, spices_dir: Option<&'s Path>, targets: TargetSet) -> WgslInput<'s> {
        WgslInput {
            source: &self.text,
            label: &self.label,
            libs: &self.libs,
            host: Some(&self.host),
            module_dir: self.dir.as_deref(),
            spices_dir,
            mode: WgslMode::Auto,
            targets,
        }
    }
}

impl ShaderStage {
    /// The module's source: from its [`ShaderSource`] when one was given (read once; a folder's entry
    /// only from inside the folder), else the WGSL the bundle carries (already complete, its libs
    /// linked in).
    fn source(&self, id: &str, module: &ModuleManifest, bundle: &DotworkBundle) -> Result<ModuleSource, String> {
        let view = ModuleView::from_manifest(module);
        let host = view.host_layout().map_err(|error| format!("Module \"{id}\": {error}"))?;
        match self.sources.get(id) {
            Some(ShaderSource::Folder(dir)) => {
                let entry =
                    module.target(&Backend::Wgsl).and_then(|target| target.entry.clone()).unwrap_or("shader.wgsl".into());
                if !crate::container::is_safe_entry_path(&entry) {
                    return Err(format!("Module \"{id}\"'s wgsl entry \"{entry}\" isn't a path inside its folder."));
                }
                let path = crate::files::file_inside(dir, &dir.join(&entry)).map_err(|error| error.to_string())?;
                let text = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
                let libs = view.wgsl_target().map(|target| target.libs.clone()).unwrap_or_default();
                Ok(ModuleSource { text, label: entry, dir: Some(dir.clone()), libs, host })
            }
            Some(ShaderSource::Compiled(path)) => {
                if !path.is_file() {
                    return Err(format!("Module \"{id}\"'s compiled WGSL {} isn't a file.", path.display()));
                }
                let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
                let label = path.file_name().and_then(|name| name.to_str()).unwrap_or("shader.wgsl").to_string();
                Ok(ModuleSource { text, label, dir: None, libs: Vec::new(), host })
            }
            None => match bundle.baked.shaders.get(id).and_then(|shader| shader.targets.wgsl.clone()) {
                Some(text) => Ok(ModuleSource { text, label: format!("{id}.wgsl"), dir: None, libs: Vec::new(), host }),
                None => Err(format!(
                    "Module \"{id}\" has no WGSL to compile: give its source folder or compiled WGSL, or a bundle that \
                     carries its wgsl."
                )),
            },
        }
    }

    /// The modules the stage compiles.
    fn modules(bundle: &DotworkBundle) -> impl Iterator<Item = (&String, &ModuleManifest)> {
        bundle.skin.modules.iter().filter(|(_, module)| module.target(&Backend::Wgsl).is_some())
    }
}

impl StageRunner for ShaderStage {
    /// The tool, the targets and their conventions, and for each module the hash of the WGSL that
    /// would be compiled: the entry file with the host prelude and every lib it links (from the
    /// module's `spices/wgsl/` or the drawer) assembled in, so an edit to the source or to a spice
    /// compiles again.
    fn fingerprint(&self, stage: &StageSpec, packed: &PackedBundle) -> Result<Value> {
        let bundle = &packed.bundle;
        let failed = |message: String| ExportError::Stage { stage: stage.id.clone(), message };
        let mut sources = Map::new();
        for (id, module) in ShaderStage::modules(bundle) {
            let source = self.source(id, module, bundle).map_err(failed)?;
            let input = source.input(self.spices_dir.as_deref(), target_set(&bundle.baked.platforms));
            // The assembled WGSL is exactly what compiles and what the bundle keeps as `wgsl`, so a
            // module reached through its folder and through the bundle hashes the same when nothing
            // changed.
            let (_, assembled, _) = assemble_wgsl(&input).map_err(|error| failed(format!("Module \"{id}\": {error}")))?;
            sources.insert(id.clone(), Value::from(content_hash(assembled.source.as_bytes())));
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

    fn run(&self, stage: &StageSpec, packed: &PackedBundle) -> Result<StageOutput> {
        let bundle = &packed.bundle;
        let platforms = &bundle.baked.platforms;
        let targets = target_set(platforms);
        let failed = |message: String| ExportError::Stage { stage: stage.id.clone(), message };
        let mut out = StageOutput::default();
        for (id, module) in ShaderStage::modules(bundle) {
            let source = self.source(id, module, bundle).map_err(failed)?;
            let compiled = compile_wgsl(&source.input(self.spices_dir.as_deref(), targets))
                .map_err(|error| failed(format!("Module \"{id}\": {error}")))?;
            let mut shader: CompiledShaderBundle = serde_json::from_value(compiled.to_bundle_json())
                .map_err(|error| failed(format!("Module \"{id}\": {error}")))?;
            if let Some(words) = &compiled.spirv {
                let bytes = SpirvTarget::words_to_bytes(words);
                SpirvTarget::check_words(words).map_err(|problem| failed(format!("Module \"{id}\": {problem}")))?;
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
                            "Module \"{id}\" compiled without {target}, which the {platform} platform needs."
                        )));
                    }
                }
            }
            out.shaders.insert(id.clone(), shader);
        }
        Ok(out)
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
