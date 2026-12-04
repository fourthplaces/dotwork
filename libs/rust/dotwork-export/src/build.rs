//! A `.dotwork` from a module folder (`dotwork compile ./skins/currents --targets web,ios,android`).
//!
//! The skin is one node, `main`, running the folder's module (`module.json`, or a LayerThing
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
//! (`dotwork/poster`, after `shaders`). The bundle is then compiled ([`crate::compile`]), so the
//! shaders are real dotwork-shader output for the requested platforms, and a poster exists only when
//! a [`crate::PosterRenderer`] drew one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dotwork_schema::{
    upgrade_legacy_module, Backend, Baked, CostEstimate, CostTier, Cue, CueAction, DocumentNode, DotworkBundle,
    EngineTarget, ModuleInput, ModuleManifest, ParamTarget, Platform, PortRef, PublicCue, PublicDriver,
    PublicInterface, PublicParam, PublicRole, PublicSlot, RenderDocument, RuntimeClass, Scene, SceneBody, Skin,
    SkinConfig, SlotKind, SlotSpec, StageSpec, DOTWORK_FORMAT, DOTWORK_VERSION, POSTER_RUNNER,
    RENDER_DOCUMENT_SCHEMA, SHADERS_RUNNER,
};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::compile::{compile, CompileReport, Remix, Runners, ShaderSource, ShaderStage};
use crate::container::{is_safe_entry_path, skin_hash, PackedBundle};
use crate::error::{ExportError, Result};
use crate::files::file_inside;

/// The node every single-module skin uses.
pub const MAIN_NODE: &str = "main";

#[derive(Debug, Clone, PartialEq)]
pub struct BuildOptions {
    /// `--targets`. Empty means `web`.
    pub platforms: Vec<Platform>,
    /// Add a `poster` stage. Its runner (`dotwork/poster`) must then be given.
    pub poster: bool,
    /// A complete WGSL file (libs already linked in) to compile instead of the folder's own entry,
    /// such as the render host's first-party `assets/compiled/<id>/shader.wgsl`. The caller chooses
    /// it; nothing in a manifest can. A module with no `wgsl` target gets one naming this file.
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
    let stage = |id: &str, run: &str, after: Vec<String>| StageSpec {
        id: id.to_string(),
        tier: CostTier::Rebake,
        node: None,
        after,
        slots: Vec::new(),
        params: Vec::new(),
        run: Some(run.to_string()),
        unknown: Map::new(),
    };
    let mut stages = vec![stage("shaders", SHADERS_RUNNER, Vec::new())];
    if poster {
        stages.push(stage("poster", POSTER_RUNNER, vec!["shaders".to_string()]));
    }
    Ok(Skin {
        document,
        modules: BTreeMap::from([(module.id.clone(), module.clone())]),
        slots,
        stages,
        unknown: Map::new(),
    })
}

/// The unbaked bundle: skin ([`sandboxed_module`], [`skin_for_module`]), empty config, the platforms
/// to compile for.
pub fn bundle_for_module(module: &ModuleManifest, options: &BuildOptions) -> Result<DotworkBundle> {
    let module = sandboxed_module(module, options.compiled_wgsl.as_deref())?;
    let mut bundle = DotworkBundle {
        format: DOTWORK_FORMAT.to_string(),
        version: DOTWORK_VERSION,
        runtime_class: RuntimeClass::SandboxedGpu,
        skin_hash: String::new(),
        skin: skin_for_module(&module, options.poster)?,
        config: SkinConfig::default(),
        baked: Baked {
            platforms: if options.platforms.is_empty() { vec![Platform::Web] } else { options.platforms.clone() },
            ..Baked::default()
        },
        receipt: None,
        unknown: Map::new(),
    };
    bundle.skin_hash = skin_hash(&bundle);
    Ok(bundle)
}

/// Builds and compiles a module folder into a playable `.dotwork`. `runners` may add a
/// `dotwork/poster` runner. The shader stage compiles [`BuildOptions::compiled_wgsl`] when it is
/// given, else the folder's own entry with its libs from the folder or `spices_dir`.
pub fn bundle_from_module_dir(
    module_dir: &Path,
    spices_dir: Option<&Path>,
    options: &BuildOptions,
    runners: Runners<'_>,
) -> Result<(PackedBundle, CompileReport)> {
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
