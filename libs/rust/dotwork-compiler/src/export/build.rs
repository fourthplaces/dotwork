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

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dotwork_runtime::schema::{
    upgrade_legacy_module, Backend, Baked, CostEstimate, CostTier, Cue, CueAction, DocumentNode, DotworkBundle,
    EngineTarget, ModuleInput, ModuleManifest, ParamTarget, Platform, PortRef, PublicCue, PublicDriver,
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

/// Packages a lowered Brushwork [`dotwork_runtime::schema::BookDocument`] into a closed, pure-data
/// `runtimeClass: "brushwork"` `.dotwork` bundle playable by `@dotwork/player` (`engines/brushwork`).
///
/// Preserves the book's `PublicInterface` (params, colour roles, scenes), `palette`, `entities`,
/// `scenes`, `backplates`, `transparent` flag, and `tokenBindings` / `roleDefaults` metadata.
pub fn bundle_for_book(
    book: &dotwork_runtime::schema::BookDocument,
    id: &str,
    options: &BuildOptions,
) -> Result<PackedBundle> {
    let book_val = serde_json::to_value(book)
        .map_err(|e| ExportError::Refused(format!("serialize BookDocument: {e}")))?;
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

    let mut bundle_unknown = Map::new();
    let brushwork_gpu = crate::shader::compile_brushwork_portable_gpu().map_err(|diags| {
        let msg = diags
            .iter()
            .map(crate::shader::PortableGpuDiagnostic::format_one_line)
            .collect::<Vec<_>>()
            .join("; ");
        ExportError::Refused(format!("compile brushwork portable-gpu shaders: {msg}"))
    })?;
    bundle_unknown.insert("portableGpu".to_string(), brushwork_gpu);

    let mut bundle = DotworkBundle {
        format: DOTWORK_FORMAT.to_string(),
        version: DOTWORK_VERSION,
        runtime_class: RuntimeClass::Brushwork,
        capabilities: None,
        skin_hash: String::new(),
        skin,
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
    bundle.skin_hash = skin_hash(&bundle);
    Ok(PackedBundle::new(bundle))
}
