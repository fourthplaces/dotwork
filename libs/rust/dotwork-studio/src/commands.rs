//! Answering commands: LayerThing's on a board ([`BoardSession::dispatch`]), the web studio's on a
//! canvas ([`BoardSession::execute_studio`]), and the app-level router over open boards and the
//! workspace ([`Studio`]).
//!
//! What only a host can do (open a window, draw, capture pixels, wait for a renderer) comes back as
//! [`CommandEffect`]s beside the result; the host carries them out.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dotwork_eval::RollMode;
use serde_json::{json, Map, Value};

use crate::board::{BoardSession, SpawnRequest};
use crate::canvas::{HoldTarget, PreviewMode};
use crate::catalog::{self, CommandKind};
use crate::error::CommandError;
use crate::origin::EditOrigin;
use crate::project::{OpenedProject, ProjectData};
use crate::workspace::WorkspaceHost;

/// Something a host must do for a command to be complete.
#[derive(Clone, Debug, PartialEq)]
pub enum CommandEffect {
    /// Show the board in a window (`board.open`).
    OpenBoard { path: PathBuf },
    /// The designer's view switched page.
    ShowPage { board: String, page: String },
    /// Select the canvas and bring it into view.
    Select { board: String, canvas: String },
    /// Start a renderer for a new canvas; with `wait`, answer once it's ready or failed.
    LoadCanvas { board: String, canvas: String, wait: bool },
    /// Rebuild the canvas's renderer from its look.
    ReloadCanvas { board: String, canvas: String, wait: bool },
    /// Tear down the canvas's renderer.
    CloseCanvas { board: String, canvas: String },
    /// Capture the canvas's pixels as a PNG and answer `{path, width, height, warning?}`.
    Screenshot { board: String, canvas: String, path: Option<String> },
}

impl CommandEffect {
    pub fn to_json(&self) -> Value {
        match self {
            CommandEffect::OpenBoard { path } => json!({ "effect": "open_board", "path": path.display().to_string() }),
            CommandEffect::ShowPage { board, page } => json!({ "effect": "show_page", "board": board, "page": page }),
            CommandEffect::Select { board, canvas } => json!({ "effect": "select", "board": board, "canvas": canvas }),
            CommandEffect::LoadCanvas { board, canvas, wait } => {
                json!({ "effect": "load_canvas", "board": board, "canvas": canvas, "wait": wait })
            }
            CommandEffect::ReloadCanvas { board, canvas, wait } => {
                json!({ "effect": "reload_canvas", "board": board, "canvas": canvas, "wait": wait })
            }
            CommandEffect::CloseCanvas { board, canvas } => {
                json!({ "effect": "close_canvas", "board": board, "canvas": canvas })
            }
            CommandEffect::Screenshot { board, canvas, path } => {
                json!({ "effect": "screenshot", "board": board, "canvas": canvas, "path": path })
            }
        }
    }
}

/// A command's answer and what the host still has to do.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandReply {
    pub result: Value,
    pub effects: Vec<CommandEffect>,
}

impl CommandReply {
    pub fn new(result: Value) -> CommandReply {
        CommandReply { result, effects: Vec::new() }
    }

    fn with(mut self, effect: CommandEffect) -> CommandReply {
        self.effects.push(effect);
        self
    }

    /// `{result, effects}`.
    pub fn to_json(&self) -> Value {
        json!({ "result": self.result, "effects": self.effects.iter().map(CommandEffect::to_json).collect::<Vec<_>>() })
    }
}

/// A web studio command's answer: `{outcome: {outcome, message?}, facts}`.
#[derive(Clone, Debug, PartialEq)]
pub struct StudioReply {
    /// `applied`, `deferred` (waiting on the designer's hold), `noop`, `validated` or `rejected`.
    pub outcome: &'static str,
    pub message: Option<String>,
    pub facts: Vec<Value>,
}

impl StudioReply {
    fn applied(facts: Vec<Value>) -> StudioReply {
        StudioReply { outcome: "applied", message: None, facts }
    }

    fn noop(facts: Vec<Value>) -> StudioReply {
        StudioReply { outcome: "noop", message: None, facts }
    }

    fn rejected(message: impl Into<String>) -> StudioReply {
        StudioReply { outcome: "rejected", message: Some(message.into()), facts: Vec::new() }
    }

    pub fn to_json(&self) -> Value {
        let mut outcome = Map::new();
        outcome.insert("outcome".into(), Value::from(self.outcome));
        if let Some(message) = &self.message {
            outcome.insert("message".into(), Value::from(message.clone()));
        }
        json!({ "outcome": outcome, "facts": self.facts })
    }
}

// MARK: - Params

fn text<'a>(params: &'a Value, key: &str) -> Option<&'a str> {
    params.get(key).and_then(Value::as_str)
}

fn present<'a>(params: &'a Value, key: &str) -> Option<&'a Value> {
    params.get(key).filter(|value| !value.is_null())
}

fn flag(params: &Value, key: &str, message: &str) -> Result<Option<bool>, CommandError> {
    match present(params, key) {
        None => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(CommandError::new(message)),
    }
}

fn pair(value: &Value, message: &str) -> Result<Vec<f64>, CommandError> {
    let numbers: Option<Vec<f64>> = value.as_array().map(|items| items.iter().filter_map(Value::as_f64).collect());
    match numbers {
        Some(numbers) if numbers.len() == 2 && value.as_array().is_some_and(|items| items.len() == 2) => Ok(numbers),
        _ => Err(CommandError::new(message)),
    }
}

fn id_list(params: &Value, key: &str, message: &str) -> Result<Option<Vec<String>>, CommandError> {
    match present(params, key) {
        None => Ok(None),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().map(str::to_string).ok_or_else(|| CommandError::new(message)))
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        Some(_) => Err(CommandError::new(message)),
    }
}

fn object<'a>(params: &'a Value, key: &str, message: &str) -> Result<&'a Map<String, Value>, CommandError> {
    present(params, key).and_then(Value::as_object).ok_or_else(|| CommandError::new(message))
}

fn with_skipped(mut result: Value, skipped: &BTreeMap<String, String>) -> Value {
    if !skipped.is_empty() {
        result["skipped"] = json!(skipped);
    }
    result
}

// MARK: - LayerThing commands on a board

impl BoardSession {
    fn canvas_param(&self, params: &Value) -> Result<String, CommandError> {
        let id = text(params, "canvas").ok_or_else(|| self.give_canvas())?;
        self.require(id)?;
        Ok(id.to_string())
    }

    /// Answers one of LayerThing's board commands (everything but `app.*`, `board.open` and
    /// `look.check`, which [`Studio::call`] answers).
    pub fn dispatch(&mut self, origin: EditOrigin, command: &str, params: &Value) -> Result<CommandReply, CommandError> {
        let board = self.name();
        match command {
            "board.save" => {
                let path = self.save()?;
                Ok(CommandReply::new(json!({ "path": path.display().to_string() })))
            }
            "board.list" => Ok(CommandReply::new(self.summary())),
            "page.list" => Ok(CommandReply::new(json!({ "showing": self.page_id(), "pages": self.pages_json() }))),
            "page.add" => {
                let show = flag(params, "show", "show must be true or false")?.unwrap_or(false);
                let page = self.add_page(text(params, "name"), show, origin);
                let reply = CommandReply::new(json!({ "page": page.id, "name": page.name, "showing": self.page_id() }));
                Ok(if show { reply.with(CommandEffect::ShowPage { board, page: page.id }) } else { reply })
            }
            "page.show" => {
                let wanted = text(params, "page").ok_or_else(|| CommandError::new("Give a page id or name"))?;
                let page = self.find_page(wanted).cloned().ok_or_else(|| self.no_page(wanted))?;
                self.show_page(&page.id);
                Ok(CommandReply::new(json!({ "showing": page.id, "name": page.name }))
                    .with(CommandEffect::ShowPage { board, page: page.id }))
            }
            "page.rename" => {
                let wanted = text(params, "page").ok_or_else(|| CommandError::new("Give a page id or name"))?;
                let name = text(params, "name").map(str::trim).filter(|name| !name.is_empty());
                let name = name.ok_or_else(|| CommandError::new("Give a name"))?;
                let id = self.find_page(wanted).ok_or_else(|| self.no_page(wanted))?.id.clone();
                self.rename_page(&id, name, origin);
                Ok(CommandReply::new(json!({ "page": id, "name": name })))
            }
            "canvas.spawn" => self.spawn_command(origin, params),
            "canvas.close" => {
                let id = self.canvas_param(params)?;
                if origin == EditOrigin::Claude {
                    self.require(&id)?.check_not_moving()?;
                }
                self.close(&id, origin)?;
                Ok(CommandReply::new(json!({ "closed": id })).with(CommandEffect::CloseCanvas { board, canvas: id }))
            }
            "canvas.move" => {
                let id = self.canvas_param(params)?;
                let position = present(params, "position");
                let page = text(params, "page");
                if position.is_none() && page.is_none() {
                    return Err(CommandError::new("Give a position, a page, or both"));
                }
                let position = position.map(|value| pair(value, "position must be [x, y]")).transpose()?;
                let page = match page {
                    Some(wanted) => Some(self.find_page(wanted).ok_or_else(|| self.no_page(wanted))?.id.clone()),
                    None => None,
                };
                if origin == EditOrigin::Claude {
                    self.require(&id)?.check_not_moving()?;
                }
                if let Some(page) = &page {
                    self.move_to_page(&id, page, origin)?;
                }
                if let Some(position) = position {
                    self.move_canvas(&id, position, origin)?;
                }
                let spec = self.require(&id)?.spec();
                Ok(CommandReply::new(json!({
                    "canvas": id,
                    "position": crate::canvas::numbers(&spec.position),
                    "page": spec.page,
                })))
            }
            "canvas.resize" => {
                let id = self.canvas_param(params)?;
                let preset = text(params, "preset");
                let size = present(params, "size")
                    .map(|value| pair(value, "size must be [width, height] in pixels, each 1 to 16384"))
                    .transpose()?;
                if preset.is_none() && size.is_none() {
                    return Err(CommandError::new("Give a preset or a size"));
                }
                let size = BoardSession::size_for(preset, size.as_deref(), None)?;
                if origin == EditOrigin::Claude {
                    self.require(&id)?.check_not_moving()?;
                }
                self.resize_canvas(&id, size, origin)?;
                let size = crate::canvas::numbers(&self.require(&id)?.spec().size);
                Ok(CommandReply::new(json!({ "canvas": id, "size": size })))
            }
            "canvas.select" => {
                let id = self.canvas_param(params)?;
                self.select(Some(&id))?;
                Ok(CommandReply::new(json!({ "selected": id })).with(CommandEffect::Select { board, canvas: id }))
            }
            "canvas.screenshot" => {
                let id = self.canvas_param(params)?;
                let path = text(params, "path").map(str::to_string);
                if path.as_ref().is_some_and(|path| !path.to_lowercase().ends_with(".png")) {
                    return Err(CommandError::new("path must end in .png"));
                }
                let showing = self.require(&id)?.spec().page.as_deref() == Some(self.page_id());
                if !showing {
                    return Err(CommandError::new(format!(
                        "{id} isn't on the showing page. Show its page first with page.show."
                    )));
                }
                Ok(CommandReply::new(json!({ "canvas": id, "path": path }))
                    .with(CommandEffect::Screenshot { board, canvas: id, path }))
            }
            "canvas.reload" => {
                let id = self.canvas_param(params)?;
                let wait = flag(params, "wait", "wait must be true or false")?.unwrap_or(false);
                self.reload_canvas(&id, &[])?;
                let mut result = Map::new();
                result.insert("canvas".into(), Value::from(id.clone()));
                result.extend(self.require(&id)?.status().fields());
                Ok(CommandReply::new(Value::Object(result)).with(CommandEffect::ReloadCanvas { board, canvas: id, wait }))
            }
            "canvas.logs" => {
                let id = self.canvas_param(params)?;
                let limit = match present(params, "limit") {
                    None => 50,
                    Some(value) => match value.as_u64().filter(|limit| *limit >= 1) {
                        Some(limit) => limit.min(100) as usize,
                        None => return Err(CommandError::new("limit must be a whole number, 1 or more")),
                    },
                };
                Ok(CommandReply::new(self.require(&id)?.logs_json(text(params, "level"), limit)))
            }
            "dials.get" => {
                let id = self.canvas_param(params)?;
                Ok(CommandReply::new(self.require(&id)?.dials_json()))
            }
            "dials.set" => {
                let id = self.canvas_param(params)?;
                let values = object(params, "values", "Give values, like {\"values\": {\"stripes\": 30}}")?;
                let canvas = self.require(&id)?;
                canvas.check_values(values)?;
                let deferred: Vec<&String> = if origin == EditOrigin::Claude {
                    values.keys().filter(|dial| canvas.is_held(dial)).collect()
                } else {
                    Vec::new()
                };
                let mut deferred: Vec<String> = deferred.into_iter().cloned().collect();
                deferred.sort();
                let driven: BTreeMap<String, String> =
                    canvas.driven().into_iter().filter(|(dial, _)| values.contains_key(dial)).collect();
                let set = self.set_dials(&id, values, origin)?;
                let mut result = json!({ "canvas": id, "values": set });
                if !deferred.is_empty() {
                    result["deferred"] = json!(deferred);
                }
                if !driven.is_empty() {
                    result["driven"] = json!(driven);
                }
                Ok(CommandReply::new(result))
            }
            "dials.roll" => {
                let id = self.canvas_param(params)?;
                let named = id_list(params, "dials", "dials must be a list of dial ids")?;
                let (rolled, skipped, _) = self.roll_dials(&id, named.as_deref(), RollMode::SweetOnly, None, origin)?;
                Ok(CommandReply::new(with_skipped(json!({ "canvas": id, "values": rolled }), &skipped)))
            }
            "dials.reset" => {
                let id = self.canvas_param(params)?;
                let named = id_list(params, "dials", "dials must be a list of dial ids")?;
                let skipped = self.reset_dials(&id, named.as_deref(), origin)?;
                let values = self.require(&id)?.values().clone();
                Ok(CommandReply::new(with_skipped(json!({ "canvas": id, "values": values }), &skipped)))
            }
            "dials.lock" => {
                let id = self.canvas_param(params)?;
                let dials = id_list(params, "dials", "Give dials to lock, like {\"dials\": [\"ink\"]}")?
                    .filter(|dials| !dials.is_empty())
                    .ok_or_else(|| CommandError::new("Give dials to lock, like {\"dials\": [\"ink\"]}"))?;
                let lock = flag(params, "locked", "Give locked: true to lock, false to unlock")?
                    .ok_or_else(|| CommandError::new("Give locked: true to lock, false to unlock"))?;
                self.lock_dials(&id, &dials, lock, origin)?;
                let locked: Vec<String> = self.require(&id)?.locked().iter().cloned().collect();
                Ok(CommandReply::new(json!({ "canvas": id, "locked": locked })))
            }
            "graph.get" => {
                let id = self.canvas_param(params)?;
                Ok(CommandReply::new(self.require(&id)?.graph_json()?))
            }
            "states.get" => {
                let id = self.canvas_param(params)?;
                let now = self.now();
                Ok(CommandReply::new(self.require(&id)?.states_json(now)))
            }
            "inputs.set" => {
                let id = self.canvas_param(params)?;
                let values = object(params, "values", "Give values, like {\"values\": {\"scroll\": 0.5}}")?;
                self.require(&id)?.check_inputs(values)?;
                let now = self.now();
                self.with_canvas(&id, |canvas, _| canvas.set_inputs(values, now))?;
                let canvas = self.require(&id)?;
                Ok(CommandReply::new(json!({ "canvas": id, "inputs": canvas.input_values(), "layers": canvas.layers_json() })))
            }
            "inputs.trigger" => {
                let id = self.canvas_param(params)?;
                let Some(input) = text(params, "input") else {
                    let triggers = self.require(&id)?.trigger_ids();
                    let listed = if triggers.is_empty() { "none".to_string() } else { triggers.join(", ") };
                    return Err(CommandError::new(format!("Give an input to fire. Triggers: {listed}")));
                };
                self.require(&id)?.check_trigger(input)?;
                let now = self.now();
                let fired = self.with_canvas(&id, |canvas, _| canvas.trigger(input, now))?;
                let layers = self.require(&id)?.layers_json();
                Ok(CommandReply::new(json!({ "canvas": id, "fired": fired, "layers": layers })))
            }
            "activity.list" => {
                let listed = self.activity().list(text(params, "since")).map_err(CommandError::new)?;
                Ok(CommandReply::new(listed))
            }
            other if catalog::named(other).is_some() => {
                Err(CommandError::new(format!("{other} isn't a board command; ask the studio, not a board.")))
            }
            other => Err(CommandError::new(format!("No command {other}. app.commands lists them."))),
        }
    }

    fn spawn_command(&mut self, origin: EditOrigin, params: &Value) -> Result<CommandReply, CommandError> {
        let board = self.name();
        let size = present(params, "size")
            .map(|value| pair(value, "size must be [width, height] in pixels, each 1 to 16384"))
            .transpose()?;
        let position = present(params, "position").map(|value| pair(value, "position must be [x, y]")).transpose()?;
        let dials = match present(params, "dials") {
            None => None,
            Some(Value::Object(dials)) => Some(dials.clone()),
            Some(_) => return Err(CommandError::new("dials must be an object of values by dial id")),
        };
        let page = text(params, "page").map(str::to_string);
        let target_page = match &page {
            Some(wanted) => self.find_page(wanted).map(|page| page.id.clone()),
            None => Some(self.page_id().to_string()),
        };
        let select = flag(params, "select", "select must be true or false")?
            .unwrap_or_else(|| self.selected().is_none() && target_page.as_deref() == Some(self.page_id()));
        let wait = flag(params, "wait", "wait must be true or false")?.unwrap_or(false);
        let request = SpawnRequest {
            look: text(params, "look").map(str::to_string),
            url: text(params, "url").map(str::to_string),
            output: text(params, "output").map(str::to_string),
            preset: text(params, "preset").map(str::to_string),
            size,
            position,
            dials,
            page,
            select,
        };
        let id = self.spawn(request, origin)?;
        let canvas = self.require(&id)?;
        let mut result = Map::new();
        result.insert("canvas".into(), Value::from(id.clone()));
        result.insert("selected".into(), Value::Bool(self.selected() == Some(id.as_str())));
        result.insert("page".into(), json!(canvas.spec().page));
        result.extend(canvas.status().fields());
        let mut reply = CommandReply::new(Value::Object(result))
            .with(CommandEffect::LoadCanvas { board: board.clone(), canvas: id.clone(), wait });
        if select {
            reply = reply.with(CommandEffect::Select { board, canvas: id });
        }
        Ok(reply)
    }

    // MARK: - Web studio commands on a canvas

    /// Answers one of the Dotwork Web Studio's commands (`{"cmd": "apply_mutations", ...}`) on a
    /// canvas. Refusals come back as `rejected` with the reason, never as an error.
    pub fn execute_studio(&mut self, canvas: &str, origin: EditOrigin, command: &Value) -> StudioReply {
        match self.studio_command(canvas, origin, command) {
            Ok(reply) => reply,
            Err(error) => StudioReply::rejected(error.message),
        }
    }

    fn studio_command(&mut self, id: &str, origin: EditOrigin, cmd: &Value) -> Result<StudioReply, CommandError> {
        self.require(id)?;
        let now = self.now();
        let name = text(cmd, "cmd").ok_or_else(|| CommandError::new("Give cmd, the command's name."))?;
        match name {
            "set_input" => {
                let slot = text(cmd, "slot").ok_or_else(|| CommandError::new("Give slot, the input's id."))?;
                let value = present(cmd, "value").ok_or_else(|| CommandError::new("Give value, like {\"kind\": \"scalar\", \"value\": 0.5}."))?;
                let kind = text(value, "kind").unwrap_or("scalar");
                if kind == "text" {
                    let words = text(value, "text").unwrap_or_default();
                    self.with_canvas(id, |canvas, _| canvas.set_text_input(slot, words))?;
                    return Ok(StudioReply::applied(vec![json!({ "fact": "text_input", "slot": slot })]));
                }
                let raw = value.get("value").cloned().unwrap_or(Value::Null);
                let values = Map::from_iter([(slot.to_string(), raw)]);
                self.require(id)?.check_inputs(&values)?;
                let changed = self.with_canvas(id, |canvas, _| canvas.set_inputs(&values, now))?;
                let layers = self.require(id)?.layers_json();
                let facts = vec![json!({ "fact": "layers", "layers": layers })];
                Ok(if changed { StudioReply::applied(facts) } else { StudioReply::noop(facts) })
            }
            "preview_scene" => {
                let scene = text(cmd, "scene_id").unwrap_or("base");
                if scene.is_empty() || scene == "base" {
                    self.with_canvas(id, |canvas, _| canvas.preview_preset(None, now))??;
                    return Ok(StudioReply::applied(vec![json!({ "fact": "scene", "scene": "base" })]));
                }
                if let Some(rest) = scene.strip_prefix("state-") {
                    let splits: Vec<usize> = rest.match_indices('-').map(|(at, _)| at).collect();
                    for at in splits {
                        let (layer, state) = (&rest[..at], &rest[at + 1..]);
                        if self.with_canvas(id, |canvas, _| canvas.pin_state(layer, state, now))?.is_ok() {
                            let layers = self.require(id)?.layers_json();
                            return Ok(StudioReply::applied(vec![
                                json!({ "fact": "scene", "scene": scene }),
                                json!({ "fact": "layers", "layers": layers }),
                            ]));
                        }
                    }
                }
                if self.require(id)?.has_preset(scene) {
                    self.with_canvas(id, |canvas, _| canvas.preview_preset(Some(scene), now))??;
                    return Ok(StudioReply::applied(vec![json!({ "fact": "scene", "scene": scene })]));
                }
                Err(CommandError::new(format!("No scene {scene} on {id}.")))
            }
            "begin_hold" => {
                let lease = text(cmd, "lease_id").ok_or_else(|| CommandError::new("Give lease_id."))?;
                let target = present(cmd, "target").ok_or_else(|| CommandError::new("Give target."))?;
                let target = match text(target, "target") {
                    Some("candidate") => HoldTarget::Candidate(
                        text(target, "candidate").ok_or_else(|| CommandError::new("Give target.candidate."))?.to_string(),
                    ),
                    Some("params" | "dials") => {
                        let list = target.get("params").or_else(|| target.get("dials")).and_then(Value::as_array);
                        let ids: Vec<String> = list
                            .into_iter()
                            .flatten()
                            .filter_map(|item| item.as_str().or_else(|| text(item, "param")).map(str::to_string))
                            .collect();
                        HoldTarget::Dials(ids)
                    }
                    _ => return Err(CommandError::new("target must be {target: candidate, ...} or {target: params, ...}.")),
                };
                self.with_canvas(id, |canvas, _| canvas.begin_lease(lease, target))??;
                Ok(StudioReply::applied(vec![json!({ "fact": "hold_started", "lease_id": lease })]))
            }
            "end_hold" => {
                let lease = text(cmd, "lease_id").ok_or_else(|| CommandError::new("Give lease_id."))?;
                let apply = text(cmd, "commit") == Some("apply");
                self.with_canvas(id, |canvas, journal| canvas.end_lease(lease, apply, origin, journal))??;
                let values = self.require(id)?.values().clone();
                Ok(StudioReply::applied(vec![json!({ "fact": "hold_ended", "lease_id": lease, "values": values })]))
            }
            "apply_mutations" => self.apply_mutations(id, origin, cmd),
            "roll" => {
                let mode = match text(cmd, "mode") {
                    None => RollMode::SweetOnly,
                    Some(word) => RollMode::parse(word).ok_or_else(|| {
                        CommandError::new(format!("No roll mode {word}. Modes: sweet_only, explore15, full_range"))
                    })?,
                };
                if text(cmd, "policy").is_some_and(|policy| policy != "respect_locks") {
                    return Err(CommandError::new("Rolls here always respect locks (policy respect_locks)."));
                }
                let named = id_list(cmd, "dials", "dials must be a list of dial ids")?;
                let (rolled, skipped, explored) = self.roll_dials(id, named.as_deref(), mode, text(cmd, "seed"), origin)?;
                let facts = vec![json!({
                    "fact": "rolled",
                    "values": rolled,
                    "skipped": skipped,
                    "explored_outside_sweet": explored,
                })];
                Ok(if rolled.is_empty() { StudioReply::noop(facts) } else { StudioReply::applied(facts) })
            }
            "preview_cue" => {
                let cue = text(cmd, "cue_id").ok_or_else(|| CommandError::new("Give cue_id."))?;
                let triggers = self.require(id)?.trigger_ids();
                if !triggers.iter().any(|trigger| trigger == cue) {
                    let listed = if triggers.is_empty() { "none".to_string() } else { triggers.join(", ") };
                    return Err(CommandError::new(format!(
                        "No cue {cue} on {id}. Cues here are the look's triggers: {listed}. Render-document cues need a render document (Phase 2)."
                    )));
                }
                let fired = self.with_canvas(id, |canvas, _| canvas.trigger(cue, now))?;
                let layers = self.require(id)?.layers_json();
                Ok(StudioReply::applied(vec![
                    json!({ "fact": "cue_fired", "cue": cue, "fired": fired }),
                    json!({ "fact": "layers", "layers": layers }),
                ]))
            }
            "preview_driver" => {
                let driver = text(cmd, "driver").ok_or_else(|| CommandError::new("Give driver, an input of the look."))?;
                if !self.require(id)?.input_ids().iter().any(|input| input == driver) {
                    return Err(CommandError::new(format!(
                        "No driver {driver} on {id}. Drivers here are the look's inputs. Render-document drivers need a render document (Phase 2)."
                    )));
                }
                let raw = present(cmd, "value").and_then(|value| value.get("value")).cloned().unwrap_or(Value::Null);
                let values = Map::from_iter([(driver.to_string(), raw)]);
                self.require(id)?.check_inputs(&values)?;
                self.with_canvas(id, |canvas, _| canvas.set_inputs(&values, now))?;
                let layers = self.require(id)?.layers_json();
                Ok(StudioReply::applied(vec![json!({ "fact": "driver", "driver": driver, "layers": layers })]))
            }
            "reset_sim" => {
                self.with_canvas(id, |canvas, _| canvas.reset_sim(now))?;
                Ok(StudioReply::applied(vec![json!({ "fact": "sim_reset" })]))
            }
            "generate_candidate_sweep" => {
                let count = match present(cmd, "count") {
                    None => 4,
                    Some(value) => value
                        .as_u64()
                        .filter(|count| (1..=64).contains(count))
                        .ok_or_else(|| CommandError::new("count must be a whole number from 1 to 64"))? as usize,
                };
                let prefix = text(cmd, "seed_prefix").ok_or_else(|| CommandError::new("Give seed_prefix."))?;
                let mode = text(cmd, "mode").map_or(Some(RollMode::SweetOnly), RollMode::parse).ok_or_else(|| {
                    CommandError::new("No roll mode. Modes: sweet_only, explore15, full_range")
                })?;
                let ignore_locks = text(cmd, "policy") == Some("ignore_locks");
                let candidates =
                    self.with_canvas(id, |canvas, _| canvas.generate_sweep(count, prefix, mode, ignore_locks, origin))?;
                Ok(StudioReply::applied(vec![json!({ "fact": "candidates", "candidates": candidates })]))
            }
            "preview_candidate" => {
                let lease = text(cmd, "lease_id").ok_or_else(|| CommandError::new("Give lease_id."))?;
                let mode = present(cmd, "mode").ok_or_else(|| CommandError::new("Give mode."))?;
                let mode = match text(mode, "mode") {
                    Some("single") => PreviewMode::Single(
                        text(mode, "id").ok_or_else(|| CommandError::new("Give mode.id."))?.to_string(),
                    ),
                    Some("morph") => PreviewMode::Morph {
                        a: text(mode, "a").ok_or_else(|| CommandError::new("Give mode.a."))?.to_string(),
                        b: text(mode, "b").ok_or_else(|| CommandError::new("Give mode.b."))?.to_string(),
                        t: mode.get("t").and_then(Value::as_f64).unwrap_or(0.0),
                    },
                    _ => return Err(CommandError::new("mode must be {mode: single, id} or {mode: morph, a, b, t}.")),
                };
                self.with_canvas(id, |canvas, _| canvas.preview_candidate(lease, &mode, now))??;
                let rendered = self.require(id)?.rendered().clone();
                Ok(StudioReply::applied(vec![json!({ "fact": "preview", "rendered": rendered })]))
            }
            other => Err(CommandError::new(format!(
                "No studio command {other}. Commands: {}",
                catalog::STUDIO_COMMANDS.join(", ")
            ))),
        }
    }

    /// `apply_mutations`: every mutation is checked before any lands, so a bad one changes nothing.
    fn apply_mutations(&mut self, id: &str, origin: EditOrigin, cmd: &Value) -> Result<StudioReply, CommandError> {
        let mutations = present(cmd, "mutations")
            .and_then(Value::as_array)
            .ok_or_else(|| CommandError::new("Give mutations, a list."))?;
        let validate = text(cmd, "mode") == Some("validate");
        let canvas = self.require(id)?;
        let param = |mutation: &Value| -> Result<String, CommandError> {
            mutation
                .get("target")
                .and_then(|target| text(target, "param"))
                .map(str::to_string)
                .ok_or_else(|| CommandError::new("Give target.param."))
        };
        for mutation in mutations {
            match text(mutation, "op") {
                Some("set_param") => {
                    let dial = param(mutation)?;
                    let value = mutation.get("value").cloned().unwrap_or(Value::Null);
                    canvas.check_values(&Map::from_iter([(dial, value)]))?;
                }
                Some("set_node_preset") => {
                    let preset = text(mutation, "preset").ok_or_else(|| CommandError::new("Give preset."))?;
                    if !canvas.has_preset(preset) {
                        return Err(CommandError::new(format!("No preset {preset} on {id}.")));
                    }
                }
                Some("toggle_param_lock") => {
                    canvas.check_dials(&[param(mutation)?])?;
                    if !mutation.get("locked").is_some_and(Value::is_boolean) {
                        return Err(CommandError::new("Give locked: true to lock, false to unlock"));
                    }
                }
                Some("apply_candidate") => {
                    let candidate = text(mutation, "candidate_id").ok_or_else(|| CommandError::new("Give candidate_id."))?;
                    if !canvas.candidates().any(|known| known.id == candidate) {
                        return Err(CommandError::new(format!("No candidate {candidate} on {id}.")));
                    }
                }
                Some(other) => return Err(CommandError::new(format!(
                    "No mutation {other}. Mutations: set_param, set_node_preset, toggle_param_lock, apply_candidate"
                ))),
                None => return Err(CommandError::new("Give op, the mutation's kind.")),
            }
        }
        if validate {
            return Ok(StudioReply { outcome: "validated", message: None, facts: Vec::new() });
        }
        let before = (canvas.values().clone(), canvas.locked().clone());
        let mut deferred = Vec::new();
        for mutation in mutations {
            match text(mutation, "op") {
                Some("set_param") => {
                    let dial = param(mutation)?;
                    let value = mutation.get("value").cloned().unwrap_or(Value::Null);
                    if origin == EditOrigin::Claude && self.require(id)?.is_held(&dial) {
                        deferred.push(dial.clone());
                    }
                    self.set_dials(id, &Map::from_iter([(dial, value)]), origin)?;
                }
                Some("set_node_preset") => {
                    let preset = text(mutation, "preset").unwrap_or_default();
                    let clear = mutation.get("clear_overrides").and_then(Value::as_bool).unwrap_or(false);
                    self.with_canvas(id, |canvas, journal| canvas.apply_preset(preset, clear, origin, journal))??;
                }
                Some("toggle_param_lock") => {
                    let dial = param(mutation)?;
                    let lock = mutation.get("locked").and_then(Value::as_bool).unwrap_or(false);
                    self.lock_dials(id, &[dial], lock, origin)?;
                }
                Some("apply_candidate") => {
                    let candidate = text(mutation, "candidate_id").unwrap_or_default();
                    let subset: Option<Vec<String>> = mutation.get("subset").and_then(Value::as_array).map(|items| {
                        items.iter().filter_map(|item| item.as_str().or_else(|| text(item, "param")).map(str::to_string)).collect()
                    });
                    self.with_canvas(id, |canvas, journal| {
                        canvas.apply_candidate(candidate, subset.as_deref(), origin, journal)
                    })??;
                }
                _ => {}
            }
        }
        let canvas = self.require(id)?;
        let facts = vec![json!({ "fact": "values", "values": canvas.values(), "locked": canvas.locked() })];
        if !deferred.is_empty() {
            deferred.sort();
            let mut reply = StudioReply { outcome: "deferred", message: None, facts };
            reply.message = Some(format!("The designer is holding {}; the values land when they let go.", deferred.join(", ")));
            return Ok(reply);
        }
        let changed = &before.0 != canvas.values() || &before.1 != canvas.locked();
        Ok(if changed { StudioReply::applied(facts) } else { StudioReply::noop(facts) })
    }
}

// MARK: - The app: open boards and the workspace

/// Every open board and project and the workspace, answering every command in the catalog.
pub struct Studio {
    workspace: WorkspaceHost,
    boards: Vec<BoardSession>,
    /// Looks, Brushwork books and `.dotwork` bundles opened with `workspace.open`, typed.
    projects: Vec<OpenedProject>,
}

impl Studio {
    pub fn new(workspace: WorkspaceHost) -> Studio {
        Studio { workspace, boards: Vec::new(), projects: Vec::new() }
    }

    pub fn workspace(&self) -> &WorkspaceHost {
        &self.workspace
    }

    pub fn boards(&self) -> &[BoardSession] {
        &self.boards
    }

    /// The projects open besides boards, in the order they were opened.
    pub fn projects(&self) -> &[OpenedProject] {
        &self.projects
    }

    /// An open project by its path (the look or Brushwork folder, the `.dotwork` file).
    pub fn project(&self, path: &Path) -> Option<&OpenedProject> {
        let path = crate::store::normalize(path)?;
        self.projects.iter().find(|project| project.path == path)
    }

    /// Closes a project opened with [`Studio::open`] and lets go of what opening it granted; a path
    /// another open document still holds stays reachable.
    pub fn close_project(&mut self, path: &Path) -> bool {
        let Some(path) = crate::store::normalize(path) else { return false };
        let Some(index) = self.projects.iter().position(|project| project.path == path) else { return false };
        let project = self.projects.remove(index);
        self.workspace.forget(&project);
        true
    }

    /// `workspace.open`, kept open: a board becomes a board session (the one already open for that
    /// file, with its undo and unsaved edits, when there is one) and asks the host to show it; any
    /// other project is kept, typed, in [`Studio::projects`]. The reply is the opened project's
    /// summary, with the board's under `board`.
    ///
    /// What an open grants outside the roots is held by what it opened: a project until
    /// [`Studio::close_project`], a new board session while the studio keeps it. Opening a project
    /// again replaces it, and the earlier open lets go of its grants once the new one holds its own,
    /// so nothing it still needs goes out of reach. Opening a board that is already open shows that
    /// session, which keeps the grants it has, and lets go of the new open's.
    pub fn open(&mut self, path: &Path) -> Result<CommandReply, CommandError> {
        let opened = self.workspace.open(path)?;
        let mut result = opened.to_json();
        match opened.data {
            ProjectData::Board(board) => {
                let path = opened.path;
                let index = match self.boards.iter().position(|open| open.path() == Some(path.as_path())) {
                    Some(index) => {
                        self.workspace.release(&opened.granted);
                        index
                    }
                    None => {
                        let session = BoardSession::from_board_package(
                            self.workspace.store(),
                            self.workspace.clock(),
                            Some(path.clone()),
                            Some(opened.rev),
                            *board,
                            opened.board_package,
                        );
                        self.boards.push(session);
                        self.boards.len() - 1
                    }
                };
                result["board"] = self.boards[index].summary();
                Ok(CommandReply::new(result).with(CommandEffect::OpenBoard { path }))
            }
            data => {
                let opened = OpenedProject { data, ..opened };
                if let Some(index) = self.projects.iter().position(|project| project.path == opened.path) {
                    let earlier = self.projects.remove(index);
                    self.workspace.forget(&earlier);
                }
                self.projects.push(opened);
                Ok(CommandReply::new(result))
            }
        }
    }

    /// A board by name, file name or path; with none given, the only open board.
    pub fn board_mut(&mut self, wanted: Option<&str>) -> Result<&mut BoardSession, CommandError> {
        let names: Vec<String> = self.boards.iter().map(BoardSession::name).collect();
        let index = match wanted {
            Some(wanted) => self.boards.iter().position(|board| {
                board.name() == wanted
                    || board.path().is_some_and(|path| {
                        path.display().to_string() == wanted
                            || path.file_name().is_some_and(|name| name.to_string_lossy() == wanted)
                    })
            }),
            None => match self.boards.len() {
                0 => return Err(CommandError::new("No board is open. Open one with board.open.")),
                1 => Some(0),
                n => {
                    return Err(CommandError::new(format!(
                        "{n} boards are open: {}. Say which with board.",
                        names.join(", ")
                    )))
                }
            },
        };
        match index {
            Some(index) => Ok(&mut self.boards[index]),
            None => Err(CommandError::new(format!(
                "No board {}. Boards: {}",
                wanted.unwrap_or_default(),
                if names.is_empty() { "none".to_string() } else { names.join(", ") }
            ))),
        }
    }

    /// Opens a board through the workspace (or returns it when it's already open).
    pub fn open_board(&mut self, path: &std::path::Path) -> Result<&mut BoardSession, CommandError> {
        let normal = crate::store::normalize(path);
        if let Some(index) = self.boards.iter().position(|board| board.path().map(std::path::Path::to_path_buf) == normal) {
            return Ok(&mut self.boards[index]);
        }
        let board = self.workspace.open_board(path)?;
        self.boards.push(board);
        let last = self.boards.len() - 1;
        Ok(&mut self.boards[last])
    }

    /// Answers any command in the catalog.
    pub fn call(&mut self, origin: EditOrigin, command: &str, params: &Value) -> Result<CommandReply, CommandError> {
        match command {
            "app.status" => {
                let boards: Vec<Value> = self
                    .boards
                    .iter()
                    .map(|board| {
                        let mut summary = board.summary();
                        summary["errors"] = json!(board.errors());
                        summary
                    })
                    .collect();
                let errors: Vec<String> = self.boards.iter().flat_map(BoardSession::errors).collect();
                Ok(CommandReply::new(json!({ "boards": boards, "errors": errors })))
            }
            "app.commands" => {
                let commands: Vec<Value> = catalog::all().iter().map(catalog::CommandSpec::to_json).collect();
                Ok(CommandReply::new(json!({ "commands": commands })))
            }
            "board.open" => {
                let path = text(params, "path").ok_or_else(|| CommandError::new("Give a path to a .layerthing board file."))?;
                let board = self.open_board(std::path::Path::new(path))?;
                let opened = board.path().map(std::path::Path::to_path_buf).unwrap_or_default();
                Ok(CommandReply::new(board.summary()).with(CommandEffect::OpenBoard { path: opened }))
            }
            "look.check" => {
                let path = text(params, "path").ok_or_else(|| CommandError::new("Give a path to a look folder."))?;
                Ok(CommandReply::new(self.workspace.look_check(std::path::Path::new(path))))
            }
            "workspace.open" => {
                let path = text(params, "path").ok_or_else(|| CommandError::new("Give path, an absolute path."))?;
                self.open(Path::new(path))
            }
            _ => match catalog::named(command).map(|spec| spec.kind) {
                Some(CommandKind::Workspace) => Ok(CommandReply::new(self.workspace.dispatch(command, params)?)),
                Some(CommandKind::Studio) => {
                    let board = self.board_mut(text(params, "board"))?;
                    let canvas = text(params, "canvas").ok_or_else(|| board.give_canvas())?.to_string();
                    let mut cmd = params.clone();
                    cmd["cmd"] = Value::from(command);
                    Ok(CommandReply::new(board.execute_studio(&canvas, origin, &cmd).to_json()))
                }
                Some(CommandKind::LayerThing) => self.board_mut(text(params, "board"))?.dispatch(origin, command, params),
                None => Err(CommandError::new(format!("No command {command}. app.commands lists them."))),
            },
        }
    }
}
