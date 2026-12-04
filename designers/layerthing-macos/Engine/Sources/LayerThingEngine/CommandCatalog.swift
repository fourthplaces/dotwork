import Foundation

/// The one list of commands, with a summary and a JSON schema for each one's params.
/// The CLI and MCP read it. See the command table in docs/CONTRACT.md.
/// Summaries are written for Claude: what the command does and what it returns.
public enum CommandCatalog {
    public static let all: [CommandSpec] = CommandName.allCases.map { spec(for: $0) }

    public static func spec(for name: CommandName) -> CommandSpec {
        CommandSpec(name: name.rawValue, summary: summary(name), params: params(name),
                    readOnly: readOnly.contains(name), destructive: name == .canvasClose)
    }

    /// Commands that change nothing: they only read the app or a look folder.
    static let readOnly: Set<CommandName> = [
        .appStatus, .appCommands, .boardList, .pageList, .canvasLogs, .dialsGet, .graphGet, .statesGet, .activityList, .lookCheck,
    ]

    public static func named(_ name: String) -> CommandSpec? {
        CommandName(rawValue: name).map(spec(for:))
    }

    /// MCP tool names can't hold dots: `dials.set` becomes `dials_set`.
    public static func toolName(_ name: CommandName) -> String {
        toolName(name.rawValue)
    }

    public static func toolName(_ command: String) -> String {
        command.replacingOccurrences(of: ".", with: "_")
    }

    public static func command(forTool tool: String) -> CommandName? {
        CommandName.allCases.first { toolName($0) == tool }
    }

    static func summary(_ name: CommandName) -> String {
        switch name {
        case .appStatus:
            "Show what LayerThing has open: boards, their canvases with each one's status, and errors such as shader compile failures."
        case .appCommands:
            "List the commands this running LayerThing answers, with their params, as the catalog."
        case .boardOpen:
            "Open a board file (.layerthing) in LayerThing and return a summary of it and its canvases."
        case .boardSave:
            "Save a board to its file now and return the file's path."
        case .boardList:
            "List a board's pages and its canvases with id, title, page, look, output, size, position, status and whether each is selected. Only the showing page's canvases are drawn."
        case .pageList:
            "List a board's pages (id, name, how many canvases, which one is showing). A page is a named group of canvases; one shows at a time."
        case .pageAdd:
            "Add a page to a board and return its id. With show, switch the designer's view to it; by default their view stays where it is."
        case .pageShow:
            "Show a page, so its canvases are drawn and can be screenshot. This changes what the designer sees, so only do it when they asked or when you need a screenshot from that page."
        case .pageRename:
            "Rename a page. The designer can undo it."
        case .canvasSpawn:
            "Add a canvas to a board, showing a look folder or a URL. Returns the new canvas id, its board, its status, and whether it was selected; unselected canvases show the designer a New mark. With wait, returns once it's ready or failed."
        case .canvasClose:
            "Close a canvas, removing it from its board. The designer can undo it."
        case .canvasMove:
            "Move a canvas so its top-left corner sits at a board position, or to another page, or both."
        case .canvasResize:
            "Change a canvas's size in pixels, by preset or exact size."
        case .canvasSelect:
            "Select a canvas so the dial panel shows it to the designer. This moves their focus, so only do it when they asked to see that canvas."
        case .canvasScreenshot:
            "Save a canvas's own pixels as a lossless PNG and return its path. Use it to see what a look draws. The canvas must be on the showing page."
        case .canvasReload:
            "Reload a canvas from disk, picking up edits to its look.json and output code. Returns its status (loading, ready or failed, with the error); with wait, returns once it's ready or failed."
        case .canvasLogs:
            "Get a canvas's recent page log lines (what the page sent to layerthing.log, and load errors), oldest first. The text is the page's own, not LayerThing's."
        case .dialsGet:
            "Get a canvas's dial specs (type, range, sweet spot, options, group), current values, locked dials, and the dials a state is setting right now (driven) with what shows instead (rendered)."
        case .dialsSet:
            "Set some of a canvas's dials and return the values after clamping each to its range. A value of the wrong type is refused. Dials the designer is dragging right now come back under deferred and apply when they let go; dials a state is setting right now come back under driven, and the new value shows once the state lets go."
        case .dialsRoll:
            "Randomize dials within their sweet spots and return the new values. With no dials named, rolls the live, visible dials that aren't locked, held by the designer, or set by a state right now; those come back under skipped with the reason."
        case .dialsReset:
            "Reset dials to the look's defaults and return the values. With no dials named, locked dials are left alone; locked and held dials come back under skipped with the reason."
        case .dialsLock:
            "Lock or unlock dials. Locked dials keep their value when the designer or Claude rolls, and when either resets all dials. Returns the canvas's locked dials."
        case .graphGet:
            "Get a canvas's node view: nodes with their dials' specs and current values, and the wires between them."
        case .statesGet:
            "Get a canvas's inputs with their values, its states, and each layer's current state and progress."
        case .inputsSet:
            "Set some of a canvas's inputs (numbers, choices, bools) and return the inputs and each layer's status after the change."
        case .inputsTrigger:
            "Fire a trigger input (a tap) on a canvas. Returns fired (false when no transition answered it) and each layer's status after it."
        case .activityList:
            "List what changed on a board, oldest first: who (designer or claude) changed which canvas and how, plus file changes and failures. Pass the returned cursor as since to get only what's new."
        case .lookCheck:
            "Check a look folder without loading it on a canvas: whether look.json and graph.json read, the problems the validator finds, and keys LayerThing ignores (often a misspelling)."
        }
    }

    static func params(_ name: CommandName) -> JSONValue {
        switch name {
        case .appStatus, .appCommands:
            object([:])
        case .boardOpen:
            object(["path": string("Path to a .layerthing board file.")], required: ["path"])
        case .boardSave:
            object(["board": board])
        case .boardList, .pageList:
            object(["board": board])
        case .pageAdd:
            object([
                "name": string("The page's name. Missing means \"Page 2\", \"Page 3\" and so on."),
                "show": ["type": "boolean", "description": "Switch the designer's view to the new page. Defaults to false."],
                "board": board,
            ])
        case .pageShow:
            object(["page": page, "board": board], required: ["page"])
        case .pageRename:
            object(["page": page, "name": string("The new name."), "board": board], required: ["page", "name"])
        case .canvasSpawn:
            object([
                "look": string("Look folder, absolute or relative to the board file. Give look or url."),
                "url": string("Any URL, such as a running dev server, for a plain web canvas. Give look or url."),
                "output": [
                    "type": "string",
                    "enum": .array(OutputKind.allCases.map { .string($0.rawValue) }),
                    "description": "Which of the look's outputs to draw. Defaults to its first.",
                ],
                "preset": preset,
                "size": pair("Size in pixels, [width, height]. Give preset or size; preset wins."),
                "position": pair("Top-left corner on the board, [x, y], in board units (1 unit = 1 canvas pixel)."),
                "dials": [
                    "type": "object",
                    "description": "Starting dial values, by dial id, where they differ from the look's defaults. A value of the wrong type is refused.",
                ],
                "select": [
                    "type": "boolean",
                    "description": "Select the new canvas and bring it into view. Defaults to false while the designer has another canvas selected, so their fiddling isn't interrupted; the canvas is marked as new from Claude instead.",
                ],
                "page": string("Page id or name to add the canvas to. Missing means the showing page. A canvas on a page that isn't showing loads when the page is shown."),
                "board": board,
                "wait": wait,
            ])
        case .canvasClose, .canvasSelect, .dialsGet, .graphGet, .statesGet:
            onCanvas([:])
        case .canvasReload:
            onCanvas(["wait": wait])
        case .canvasLogs:
            onCanvas([
                "level": string("Only lines at this level, such as \"error\". Missing means every level."),
                "limit": [
                    "type": "integer",
                    "minimum": 1,
                    "description": "Most recent lines to return. Defaults to 50; the app keeps the last 100.",
                ],
            ])
        case .canvasMove:
            onCanvas([
                "position": pair("New top-left corner on the board, [x, y], in board units. Give position or page."),
                "page": string("Page id or name to move the canvas to."),
            ])
        case .canvasResize:
            onCanvas([
                "preset": preset,
                "size": pair("New size in pixels, [width, height]. Give preset or size."),
            ])
        case .canvasScreenshot:
            onCanvas([
                "path": string("Where to write the PNG; must end in .png and may only replace a PNG. Defaults to a file the app picks, keeping the newest 20 per canvas."),
            ])
        case .dialsSet:
            onCanvas([
                "values": [
                    "type": "object",
                    "description": """
                    New values by dial id: a number for number dials, "#rrggbb" or "#rrggbbaa" for colours, \
                    true or false for bools, one of the options for choices, a string or whole number for seeds. \
                    Numbers outside a dial's range are clamped; a value of the wrong type is refused.
                    """,
                ],
            ], required: ["values"])
        case .dialsRoll:
            onCanvas([
                "dials": ids("""
                Dial ids to roll. Missing means every live, visible dial that isn't locked, held by the designer, or set by a \
                state right now. Named dials roll even when hidden, rebake or driven; locked and held ones never do.
                """),
            ])
        case .dialsReset:
            onCanvas([
                "dials": ids("Dial ids to reset. Missing means every dial that isn't locked; named locked dials are reset too."),
            ])
        case .dialsLock:
            onCanvas([
                "dials": ids("Dial ids to lock or unlock."),
                "locked": ["type": "boolean", "description": "true to lock, false to unlock."],
            ], required: ["dials", "locked"])
        case .inputsSet:
            onCanvas([
                "values": [
                    "type": "object",
                    "description": """
                    New values by input id: a number for number inputs (0 to 1 unless the look says otherwise), \
                    one of the options for choices, true or false for bools. Fire triggers with inputs.trigger.
                    """,
                ],
            ], required: ["values"])
        case .inputsTrigger:
            onCanvas([
                "input": string("Id of a trigger input, as listed by states.get (for example \"tap\")."),
            ], required: ["input"])
        case .activityList:
            object([
                "board": board,
                "since": string("The cursor from an earlier activity.list. Missing means everything still listed (the last 500 changes)."),
            ])
        case .lookCheck:
            object(["path": string("Absolute path to a look folder, or to its look.json.")], required: ["path"])
        }
    }

    // MARK: Schema pieces

    static let canvas = string("Canvas id, as listed by board.list (for example \"c1\").")
    static let page = string("Page id or name, as listed by page.list (for example \"p2\").")
    static let board = string("Board name, file name or path, as app.status lists them. Needed when several boards are open.")
    static let wait: JSONValue = [
        "type": "boolean",
        "description": "Return once the canvas is ready or failed, or after 10 s, instead of right away.",
    ]
    static let preset: JSONValue = [
        "type": "string",
        "enum": .array(SizePreset.all.map { .string($0.id) }),
        "description": .string("Size preset: " + SizePreset.all
            .map { "\($0.id) \(Int($0.width))x\(Int($0.height))" }
            .joined(separator: ", ") + "."),
    ]

    /// A command on one canvas: `canvas`, the optional `board`, and the command's own params.
    static func onCanvas(_ properties: [String: JSONValue], required: [String] = []) -> JSONValue {
        object(properties.merging(["canvas": canvas, "board": board]) { own, _ in own }, required: ["canvas"] + required)
    }

    static func object(_ properties: [String: JSONValue], required: [String] = []) -> JSONValue {
        ["type": "object", "properties": .object(properties), "required": .array(required.map { .string($0) })]
    }

    static func string(_ description: String) -> JSONValue {
        ["type": "string", "description": .string(description)]
    }

    static func pair(_ description: String) -> JSONValue {
        ["type": "array", "items": ["type": "number"], "minItems": 2, "maxItems": 2, "description": .string(description)]
    }

    static func ids(_ description: String) -> JSONValue {
        ["type": "array", "items": ["type": "string"], "description": .string(description)]
    }
}
