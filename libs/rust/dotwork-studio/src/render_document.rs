//! A single render-document studio session: the state owner behind `WasmRenderStudio`.
//!
//! Owns a [`schema::StudioDocument`], its [`eval::RenderDocument`] and [`eval::ModuleSet`], the
//! [`eval::LiveRuntime`], registered shaders and assets, candidates and locks. The WASM wrapper in
//! `dotwork-wasm/src/studio.rs` delegates JSON in/out here and uses the reader's shared
//! [`evaluate_wire`] for live frames (so a studio frame and a player tick of the same document at
//! the same clock produce the same JSON).

use std::collections::BTreeMap;

use dotwork_runtime::eval::value::from_f64;
use dotwork_runtime::eval::{self as eval, clamp, check, FrameClock, LiveRuntime, ModuleSet, RenderDocument, RollMode};
use dotwork_runtime::schema::{self as schema, Candidate};
use serde_json::{json, Map, Value};

use crate::catalog;
use crate::commands::StudioReply;
use crate::error::CommandError;

// MARK: - Session

/// A render-document studio session.
pub struct RenderDocumentSession {
    /// The schema-level studio document (serialised back for `getDocumentJson`).
    studio_doc: schema::StudioDocument,
    /// The evaluator's document (drives evaluation).
    document: RenderDocument,
    /// Module manifests by id (for export and dial specs).
    manifests: BTreeMap<String, schema::ModuleManifest>,
    /// The evaluator's module set.
    modules: ModuleSet,
    /// Live runtime: scene state, state runs, drivers.
    runtime: LiveRuntime,
    /// Compiled shaders by module id (for export).
    shaders: BTreeMap<String, Value>,
    /// Bundled assets by hash (for export).
    assets: BTreeMap<String, Value>,
    /// Slot bindings: slot id to asset hash (for export).
    slot_assets: BTreeMap<String, String>,
    /// Text inputs by slot id.
    text_inputs: BTreeMap<String, String>,
    /// Candidates from sweeps.
    candidates: BTreeMap<String, Candidate>,
    /// The last roll seed.
    seed: String,
    /// The clock of the last call that carried one.
    clock: FrameClock,
}

impl RenderDocumentSession {
    /// Parse a `StudioDocument` JSON and a modules array JSON (array of `ModuleManifest`).
    pub fn from_json(studio_doc_json: &str, modules_array_json: &str) -> Result<Self, String> {
        let studio_doc: schema::StudioDocument = serde_json::from_str(studio_doc_json)
            .map_err(|e| format!("Invalid StudioDocument JSON: {e}"))?;
        let manifest_list: Vec<schema::ModuleManifest> = serde_json::from_str(modules_array_json)
            .map_err(|e| format!("Invalid modules array JSON: {e}"))?;

        let document =
            RenderDocument::from_studio(&studio_doc).map_err(|e| format!("Invalid studio document: {}", e.message))?;

        let mut modules = ModuleSet::new();
        let mut manifests = BTreeMap::new();
        for manifest in manifest_list {
            modules.insert_module(&manifest).map_err(|e| format!("module {}: {}", manifest.id, e.message))?;
            manifests.insert(manifest.id.clone(), manifest);
        }

        // Check that every node references a known module.
        for node in &document.nodes {
            if modules.get(&node.module).is_none() {
                return Err(format!(
                    "Node \"{}\" uses module \"{}\", which the modules array doesn't include.",
                    node.id, node.module
                ));
            }
        }

        // Start the first scene (scene 0, the author's first preset), as the reader does.
        let mut runtime = LiveRuntime::new();
        if let Some(scene) = document.scenes.first().map(|s| s.id.clone()) {
            let cut = eval::SceneTransitionRequest { mode: "cut".to_owned(), ..Default::default() };
            runtime
                .go_to_scene(&document, &modules, &scene, &cut, &FrameClock::default())
                .map_err(|e| e.message)?;
        }

        // Locked params from the studio document.
        let locked_params: Vec<(String, String)> = studio_doc
            .locked_params
            .iter()
            .map(|r| (r.node.clone(), r.param.clone()))
            .collect();

        let candidates: BTreeMap<String, Candidate> = studio_doc
            .candidates
            .as_ref()
            .map(|map| map.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();

        let mut session = Self {
            studio_doc,
            document,
            manifests,
            modules,
            runtime,
            shaders: BTreeMap::new(),
            assets: BTreeMap::new(),
            slot_assets: BTreeMap::new(),
            text_inputs: BTreeMap::new(),
            candidates,
            seed: "dotwork".to_owned(),
            clock: FrameClock::default(),
        };
        // Apply locked params.
        session.document.locked = locked_params;
        Ok(session)
    }

    // MARK: - Accessors for the WASM wrapper's evaluate_wire

    pub fn document(&self) -> &RenderDocument {
        &self.document
    }

    pub fn modules(&self) -> &ModuleSet {
        &self.modules
    }

    pub fn runtime_mut(&mut self) -> &mut LiveRuntime {
        &mut self.runtime
    }

    pub fn runtime(&self) -> &LiveRuntime {
        &self.runtime
    }

    pub fn clock(&self) -> &FrameClock {
        &self.clock
    }

    pub fn set_clock(&mut self, clock: FrameClock) {
        self.clock = clock;
    }

    /// Disjoint borrows for the 60fps evaluate_wire call path.
    pub fn eval_parts(&mut self) -> (&mut LiveRuntime, &RenderDocument, &ModuleSet) {
        (&mut self.runtime, &self.document, &self.modules)
    }

    // MARK: - Shaders, assets

    /// Register a compiled shader for a module.
    pub fn register_shader(&mut self, module_id: &str, shader_json: &str) -> Result<(), String> {
        let value: Value = serde_json::from_str(shader_json).map_err(|e| format!("Invalid shader JSON: {e}"))?;
        self.shaders.insert(module_id.to_owned(), value);
        Ok(())
    }

    /// Register a bundled asset, optionally binding it to a slot.
    pub fn register_asset(&mut self, hash: &str, asset_json: &str, bind_slot: Option<&str>) -> Result<(), String> {
        let value: Value = serde_json::from_str(asset_json).map_err(|e| format!("Invalid asset JSON: {e}"))?;
        self.assets.insert(hash.to_owned(), value);
        if let Some(slot) = bind_slot {
            self.slot_assets.insert(slot.to_owned(), hash.to_owned());
            // Also set the slot in the runtime so evaluation sees it.
            let input = json!({ "kind": "asset", "hash": hash });
            self.set_slot_in_runtime(slot, input);
        }
        Ok(())
    }

    fn set_slot_in_runtime(&mut self, slot: &str, input: Value) {
        // Find the slot target in the document's interface.
        if let Some(public_slot) = self.studio_doc.published.interface.slots.iter().find(|s| s.id == slot) {
            self.runtime.set_slot(&public_slot.target.node, &public_slot.target.port, input);
        }
    }

    // MARK: - getDocumentJson

    /// The current `StudioDocument` as JSON, with candidates and locked params updated.
    pub fn document_json(&self) -> String {
        let mut doc = self.studio_doc.clone();
        // Sync locked params.
        doc.locked_params = self
            .document
            .locked
            .iter()
            .map(|(node, param)| schema::document::ParamTarget { node: node.clone(), param: param.clone(), unknown: Map::new() })
            .collect();
        // Sync candidates.
        if !self.candidates.is_empty() {
            doc.candidates = Some(self.candidates.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
        } else {
            doc.candidates = None;
        }
        serde_json::to_string(&doc).unwrap_or_else(|_| "{}".to_owned())
    }

    // MARK: - commandCatalogJson

    /// The command catalog as `{"commands": [...]}`.
    pub fn command_catalog_json(&self) -> String {
        let commands: Vec<Value> = catalog::all().iter().map(|spec| spec.to_json()).collect();
        json!({ "commands": commands }).to_string()
    }

    // MARK: - executeJson

    /// Execute a studio command. Returns a `StudioReply` as JSON.
    pub fn execute(&mut self, _actor: &str, _origin: &str, command_json: &str) -> Result<String, String> {
        let cmd: Value =
            serde_json::from_str(command_json).map_err(|e| format!("Invalid command JSON: {e}"))?;
        let reply = self.dispatch_command(&cmd);
        Ok(reply.to_json().to_string())
    }

    /// Execute a named command with args. `invokeCommandJson` wraps this.
    pub fn invoke_command(&mut self, _actor: &str, _origin: &str, name: &str, args_json: &str) -> Result<String, String> {
        let args: Value =
            serde_json::from_str(args_json).map_err(|e| format!("Invalid args JSON: {e}"))?;
        let mut cmd = if let Value::Object(map) = args { Value::Object(map) } else { json!({}) };
        cmd.as_object_mut().unwrap().insert("cmd".to_owned(), Value::String(name.to_owned()));
        let reply = self.dispatch_command(&cmd);
        Ok(reply.to_json().to_string())
    }

    fn dispatch_command(&mut self, cmd: &Value) -> StudioReply {
        match self.try_dispatch(cmd) {
            Ok(reply) => reply,
            Err(error) => reply_rejected(error.message),
        }
    }

    fn try_dispatch(&mut self, cmd: &Value) -> Result<StudioReply, CommandError> {
        let name = cmd
            .get("cmd")
            .and_then(Value::as_str)
            .ok_or_else(|| CommandError::new("Give cmd, the command's name."))?;

        match name {
            "set_input" => self.cmd_set_input(cmd),
            "preview_scene" => self.cmd_preview_scene(cmd),
            "begin_hold" => self.cmd_begin_hold(cmd),
            "end_hold" => self.cmd_end_hold(cmd),
            "apply_mutations" => self.cmd_apply_mutations(cmd),
            "roll" => self.cmd_roll(cmd),
            "preview_cue" => self.cmd_preview_cue(cmd),
            "preview_driver" => self.cmd_preview_driver(cmd),
            "reset_sim" => self.cmd_reset_sim(cmd),
            "generate_candidate_sweep" => self.cmd_generate_candidate_sweep(cmd),
            "preview_candidate" => self.cmd_preview_candidate(cmd),
            other => Err(CommandError::new(format!(
                "No studio command {other}. Commands: {}",
                catalog::STUDIO_COMMANDS.join(", ")
            ))),
        }
    }

    // MARK: - Command implementations

    fn cmd_set_input(&mut self, cmd: &Value) -> Result<StudioReply, CommandError> {
        let slot = text(cmd, "slot").ok_or_else(|| CommandError::new("Give slot, the input's id."))?;
        let value =
            present(cmd, "value").ok_or_else(|| CommandError::new("Give value."))?;
        let kind = text(value, "kind").unwrap_or("scalar");
        if kind == "text" {
            let words = text(value, "text").unwrap_or_default();
            self.text_inputs.insert(slot.to_owned(), words.to_owned());
            let input = json!({ "kind": "text", "text": words });
            self.set_slot_in_runtime(slot, input);
            return Ok(reply_applied(vec![json!({ "fact": "text_input", "slot": slot })]));
        }
        // Numeric/scalar input: set as a module input on the runtime.
        let raw = value.get("value").cloned().unwrap_or(Value::Null);
        let input = json!({ "kind": "scalar", "value": raw });
        self.set_slot_in_runtime(slot, input);
        Ok(reply_applied(vec![json!({ "fact": "input_set", "slot": slot })]))
    }

    fn cmd_preview_scene(&mut self, cmd: &Value) -> Result<StudioReply, CommandError> {
        let scene = text(cmd, "scene_id").unwrap_or("base");
        let clock = cmd.get("clock").map(FrameClock::from_value).unwrap_or(self.clock);
        let transition = cmd.get("transition").map(eval::SceneTransitionRequest::from_value).unwrap_or_else(|| {
            eval::SceneTransitionRequest { mode: "cut".to_owned(), ..Default::default() }
        });
        if scene.is_empty() || scene == "base" {
            // Go to the first scene (or leave it alone if no scenes).
            if let Some(first) = self.document.scenes.first().map(|s| s.id.clone()) {
                self.runtime
                    .go_to_scene(&self.document, &self.modules, &first, &transition, &clock)
                    .map_err(|e| CommandError::new(e.message))?;
            }
            return Ok(reply_applied(vec![json!({ "fact": "scene", "scene": "base" })]));
        }
        // Try as a document scene.
        if self.document.scene(scene).is_some() {
            self.runtime
                .go_to_scene(&self.document, &self.modules, scene, &transition, &clock)
                .map_err(|e| CommandError::new(e.message))?;
            return Ok(reply_applied(vec![json!({ "fact": "scene", "scene": scene })]));
        }
        // Try as a state pin (state-layer-state).
        if let Some(rest) = scene.strip_prefix("state-") {
            let splits: Vec<usize> = rest.match_indices('-').map(|(at, _)| at).collect();
            for at in &splits {
                let (layer, state) = (&rest[..*at], &rest[at + 1..]);
                // Try pinning this layer's state on the first node's state run.
                if let Some(first_node) = self.document.nodes.first() {
                    let pins = vec![(layer.to_owned(), state.to_owned())];
                    self.runtime.pin_states(&self.document, &self.modules, &first_node.id, &pins, &clock);
                    return Ok(reply_applied(vec![json!({ "fact": "scene", "scene": scene })]));
                }
            }
        }
        Err(CommandError::new(format!("No scene {scene}.")))
    }

    fn cmd_begin_hold(&mut self, cmd: &Value) -> Result<StudioReply, CommandError> {
        let lease = text(cmd, "lease_id").ok_or_else(|| CommandError::new("Give lease_id."))?;
        Ok(reply_applied(vec![json!({ "fact": "hold_started", "lease_id": lease })]))
    }

    fn cmd_end_hold(&mut self, cmd: &Value) -> Result<StudioReply, CommandError> {
        let lease = text(cmd, "lease_id").ok_or_else(|| CommandError::new("Give lease_id."))?;
        let values = self.first_node_values();
        Ok(reply_applied(vec![json!({ "fact": "hold_ended", "lease_id": lease, "values": values })]))
    }

    fn cmd_apply_mutations(&mut self, cmd: &Value) -> Result<StudioReply, CommandError> {
        let mutations = present(cmd, "mutations")
            .and_then(Value::as_array)
            .ok_or_else(|| CommandError::new("Give mutations, a list."))?;
        let validate = text(cmd, "mode") == Some("validate");

        // Validation pass: check everything before changing anything.
        for mutation in mutations {
            match text(mutation, "op") {
                Some("set_param") => {
                    let param = mutation_param(mutation)?;
                    let value = mutation.get("value").cloned().unwrap_or(Value::Null);
                    self.check_param_value(&param, &value)?;
                }
                Some("set_node_preset") => {
                    let preset = text(mutation, "preset").ok_or_else(|| CommandError::new("Give preset."))?;
                    if !self.has_preset(preset) {
                        return Err(CommandError::new(format!("No preset {preset}.")));
                    }
                }
                Some("toggle_param_lock") => {
                    let param = mutation_param(mutation)?;
                    self.check_param_exists(&param)?;
                    if !mutation.get("locked").is_some_and(Value::is_boolean) {
                        return Err(CommandError::new("Give locked: true to lock, false to unlock"));
                    }
                }
                Some("apply_candidate") => {
                    let candidate =
                        text(mutation, "candidate_id").ok_or_else(|| CommandError::new("Give candidate_id."))?;
                    if !self.candidates.contains_key(candidate) {
                        return Err(CommandError::new(format!("No candidate {candidate}.")));
                    }
                }
                Some(other) => {
                    return Err(CommandError::new(format!(
                        "No mutation {other}. Mutations: set_param, set_node_preset, toggle_param_lock, apply_candidate"
                    )));
                }
                None => return Err(CommandError::new("Give op, the mutation's kind.")),
            }
        }

        if validate {
            return Ok(StudioReply { outcome: "validated", message: None, facts: Vec::new() });
        }

        let before_values = self.first_node_values();
        let before_locked = self.document.locked.clone();

        // Apply mutations.
        for mutation in mutations {
            match text(mutation, "op") {
                Some("set_param") => {
                    let param = mutation_param(mutation).unwrap();
                    let value = mutation.get("value").cloned().unwrap_or(Value::Null);
                    self.set_param(&param, value);
                }
                Some("set_node_preset") => {
                    let preset = text(mutation, "preset").unwrap_or_default();
                    let clear = mutation.get("clear_overrides").and_then(Value::as_bool).unwrap_or(false);
                    self.apply_preset(preset, clear);
                }
                Some("toggle_param_lock") => {
                    let param = mutation_param(mutation).unwrap();
                    let lock = mutation.get("locked").and_then(Value::as_bool).unwrap_or(false);
                    self.toggle_lock(&param, lock);
                }
                Some("apply_candidate") => {
                    let candidate = text(mutation, "candidate_id").unwrap_or_default();
                    self.apply_candidate_patches(candidate);
                }
                _ => {}
            }
        }

        let after_values = self.first_node_values();
        let changed = before_values != after_values || before_locked != self.document.locked;
        let facts = vec![json!({ "fact": "values", "values": after_values, "locked": self.locked_param_ids() })];
        Ok(if changed { reply_applied(facts) } else { reply_noop(facts) })
    }

    fn cmd_roll(&mut self, cmd: &Value) -> Result<StudioReply, CommandError> {
        let mode = match text(cmd, "mode") {
            None => RollMode::SweetOnly,
            Some(word) => RollMode::parse(word).ok_or_else(|| {
                CommandError::new(format!("No roll mode {word}. Modes: sweet_only, explore15, full_range"))
            })?,
        };
        let seed = text(cmd, "seed").unwrap_or("").to_owned();
        let seed = if seed.is_empty() { self.seed.clone() } else { seed };

        let rolls = self.runtime.roll(&self.document, &self.modules, &seed, mode, &self.clock);

        // Apply rolled values to the document nodes and schema doc.
        let mut rolled_values = Map::new();
        let mut explored = false;
        for r in &rolls {
            if let Some(node) = self.document.nodes.iter_mut().find(|n| n.id == r.node) {
                for d in &r.result.rolled {
                    node.params.insert(d.id.clone(), d.value.clone());
                    rolled_values.insert(d.id.clone(), d.value.clone());
                    if d.explored_outside_sweet {
                        explored = true;
                    }
                }
            }
            // Sync to the schema doc.
            if let Some(schema_node) = self.studio_doc.published.nodes.iter_mut().find(|n| n.id == r.node) {
                for d in &r.result.rolled {
                    schema_node.params.insert(d.id.clone(), d.value.clone());
                }
            }
        }
        self.seed = seed;

        let facts = vec![json!({
            "fact": "rolled",
            "values": rolled_values,
            "skipped": {},
            "explored_outside_sweet": explored,
        })];
        Ok(if rolled_values.is_empty() { reply_noop(facts) } else { reply_applied(facts) })
    }

    fn cmd_preview_cue(&mut self, cmd: &Value) -> Result<StudioReply, CommandError> {
        let cue = text(cmd, "cue_id").ok_or_else(|| CommandError::new("Give cue_id."))?;
        let clock = cmd.get("clock").map(FrameClock::from_value).unwrap_or(self.clock);
        match self.runtime.fire_cue(&self.document, &self.modules, cue, &clock) {
            Ok(_) => Ok(reply_applied(vec![json!({ "fact": "cue_fired", "cue": cue })])),
            Err(e) => {
                if self.document.cue(cue).is_some() {
                    Err(CommandError::new(format!("Cue {cue} failed: {}", e.message)))
                } else {
                    Err(CommandError::new(format!("No cue {cue}.")))
                }
            }
        }
    }

    fn cmd_preview_driver(&mut self, cmd: &Value) -> Result<StudioReply, CommandError> {
        let driver = text(cmd, "driver").ok_or_else(|| CommandError::new("Give driver."))?;
        let clock = cmd.get("clock").map(FrameClock::from_value).unwrap_or(self.clock);
        let raw = present(cmd, "value")
            .and_then(|v| v.get("value"))
            .cloned()
            .unwrap_or(Value::Null);
        let x = number(&raw).ok_or_else(|| CommandError::new(format!("{driver} takes a number.")))?;
        self.runtime
            .set_driver(&self.document, &self.modules, driver, x, &clock)
            .map_err(|e| CommandError::new(e.message))?;
        Ok(reply_applied(vec![json!({ "fact": "driver", "driver": driver })]))
    }

    fn cmd_reset_sim(&mut self, _cmd: &Value) -> Result<StudioReply, CommandError> {
        self.runtime.reset();
        Ok(reply_applied(vec![json!({ "fact": "sim_reset" })]))
    }

    fn cmd_generate_candidate_sweep(&mut self, cmd: &Value) -> Result<StudioReply, CommandError> {
        let count = match present(cmd, "count") {
            None => 4,
            Some(value) => value
                .as_u64()
                .filter(|c| (1..=64).contains(c))
                .ok_or_else(|| CommandError::new("count must be a whole number from 1 to 64"))? as usize,
        };
        let prefix = text(cmd, "seed_prefix").ok_or_else(|| CommandError::new("Give seed_prefix."))?;
        let mode = text(cmd, "mode")
            .map_or(Some(RollMode::SweetOnly), RollMode::parse)
            .ok_or_else(|| CommandError::new("No roll mode."))?;

        let mut generated = Vec::new();
        for i in 0..count {
            let seed = format!("{prefix}{i}");
            let rolls = self.runtime.roll(&self.document, &self.modules, &seed, mode, &self.clock);
            let mut patches = Map::new();
            let mut any_explored = false;
            for r in &rolls {
                for d in &r.result.rolled {
                    patches.insert(d.id.clone(), d.value.clone());
                    if d.explored_outside_sweet {
                        any_explored = true;
                    }
                }
            }
            let id = format!("{prefix}{i}");
            let candidate = Candidate {
                id: id.clone(),
                label: format!("Candidate {}", i + 1),
                origin: schema::Origin::Other("studio".to_owned()),
                note: None,
                patches: patches.clone(),
                explored_outside_sweet: any_explored,
                unknown: Map::new(),
            };
            self.candidates.insert(id.clone(), candidate);
            generated.push(json!({ "id": id, "patches": patches, "explored_outside_sweet": any_explored }));
        }
        Ok(reply_applied(vec![json!({ "fact": "candidates", "candidates": generated })]))
    }

    fn cmd_preview_candidate(&mut self, cmd: &Value) -> Result<StudioReply, CommandError> {
        let _lease = text(cmd, "lease_id").ok_or_else(|| CommandError::new("Give lease_id."))?;
        let mode = present(cmd, "mode").ok_or_else(|| CommandError::new("Give mode."))?;
        match text(mode, "mode") {
            Some("single") => {
                let id = text(mode, "id").ok_or_else(|| CommandError::new("Give mode.id."))?;
                let candidate =
                    self.candidates.get(id).ok_or_else(|| CommandError::new(format!("No candidate {id}.")))?;
                // Apply candidate patches as overlay on the runtime.
                for node in &self.document.nodes {
                    let mut overlay = Map::new();
                    for (param, value) in &candidate.patches {
                        overlay.insert(param.clone(), value.clone());
                    }
                    if !overlay.is_empty() {
                        self.runtime.set_overlay(&node.id, overlay);
                    }
                }
            }
            Some("morph") => {
                let a = text(mode, "a").ok_or_else(|| CommandError::new("Give mode.a."))?;
                let b = text(mode, "b").ok_or_else(|| CommandError::new("Give mode.b."))?;
                let t = mode.get("t").and_then(Value::as_f64).unwrap_or(0.0);
                let ca = self.candidates.get(a).ok_or_else(|| CommandError::new(format!("No candidate {a}.")))?;
                let cb = self.candidates.get(b).ok_or_else(|| CommandError::new(format!("No candidate {b}.")))?;
                // Morph between the two candidates.
                let mut overlay = Map::new();
                for (param, va) in &ca.patches {
                    let vb = cb.patches.get(param).cloned().unwrap_or_else(|| va.clone());
                    overlay.insert(param.clone(), morph_value(va, &vb, t));
                }
                for (param, vb) in &cb.patches {
                    if !overlay.contains_key(param) {
                        overlay.insert(param.clone(), vb.clone());
                    }
                }
                for node in &self.document.nodes {
                    if !overlay.is_empty() {
                        self.runtime.set_overlay(&node.id, overlay.clone());
                    }
                }
            }
            _ => return Err(CommandError::new("mode must be {mode: single, id} or {mode: morph, a, b, t}.")),
        }
        let rendered = self.first_node_values();
        Ok(reply_applied(vec![json!({ "fact": "preview", "rendered": rendered })]))
    }

    // MARK: - Export

    /// Build a `render-bundle/v2` from the current document, modules, shaders and assets.
    pub fn export_bundle_json(&self) -> Result<String, String> {
        let mut modules = Map::new();
        for (id, manifest) in &self.manifests {
            let value = serde_json::to_value(manifest).map_err(|e| format!("module {id}: {e}"))?;
            modules.insert(id.clone(), value);
        }

        let mut shaders = Map::new();
        for (id, shader) in &self.shaders {
            shaders.insert(id.clone(), shader.clone());
        }

        let mut assets = Map::new();
        for (hash, asset) in &self.assets {
            assets.insert(hash.clone(), asset.clone());
        }

        let slot_assets: Option<Map<String, Value>> = if self.slot_assets.is_empty() {
            None
        } else {
            Some(self.slot_assets.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect())
        };

        let doc_value = serde_json::to_value(&self.studio_doc.published).map_err(|e| e.to_string())?;
        let bundle = json!({
            "schema": schema::PUBLISHED_BUNDLE_SCHEMA,
            "document": doc_value,
            "modules": modules,
            "shaders": shaders,
            "assets": assets,
            "slot_assets": slot_assets,
        });
        serde_json::to_string(&bundle).map_err(|e| e.to_string())
    }

    // MARK: - Internal helpers

    fn first_node_values(&self) -> Map<String, Value> {
        self.document.nodes.first().map(|n| n.params.clone()).unwrap_or_default()
    }

    fn locked_param_ids(&self) -> Vec<Value> {
        self.document.locked.iter().map(|(n, p)| json!({ "node": n, "param": p })).collect()
    }

    fn set_param(&mut self, param: &str, value: Value) {
        // Apply to the first node (the web studio works with single-node documents).
        let module_id = match self.document.nodes.first() {
            Some(node) => node.module.clone(),
            None => return,
        };
        let clamped = self.clamp_for_node(&module_id, param, &value);
        if let Some(node) = self.document.nodes.first_mut() {
            node.params.insert(param.to_owned(), clamped.clone());
        }
        // Sync to the schema doc.
        if let Some(schema_node) = self.studio_doc.published.nodes.first_mut() {
            schema_node.params.insert(param.to_owned(), clamped);
        }
    }

    fn clamp_for_node(&self, module_id: &str, param: &str, value: &Value) -> Value {
        self.modules
            .get(module_id)
            .and_then(|m| m.look.dial(param))
            .map(|spec| clamp(spec, value))
            .unwrap_or_else(|| value.clone())
    }

    fn apply_preset(&mut self, preset: &str, clear: bool) {
        let first_module = self.document.nodes.first().map(|n| n.module.clone());
        let Some(module_id) = first_module else { return };
        let Some(module_look) = self.modules.get(&module_id) else { return };
        let preset_values = module_look.look.preset(preset).map(|p| p.values.clone());
        let Some(values) = preset_values else { return };
        if let Some(node) = self.document.nodes.first_mut() {
            if clear {
                node.params = values.clone();
            } else {
                for (k, v) in &values {
                    node.params.insert(k.clone(), v.clone());
                }
            }
            node.preset = Some(preset.to_owned());
        }
        // Sync to schema doc.
        if let Some(schema_node) = self.studio_doc.published.nodes.first_mut() {
            if clear {
                schema_node.params = values;
            } else {
                for (k, v) in &values {
                    schema_node.params.insert(k.clone(), v.clone());
                }
            }
            schema_node.preset = Some(preset.to_owned());
        }
    }

    fn toggle_lock(&mut self, param: &str, lock: bool) {
        let node_id = self.document.nodes.first().map(|n| n.id.clone()).unwrap_or_default();
        let pair = (node_id, param.to_owned());
        if lock {
            if !self.document.locked.contains(&pair) {
                self.document.locked.push(pair);
            }
        } else {
            self.document.locked.retain(|p| p != &pair);
        }
    }

    fn apply_candidate_patches(&mut self, candidate_id: &str) {
        let patches = match self.candidates.get(candidate_id) {
            Some(c) => c.patches.clone(),
            None => return,
        };
        for (param, value) in &patches {
            self.set_param(param, value.clone());
        }
        // Clear the preview overlay.
        for node in &self.document.nodes {
            self.runtime.set_overlay(&node.id, Map::new());
        }
    }

    fn has_preset(&self, preset: &str) -> bool {
        self.document
            .nodes
            .first()
            .and_then(|n| self.modules.get(&n.module))
            .map(|m| m.look.preset(preset).is_some())
            .unwrap_or(false)
    }

    fn check_param_exists(&self, param: &str) -> Result<(), CommandError> {
        let first = self.document.nodes.first().ok_or_else(|| CommandError::new("No nodes."))?;
        let module = self
            .modules
            .get(&first.module)
            .ok_or_else(|| CommandError::new(format!("No module {}.", first.module)))?;
        if module.look.dial(param).is_none() {
            return Err(CommandError::new(format!("No param {param}.")));
        }
        Ok(())
    }

    fn check_param_value(&self, param: &str, value: &Value) -> Result<(), CommandError> {
        let first = self.document.nodes.first().ok_or_else(|| CommandError::new("No nodes."))?;
        let module = self
            .modules
            .get(&first.module)
            .ok_or_else(|| CommandError::new(format!("No module {}.", first.module)))?;
        let spec = module.look.dial(param).ok_or_else(|| CommandError::new(format!("No param {param}.")))?;
        if let Some(problem) = check(spec, value) {
            return Err(CommandError::new(format!("{param}: {problem}.")));
        }
        Ok(())
    }
}

// MARK: - Helpers

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn present<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.get(key).filter(|value| !value.is_null())
}

fn number(v: &Value) -> Option<f64> {
    eval::value::number(v)
}

fn mutation_param(mutation: &Value) -> Result<String, CommandError> {
    mutation
        .get("target")
        .and_then(|t| text(t, "param"))
        .map(str::to_string)
        .ok_or_else(|| CommandError::new("Give target.param."))
}

fn reply_applied(facts: Vec<Value>) -> StudioReply {
    StudioReply { outcome: "applied", message: None, facts }
}

fn reply_noop(facts: Vec<Value>) -> StudioReply {
    StudioReply { outcome: "noop", message: None, facts }
}

fn reply_rejected(message: impl Into<String>) -> StudioReply {
    StudioReply { outcome: "rejected", message: Some(message.into()), facts: Vec::new() }
}

/// Morph between two values: numbers blend linearly, others switch at t = 0.5.
fn morph_value(a: &Value, b: &Value, t: f64) -> Value {
    match (a.as_f64(), b.as_f64()) {
        (Some(va), Some(vb)) => from_f64(va + (vb - va) * t),
        _ => {
            if t < 0.5 {
                a.clone()
            } else {
                b.clone()
            }
        }
    }
}
