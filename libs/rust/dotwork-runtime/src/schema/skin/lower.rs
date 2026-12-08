//! Lowering ([`Skin::lower`]): a canonical skin as the package skin a `.dotwork` bundle carries
//! ([`crate::schema::bundle::Skin`]).
//!
//! - Every drawing pass (`wgsl`, `metal`, `brushwork`, `overlay`, `web-frame`) is a document node with
//!   the pass's id, using a generated `render-module/v2` manifest: the skin's params, its scenes as
//!   presets, its states, transitions and layers, an input for each slot or pass that feeds it, and one
//!   for every signal. The module's id is the skin's id when one pass draws, otherwise the pass's id.
//!   A skin of one pass, which draws, is one module: it takes back what a module read as a skin keeps
//!   in the skin's `extra` (its `stages`, `sizing`, `pipeline`, a clock other than continuous, its
//!   `extra` object and its unknown keys), and each preset its scene's `extra`.
//! - A `skin` pass is a node of the module its `ref` names, its `pin` as the node's params.
//!   [`Skin::lower_with`] resolves the `ref` to a manifest the package then carries; without one the
//!   node names the `ref` and the package doesn't carry it.
//! - An `ml` pass is a `prepare` stage (run by its `op`); a `bake` pass is a `rebake` stage of its node;
//!   a `shaders` stage compiles the `wgsl` passes. A stage runs after the staged passes it reads.
//! - The public interface: the public params (`public`, else every param that isn't hidden) and the
//!   params sub-skins expose, on their node; each role over every node that has it; each slot at the
//!   input it feeds; each cue as a `trigger_input` cue; each driver.
//! - Scenes: each skin scene as overrides on every drawing node (the first is also their preset), then
//!   `state-<layer>-<state>` for each layer state whose id no scene takes.
//! - `unknown.recipe` holds the whole canonical skin ([`Skin::to_value`]).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::{
    split_port, Capability, Cost, Expose, ExposeAs, Layer, MotionSpec, Param, Pass, PassKind, Signal, SignalKind, Skin, Slot,
    Stage, State, Temporal, Transition, DEFAULT_OUTPUT, ROOT_ROLE_PREFIX,
};
use crate::schema::bundle::{CostEstimate, Skin as PackageSkin, SlotSpec, StageSpec, SHADERS_RUNNER};
use crate::schema::decode::SchemaError;
use crate::schema::document::{
    Cue, CueAction, DocumentEdge, DocumentNode, ParamTarget, PortRef, PublicCue, PublicDriver, PublicInterface, PublicParam,
    PublicRole, PublicSlot, RenderDocument, Scene as DocumentScene, SceneBody, SlotKind as DocumentSlotKind,
    RENDER_DOCUMENT_SCHEMA,
};
use crate::schema::json::format_number;
use crate::schema::keyed::KeyedList;
use crate::schema::look::{label_from_id, StateSpec, TransitionSpec};
use crate::schema::module::{
    Backend, BlendStop as ModuleBlendStop, BlendStopAt, CostTier, EngineTarget, ModuleBlend, ModuleInput, ModuleLayer,
    ModuleManifest, ModuleOutput, ParamCost, ParamSpec, ParamType as ModuleParamType, PresetSpec, PressKind, PressPolicy,
    Temporal as ModuleTemporal, MODULE_SCHEMA,
};
use crate::schema::upgrade::{press_from_sweet, shape_input, temporal_of};

/// The key of the package skin's `unknown` that holds the canonical skin it was lowered from.
/// The stage id for shader compilation in a lowered skin.
/// The id of the stage that compiles the `wgsl` passes (`dotwork-shaders` if a pass takes `shaders`).
pub const SHADERS_STAGE: &str = "shaders";
/// A drawing pass's `extra` key for its target's own keys (a module's, when it was read as a skin).
pub const TARGET_KEY: &str = "target";
/// A drawing pass's `extra` key for a module's other targets, kept when it was read as a skin.
pub const TARGETS_KEY: &str = "targets";
/// A manifest's own keys: a key of the skin's `extra` among them never lands in a module's `unknown`
/// (`stages`, `sizing`, `pipeline`, `temporal` and `extra` come back as those fields).
const MANIFEST_KEYS: [&str; 17] = [
    "schema", "id", "name", "description", "temporal", "targets", "inputs", "outputs", "params", "presets", "states",
    "transitions", "layers", "stages", "sizing", "pipeline", "extra",
];

impl Skin {
    /// The package skin a bundle carries (see the module notes). A skin with problems is refused, the
    /// problems joined into one message.
    pub fn lower(&self) -> Result<PackageSkin, SchemaError> {
        self.lower_with(&|_: &str| None)
    }

    /// [`Skin::lower`], with `resolve` finding the module each `skin` pass's `ref` names. It reads
    /// nothing itself: a caller that loads files does so in `resolve`.
    pub fn lower_with(&self, resolve: &dyn Fn(&str) -> Option<ModuleManifest>) -> Result<PackageSkin, SchemaError> {
        let validation = self.validate();
        if !validation.is_ok() {
            return Err(SchemaError::Invalid(validation.problems.join(" ")));
        }
        Ok(Lowering::new(self, resolve).package())
    }
}

/// Whether a pass draws with a module of its own.
fn draws(pass: &Pass) -> bool {
    !matches!(pass.kind, PassKind::Ml | PassKind::Skin)
}

struct Lowering<'a> {
    skin: &'a Skin,
    /// The drawing passes, in pass order.
    drawn: Vec<&'a Pass>,
    /// Each node's module id, by node (pass) id. Every pass but an `ml` pass is a node.
    modules: BTreeMap<String, String>,
    /// The manifests `skin` passes resolved to, by pass id.
    resolved: BTreeMap<String, ModuleManifest>,
    /// Where the skin's own params, cues and unbound slots land: the output pass when it draws, else
    /// the first drawing pass.
    home: Option<String>,
}

impl<'a> Lowering<'a> {
    fn new(skin: &'a Skin, resolve: &dyn Fn(&str) -> Option<ModuleManifest>) -> Lowering<'a> {
        let drawn: Vec<&'a Pass> = skin.passes.iter().filter(|pass| draws(pass)).collect();
        let mut modules = BTreeMap::new();
        let mut resolved = BTreeMap::new();
        for pass in &skin.passes {
            match &pass.kind {
                PassKind::Ml => {}
                PassKind::Skin => {
                    let reference = pass.reference.clone().unwrap_or_default();
                    match resolve(reference.as_str()) {
                        Some(module) => {
                            modules.insert(pass.id.clone(), module.id.clone());
                            resolved.insert(pass.id.clone(), module);
                        }
                        None => {
                            modules.insert(pass.id.clone(), reference);
                        }
                    }
                }
                _ => {
                    let id = if drawn.len() == 1 { skin.id.clone() } else { pass.id.clone() };
                    modules.insert(pass.id.clone(), id);
                }
            }
        }
        let output = skin.output_port().map(|(pass, _)| pass);
        let home = drawn
            .iter()
            .find(|pass| Some(pass.id.as_str()) == output)
            .or(drawn.first())
            .map(|pass| pass.id.clone());
        Lowering { skin, drawn, modules, resolved, home }
    }

    fn package(&self) -> PackageSkin {
        let mut modules = BTreeMap::new();
        for pass in &self.drawn {
            let id = self.modules[&pass.id].clone();
            modules.insert(id.clone(), self.module(pass, id));
        }
        for module in self.resolved.values() {
            modules.entry(module.id.clone()).or_insert_with(|| module.clone());
        }
        PackageSkin {
            document: self.document(),
            modules,
            slots: self.slots(),
            stages: self.stages(),
            recipe: Some(self.skin.to_value()),
            book: None,
            unknown: Map::new(),
        }
    }

    fn is_node(&self, id: &str) -> bool {
        self.modules.contains_key(id)
    }

    fn is_drawn(&self, id: &str) -> bool {
        self.drawn.iter().any(|pass| pass.id == id)
    }

    /// `(pass, port, source)` for every edge and every sub-skin slot binding; the source as written (a
    /// slot id or `"pass.port"`).
    fn feeds(&self) -> Vec<(&'a str, &'a str, &'a str)> {
        let skin = self.skin;
        let mut out = Vec::new();
        for edge in &skin.edges {
            if let Some((pass, port)) = split_port(&edge.to) {
                out.push((pass, port, edge.from.as_str()));
            }
        }
        for pass in &skin.passes {
            for (slot, source) in &pass.slots {
                out.push((pass.id.as_str(), slot.as_str(), source.as_str()));
            }
        }
        out
    }

    /// Whether an edge or a sub-skin binding reads the slot.
    fn bound(&self, slot: &str) -> bool {
        self.feeds().iter().any(|feed| feed.2 == slot)
    }

    /// The node input a slot fills: the first node that reads it, or the home node's input of the
    /// slot's id when nothing reads it. `None` when only an `ml` pass reads it.
    fn slot_target(&self, slot: &str) -> Option<PortRef> {
        let feeds = self.feeds();
        let readers: Vec<&(&str, &str, &str)> = feeds.iter().filter(|feed| feed.2 == slot).collect();
        if readers.is_empty() {
            return self.home.as_deref().map(|home| PortRef::new(home, slot));
        }
        readers.iter().find(|feed| self.is_node(feed.0)).map(|feed| PortRef::new(feed.0, feed.1))
    }

    /// The tier a slot re-runs: `prepare` when an `ml` pass reads it, `rebake` when a bake pass does.
    fn slot_tier(&self, slot: &str) -> Option<CostTier> {
        let stages: Vec<Stage> = self
            .feeds()
            .iter()
            .filter(|feed| feed.2 == slot)
            .filter_map(|feed| self.skin.pass(feed.0))
            .map(Pass::effective_stage)
            .collect();
        if stages.contains(&Stage::Prepare) {
            Some(CostTier::Prepare)
        } else if stages.contains(&Stage::Bake) {
            Some(CostTier::Rebake)
        } else {
            None
        }
    }

    /// Whether a pass is a pipeline stage: an `ml` pass, or a drawing pass at the prepare or bake stage.
    fn has_stage(&self, id: &str) -> bool {
        self.skin.pass(id).is_some_and(|pass| match &pass.kind {
            PassKind::Skin => false,
            PassKind::Ml => true,
            _ => matches!(pass.effective_stage(), Stage::Prepare | Stage::Bake),
        })
    }

    /// The first node downstream of a pass (through `ml` passes).
    fn downstream_node(&self, id: &str) -> Option<String> {
        let feeds = self.feeds();
        let next: Vec<&str> =
            feeds.iter().filter(|feed| split_port(feed.2).is_some_and(|(from, _)| from == id)).map(|feed| feed.0).collect();
        match next.iter().find(|to| self.is_node(to)) {
            Some(node) => Some(node.to_string()),
            None => next.iter().find_map(|to| self.downstream_node(to)),
        }
    }

    fn module(&self, pass: &Pass, id: String) -> ModuleManifest {
        let skin = self.skin;
        let name = if self.drawn.len() == 1 { skin.name.clone() } else { format!("{} ({})", skin.name, pass.id) };
        let transitions: Vec<TransitionSpec> = skin.transitions.iter().map(|transition| self.transition(transition)).collect();
        // A skin of one drawing pass is one module: what a module read as a skin keeps in the skin's
        // `extra` (see `edge`) comes back on it, and each scene's `extra` on its preset.
        let whole = self.drawn.len() == 1 && skin.passes.len() == 1;
        let kept = |key: &str| skin.extra.get(key).filter(|_| whole);
        let temporal = match (&skin.temporal, kept("temporal").and_then(Value::as_str)) {
            (Some(Temporal::Continuous), _) => ModuleTemporal::Continuous,
            (_, Some(word)) => ModuleTemporal::from(word),
            _ => temporal_of(Some(transitions.as_slice())),
        };
        let mut extra = match kept("extra") {
            Some(Value::Object(written)) => written.clone(),
            _ => Map::new(),
        };
        if let Some(sizes) = &skin.sizes {
            extra.insert("sizes".to_string(), Value::from(sizes.clone()));
        }
        if let Some(space) = &skin.mix_space {
            extra.insert("mixSpace".to_string(), Value::from(space.as_str()));
        }
        let unknown: Map<String, Value> = if whole {
            let own = skin.extra.iter().filter(|(key, _)| !MANIFEST_KEYS.contains(&key.as_str()));
            own.map(|(key, value)| (key.clone(), value.clone())).collect()
        } else {
            Map::new()
        };
        let presets = skin
            .scenes
            .iter()
            .map(|scene| {
                let unknown = if whole {
                    let own = scene.extra.iter().filter(|(key, _)| !matches!(key.as_str(), "label" | "values"));
                    own.map(|(key, value)| (key.clone(), value.clone())).collect()
                } else {
                    Map::new()
                };
                let preset = PresetSpec { label: scene.label.clone(), values: scene.params.clone(), unknown };
                (scene.id.clone(), preset)
            })
            .collect();
        ModuleManifest {
            schema: MODULE_SCHEMA.to_string(),
            id,
            name,
            description: skin.about.clone(),
            temporal,
            targets: self.targets(pass),
            inputs: listed(self.inputs(pass)),
            outputs: Some(vec![ModuleOutput {
                id: pass.output_id().to_string(),
                label: Some("Output".to_string()),
                port: Some("surface".to_string()),
                format: Some(pass.output_format().as_str().to_string()),
                role: Some("color".to_string()),
                ..ModuleOutput::default()
            }]),
            params: skin.params.iter().map(param_spec).collect(),
            presets: KeyedList(presets),
            states: listed(skin.states.iter().map(state_spec).collect()),
            transitions: listed(transitions),
            layers: listed(skin.layers.iter().map(module_layer).collect()),
            stages: kept("stages").and_then(|stages| serde_json::from_value(stages.clone()).ok()),
            sizing: kept("sizing").and_then(|sizing| serde_json::from_value(sizing.clone()).ok()),
            pipeline: kept("pipeline").cloned(),
            extra: Some(extra).filter(|extra| !extra.is_empty()),
            unknown,
        }
    }

    /// The pass's target (its `extra.target` keys filling what the pass doesn't say), then the targets
    /// under its `extra.targets` (a module's others, kept when it was read as a skin).
    fn targets(&self, pass: &Pass) -> Vec<EngineTarget> {
        let own = self.target(pass);
        let own = match pass.extra.get(TARGET_KEY) {
            Some(Value::Object(written)) => {
                let mut merged = object(serde_json::to_value(&own));
                for (key, value) in written {
                    merged.entry(key.clone()).or_insert_with(|| value.clone());
                }
                serde_json::from_value(Value::Object(merged)).unwrap_or(own)
            }
            _ => own,
        };
        let mut targets = vec![own];
        if let Some(Value::Array(others)) = pass.extra.get(TARGETS_KEY) {
            targets.extend(others.iter().filter_map(|other| serde_json::from_value::<EngineTarget>(other.clone()).ok()));
        }
        targets
    }

    fn target(&self, pass: &Pass) -> EngineTarget {
        let mut target = match &pass.kind {
            PassKind::Wgsl => EngineTarget { libs: pass.uses.clone(), ..EngineTarget::new(Backend::Wgsl) },
            PassKind::Metal => EngineTarget { spices: pass.uses.clone(), ..EngineTarget::new(Backend::Metal) },
            PassKind::WebFrame => EngineTarget { spices: pass.uses.clone(), ..EngineTarget::new(Backend::Web) },
            PassKind::Brushwork => {
                EngineTarget { capability: Some(self.brushwork_capability()), ..EngineTarget::new(Backend::Compute) }
            }
            PassKind::Overlay => {
                EngineTarget { capability: Some("overlay".to_string()), ..EngineTarget::new(Backend::Compute) }
            }
            other => EngineTarget::new(Backend::from(other.as_str())),
        };
        target.entry = pass.entry.clone();
        if pass.has_feedback() {
            target.unknown.insert("feedback".to_string(), Value::Bool(true));
        }
        if let Some(space) = &pass.color_space {
            target.unknown.insert("colorSpace".to_string(), Value::from(space.as_str()));
        }
        if let Some(on_resize) = &pass.on_resize {
            target.unknown.insert("onResize".to_string(), Value::from(on_resize.as_str()));
        }
        if let Some(frames) = pass.warmup_frames {
            target.unknown.insert("warmupFrames".to_string(), Value::from(frames));
        }
        if let Some(scale) = pass.output.as_ref().and_then(|output| output.scale) {
            target.unknown.insert("scale".to_string(), Value::from(scale));
        }
        target
    }

    /// The brushwork runtime the skin declares (`brushwork-gpu` or `brushwork-js`), else `brushwork`.
    fn brushwork_capability(&self) -> String {
        self.skin
            .capabilities
            .iter()
            .flatten()
            .find(|capability| matches!(capability, Capability::BrushworkGpu | Capability::BrushworkJs))
            .map_or_else(|| "brushwork".to_string(), |capability| capability.as_str().to_string())
    }

    /// What feeds a drawing pass, then every signal: an input per edge into it (a slot, or another
    /// pass's surface); on the home node, each slot nothing binds; then the signals.
    fn inputs(&self, pass: &Pass) -> Vec<ModuleInput> {
        let skin = self.skin;
        let mut inputs = Vec::new();
        let mut taken: Vec<&str> = Vec::new();
        for (to, port, source) in self.feeds() {
            if to != pass.id.as_str() || taken.contains(&port) {
                continue;
            }
            taken.push(port);
            inputs.push(match skin.slot(source) {
                Some(slot) => slot_input(slot, port),
                None => surface_input(port),
            });
        }
        if self.home.as_deref() == Some(pass.id.as_str()) {
            for slot in &skin.slots {
                if !self.bound(&slot.id) && !taken.contains(&slot.id.as_str()) {
                    taken.push(slot.id.as_str());
                    inputs.push(slot_input(slot, &slot.id));
                }
            }
        }
        for signal in &skin.signals {
            if !taken.contains(&signal.id.as_str()) {
                inputs.push(signal_input(signal));
            }
        }
        inputs
    }

    /// A transition with its motion resolved (its own, else the skin's default `change`) to a duration
    /// and a curve: a spring as the `spring(bounce)` curve, a cut as 0 seconds. The motion as written is
    /// kept under `motion`.
    fn transition(&self, transition: &Transition) -> TransitionSpec {
        let fallback = self.skin.default_transitions.as_ref().and_then(|slots| slots.change.as_ref());
        let motion = transition
            .motion
            .as_ref()
            .filter(|motion| !matches!(motion, MotionSpec::Inherit))
            .or(fallback)
            .filter(|motion| !matches!(motion, MotionSpec::Inherit));
        let (duration, curve) = match motion {
            None => (None, None),
            Some(MotionSpec::Cut { .. }) => (Some(0.0), None),
            Some(MotionSpec::Curve { curve, duration, .. }) => (*duration, curve.clone()),
            Some(MotionSpec::Spring { duration, bounce, .. }) => {
                (Some(*duration), Some(format!("spring({})", format_number(bounce.unwrap_or(0.0)))))
            }
            Some(other) => (other.duration(), None),
        };
        let mut unknown = transition.extra.clone();
        if let Some(motion) = motion {
            unknown.insert("motion".to_string(), serde_json::to_value(motion).unwrap_or(Value::Null));
        }
        TransitionSpec {
            from: transition.from.clone(),
            to: transition.to.clone(),
            layer: transition.layer.clone(),
            duration,
            curve,
            when: transition.when.clone(),
            interruptible: transition.interruptible,
            unknown,
        }
    }

    fn document(&self) -> RenderDocument {
        let skin = self.skin;
        let first_scene = skin.scenes.first().map(|scene| scene.id.clone());
        let mut nodes = Vec::new();
        for pass in &skin.passes {
            let Some(module) = self.modules.get(&pass.id) else { continue };
            let drawn = draws(pass);
            nodes.push(DocumentNode {
                id: pass.id.clone(),
                module: module.clone(),
                label: None,
                params: if drawn { Map::new() } else { pass.pin.clone() },
                preset: if drawn { first_scene.clone() } else { None },
                unknown: pass
                    .extra
                    .iter()
                    .filter(|(key, _)| !drawn || (key.as_str() != TARGET_KEY && key.as_str() != TARGETS_KEY))
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect(),
            });
        }
        let mut edges = Vec::new();
        for (to, port, source) in self.feeds() {
            let Some((from, out)) = split_port(source) else { continue };
            if self.is_node(from) && self.is_node(to) {
                edges.push(DocumentEdge { from: PortRef::new(from, out), to: PortRef::new(to, port), unknown: Map::new() });
            }
        }
        let output = match skin.output_port() {
            Some((pass, port)) => PortRef::new(pass, port),
            None => PortRef::new(self.home.as_deref().unwrap_or("main"), DEFAULT_OUTPUT),
        };
        let cues = match &self.home {
            Some(home) => skin
                .signals
                .iter()
                .filter(|signal| signal.kind == SignalKind::Cue)
                .map(|signal| Cue {
                    id: signal.id.clone(),
                    label: signal.label.clone(),
                    at_progress: None,
                    crossing: None,
                    action: CueAction {
                        action: "trigger_input".to_string(),
                        node: Some(home.clone()),
                        input: Some(signal.id.clone()),
                        unknown: Map::new(),
                    },
                    unknown: Map::new(),
                })
                .collect(),
            None => Vec::new(),
        };
        RenderDocument {
            schema: RENDER_DOCUMENT_SCHEMA.to_string(),
            id: format!("doc-{}", skin.id),
            nodes,
            edges,
            output,
            interface: self.interface(),
            scenes: self.scenes(),
            cues,
            drivers: Vec::new(),
            unknown: Map::new(),
        }
    }

    fn interface(&self) -> PublicInterface {
        let skin = self.skin;
        let slots = skin
            .slots
            .iter()
            .filter_map(|slot| {
                let target = self.slot_target(&slot.id)?;
                Some(PublicSlot {
                    id: slot.id.clone(),
                    label: slot.label.clone(),
                    kind: DocumentSlotKind::from(slot.kind.as_str()),
                    target,
                    unknown: Map::new(),
                })
            })
            .collect();
        let cues = skin
            .signals
            .iter()
            .filter(|signal| signal.kind == SignalKind::Cue)
            .map(|signal| PublicCue { id: signal.id.clone(), label: signal.label.clone(), unknown: Map::new() })
            .collect();
        let drivers = skin
            .signals
            .iter()
            .filter(|signal| signal.kind != SignalKind::Cue)
            .map(|signal| PublicDriver {
                id: signal.id.clone(),
                label: signal.label.clone(),
                kind: signal_word(signal).to_string(),
                unknown: signal_range(signal),
            })
            .collect();
        PublicInterface { params: self.public_params(), roles: self.roles(), slots, cues, drivers, unknown: Map::new() }
    }

    fn public_params(&self) -> Vec<PublicParam> {
        let skin = self.skin;
        let mut out = Vec::new();
        if let Some(home) = &self.home {
            for param in skin.params.iter().filter(|param| param.public.unwrap_or(param.hidden != Some(true))) {
                out.push(PublicParam {
                    id: param.id.clone(),
                    label: param.label.clone(),
                    target: ParamTarget::new(home.as_str(), param.id.as_str()),
                    unknown: Map::new(),
                });
            }
        }
        for pass in &skin.passes {
            for (param, exposed) in &pass.expose {
                let mut unknown = Map::new();
                if let Expose::As(ExposeAs { sweet: Some(sweet), .. }) = exposed {
                    unknown.insert("sweet".to_string(), Value::Array(sweet.clone()));
                }
                let label = self
                    .resolved
                    .get(&pass.id)
                    .and_then(|module| module.param(param))
                    .and_then(|spec| spec.label.clone());
                out.push(PublicParam {
                    id: exposed.id().to_string(),
                    label,
                    target: ParamTarget::new(pass.id.as_str(), param.as_str()),
                    unknown,
                });
            }
        }
        out
    }

    /// Each role, in the order params first name it, over every drawing node's param of that role, and
    /// the params of resolved sub-skins whose roles bind to it (`"$root.<role>"`).
    fn roles(&self) -> Vec<PublicRole> {
        let skin = self.skin;
        let mut roles: Vec<PublicRole> = Vec::new();
        let mut add = |role: &str, targets: Vec<ParamTarget>| match roles.iter().position(|known| known.role == role) {
            Some(at) => roles[at].targets.extend(targets),
            None => roles.push(PublicRole { role: role.to_string(), targets, unknown: Map::new() }),
        };
        for param in &skin.params {
            let Some(role) = &param.role else { continue };
            let targets =
                self.drawn.iter().map(|pass| ParamTarget::new(pass.id.as_str(), param.id.as_str())).collect();
            add(role.as_str(), targets);
        }
        for pass in &skin.passes {
            let Some(module) = self.resolved.get(&pass.id) else { continue };
            for (inner, binding) in &pass.roles {
                let Some(root) = binding.strip_prefix(ROOT_ROLE_PREFIX) else { continue };
                let targets = module
                    .params
                    .iter()
                    .filter(|spec| spec.role.as_deref() == Some(inner.as_str()))
                    .map(|spec| ParamTarget::new(pass.id.as_str(), spec.id.as_str()))
                    .collect();
                add(root, targets);
            }
        }
        roles
    }

    /// Every skin scene on every drawing node: the values of every param any scene sets (a scene that
    /// doesn't set one puts it back to its default) and the scene's layer states; then a scene per layer
    /// state.
    fn scenes(&self) -> Vec<DocumentScene> {
        let skin = self.skin;
        let drawn: Vec<&str> = self.drawn.iter().map(|pass| pass.id.as_str()).collect();
        let mut mentioned: Vec<&String> = Vec::new();
        for scene in &skin.scenes {
            for key in scene.params.keys() {
                if !mentioned.contains(&key) {
                    mentioned.push(key);
                }
            }
        }
        let mut scenes = Vec::new();
        for scene in &skin.scenes {
            let mut values = Map::new();
            for key in &mentioned {
                let value = scene.params.get(*key).cloned().or_else(|| skin.param(key).map(|param| param.default.clone()));
                if let Some(value) = value {
                    values.insert((*key).clone(), value);
                }
            }
            let params: BTreeMap<String, Map<String, Value>> = if values.is_empty() {
                BTreeMap::new()
            } else {
                drawn.iter().map(|node| (node.to_string(), values.clone())).collect()
            };
            let states: Option<BTreeMap<String, BTreeMap<String, String>>> = (!scene.states.is_empty() && !drawn.is_empty())
                .then(|| drawn.iter().map(|node| (node.to_string(), scene.states.clone())).collect());
            let mut unknown = scene.extra.clone();
            if let Some(transition) = &scene.transition {
                unknown.insert("transition".to_string(), serde_json::to_value(transition).unwrap_or(Value::Null));
            }
            scenes.push(DocumentScene {
                id: scene.id.clone(),
                label: scene.label.clone(),
                body: SceneBody { kind: "overrides".to_string(), params, states, unknown: Map::new() },
                unknown,
            });
        }
        let mut taken: BTreeSet<String> = scenes.iter().map(|scene| scene.id.clone()).collect();
        for state in &skin.states {
            let Some(layer) = &state.layer else { continue };
            let id = format!("state-{layer}-{}", state.id);
            if drawn.is_empty() || !taken.insert(id.clone()) {
                continue;
            }
            let pick: BTreeMap<String, String> = BTreeMap::from([(layer.clone(), state.id.clone())]);
            scenes.push(DocumentScene {
                id,
                label: Some(state.label.clone().unwrap_or_else(|| label_from_id(&state.id))),
                body: SceneBody {
                    kind: "overrides".to_string(),
                    params: BTreeMap::new(),
                    states: Some(drawn.iter().map(|node| (node.to_string(), pick.clone())).collect()),
                    unknown: Map::new(),
                },
                unknown: Map::new(),
            });
        }
        scenes
    }

    fn slots(&self) -> Vec<SlotSpec> {
        self.skin
            .slots
            .iter()
            .map(|slot| {
                let mut unknown = slot.extra.clone();
                let requires_cutout = take_bool(&mut unknown, "requiresCutout");
                let min_chars = take_u32(&mut unknown, "minChars");
                if let Some(required) = slot.required {
                    unknown.insert("required".to_string(), Value::Bool(required));
                }
                if let Some(live) = slot.live {
                    unknown.insert("live".to_string(), Value::Bool(live));
                }
                let fallback = match &slot.default {
                    Some(Value::String(text)) => Some(text.clone()),
                    Some(other) => {
                        unknown.insert("default".to_string(), other.clone());
                        None
                    }
                    None => None,
                };
                SlotSpec {
                    id: slot.id.clone(),
                    kind: DocumentSlotKind::from(slot.kind.as_str()),
                    label: slot.label.clone(),
                    target: self.slot_target(&slot.id),
                    accepts: slot.accepts.clone(),
                    requires_cutout,
                    min_chars,
                    max_chars: slot.max_chars,
                    fallback,
                    cost_estimate: self
                        .slot_tier(&slot.id)
                        .map(|tier| CostEstimate { tier, ms: None, unknown: Map::new() }),
                    unknown,
                }
            })
            .collect()
    }

    /// `shaders` when a pass is `wgsl`, then a stage per `ml` pass (`prepare`, run by its `op`, for the
    /// first node downstream) and per drawing pass at the prepare or bake stage, each after the staged
    /// passes it reads (and a `wgsl` bake after `shaders`), with the slots it reads and the params of
    /// its cost.
    fn stages(&self) -> Vec<StageSpec> {
        let skin = self.skin;
        let mut stages = Vec::new();
        let compiles = self.drawn.iter().any(|pass| pass.kind == PassKind::Wgsl);
        let shaders =
            if skin.pass(SHADERS_STAGE).is_some() { format!("dotwork-{SHADERS_STAGE}") } else { SHADERS_STAGE.to_string() };
        if compiles {
            stages.push(StageSpec {
                id: shaders.clone(),
                tier: CostTier::Rebake,
                node: None,
                after: Vec::new(),
                slots: Vec::new(),
                params: Vec::new(),
                run: Some(SHADERS_RUNNER.to_string()),
                unknown: Map::new(),
            });
        }
        for pass in &skin.passes {
            let (tier, cost) = match (&pass.kind, pass.effective_stage()) {
                (PassKind::Skin, _) => continue,
                (PassKind::Ml, _) | (_, Stage::Prepare) => (CostTier::Prepare, Cost::Prepare),
                (_, Stage::Bake) => (CostTier::Rebake, Cost::Bake),
                _ => continue,
            };
            let feeds: Vec<(&str, &str, &str)> =
                self.feeds().into_iter().filter(|feed| feed.0 == pass.id.as_str()).collect();
            let mut after: Vec<String> = Vec::new();
            if tier == CostTier::Rebake && compiles && pass.kind == PassKind::Wgsl {
                after.push(shaders.clone());
            }
            let upstream = feeds.iter().filter_map(|feed| split_port(feed.2)).map(|(from, _)| from);
            for from in upstream.filter(|from| self.has_stage(from)) {
                if !after.iter().any(|id| id == from) {
                    after.push(from.to_string());
                }
            }
            let node = if self.is_node(&pass.id) { Some(pass.id.clone()) } else { self.downstream_node(&pass.id) };
            let params = match &node {
                Some(node) if self.is_drawn(node) => skin
                    .params
                    .iter()
                    .filter(|param| param.cost.as_ref() == Some(&cost))
                    .map(|param| ParamTarget::new(node.as_str(), param.id.as_str()))
                    .collect(),
                _ => Vec::new(),
            };
            let slots = feeds.iter().filter(|feed| skin.slot(feed.2).is_some()).map(|feed| feed.2.to_string()).collect();
            stages.push(StageSpec {
                id: pass.id.clone(),
                tier,
                node,
                after,
                slots,
                params,
                run: pass.op.clone(),
                unknown: if draws(pass) { Map::new() } else { pass.extra.clone() },
            });
        }
        stages
    }
}

/// An object's keys, or none.
pub(super) fn object(value: Result<Value, serde_json::Error>) -> Map<String, Value> {
    match value {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// `Some` unless empty.
fn listed<T>(items: Vec<T>) -> Option<Vec<T>> {
    (!items.is_empty()).then_some(items)
}

fn take_bool(map: &mut Map<String, Value>, key: &str) -> Option<bool> {
    let value = map.get(key)?.as_bool()?;
    map.remove(key);
    Some(value)
}

fn take_u32(map: &mut Map<String, Value>, key: &str) -> Option<u32> {
    let value = u32::try_from(map.get(key)?.as_u64()?).ok()?;
    map.remove(key);
    Some(value)
}

/// A slot as a module input on `port`, shaped as the module upgrade shapes one: an image, mask or text
/// surface with a slot a host fills, or a data port of the slot's kind. A default is kept under
/// `default` (a text slot's is also its placeholder).
fn slot_input(slot: &Slot, port: &str) -> ModuleInput {
    let mut unknown = Map::new();
    if let Some(default) = &slot.default {
        unknown.insert("default".to_string(), default.clone());
    }
    let mut input =
        ModuleInput { id: port.to_string(), label: slot.label.clone(), required: slot.required, unknown, ..ModuleInput::default() };
    shape_input(&mut input, slot.kind.as_str());
    input
}

/// Another pass's picture as an input.
fn surface_input(port: &str) -> ModuleInput {
    let mut input = ModuleInput { id: port.to_string(), ..ModuleInput::default() };
    shape_input(&mut input, "surface");
    input
}

/// The input kind a signal is: a cue is a `trigger`; a driver is a `scalar` (number, the default),
/// `toggle` (bool), `choice` or its type's word.
fn signal_word(signal: &Signal) -> &str {
    match (&signal.kind, &signal.value_type) {
        (SignalKind::Cue, _) => "trigger",
        (_, None) => "scalar",
        (_, Some(kind)) => match kind.as_str() {
            "number" => "scalar",
            "bool" => "toggle",
            word => word,
        },
    }
}

/// A signal's `min`, `max` and `options`.
fn signal_range(signal: &Signal) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(min) = signal.min {
        out.insert("min".to_string(), Value::from(min));
    }
    if let Some(max) = signal.max {
        out.insert("max".to_string(), Value::from(max));
    }
    if let Some(options) = &signal.options {
        out.insert("options".to_string(), Value::from(options.clone()));
    }
    out
}

fn signal_input(signal: &Signal) -> ModuleInput {
    let mut unknown = signal.extra.clone();
    unknown.extend(signal_range(signal));
    let mut input =
        ModuleInput { id: signal.id.clone(), label: signal.label.clone(), unknown, ..ModuleInput::default() };
    shape_input(&mut input, signal_word(signal));
    input
}

/// A param as a module param: `bake` costs `rebake` (with no `cost`, a module's custom cost kept under
/// `extra.cost` comes back); the press policy is `extra.press` when it is one,
/// else what `sweet` says (a sweet the policy can't hold stays under `sweet`), else `rollable` for a
/// seed and `fixed` otherwise; `wrap` stays under `wrap`.
fn param_spec(param: &Param) -> ParamSpec {
    let kind = ModuleParamType::from(param.kind.as_str());
    let mut unknown = param.extra.clone();
    let mut press = unknown.get("press").and_then(|written| serde_json::from_value::<PressPolicy>(written.clone()).ok());
    if press.is_some() {
        unknown.remove("press");
    }
    if let Some(sweet) = param.sweet.as_ref().filter(|_| press.is_none()) {
        press = press_from_sweet(&kind, sweet);
        if press.is_none() {
            unknown.insert("sweet".to_string(), Value::Array(sweet.clone()));
        }
    }
    if press.is_none() && kind == ModuleParamType::Seed {
        press = Some(PressPolicy::new(PressKind::Rollable));
    }
    if let Some(wrap) = param.wrap {
        unknown.insert("wrap".to_string(), Value::from(wrap));
    }
    let written_cost = unknown
        .get("cost")
        .and_then(|written| serde_json::from_value::<ParamCost>(written.clone()).ok())
        .filter(|_| param.cost.is_none());
    if written_cost.is_some() {
        unknown.remove("cost");
    }
    let cost = written_cost.unwrap_or_else(|| param_cost(param.cost.as_ref()));
    ParamSpec {
        label: param.label.clone(),
        help: param.help.clone(),
        group: param.group.clone(),
        role: param.role.clone(),
        unit: param.unit.clone(),
        cost: Some(cost),
        hidden: Some(param.hidden.unwrap_or(false)),
        press: Some(press.unwrap_or_else(|| PressPolicy::new(PressKind::Fixed))),
        min: param.min,
        max: param.max,
        step: param.step,
        options: param.options.clone(),
        unknown,
        ..ParamSpec::new(param.id.clone(), kind, param.default.clone())
    }
}

fn param_cost(cost: Option<&Cost>) -> ParamCost {
    match cost {
        None | Some(Cost::Live) => ParamCost::Tier(CostTier::Live),
        Some(Cost::Bake) => ParamCost::Tier(CostTier::Rebake),
        Some(Cost::Prepare) => ParamCost::Tier(CostTier::Prepare),
        Some(Cost::Other(word)) => ParamCost::from_word(word),
    }
}

fn state_spec(state: &State) -> StateSpec {
    StateSpec {
        id: state.id.clone(),
        label: state.label.clone(),
        layer: state.layer.clone(),
        values: state.values.clone(),
        unknown: state.extra.clone(),
    }
}

fn module_layer(layer: &Layer) -> ModuleLayer {
    ModuleLayer {
        id: layer.id.clone(),
        label: layer.label.clone(),
        dials: Some(layer.owns.clone()),
        params: None,
        initial: layer.initial.clone(),
        blend: layer.blend.as_ref().map(|blend| ModuleBlend {
            input: blend.input.clone(),
            stops: blend
                .stops
                .iter()
                .map(|stop| {
                    ModuleBlendStop::At(BlendStopAt { at: stop.at, state: stop.state.clone(), unknown: stop.extra.clone() })
                })
                .collect(),
            unknown: blend.extra.clone(),
        }),
        unknown: layer.extra.clone(),
    }
}
