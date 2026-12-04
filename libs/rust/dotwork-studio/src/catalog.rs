//! The one list of commands, with a summary and a JSON schema for each one's params: LayerThing's 28
//! (CommandCatalog.swift, word for word, in its order), the Dotwork Web Studio's 11 and the 5
//! workspace commands. The CLI, MCP, the FFI and the web studio all read it.

use dotwork_schema::{OutputKind, SizePreset};
use serde_json::{json, Map, Value};

/// Which surface a command comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandKind {
    /// The LayerThing control socket and MCP commands (`dials.set`).
    LayerThing,
    /// The Dotwork Web Studio's session commands (`apply_mutations`), on one canvas.
    Studio,
    /// The project gallery and files (`workspace.list`).
    Workspace,
}

impl CommandKind {
    pub fn as_str(self) -> &'static str {
        match self {
            CommandKind::LayerThing => "layerthing",
            CommandKind::Studio => "studio",
            CommandKind::Workspace => "workspace",
        }
    }
}

/// One command.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandSpec {
    pub name: &'static str,
    pub summary: &'static str,
    /// A JSON schema object for the params.
    pub params: Value,
    pub kind: CommandKind,
    /// Changes nothing: only reads.
    pub read_only: bool,
    /// Removes something (the designer can undo it).
    pub destructive: bool,
}

impl CommandSpec {
    /// The MCP tool name: dots can't appear there, so `dials.set` is `dials_set`.
    pub fn tool_name(&self) -> String {
        tool_name(self.name)
    }

    /// `{name, tool, summary, params, readOnly, destructive, kind}`.
    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "tool": self.tool_name(),
            "summary": self.summary,
            "params": self.params,
            "readOnly": self.read_only,
            "destructive": self.destructive,
            "kind": self.kind.as_str(),
        })
    }
}

/// `dials.set` -> `dials_set`.
pub fn tool_name(command: &str) -> String {
    command.replace('.', "_")
}

/// The command a tool name stands for.
pub fn command_for_tool(tool: &str) -> Option<CommandSpec> {
    all().into_iter().find(|spec| spec.tool_name() == tool)
}

/// LayerThing's commands, in CommandCatalog's order.
pub const LAYERTHING_COMMANDS: [&str; 28] = [
    "app.status",
    "app.commands",
    "board.open",
    "board.save",
    "board.list",
    "page.list",
    "page.add",
    "page.show",
    "page.rename",
    "canvas.spawn",
    "canvas.close",
    "canvas.move",
    "canvas.resize",
    "canvas.select",
    "canvas.screenshot",
    "canvas.reload",
    "canvas.logs",
    "dials.get",
    "dials.set",
    "dials.roll",
    "dials.reset",
    "dials.lock",
    "graph.get",
    "states.get",
    "inputs.set",
    "inputs.trigger",
    "activity.list",
    "look.check",
];

/// The Dotwork Web Studio's session commands.
pub const STUDIO_COMMANDS: [&str; 11] = [
    "set_input",
    "preview_scene",
    "begin_hold",
    "end_hold",
    "apply_mutations",
    "roll",
    "preview_cue",
    "preview_driver",
    "reset_sim",
    "generate_candidate_sweep",
    "preview_candidate",
];

pub const WORKSPACE_COMMANDS: [&str; 5] =
    ["workspace.roots", "workspace.list", "workspace.open", "workspace.create", "workspace.compile"];

const READ_ONLY: [&str; 11] = [
    "app.status",
    "app.commands",
    "board.list",
    "page.list",
    "canvas.logs",
    "dials.get",
    "graph.get",
    "states.get",
    "activity.list",
    "look.check",
    "workspace.list",
];

/// Every command: LayerThing's, then the studio's, then the workspace's.
pub fn all() -> Vec<CommandSpec> {
    let layerthing = LAYERTHING_COMMANDS.iter().map(|name| (CommandKind::LayerThing, *name));
    let studio = STUDIO_COMMANDS.iter().map(|name| (CommandKind::Studio, *name));
    let workspace = WORKSPACE_COMMANDS.iter().map(|name| (CommandKind::Workspace, *name));
    layerthing.chain(studio).chain(workspace).map(|(kind, name)| spec(kind, name)).collect()
}

/// One command by name.
pub fn named(name: &str) -> Option<CommandSpec> {
    all().into_iter().find(|spec| spec.name == name)
}

fn spec(kind: CommandKind, name: &'static str) -> CommandSpec {
    CommandSpec {
        name,
        summary: summary(name),
        params: params(name),
        kind,
        read_only: READ_ONLY.contains(&name),
        destructive: name == "canvas.close",
    }
}

fn summary(name: &str) -> &'static str {
    match name {
        "app.status" => "Show what LayerThing has open: boards, their canvases with each one's status, and errors such as shader compile failures.",
        "app.commands" => "List the commands this running LayerThing answers, with their params, as the catalog.",
        "board.open" => "Open a board file (.layerthing) in LayerThing and return a summary of it and its canvases.",
        "board.save" => "Save a board to its file now and return the file's path.",
        "board.list" => "List a board's pages and its canvases with id, title, page, look, output, size, position, status and whether each is selected. Only the showing page's canvases are drawn.",
        "page.list" => "List a board's pages (id, name, how many canvases, which one is showing). A page is a named group of canvases; one shows at a time.",
        "page.add" => "Add a page to a board and return its id. With show, switch the designer's view to it; by default their view stays where it is.",
        "page.show" => "Show a page, so its canvases are drawn and can be screenshot. This changes what the designer sees, so only do it when they asked or when you need a screenshot from that page.",
        "page.rename" => "Rename a page. The designer can undo it.",
        "canvas.spawn" => "Add a canvas to a board, showing a look folder or a URL. Returns the new canvas id, its board, its status, and whether it was selected; unselected canvases show the designer a New mark. With wait, returns once it's ready or failed.",
        "canvas.close" => "Close a canvas, removing it from its board. The designer can undo it.",
        "canvas.move" => "Move a canvas so its top-left corner sits at a board position, or to another page, or both.",
        "canvas.resize" => "Change a canvas's size in pixels, by preset or exact size.",
        "canvas.select" => "Select a canvas so the dial panel shows it to the designer. This moves their focus, so only do it when they asked to see that canvas.",
        "canvas.screenshot" => "Save a canvas's own pixels as a lossless PNG and return its path. Use it to see what a look draws. The canvas must be on the showing page.",
        "canvas.reload" => "Reload a canvas from disk, picking up edits to its look.json and output code. Returns its status (loading, ready or failed, with the error); with wait, returns once it's ready or failed.",
        "canvas.logs" => "Get a canvas's recent page log lines (what the page sent to layerthing.log, and load errors), oldest first. The text is the page's own, not LayerThing's.",
        "dials.get" => "Get a canvas's dial specs (type, range, sweet spot, options, group), current values, locked dials, and the dials a state is setting right now (driven) with what shows instead (rendered).",
        "dials.set" => "Set some of a canvas's dials and return the values after clamping each to its range. A value of the wrong type is refused. Dials the designer is dragging right now come back under deferred and apply when they let go; dials a state is setting right now come back under driven, and the new value shows once the state lets go.",
        "dials.roll" => "Randomize dials within their sweet spots and return the new values. With no dials named, rolls the live, visible dials that aren't locked, held by the designer, or set by a state right now; those come back under skipped with the reason.",
        "dials.reset" => "Reset dials to the look's defaults and return the values. With no dials named, locked dials are left alone; locked and held dials come back under skipped with the reason.",
        "dials.lock" => "Lock or unlock dials. Locked dials keep their value when the designer or Claude rolls, and when either resets all dials. Returns the canvas's locked dials.",
        "graph.get" => "Get a canvas's node view: nodes with their dials' specs and current values, and the wires between them.",
        "states.get" => "Get a canvas's inputs with their values, its states, and each layer's current state and progress.",
        "inputs.set" => "Set some of a canvas's inputs (numbers, choices, bools) and return the inputs and each layer's status after the change.",
        "inputs.trigger" => "Fire a trigger input (a tap) on a canvas. Returns fired (false when no transition answered it) and each layer's status after it.",
        "activity.list" => "List what changed on a board, oldest first: who (designer or claude) changed which canvas and how, plus file changes and failures. Pass the returned cursor as since to get only what's new.",
        "look.check" => "Check a look folder without loading it on a canvas: whether look.json and graph.json read, the problems the validator finds, and keys LayerThing ignores (often a misspelling).",
        "set_input" => "Set a canvas input: a text slot, or a number, choice or bool input of the look. Returns the layers after the change.",
        "preview_scene" => "Show a scene without changing any dial: a look preset by id, a layer state as state-<layer>-<state>, or the base values. Nothing is undoable because nothing is changed.",
        "begin_hold" => "Start a hold lease: dials the designer is dragging (Claude's sets to them wait), or a candidate being previewed.",
        "end_hold" => "End a hold lease. commit apply lands a previewed candidate as one undoable edit; discard drops the preview. Held dials are let go either way.",
        "apply_mutations" => "Apply edits to a canvas as the designer or Claude: set_param, set_node_preset, toggle_param_lock and apply_candidate. Each mutation is one undoable step; with mode validate, nothing changes and the problems come back.",
        "roll" => "Roll the canvas's dials within their sweet spots from a seed, so the same seed rolls the same values. respect_locks leaves locked dials alone.",
        "preview_cue" => "Fire a cue on the canvas preview: a trigger input of the look by id. Changes no dial.",
        "preview_driver" => "Drive a canvas input (a scroll or a toggle) from the preview, without changing any dial.",
        "reset_sim" => "Start the canvas's states over: inputs cleared, layers back at their first states, the clock at 0.",
        "generate_candidate_sweep" => "Make count candidates, each a roll of the canvas's dials from the seed <seed_prefix>-<n>. Changes no dial: preview one with begin_hold and preview_candidate, apply one with apply_mutations.",
        "preview_candidate" => "Show a candidate, or a blend of two, on the canvas under a candidate hold, without changing any dial.",
        "workspace.roots" => "List the workspace's project folders, adding or removing one first.",
        "workspace.list" => "List the projects in the workspace's folders as gallery cards: boards, skins, looks, Brushwork books and .dotwork files, with id, title, kind, path, updatedAt, thumbnailPath and tags.",
        "workspace.open" => "Open a board, a skin, a look, a Brushwork book or a .dotwork by path, and return what it holds. Anything that isn't one is refused with the reason. On the desktop a document outside the workspace's folders opens too, and only it (with the looks a board names; a skin's folder, with the sub-skins inside it) becomes reachable.",
        "workspace.create" => "Make a new board, look or Brushwork book in a workspace folder: an empty board; a look copied from a template or started from a small Metal scaffold; a book copied from a template or started from a two-orb starter.",
        "workspace.compile" => "Build a skin folder (its sub-skins inlined, its passes compiled) or remix a .dotwork, with overrides (params, slots, roles, scene, states, seed, targets), re-running only the stages they change, and write the new bundle to out. Returns what ran and was kept, the skin hash, the receipt and each step.",
        _ => "",
    }
}

fn object(properties: Vec<(&str, Value)>, required: &[&str]) -> Value {
    let properties: Map<String, Value> = properties.into_iter().map(|(key, value)| (key.to_string(), value)).collect();
    json!({ "type": "object", "properties": properties, "required": required })
}

fn string(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn pair(description: &str) -> Value {
    json!({ "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": description })
}

fn ids(description: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": description })
}

fn boolean(description: &str) -> Value {
    json!({ "type": "boolean", "description": description })
}

fn canvas() -> Value {
    string("Canvas id, as listed by board.list (for example \"c1\").")
}

fn page() -> Value {
    string("Page id or name, as listed by page.list (for example \"p2\").")
}

fn board() -> Value {
    string("Board name, file name or path, as app.status lists them. Needed when several boards are open.")
}

fn wait() -> Value {
    boolean("Return once the canvas is ready or failed, or after 10 s, instead of right away.")
}

fn preset() -> Value {
    let names: Vec<&str> = SizePreset::ALL.iter().map(|preset| preset.id).collect();
    let listed: Vec<String> = SizePreset::ALL
        .iter()
        .map(|preset| format!("{} {}x{}", preset.id, preset.width as i64, preset.height as i64))
        .collect();
    json!({ "type": "string", "enum": names, "description": format!("Size preset: {}.", listed.join(", ")) })
}

/// A command on one canvas: `canvas`, the optional `board`, and the command's own params.
fn on_canvas(mut properties: Vec<(&str, Value)>, required: &[&str]) -> Value {
    properties.push(("canvas", canvas()));
    properties.push(("board", board()));
    let mut all = vec!["canvas"];
    all.extend_from_slice(required);
    object(properties, &all)
}

/// A studio command: the canvas it acts on (and its board), then its own params.
fn on_studio_canvas(properties: Vec<(&str, Value)>, required: &[&str]) -> Value {
    on_canvas(properties, required)
}

fn roll_mode() -> Value {
    json!({
        "type": "string",
        "enum": ["sweet_only", "explore15", "full_range"],
        "description": "sweet_only stays in each sweet spot; explore15 sometimes reaches past it; full_range uses the whole range. Defaults to sweet_only.",
    })
}

fn policy() -> Value {
    json!({ "type": "string", "enum": ["respect_locks", "ignore_locks"], "description": "Defaults to respect_locks." })
}

fn params(name: &str) -> Value {
    match name {
        "app.status" | "app.commands" => object(vec![], &[]),
        "board.open" => object(vec![("path", string("Path to a .layerthing board file."))], &["path"]),
        "board.save" | "board.list" | "page.list" => object(vec![("board", board())], &[]),
        "page.add" => object(
            vec![
                ("name", string("The page's name. Missing means \"Page 2\", \"Page 3\" and so on.")),
                ("show", boolean("Switch the designer's view to the new page. Defaults to false.")),
                ("board", board()),
            ],
            &[],
        ),
        "page.show" => object(vec![("page", page()), ("board", board())], &["page"]),
        "page.rename" => {
            object(vec![("page", page()), ("name", string("The new name.")), ("board", board())], &["page", "name"])
        }
        "canvas.spawn" => {
            let kinds: Vec<&str> = OutputKind::ALL.iter().map(|kind| kind.as_str()).collect();
            object(
                vec![
                    ("look", string("Look folder, absolute or relative to the board file. Give look or url.")),
                    ("url", string("Any URL, such as a running dev server, for a plain web canvas. Give look or url.")),
                    (
                        "output",
                        json!({ "type": "string", "enum": kinds, "description": "Which of the look's outputs to draw. Defaults to its first." }),
                    ),
                    ("preset", preset()),
                    ("size", pair("Size in pixels, [width, height]. Give preset or size; preset wins.")),
                    ("position", pair("Top-left corner on the board, [x, y], in board units (1 unit = 1 canvas pixel).")),
                    (
                        "dials",
                        json!({ "type": "object", "description": "Starting dial values, by dial id, where they differ from the look's defaults. A value of the wrong type is refused." }),
                    ),
                    ("select", boolean("Select the new canvas and bring it into view. Defaults to false while the designer has another canvas selected, so their fiddling isn't interrupted; the canvas is marked as new from Claude instead.")),
                    ("page", string("Page id or name to add the canvas to. Missing means the showing page. A canvas on a page that isn't showing loads when the page is shown.")),
                    ("board", board()),
                    ("wait", wait()),
                ],
                &[],
            )
        }
        "canvas.close" | "canvas.select" | "dials.get" | "graph.get" | "states.get" => on_canvas(vec![], &[]),
        "canvas.reload" => on_canvas(vec![("wait", wait())], &[]),
        "canvas.logs" => on_canvas(
            vec![
                ("level", string("Only lines at this level, such as \"error\". Missing means every level.")),
                (
                    "limit",
                    json!({ "type": "integer", "minimum": 1, "description": "Most recent lines to return. Defaults to 50; the app keeps the last 100." }),
                ),
            ],
            &[],
        ),
        "canvas.move" => on_canvas(
            vec![
                ("position", pair("New top-left corner on the board, [x, y], in board units. Give position or page.")),
                ("page", string("Page id or name to move the canvas to.")),
            ],
            &[],
        ),
        "canvas.resize" => on_canvas(
            vec![("preset", preset()), ("size", pair("New size in pixels, [width, height]. Give preset or size."))],
            &[],
        ),
        "canvas.screenshot" => on_canvas(
            vec![(
                "path",
                string("Where to write the PNG; must end in .png and may only replace a PNG. Defaults to a file the app picks, keeping the newest 20 per canvas."),
            )],
            &[],
        ),
        "dials.set" => on_canvas(
            vec![(
                "values",
                json!({ "type": "object", "description": "New values by dial id: a number for number dials, \"#rrggbb\" or \"#rrggbbaa\" for colours, true or false for bools, one of the options for choices, a string or whole number for seeds. Numbers outside a dial's range are clamped; a value of the wrong type is refused." }),
            )],
            &["values"],
        ),
        "dials.roll" => on_canvas(
            vec![(
                "dials",
                ids("Dial ids to roll. Missing means every live, visible dial that isn't locked, held by the designer, or set by a state right now. Named dials roll even when hidden, rebake or driven; locked and held ones never do."),
            )],
            &[],
        ),
        "dials.reset" => on_canvas(
            vec![("dials", ids("Dial ids to reset. Missing means every dial that isn't locked; named locked dials are reset too."))],
            &[],
        ),
        "dials.lock" => on_canvas(
            vec![("dials", ids("Dial ids to lock or unlock.")), ("locked", boolean("true to lock, false to unlock."))],
            &["dials", "locked"],
        ),
        "inputs.set" => on_canvas(
            vec![(
                "values",
                json!({ "type": "object", "description": "New values by input id: a number for number inputs (0 to 1 unless the look says otherwise), one of the options for choices, true or false for bools. Fire triggers with inputs.trigger." }),
            )],
            &["values"],
        ),
        "inputs.trigger" => on_canvas(
            vec![("input", string("Id of a trigger input, as listed by states.get (for example \"tap\")."))],
            &["input"],
        ),
        "activity.list" => object(
            vec![
                ("board", board()),
                ("since", string("The cursor from an earlier activity.list. Missing means everything still listed (the last 500 changes).")),
            ],
            &[],
        ),
        "look.check" => object(vec![("path", string("Absolute path to a look folder, or to its look.json."))], &["path"]),
        "set_input" => on_studio_canvas(
            vec![
                ("slot", string("The input's id, or a text slot's name.")),
                (
                    "value",
                    json!({ "type": "object", "description": "{kind: text, text}, {kind: scalar, value}, {kind: bool, value} or {kind: choice, value}." }),
                ),
            ],
            &["slot", "value"],
        ),
        "preview_scene" => on_studio_canvas(
            vec![
                ("scene_id", string("A look preset id, state-<layer>-<state>, or base for the canvas's own values.")),
                ("transition", json!({ "type": "object", "description": "{duration_secs, curve}. The host animates; the values land at once here." })),
            ],
            &["scene_id"],
        ),
        "begin_hold" => on_studio_canvas(
            vec![
                ("lease_id", string("A name for the hold, unique on the canvas.")),
                (
                    "target",
                    json!({ "type": "object", "description": "{target: candidate, candidate} or {target: params, params: [{node, param}]}." }),
                ),
            ],
            &["lease_id", "target"],
        ),
        "end_hold" => on_studio_canvas(
            vec![
                ("lease_id", string("The hold to end.")),
                ("commit", json!({ "type": "string", "enum": ["apply", "discard"], "description": "Defaults to discard." })),
            ],
            &["lease_id"],
        ),
        "apply_mutations" => on_studio_canvas(
            vec![
                ("mode", json!({ "type": "string", "enum": ["apply", "validate"], "description": "Defaults to apply." })),
                (
                    "mutations",
                    json!({
                        "type": "array",
                        "items": { "type": "object" },
                        "description": "{op: set_param, target, value}, {op: set_node_preset, node, preset, clear_overrides}, {op: toggle_param_lock, target, locked}, {op: apply_candidate, candidate_id, subset}. A target is a dial, {node, param}; a look has one node, so node may be left out.",
                    }),
                ),
            ],
            &["mutations"],
        ),
        "roll" => on_studio_canvas(
            vec![
                ("seed", string("The seed. Missing means a fresh one.")),
                ("mode", roll_mode()),
                ("policy", policy()),
                ("dials", ids("Dial ids to roll. Missing means every dial a roll covers.")),
            ],
            &[],
        ),
        "preview_cue" => on_studio_canvas(
            vec![("cue_id", string("A trigger input of the look.")), ("clock", json!({ "type": "object" }))],
            &["cue_id"],
        ),
        "preview_driver" => on_studio_canvas(
            vec![
                ("driver", string("An input of the look.")),
                ("value", json!({ "type": "object", "description": "{kind: scalar, value} or {kind: bool, value}." })),
                ("clock", json!({ "type": "object" })),
            ],
            &["driver", "value"],
        ),
        "reset_sim" => on_studio_canvas(vec![], &[]),
        "generate_candidate_sweep" => on_studio_canvas(
            vec![
                ("count", json!({ "type": "integer", "minimum": 1, "maximum": 64, "description": "How many candidates. Defaults to 4." })),
                ("seed_prefix", string("Candidates are <seed_prefix>-1 and so on, each rolled from its own id.")),
                ("mode", roll_mode()),
                ("policy", policy()),
            ],
            &["seed_prefix"],
        ),
        "preview_candidate" => on_studio_canvas(
            vec![
                ("lease_id", string("A candidate hold from begin_hold.")),
                ("mode", json!({ "type": "object", "description": "{mode: single, id} or {mode: morph, a, b, t}." })),
            ],
            &["lease_id", "mode"],
        ),
        "workspace.roots" => object(
            vec![
                ("add", string("An existing absolute folder to add (the desktop only; elsewhere the host sets the folders).")),
                ("remove", string("A folder to remove. Projects opened from it stay open.")),
            ],
            &[],
        ),
        "workspace.list" => object(
            vec![
                ("kind", json!({ "type": "string", "enum": ["board", "look", "dotwork", "brushwork", "skin"] })),
                ("query", string("Only projects whose title or file name holds this text, ignoring case.")),
            ],
            &[],
        ),
        "workspace.open" => object(
            vec![(
                "path",
                string("A .layerthing board, a skin folder or its skin.json, a look folder or its look.json, a Brushwork folder or its book.json, or a .dotwork file (JSON, ZIP, or a progressive manifest with its chunks in the <name>.assets folder beside it)."),
            )],
            &["path"],
        ),
        "workspace.create" => object(
            vec![
                ("kind", json!({ "type": "string", "enum": ["board", "look", "brushwork"] })),
                ("template", string("For a look, a look folder to copy; for a Brushwork book, a Brushwork folder to copy.")),
                ("title", string("The project's title; the file or folder is named after it.")),
                ("folder", string("An absolute folder inside the workspace to create it in.")),
            ],
            &["kind", "title", "folder"],
        ),
        "workspace.compile" => object(
            vec![
                ("input", string("The .dotwork to remix, or a skin folder (or its skin.json) to build.")),
                ("inputRev", string("Build only if the input (the .dotwork, or the skin's skin.json) is still at this revision (sha256:...). Missing builds whatever is there.")),
                (
                    "overrides",
                    json!({
                        "type": "object",
                        "description": "What to change: params (by public param id or node/param), slots (text, null to clear, {json}, or {path, mimeType} for a picture in the workspace), roles, scene, states (node to layer to state), seed, targets (\"web,ios,android\"). Missing keeps the bundle's.",
                    }),
                ),
                ("out", string("The new .dotwork, inside the workspace's folders. Never the input.")),
                ("expectedRev", string("Write only over this revision of out (sha256:...), or \"absent\" to only create. Missing replaces whatever is there.")),
            ],
            &["input", "out"],
        ),
        _ => object(vec![], &[]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_command_once_with_a_summary() {
        let all = all();
        assert_eq!(all.len(), 44);
        let names: HashSet<&str> = all.iter().map(|spec| spec.name).collect();
        assert_eq!(names.len(), 44);
        assert!(all.iter().all(|spec| !spec.summary.is_empty()));
        assert!(all.iter().all(|spec| spec.params["type"] == "object"));
        let layerthing: Vec<&str> =
            all.iter().filter(|spec| spec.kind == CommandKind::LayerThing).map(|spec| spec.name).collect();
        assert_eq!(layerthing, LAYERTHING_COMMANDS.to_vec());
    }

    #[test]
    fn flags_and_tool_names_match_layerthing() {
        let close = named("canvas.close").unwrap();
        assert!(close.destructive && !close.read_only);
        assert_eq!(close.tool_name(), "canvas_close");
        assert!(named("dials.get").unwrap().read_only);
        assert!(!named("dials.set").unwrap().read_only);
        assert_eq!(command_for_tool("dials_set").unwrap().name, "dials.set");
        let set = named("dials.set").unwrap().to_json();
        assert_eq!(set["params"]["required"], json!(["canvas", "values"]));
        assert_eq!(set["readOnly"], false);
        let spawn = named("canvas.spawn").unwrap();
        let preset = spawn.params["properties"]["preset"]["description"].as_str().unwrap();
        assert!(preset.starts_with("Size preset: 1:1 1080x1080, "), "{preset}");
    }
}
