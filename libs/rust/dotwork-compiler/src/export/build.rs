//! A `.dotwork` from a module folder (`dotwork compile ./skins/currents --targets web,ios,android`).
//!
//! The skin is one node, `main`, running the folder's module (`module.json`, or a Dotwork
//! `look.json` upgraded the way the runtime upgrades it). Its public interface comes from the
//! manifest: every param that isn't hidden, a colour role for each param `role`, a slot for each
//! medium input, a cue for each `trigger` input, a driver for each `scalar` input. A medium input is
//! one with a `slot`, or a non-signal input of kind `image`, `mask` or `text` (a `render-module/v2`
//! surface port such as Omono's `source` and `mask` says only that); an explicit `slot`'s press
//! metadata (`accepts`, `requiresCutout`, `minChars`, `maxChars`, `fallback`, `costEstimate`) is
//! kept on the skin's slot. Scenes are the presets (the first is where the node starts, so its scene
//! overrides nothing) and one scene per layer state (`state-<layer>-<state>`). Unlike the web host's
//! default document this adds no synthetic `pulse` cue or `scroll` driver: only what the module
//! declares is exposed.
//!
//! The module's WGSL comes from its source folder, or from a complete WGSL file the caller names
//! ([`BuildOptions::compiled_wgsl`]): the render host keeps `assets/modules/<id>/module.json` apart
//! from `assets/compiled/<id>/shader.wgsl` ([`render_host_module`]). A module whose manifest has no
//! `wgsl` target (riso-print declares `webgl2` with `renderer.js`, and `metal`) is refused unless
//! compiled WGSL is given, which then adds the target. Either way the bundle is `sandboxed-gpu` and
//! the bundled manifest keeps no target that runs code (`web`, `plugin`, a script entry such as
//! `renderer.js`): the bundle carries no code, so nothing in it sends a player looking for some.
//!
//! The stages are `shaders` (`dotwork/shaders`, always) and, when asked, `poster`
//! (`dotwork/poster`, after `shaders`). The bundle is then compiled ([`crate::export::compile`]), so the
//! shaders are real dotwork-shader output for the requested platforms, and a poster exists only when
//! a [`crate::export::PosterRenderer`] drew one.
//!
//! A folder with an authored `skin.json` (`dotwork.skin/v1`) always builds from it instead
//! ([`bundle_for_skin`]), whether or not a manifest sits beside it and whether or not the caller
//! names compiled WGSL (the render host's paired layout, [`render_host_module`]): dotwork-schema
//! lowers it to the package skin a `.dotwork` carries (`bundle_skin_from_json`: the
//! legacy-compatible envelope, the full canonical skin at `unknown.recipe`), and the shader stage
//! compiles each `wgsl` pass from the entry it declares inside the folder, with its `uses` linked
//! from the folder's `spices/wgsl/` or the drawer. [`BuildOptions::compiled_wgsl`] stays a legacy
//! module's (riso-print's) option.
//!
//! Every bundle built here says at its top level what a player must run ([`CAPABILITIES_KEY`], as
//! `DotworkBundle::required_capabilities` reads it): a module's is `["wgsl"]`; a skin's is what its
//! runtime class needs, what it (and each sub-skin) declares, and what its passes need (`wgsl`,
//! `web-frame`; a brushwork runtime, `brushwork-gpu` or `brushwork-js`, only as declared). A bundle
//! read from a file keeps what it has: nothing here adds it to one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dotwork_brushwork::dwpt::{
    dwpt_ref_asset, encode_painting_json_to_dwpt, make_dwpt_ref, DWPT_MIME_TYPE,
};
use dotwork_runtime::schema::{
    upgrade_legacy_module, Backend, Baked, CostEstimate, CostTier, Cue, CueAction, DocumentNode, DotworkBundle,
    EngineTarget, ModuleInput, ModuleManifest, ParamTarget, Platform, PortRef, Preload, PublicCue, PublicDriver,
    PublicInterface, PublicParam, PublicRole, PublicSlot, RenderDocument, RuntimeClass, Scene, SceneBody, Skin,
    SkinConfig, SlotKind, SlotSpec, StageSpec, DOTWORK_FORMAT, DOTWORK_VERSION, POSTER_RUNNER,
    RENDER_DOCUMENT_SCHEMA, SHADERS_RUNNER,
};
pub use dotwork_runtime::schema::bundle::CAPABILITIES_KEY;
use dotwork_runtime::schema::skin::{Skin as CanonicalSkin, SKIN_FILE};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::export::compile::{
    compile, runner_name, skin_shader_keys, CompileReport, ReadShaders, Remix, Runners, ShaderSource, ShaderStage,
};
use crate::export::compose::{compose, has_sub_skins, read_text};
use crate::export::container::{is_safe_entry_path, skin_hash, PackedBundle};
use crate::export::error::{ExportError, Result};
use crate::export::files::file_inside;

/// The node every single-module skin uses.
pub const MAIN_NODE: &str = "main";

/// Declares at a freshly built bundle's top level what a player must run ([`CAPABILITIES_KEY`]):
/// what [`DotworkBundle::required_capabilities`] reads from its runtime class and its recipe (the
/// skin's declared capabilities, its sub-skins' carried in, and what its passes need), each once, in
/// the order the player writes them.
fn declare_capabilities(bundle: &mut DotworkBundle) -> Result<()> {
    let required = bundle.required_capabilities()?;
    bundle.set_capabilities(&required.capabilities);
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct BuildOptions {
    /// `--targets`. Empty means `web`.
    pub platforms: Vec<Platform>,
    /// Add a `poster` stage. Its runner (`dotwork/poster`) must then be given.
    pub poster: bool,
    /// A complete WGSL file (libs already linked in) to compile instead of the folder's own entry,
    /// such as the render host's first-party `assets/compiled/<id>/shader.wgsl`. The caller chooses
    /// it; nothing in a manifest can. A module with no `wgsl` target gets one naming this file. A
    /// folder with an authored `skin.json` builds its passes' own WGSL and doesn't read this.
    pub compiled_wgsl: Option<PathBuf>,
}

impl Default for BuildOptions {
    fn default() -> BuildOptions {
        BuildOptions { platforms: vec![Platform::Web], poster: false, compiled_wgsl: None }
    }
}

/// The render host's paired layout under `assets` (`libs/render-host/assets`): the module folder
/// `modules/<id>/` and its compiled WGSL `compiled/<id>/shader.wgsl`. `id` must be one plain folder
/// name, and both must really be inside `assets` (a symbolic link out is refused). Returns the module
/// folder and the WGSL file, for [`bundle_from_module_dir`] with [`BuildOptions::compiled_wgsl`].
pub fn render_host_module(assets: &Path, id: &str) -> Result<(PathBuf, PathBuf)> {
    if !is_safe_entry_path(id) || id.contains('/') {
        return Err(ExportError::Refused(format!("\"{}\" isn't a module folder name.", id.escape_debug())));
    }
    let module_dir = assets.join("modules").join(id);
    let manifest = ["module.json", "look.json"]
        .iter()
        .map(|name| module_dir.join(name))
        .find(|path| path.is_file())
        .ok_or_else(|| ExportError::Refused(format!("{} has no module.json or look.json.", module_dir.display())))?;
    let manifest = file_inside(assets, &manifest)?;
    let wgsl = file_inside(assets, &assets.join("compiled").join(id).join("shader.wgsl"))?;
    let module_dir = manifest.parent().map_or(module_dir, Path::to_path_buf);
    Ok((module_dir, wgsl))
}

/// Reads `module.json`, else `look.json`, from a folder.
pub fn read_module(module_dir: &Path) -> Result<ModuleManifest> {
    for name in ["module.json", "look.json"] {
        let path = module_dir.join(name);
        if path.is_file() {
            let text = std::fs::read_to_string(&path).map_err(|error| ExportError::io(&path, error))?;
            return Ok(upgrade_legacy_module(&text)?);
        }
    }
    Err(ExportError::Refused(format!("{} has no module.json or look.json.", module_dir.display())))
}

/// The slot kind of a medium input: its `slot`'s, else `image`, `mask` or `text` for a non-signal
/// input of that kind. A generic `surface` (another node's output) isn't a slot.
fn slot_kind(input: &ModuleInput) -> Option<SlotKind> {
    if let Some(slot) = &input.slot {
        return Some(slot.kind.clone());
    }
    if input.port.as_deref() == Some("signal") {
        return None;
    }
    match input.kind.as_deref()? {
        "image" => Some(SlotKind::Image),
        "mask" => Some(SlotKind::Mask),
        "text" => Some(SlotKind::Text),
        _ => None,
    }
}

/// The skin's slot for a medium input. An explicit `slot`'s press metadata, written in camelCase or
/// snake_case, becomes the slot's fields; its placeholder and anything else it says are kept as they
/// are. Metadata of the wrong shape is refused rather than dropped.
fn slot_spec(input: &ModuleInput, kind: SlotKind) -> Result<SlotSpec> {
    let mut spec = SlotSpec {
        id: input.id.clone(),
        kind,
        label: input.label.clone(),
        target: Some(PortRef::new(MAIN_NODE, input.id.as_str())),
        accepts: None,
        requires_cutout: None,
        min_chars: None,
        max_chars: None,
        fallback: None,
        cost_estimate: None,
        unknown: Map::new(),
    };
    let Some(slot) = &input.slot else { return Ok(spec) };
    let mut press = slot.unknown.clone();
    fn take<T: DeserializeOwned>(
        input: &str,
        press: &mut Map<String, Value>,
        camel: &str,
        snake: &str,
        shape: &str,
    ) -> Result<Option<T>> {
        let snake_value = press.remove(snake);
        let Some(value) = press.remove(camel).or(snake_value) else { return Ok(None) };
        serde_json::from_value(value).map(Some).map_err(|_| {
            ExportError::Refused(format!("Input \"{input}\"'s slot has {camel} that isn't {shape}."))
        })
    }
    let id = input.id.as_str();
    spec.accepts = take(id, &mut press, "accepts", "accepts", "a list of words")?;
    spec.requires_cutout = take(id, &mut press, "requiresCutout", "requires_cutout", "true or false")?;
    spec.min_chars = take(id, &mut press, "minChars", "min_chars", "a whole number")?;
    spec.max_chars = take(id, &mut press, "maxChars", "max_chars", "a whole number")?;
    spec.fallback = take(id, &mut press, "fallback", "fallback", "text or an asset key")?;
    spec.cost_estimate =
        take::<CostEstimate>(id, &mut press, "costEstimate", "cost_estimate", "{ tier, ms? }")?;
    if let Some(placeholder) = &slot.placeholder {
        spec.unknown.insert("placeholder".to_string(), Value::from(placeholder.as_str()));
    }
    // Keys the slot's own fields already are would be written twice.
    for (key, value) in press {
        if !matches!(key.as_str(), "id" | "kind" | "label" | "target" | "placeholder") {
            spec.unknown.insert(key, value);
        }
    }
    Ok(spec)
}

/// The module as a `sandboxed-gpu` bundle carries it: with a `wgsl` target (added, naming the file,
/// when the caller gives compiled WGSL for a module without one) and without the targets that run
/// code.
pub fn sandboxed_module(module: &ModuleManifest, compiled_wgsl: Option<&Path>) -> Result<ModuleManifest> {
    let mut module = module.clone();
    if module.target(&Backend::Wgsl).is_none() {
        let Some(path) = compiled_wgsl else {
            return Err(ExportError::Refused(format!(
                "{} has no wgsl target, so it can't be a sandboxed-gpu .dotwork. Give its compiled WGSL \
                 (BuildOptions::compiled_wgsl) to export it.",
                module.name
            )));
        };
        let entry = path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| is_safe_entry_path(name))
            .unwrap_or("shader.wgsl");
        module.targets.insert(0, EngineTarget { entry: Some(entry.to_string()), ..EngineTarget::new(Backend::Wgsl) });
    }
    module.targets.retain(|target| !runs_code(target));
    Ok(module)
}

/// A target a sandboxed player must never run: `web`, `plugin`, or an entry that is a script, page or
/// WebAssembly module.
fn runs_code(target: &EngineTarget) -> bool {
    let script = target.entry.as_deref().is_some_and(|entry| {
        let entry = entry.to_ascii_lowercase();
        [".js", ".mjs", ".cjs", ".ts", ".html", ".htm", ".wasm"].iter().any(|ext| entry.ends_with(ext))
    });
    script || matches!(target.backend, Backend::Web | Backend::Plugin)
}

/// The one-node skin for a module, with an empty config and nothing baked.
pub fn skin_for_module(module: &ModuleManifest, poster: bool) -> Result<Skin> {
    let main = |param: &str| ParamTarget::new(MAIN_NODE, param);
    let mut interface = PublicInterface::default();
    let mut roles: BTreeMap<String, Vec<ParamTarget>> = BTreeMap::new();
    for param in &module.params {
        if param.hidden != Some(true) {
            interface.params.push(PublicParam {
                id: param.id.clone(),
                label: param.label.clone(),
                target: main(&param.id),
                unknown: Map::new(),
            });
        }
        if let Some(role) = &param.role {
            roles.entry(role.clone()).or_default().push(main(&param.id));
        }
    }
    interface.roles =
        roles.into_iter().map(|(role, targets)| PublicRole { role, targets, unknown: Map::new() }).collect();
    let mut slots = Vec::new();
    let mut cues = Vec::new();
    for input in module.inputs.iter().flatten() {
        if let Some(kind) = slot_kind(input) {
            interface.slots.push(PublicSlot {
                id: input.id.clone(),
                label: input.label.clone(),
                kind: kind.clone(),
                target: PortRef::new(MAIN_NODE, input.id.as_str()),
                unknown: Map::new(),
            });
            slots.push(slot_spec(input, kind)?);
        }
        match input.kind.as_deref() {
            Some("trigger") => {
                interface.cues.push(PublicCue { id: input.id.clone(), label: input.label.clone(), unknown: Map::new() });
                cues.push(Cue {
                    id: input.id.clone(),
                    label: input.label.clone(),
                    at_progress: None,
                    crossing: None,
                    action: CueAction {
                        action: "trigger_input".to_string(),
                        node: Some(MAIN_NODE.to_string()),
                        input: Some(input.id.clone()),
                        unknown: Map::new(),
                    },
                    unknown: Map::new(),
                });
            }
            Some("scalar") => interface.drivers.push(PublicDriver {
                id: input.id.clone(),
                label: input.label.clone(),
                kind: "scalar".to_string(),
                unknown: Map::new(),
            }),
            _ => {}
        }
    }
    let first_preset = module.presets.keys().next().map(str::to_string);
    let mut scenes: Vec<Scene> = Vec::new();
    for (index, (id, preset)) in module.presets.iter().enumerate() {
        let mut params = BTreeMap::new();
        if index > 0 {
            params.insert(MAIN_NODE.to_string(), preset.values.clone());
        }
        scenes.push(Scene {
            id: id.to_string(),
            label: preset.label.clone(),
            body: SceneBody { kind: "overrides".to_string(), params, states: None, unknown: Map::new() },
            unknown: Map::new(),
        });
    }
    for state in module.states.iter().flatten() {
        let Some(layer) = &state.layer else { continue };
        let states = BTreeMap::from([(MAIN_NODE.to_string(), BTreeMap::from([(layer.clone(), state.id.clone())]))]);
        scenes.push(Scene {
            id: format!("state-{layer}-{}", state.id),
            label: state.label.clone(),
            body: SceneBody { kind: "overrides".to_string(), params: BTreeMap::new(), states: Some(states), unknown: Map::new() },
            unknown: Map::new(),
        });
    }
    let output_port = module.outputs.iter().flatten().next().map_or("out".to_string(), |output| output.id.clone());
    let document = RenderDocument {
        schema: RENDER_DOCUMENT_SCHEMA.to_string(),
        id: format!("doc-{}", module.id),
        nodes: vec![DocumentNode {
            id: MAIN_NODE.to_string(),
            module: module.id.clone(),
            label: Some(module.name.clone()),
            params: Map::new(),
            preset: first_preset,
            unknown: Map::new(),
        }],
        edges: Vec::new(),
        output: PortRef::new(MAIN_NODE, output_port.as_str()),
        interface,
        scenes,
        cues,
        drivers: Vec::new(),
        unknown: Map::new(),
    };
    let mut stages = vec![runner_stage("shaders", SHADERS_RUNNER, Vec::new())];
    if poster {
        stages.push(runner_stage("poster", POSTER_RUNNER, vec!["shaders".to_string()]));
    }
    Ok(Skin {
        document,
        modules: BTreeMap::from([(module.id.clone(), module.clone())]),
        slots,
        stages,
        recipe: None,
        book: None,
        unknown: Map::new(),
    })
}

/// A `rebake` stage run by a built-in runner.
fn runner_stage(id: &str, run: &str, after: Vec<String>) -> StageSpec {
    StageSpec {
        id: id.to_string(),
        tier: CostTier::Rebake,
        node: None,
        after,
        slots: Vec::new(),
        params: Vec::new(),
        run: Some(run.to_string()),
        unknown: Map::new(),
    }
}

/// Reads a folder's authored `skin.json`, when it has one (only from inside the folder).
pub fn read_skin(dir: &Path) -> Result<Option<String>> {
    let path = dir.join(SKIN_FILE);
    if !path.is_file() {
        return Ok(None);
    }
    let path = file_inside(dir, &path)?;
    std::fs::read_to_string(&path).map(Some).map_err(|error| ExportError::io(&path, error))
}

/// The unbaked bundle of an authored `skin.json`: the package skin dotwork-schema lowers it to
/// (`bundle_skin_from_json`, the full canonical skin at `unknown.recipe`), with a `shaders` stage
/// (and a `poster` stage after it, when asked) unless the skin has one; the runtime class the skin
/// needs; an empty config; the platforms to compile for. A skin with problems is refused; a
/// `sandboxed-gpu` bundle keeps no module target that runs code. Its sub-skins aren't read here:
/// [`bundle_from_skin_source`] flattens them in.
pub fn bundle_for_skin(raw: &str, options: &BuildOptions) -> Result<DotworkBundle> {
    let recipe = CanonicalSkin::from_json(raw)?;
    let validation = recipe.validate();
    if !validation.is_ok() {
        return Err(ExportError::Bundle(validation.problems));
    }
    let skin = dotwork_runtime::schema::bundle_skin_from_json(raw)?;
    package_bundle(skin, recipe.effective_runtime_class(), options)
}

/// [`bundle_for_skin`] of a lowered package skin: the stages it lacks, the runtime class, the
/// capabilities ([`declare_capabilities`]), the platforms, the `skinHash`.
fn package_bundle(mut skin: Skin, runtime_class: RuntimeClass, options: &BuildOptions) -> Result<DotworkBundle> {
    if runtime_class == RuntimeClass::SandboxedGpu {
        for module in skin.modules.values_mut() {
            module.targets.retain(|target| !runs_code(target));
        }
    }
    let has = |skin: &Skin, runner: &str| skin.stages.iter().any(|stage| runner_name(stage) == runner);
    if !has(&skin, SHADERS_RUNNER) {
        skin.stages.insert(0, runner_stage("shaders", SHADERS_RUNNER, Vec::new()));
    }
    if options.poster && !has(&skin, POSTER_RUNNER) {
        let shaders = skin.stages.iter().find(|stage| runner_name(stage) == SHADERS_RUNNER).map(|stage| stage.id.clone());
        skin.stages.push(runner_stage("poster", POSTER_RUNNER, shaders.into_iter().collect()));
    }
    let mut bundle = DotworkBundle {
        format: DOTWORK_FORMAT.to_string(),
        version: DOTWORK_VERSION,
        runtime_class,
        capabilities: None,
        skin_hash: String::new(),
        skin,
        portable_gpu: None,
        config: SkinConfig::default(),
        baked: Baked {
            platforms: if options.platforms.is_empty() { vec![Platform::Web] } else { options.platforms.clone() },
            ..Baked::default()
        },
        scripts: Vec::new(),
        receipt: None,
        unknown: Map::new(),
    };
    declare_capabilities(&mut bundle)?;
    bundle.skin_hash = skin_hash(&bundle);
    Ok(bundle)
}

/// Builds and compiles the skin in the folder `root`, reading every file through `read`: its
/// `skin.json`, each sub-skin's, every pass's entry and every spice its `uses` link (the skin's or
/// sub-skin's own `spices/wgsl/<name>.wgsl`, else `<spices>/wgsl/<name>.wgsl`), each asked for by
/// its absolute path under `root` or `spices`. Nothing else is read, from the filesystem or
/// anywhere. `read` keeps its own grants and answers an error for a file it doesn't give; a spice it
/// doesn't give is taken as absent, so the drawer is tried after the skin's own folder.
///
/// A skin without sub-skins builds as [`bundle_for_skin`]. One with `kind: "skin"` passes has them
/// flattened in first (the `compose` notes): the package and its recipe carry no `skin` pass, and
/// each sub-skin pass compiles against its own skin's params from its own folder. What is built
/// records no folder, so the same files under another root, through another reader, build the same
/// bundle byte for byte. [`BuildOptions::compiled_wgsl`] is a legacy module's and isn't read here.
pub fn bundle_from_skin_source(
    root: &Path,
    read: &dyn Fn(&Path) -> Result<Vec<u8>>,
    spices: Option<&Path>,
    options: &BuildOptions,
    runners: Runners<'_>,
) -> Result<(PackedBundle, CompileReport)> {
    bundle_from_skin_source_with_remix(root, read, spices, options, &Remix::default(), runners)
}

/// [`bundle_from_skin_source`] with `remix` applied to the fresh bundle before any stage runs (as
/// [`compile`] applies one): its slot fills, params, roles, scene, states and seed are what the
/// stages that read them (a bake that reads a slot, a runner the caller gives) run on, and
/// `remix.platforms` replaces [`BuildOptions::platforms`].
pub fn bundle_from_skin_source_with_remix(
    root: &Path,
    read: &dyn Fn(&Path) -> Result<Vec<u8>>,
    spices: Option<&Path>,
    options: &BuildOptions,
    remix: &Remix,
    runners: Runners<'_>,
) -> Result<(PackedBundle, CompileReport)> {
    let raw = read_text(read, &root.join(SKIN_FILE))?;
    let recipe = CanonicalSkin::from_json(&raw)?;
    let (bundle, folders) = if has_sub_skins(&recipe) {
        let composed = compose(root, recipe, read)?;
        (package_bundle(composed.package, composed.runtime_class, options)?, composed.folders)
    } else {
        (bundle_for_skin(&raw, options)?, BTreeMap::new())
    };
    let folder = |key: &str| ShaderSource::Folder(folders.get(key).cloned().unwrap_or_else(|| root.to_path_buf()));
    let mut sources: BTreeMap<String, ShaderSource> = BTreeMap::new();
    for (id, module) in &bundle.skin.modules {
        if module.target(&Backend::Wgsl).is_some() {
            sources.insert(id.clone(), folder(id));
        }
    }
    for key in skin_shader_keys(&bundle)? {
        let source = folder(&key);
        sources.insert(key, source);
    }
    let shaders = ReadShaders { stage: ShaderStage { spices_dir: spices.map(Path::to_path_buf), sources }, read };
    let runners = runners.with(SHADERS_RUNNER, &shaders);
    compile(&PackedBundle::new(bundle), remix, &runners)
}

/// A file from disk for [`bundle_from_skin_source`], only from inside one of `folders` (the skin's
/// folder, the spice drawer): a path outside them, or a symbolic link that leads out, is refused
/// before anything is read.
fn read_inside(folders: &[&Path], path: &Path) -> Result<Vec<u8>> {
    let Some(folder) = folders.iter().find(|folder| path.starts_with(folder)) else {
        return Err(ExportError::Refused(format!("{} isn't inside a folder this build may read.", path.display())));
    };
    let real = file_inside(folder, path)?;
    std::fs::read(&real).map_err(|error| ExportError::io(&real, error))
}

/// The unbaked bundle: skin ([`sandboxed_module`], [`skin_for_module`]), empty config, the platforms
/// to compile for.
pub fn bundle_for_module(module: &ModuleManifest, options: &BuildOptions) -> Result<DotworkBundle> {
    let module = sandboxed_module(module, options.compiled_wgsl.as_deref())?;
    let mut bundle = DotworkBundle {
        format: DOTWORK_FORMAT.to_string(),
        version: DOTWORK_VERSION,
        runtime_class: RuntimeClass::SandboxedGpu,
        capabilities: None,
        skin_hash: String::new(),
        skin: skin_for_module(&module, options.poster)?,
        portable_gpu: None,
        config: SkinConfig::default(),
        baked: Baked {
            platforms: if options.platforms.is_empty() { vec![Platform::Web] } else { options.platforms.clone() },
            ..Baked::default()
        },
        scripts: Vec::new(),
        receipt: None,
        unknown: Map::new(),
    };
    // A sandboxed module runs its wgsl target: `["wgsl"]`.
    declare_capabilities(&mut bundle)?;
    bundle.skin_hash = skin_hash(&bundle);
    Ok(bundle)
}

/// Builds and compiles a module or skin folder into a playable `.dotwork`. `runners` may add a
/// `dotwork/poster` runner.
///
/// A folder with an authored `skin.json` always builds the skin ([`bundle_from_skin_source`], from
/// disk): its passes' declared WGSL and `uses` and its sub-skins, whatever manifest sits beside it
/// and whether or not [`BuildOptions::compiled_wgsl`] is given (as [`render_host_module`] callers
/// give it), so a migrated module never falls back to its old compiled shader. Every file is read
/// only from inside the folder or `spices_dir` ([`file_inside`]). A skin that doesn't read or has
/// problems is refused, never passed over. A folder without one builds its module: the shader stage
/// compiles [`BuildOptions::compiled_wgsl`] when it is given, else the folder's own entry with its
/// libs from the folder or `spices_dir`.
pub fn bundle_from_module_dir(
    module_dir: &Path,
    spices_dir: Option<&Path>,
    options: &BuildOptions,
    runners: Runners<'_>,
) -> Result<(PackedBundle, CompileReport)> {
    if module_dir.join(SKIN_FILE).is_file() {
        let folders: Vec<&Path> = std::iter::once(module_dir).chain(spices_dir).collect();
        let read = |path: &Path| read_inside(&folders, path);
        return bundle_from_skin_source(module_dir, &read, spices_dir, options, runners);
    }
    let module = read_module(module_dir)?;
    let bundle = bundle_for_module(&module, options)?;
    let source = match &options.compiled_wgsl {
        Some(path) => ShaderSource::Compiled(path.clone()),
        None => ShaderSource::Folder(module_dir.to_path_buf()),
    };
    let shaders = ShaderStage {
        spices_dir: spices_dir.map(Path::to_path_buf),
        sources: BTreeMap::from([(module.id.clone(), source)]),
    };
    let runners = runners.with(SHADERS_RUNNER, &shaders);
    compile(&PackedBundle::new(bundle), &Remix::default(), &runners)
}

/// Packages a lowered Brushwork [`dotwork_brushwork::BookDocument`] into a closed, pure-data
/// `runtimeClass: "brushwork"` `.dotwork` bundle playable by `@dotwork/player` (`engines/brushwork`).
///
/// Preserves the book's `PublicInterface` (params, colour roles, scenes), `palette`, `entities`,
/// `scenes`, `backplates`, `transparent` flag, and `tokenBindings` / `roleDefaults` metadata.
///
/// The packed `skin.book` is the native book: every `Backplate` that binds a sampled painting
/// (`painting:`) also gets its painted entity and per-scene holds ([`derive_backplate_entities`]),
/// so the Rust/Metal/WASM engine draws the plane the web pass draws from the image.
pub fn bundle_for_book(
    book: &dotwork_brushwork::BookDocument,
    id: &str,
    options: &BuildOptions,
) -> Result<PackedBundle> {
    let mut book_val = serde_json::to_value(book)
        .map_err(|e| ExportError::Refused(format!("serialize BookDocument: {e}")))?;
    derive_backplate_entities(&mut book_val);
    let mut scenes = Vec::with_capacity(book.scenes.len());
    for (idx, sc) in book.scenes.iter().enumerate() {
        let scene_id = sc
            .name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("scene-{idx}"));
        scenes.push(Scene {
            id: scene_id.clone(),
            label: sc.name.clone().or(Some(scene_id)),
            body: SceneBody {
                kind: "overrides".to_string(),
                params: BTreeMap::new(),
                states: None,
                unknown: Map::new(),
            },
            unknown: Map::new(),
        });
    }

    let mut doc_unknown = Map::new();
    if let Some(ref name) = book.name {
        doc_unknown.insert("name".to_string(), Value::String(name.clone()));
    }
    let doc = RenderDocument {
        schema: RENDER_DOCUMENT_SCHEMA.to_string(),
        id: id.to_string(),
        interface: book.interface.clone().unwrap_or_default(),
        scenes,
        unknown: doc_unknown,
        ..RenderDocument::default()
    };

    let skin = Skin {
        document: doc,
        modules: BTreeMap::new(),
        slots: Vec::new(),
        stages: Vec::new(),
        recipe: None,
        book: Some(book_val),
        unknown: Map::new(),
    };

    let bundle_unknown = Map::new();
    let brushwork_gpu = crate::shader::compile_brushwork_portable_gpu().map_err(|diags| {
        let msg = diags
            .iter()
            .map(crate::shader::PortableGpuDiagnostic::format_one_line)
            .collect::<Vec<_>>()
            .join("; ");
        ExportError::Refused(format!("compile brushwork portable-gpu shaders: {msg}"))
    })?;
    let mut bundle = DotworkBundle {
        format: DOTWORK_FORMAT.to_string(),
        version: DOTWORK_VERSION,
        runtime_class: RuntimeClass::Brushwork,
        capabilities: None,
        skin_hash: String::new(),
        skin,
        portable_gpu: Some(brushwork_gpu),
        config: SkinConfig::default(),
        baked: Baked {
            platforms: if options.platforms.is_empty() {
                vec![Platform::Web, Platform::Ios, Platform::Android]
            } else {
                options.platforms.clone()
            },
            ..Baked::default()
        },
        scripts: Vec::new(),
        receipt: None,
        unknown: bundle_unknown,
    };
    bundle.set_capabilities(&[dotwork_runtime::schema::skin::Capability::from("brushwork-gpu")]);
    let mut packed = PackedBundle::new(bundle);
    externalize_book_paintings(&mut packed)?;
    // Fail closed at export time: inspect canonical `native_gaps` across the full book graph
    // (backplates, shorthand/missing entities, inline `hold.is`, dangling paintings, unknown flows,
    // procedural shapes, and legacy/JS-only look keys). Invalid/typo shapes always refuse export;
    // any non-empty gap honestly declares `brushwork-js` (zero `Approximate` loopholes); zero-gap
    // books validate strictly through `BrushworkEngine::from_book_with_assets` and declare `brushwork-gpu`.
    if let Some(ref packed_book) = packed.bundle.skin.book {
        let gaps = dotwork_brushwork::native_gaps(packed_book, |key| {
            packed.assets.get(key).map(Vec::as_slice)
        });
        if let Some(dotwork_brushwork::NativeGap::UnsupportedShape { shape, .. }) =
            gaps.iter().find(|g| g.is_invalid_shape())
        {
            return Err(ExportError::Refused(format!(
                "Unsupported procedural Brushwork shape `{shape}` (not supported by native Rust or JS runtime)."
            )));
        }
        // Refuse missing, corrupt, empty, or malformed DWPT painting references even when a book
        // also uses a JS-only procedural shape (so broken assets never escape export preflight).
        if let Some(dotwork_brushwork::NativeGap::MissingPainting { painting, .. }) =
            gaps.iter().find(|g| {
                matches!(
                    g,
                    dotwork_brushwork::NativeGap::MissingPainting { painting, .. }
                        if painting.contains("dwpt")
                )
            })
        {
            return Err(ExportError::Refused(format!(
                "Brushwork bundle contains missing or invalid DWPT painting `{painting}`."
            )));
        }
        if let Some(raw_paintings) = packed_book.get("paintings").and_then(Value::as_object) {
            for (pname, pval) in raw_paintings {
                let is_dwpt_fmt = pval
                    .as_object()
                    .and_then(|m| m.get("format"))
                    .and_then(Value::as_str)
                    == Some("dwpt/v1");
                if is_dwpt_fmt {
                    let Some(asset_key) = dotwork_brushwork::dwpt::dwpt_ref_asset(pval) else {
                        return Err(ExportError::Refused(format!(
                            "Brushwork DWPT painting `{pname}` is missing a valid `asset` key."
                        )));
                    };
                    let Some(bytes) = packed.assets.get(asset_key) else {
                        return Err(ExportError::Refused(format!(
                            "Brushwork DWPT painting `{pname}` references missing asset `{asset_key}`."
                        )));
                    };
                    let decoded = dotwork_brushwork::dwpt::decode_dwpt(bytes).map_err(|e| {
                        ExportError::Refused(format!(
                            "Brushwork DWPT painting `{pname}` failed decode: {e}"
                        ))
                    })?;
                    if decoded.x.is_empty() || decoded.x.len() != decoded.y.len() {
                        return Err(ExportError::Refused(format!(
                            "Brushwork DWPT painting `{pname}` has empty or mismatched coordinates."
                        )));
                    }
                }
            }
        }
        let has_js_only_shape = gaps.iter().any(|g| g.is_js_only_shape());
        if !has_js_only_shape {
            dotwork_brushwork::BrushworkEngine::from_book_with_assets(
                packed_book,
                |key| packed.assets.get(key).map(Vec::as_slice),
                dotwork_brushwork::shaders::BRUSHWORK_MAX_INSTANCES,
            )
            .map_err(|err| {
                ExportError::Refused(format!(
                    "Brushwork bundle failed native Rust engine validation: {err}"
                ))
            })?;
        }
        if !gaps.is_empty() {
            packed
                .bundle
                .set_capabilities(&[dotwork_runtime::schema::skin::Capability::from("brushwork-js")]);
        }
    }
    packed.rehash_skin();
    Ok(packed)
}

/// One `Backplate` bound to a sampled painting, as [`derive_backplate_entities`] reads it.
struct BoundPlate {
    id: String,
    painting: String,
    label: Option<String>,
    /// Effective (absolute) size, as lowering writes it: a nested plate's is already
    /// `parent effective size × its own .pc size`.
    size: f64,
    depth: f64,
    parent: Option<String>,
    /// Index in `book.backplates` (the web stack order).
    order: usize,
    brush: Option<f64>,
}

/// Derives the native painted representation of every sampled multiplane `Backplate`.
///
/// The `Backplate` list (from `.pc`, nested `Backplate { Backplate }` lowered to `parent` links
/// and effective sizes) is the single source of plane structure and transform. A plate that names
/// a sampled painting with `painting: "<key>"` (present in `book.paintings`) becomes:
/// - an entity `<plate id>` (`label`, the painting's `brush` hint, form `main` painting `<key>`);
/// - in **every** scene, a hold `as: "main"` at `[0, 0]` with the plate's `depth`, `order` (its
///   index in `backplates`) and `alpha: 1`. A plate whose `parent` is another derived plate is
///   nested in that hold's `children` with a relative size (`size / parent size`) and its own
///   explicit depth, so resizing the parent plate carries the child; every other plate is a
///   top-level hold with its effective size.
///
/// The runtime matches each entity to its plate by id for parallax / drift / sway / pulse /
/// opacity, so motion is not duplicated here. Nothing is derived for a plate with no binding, a
/// binding to a missing painting (the plane stays web-only), or an id the book already uses as an
/// entity or hold (authored entities win). Pure and idempotent: a book that already carries the
/// derived entities is returned as it was.
fn derive_backplate_entities(book: &mut Value) {
    let Some(obj) = book.as_object_mut() else { return };
    let Some(plates) = obj.get("backplates").and_then(Value::as_array) else { return };
    let paintings = obj.get("paintings").and_then(Value::as_object);
    let entities = obj.get("entities");
    // Only the canonical `entities` map shape can be extended safely.
    if entities.is_some_and(|e| !e.is_object()) {
        return;
    }
    let entity_ids: BTreeSet<String> = entities
        .and_then(Value::as_object)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    let mut held_ids: BTreeSet<String> = BTreeSet::new();
    fn collect_held(holds: &Map<String, Value>, out: &mut BTreeSet<String>) {
        for (id, hold) in holds {
            out.insert(id.clone());
            if let Some(children) = hold.get("children").and_then(Value::as_object) {
                collect_held(children, out);
            }
        }
    }
    for scene in obj.get("scenes").and_then(Value::as_array).into_iter().flatten() {
        if let Some(holds) = scene.get("holds").and_then(Value::as_object) {
            collect_held(holds, &mut held_ids);
        }
    }

    let finite = |v: Option<&Value>| v.and_then(Value::as_f64).filter(|f| f.is_finite());
    let mut bound: Vec<BoundPlate> = Vec::new();
    for (order, plate) in plates.iter().enumerate() {
        let Some(id) = plate.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) else { continue };
        let Some(key) = plate
            .get("painting")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let Some(painting) = paintings.and_then(|p| p.get(key)) else { continue };
        if entity_ids.contains(id) || held_ids.contains(id) || bound.iter().any(|b| b.id == id) {
            continue;
        }
        bound.push(BoundPlate {
            id: id.to_string(),
            painting: key.to_string(),
            label: plate.get("label").and_then(Value::as_str).map(str::to_string),
            size: finite(plate.get("size")).filter(|s| *s > 0.0).unwrap_or(1.0),
            depth: finite(plate.get("depth")).unwrap_or(0.2),
            parent: plate
                .get("parent")
                .and_then(Value::as_str)
                .filter(|p| *p != id)
                .map(str::to_string),
            order,
            brush: finite(painting.get("brush")).filter(|b| *b > 0.0),
        });
    }
    if bound.is_empty() {
        return;
    }

    // Nest only under a parent that is itself derived; walk from roots so a malformed `parent`
    // cycle can never recurse (cycle members fall back to top-level holds).
    let is_bound = |id: &str| bound.iter().any(|b| b.id == id);
    let mut children_of: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut roots: Vec<usize> = Vec::new();
    for (idx, plate) in bound.iter().enumerate() {
        match plate.parent.as_deref().filter(|p| is_bound(p)) {
            Some(pid) => children_of.entry(pid).or_default().push(idx),
            None => roots.push(idx),
        }
    }
    let mut placed = vec![false; bound.len()];
    fn mark(idx: usize, bound: &[BoundPlate], children_of: &BTreeMap<&str, Vec<usize>>, placed: &mut [bool]) {
        if placed[idx] {
            return;
        }
        placed[idx] = true;
        for &kid in children_of.get(bound[idx].id.as_str()).into_iter().flatten() {
            mark(kid, bound, children_of, placed);
        }
    }
    for &root in &roots {
        mark(root, &bound, &children_of, &mut placed);
    }
    while let Some(idx) = placed.iter().position(|p| !p) {
        roots.push(idx);
        mark(idx, &bound, &children_of, &mut placed);
    }

    fn hold_for(
        idx: usize,
        parent_size: Option<f64>,
        bound: &[BoundPlate],
        children_of: &BTreeMap<&str, Vec<usize>>,
        roots: &[usize],
        visiting: &mut Vec<usize>,
    ) -> Value {
        let plate = &bound[idx];
        let size = match parent_size {
            Some(ps) if ps > 0.0 => ((plate.size / ps) * 1e6).round() / 1e6,
            _ => plate.size,
        };
        let mut hold = Map::new();
        hold.insert("as".to_string(), Value::from("main"));
        hold.insert("at".to_string(), serde_json::json!([0.0, 0.0]));
        hold.insert("size".to_string(), Value::from(size));
        hold.insert("depth".to_string(), Value::from(plate.depth));
        hold.insert("order".to_string(), Value::from(plate.order as u64));
        hold.insert("alpha".to_string(), Value::from(1.0));
        visiting.push(idx);
        let mut children = Map::new();
        for &kid in children_of.get(plate.id.as_str()).into_iter().flatten() {
            // A cycle member already promoted to a root is held there, not again here.
            if visiting.contains(&kid) || roots.contains(&kid) {
                continue;
            }
            let child = hold_for(kid, Some(plate.size), bound, children_of, roots, visiting);
            children.insert(bound[kid].id.clone(), child);
        }
        visiting.pop();
        if !children.is_empty() {
            hold.insert("children".to_string(), Value::Object(children));
        }
        Value::Object(hold)
    }
    let mut root_holds: Vec<(String, Value)> = Vec::new();
    for &root in &roots {
        let mut visiting = Vec::new();
        root_holds.push((bound[root].id.clone(), hold_for(root, None, &bound, &children_of, &roots, &mut visiting)));
    }

    let entities = obj
        .entry("entities")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .expect("entities checked to be an object");
    for plate in &bound {
        let mut entity = Map::new();
        entity.insert("id".to_string(), Value::from(plate.id.clone()));
        if let Some(label) = &plate.label {
            entity.insert("label".to_string(), Value::from(label.clone()));
        }
        if let Some(brush) = plate.brush {
            entity.insert("brush".to_string(), Value::from(brush));
        }
        entity.insert(
            "forms".to_string(),
            serde_json::json!({ "main": { "painting": plate.painting } }),
        );
        entities.insert(plate.id.clone(), Value::Object(entity));
    }
    for scene in obj.get_mut("scenes").and_then(Value::as_array_mut).into_iter().flatten() {
        let Some(scene_obj) = scene.as_object_mut() else { continue };
        let holds = scene_obj.entry("holds").or_insert_with(|| Value::Object(Map::new()));
        if holds.is_null() {
            *holds = Value::Object(Map::new());
        }
        let Some(holds) = holds.as_object_mut() else { continue };
        for (id, hold) in &root_holds {
            holds.entry(id.clone()).or_insert_with(|| hold.clone());
        }
    }
}

fn collect_hold_paintings(holds: &Map<String, Value>, out: &mut BTreeSet<String>) {
    for hold in holds.values() {
        let Some(hobj) = hold.as_object() else { continue };
        if let Some(p) = hobj.get("painting").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            out.insert(p.to_string());
        }
        if let Some(children) = hobj.get("children").and_then(Value::as_object) {
            collect_hold_paintings(children, out);
        }
    }
}

/// Prunes unreferenced paintings and externalizes inline SoA paintings into content-addressed
/// `.dwpt` v1 binary assets (`application/vnd.dotwork.painting`), replacing each inline payload
/// in `skin.book.paintings` with a compact `dwpt/v1` reference.
fn externalize_book_paintings(packed: &mut PackedBundle) -> Result<()> {
    let mut referenced: BTreeSet<String> = BTreeSet::new();
    let mut has_entities = false;
    if let Some(book_obj) = packed.bundle.skin.book.as_ref().and_then(Value::as_object) {
        if let Some(entities) = book_obj.get("entities").and_then(Value::as_object) {
            has_entities = !entities.is_empty();
            for entity in entities.values() {
                let Some(eobj) = entity.as_object() else { continue };
                if let Some(p) = eobj.get("painting").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    referenced.insert(p.to_string());
                }
                if let Some(forms) = eobj.get("forms").and_then(Value::as_object) {
                    for form in forms.values() {
                        if let Some(p) = form
                            .as_object()
                            .and_then(|f| f.get("painting"))
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                        {
                            referenced.insert(p.to_string());
                        }
                    }
                }
            }
        }
        if let Some(scenes) = book_obj.get("scenes").and_then(Value::as_array) {
            for sc in scenes {
                if let Some(holds) = sc.get("holds").and_then(Value::as_object) {
                    collect_hold_paintings(holds, &mut referenced);
                }
            }
        }
    }

    let mut replacements: Vec<(String, Value)> = Vec::new();
    let mut prune_keys: Vec<String> = Vec::new();
    let mut new_assets: Vec<(String, Vec<u8>)> = Vec::new();

    if let Some(paintings) = packed
        .bundle
        .skin
        .book
        .as_ref()
        .and_then(Value::as_object)
        .and_then(|b| b.get("paintings"))
        .and_then(Value::as_object)
    {
        for (key, val) in paintings {
            if has_entities && !referenced.is_empty() && !referenced.contains(key) {
                prune_keys.push(key.clone());
                continue;
            }
            if dwpt_ref_asset(val).is_some() {
                continue;
            }
            let Some(p_obj) = val.as_object() else { continue };
            let (Some(xs), Some(ys)) = (
                p_obj.get("x").and_then(Value::as_array),
                p_obj.get("y").and_then(Value::as_array),
            ) else {
                continue;
            };
            if xs.is_empty() || xs.len() != ys.len() {
                continue;
            }
            let bytes = encode_painting_json_to_dwpt(p_obj)
                .map_err(|e| ExportError::Refused(format!("encode painting `{key}` to dwpt/v1: {e}")))?;
            let width = p_obj
                .get("width")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(640.0) as f32;
            let height = p_obj
                .get("height")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(480.0) as f32;
            let painted = p_obj
                .get("painted")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite())
                .map(|v| v as f32);
            let palette: Vec<String> = p_obj
                .get("palette")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(ToOwned::to_owned).collect())
                .unwrap_or_default();
            let parts: Vec<String> = p_obj
                .get("parts")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(ToOwned::to_owned).collect())
                .unwrap_or_default();

            let asset_key = crate::export::hash::content_hash(&bytes);
            new_assets.push((asset_key.clone(), bytes));
            replacements.push((
                key.clone(),
                make_dwpt_ref(&asset_key, width, height, painted, xs.len(), &palette, &parts),
            ));
        }
    }

    for (_, bytes) in new_assets {
        packed.add_asset(DWPT_MIME_TYPE, bytes, Some(Preload::Initial), None);
    }

    if let Some(paintings) = packed
        .bundle
        .skin
        .book
        .as_mut()
        .and_then(Value::as_object_mut)
        .and_then(|b| b.get_mut("paintings"))
        .and_then(Value::as_object_mut)
    {
        for key in prune_keys {
            paintings.remove(&key);
        }
        for (key, dwpt_ref) in replacements {
            paintings.insert(key, dwpt_ref);
        }
    }

    Ok(())
}

#[cfg(test)]
mod backplate_entity_tests {
    use super::derive_backplate_entities;
    use serde_json::{json, Value};

    fn painting() -> Value {
        json!({ "width": 10, "height": 10, "palette": ["#ffffff"], "x": [5], "y": [5], "brush": 0.7 })
    }

    fn book() -> Value {
        json!({
            "paintings": { "mid_paint": painting(), "light_paint": painting(), "actor_paint": painting() },
            "entities": { "actor": { "forms": { "main": { "painting": "actor_paint" } } } },
            "backplates": [
                { "id": "sky", "depth": 0.9, "size": 1.12, "imageUrl": "assets/layers/sky.png" },
                { "id": "mid", "label": "Cottage", "depth": 0.48, "size": 1.344, "painting": "mid_paint" },
                { "id": "light", "depth": 0.475, "size": 1.344, "parent": "mid", "painting": "light_paint" },
                { "id": "ghost", "depth": 0.3, "size": 1.0, "painting": "missing_paint" },
                { "id": "actor", "depth": 0.2, "size": 1.0, "painting": "actor_paint" }
            ],
            "scenes": [
                { "name": "living", "holds": { "actor": { "as": "main", "at": [0.1, 0.2], "size": 0.4 } } },
                { "name": "calm", "holds": { "actor": { "as": "main", "at": [0.1, 0.2], "size": 0.4 } } },
                { "name": "empty" }
            ]
        })
    }

    #[test]
    fn bound_plates_become_entities_with_nested_holds_in_every_scene() {
        let mut b = book();
        derive_backplate_entities(&mut b);
        // Unbound and missing-binding plates stay web-only; an authored entity id is untouched.
        assert!(b["entities"].get("sky").is_none());
        assert!(b["entities"].get("ghost").is_none());
        assert_eq!(b["entities"]["actor"], json!({ "forms": { "main": { "painting": "actor_paint" } } }));
        assert_eq!(b["entities"]["mid"]["forms"]["main"]["painting"], "mid_paint");
        assert_eq!(b["entities"]["mid"]["label"], "Cottage");
        assert_eq!(b["entities"]["mid"]["brush"], json!(0.7));
        assert_eq!(b["entities"]["light"]["forms"]["main"]["painting"], "light_paint");
        for scene in b["scenes"].as_array().unwrap() {
            let holds = &scene["holds"];
            assert!(holds.get("light").is_none(), "child is nested, not top-level: {holds}");
            let mid = &holds["mid"];
            assert_eq!(mid["size"], json!(1.344));
            assert_eq!(mid["depth"], json!(0.48));
            assert_eq!(mid["order"], json!(1));
            assert_eq!(mid["at"], json!([0.0, 0.0]));
            let light = &mid["children"]["light"];
            assert_eq!(light["size"], json!(1.0), "relative to parent");
            assert_eq!(light["depth"], json!(0.475));
            assert_eq!(light["order"], json!(2));
            // The `actor` plate collides with an authored entity, so nothing is derived for it:
            // scenes that authored the hold keep it verbatim, and `empty` never gains one.
            match scene["name"].as_str().unwrap() {
                "living" | "calm" => assert_eq!(
                    holds["actor"],
                    json!({ "as": "main", "at": [0.1, 0.2], "size": 0.4 }),
                    "authored hold untouched in {}",
                    scene["name"]
                ),
                "empty" => assert!(holds.get("actor").is_none(), "no derived actor hold in empty: {holds}"),
                other => panic!("unexpected scene {other}"),
            }
        }
    }

    #[test]
    fn derivation_is_idempotent_and_orphans_or_cycles_fall_back_to_top_level() {
        let mut b = book();
        derive_backplate_entities(&mut b);
        let once = b.clone();
        derive_backplate_entities(&mut b);
        assert_eq!(b, once);

        let mut cyclic = json!({
            "paintings": { "p": painting() },
            "entities": {},
            "backplates": [
                { "id": "a", "depth": 0.5, "size": 1.0, "parent": "b", "painting": "p" },
                { "id": "b", "depth": 0.4, "size": 2.0, "parent": "a", "painting": "p" },
                { "id": "c", "depth": 0.3, "size": 0.5, "parent": "gone", "painting": "p" }
            ],
            "scenes": [{ "name": "s", "holds": {} }]
        });
        derive_backplate_entities(&mut cyclic);
        let holds = &cyclic["scenes"][0]["holds"];
        assert_eq!(holds["c"]["size"], json!(0.5), "orphan keeps its effective size at top level");
        assert!(holds["a"].is_object(), "first cycle member is promoted to a root: {holds}");
        assert_eq!(holds["a"]["children"]["b"]["size"], json!(2.0));
        assert!(holds.get("b").is_none());
    }

    #[test]
    fn books_without_bindings_are_left_as_they_were() {
        let mut legacy = json!({
            "entities": { "sky": { "forms": { "main": { "painting": "sky_paint" } } } },
            "paintings": { "sky_paint": painting() },
            "backplates": [{ "id": "sky", "depth": 0.9, "size": 1.12 }],
            "scenes": [{ "name": "s", "holds": { "sky": { "as": "main", "size": 1.12 } } }]
        });
        let before = legacy.clone();
        derive_backplate_entities(&mut legacy);
        assert_eq!(legacy, before);
    }
}
