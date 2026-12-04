import Foundation

/// Every command with a one-line summary and a JSON schema for its params. The CLI lists it, MCP turns
/// each entry into a tool, and the app answers `app.commands` with it. It must match the command table
/// in docs/CONTRACT.md.
public enum CommandCatalog {
    /// One entry per `CommandName`, in the same order.
    public static let all: [CommandSpec] = CommandName.allCases.map(entry)

    /// Commands that change nothing.
    public static let readOnly: Set<CommandName> = [
        .appStatus, .appCommands, .boardList, .pageList, .canvasLogs, .dialsGet, .graphGet, .statesGet, .activityList, .lookCheck,
    ]

    /// Commands that remove something.
    static let destructive: Set<CommandName> = [.canvasClose]

    public static func spec(for command: CommandName) -> CommandSpec {
        all.first { $0.name == command.rawValue } ?? entry(command)
    }

    /// The entry with this wire name, or nil.
    public static func named(_ name: String) -> CommandSpec? {
        all.first { $0.name == name }
    }

    /// The MCP tool name: dots become underscores (`dials.set` is `dials_set`).
    public static func toolName(_ command: CommandName) -> String { toolName(command.rawValue) }

    public static func toolName(_ name: String) -> String { name.replacingOccurrences(of: ".", with: "_") }

    /// The command a tool name stands for. A name with dots in it isn't a tool name.
    public static func command(forTool tool: String) -> CommandName? {
        CommandName.allCases.first { toolName($0) == tool }
    }

    // MARK: - Entries

    private static func entry(_ command: CommandName) -> CommandSpec {
        let (summary, params) = describe(command)
        return CommandSpec(name: command.rawValue, summary: summary, params: params,
                           readOnly: readOnly.contains(command), destructive: destructive.contains(command))
    }

    private static func describe(_ command: CommandName) -> (String, JSONValue) {
        switch command {
        case .appStatus:
            return ("The open boards, each canvas with its status, and every error showing now.", schema())
        case .appCommands:
            return ("This app's command catalog: each command's summary, params schema and hints.", schema())
        case .boardOpen:
            return ("Open a board file in a new tab, or bring it forward if it's open.",
                    schema(["path": text("Path to a .layerthing board file.")], required: ["path"]))
        case .boardSave:
            return ("Save a board to its file.", schema(["board": board]))
        case .boardList:
            return ("A board's pages and canvases: id, title, page, look, output, size, position, status, selected.",
                    schema(["board": board]))
        case .pageList:
            return ("A board's pages: id, name, how many canvases, and which page is showing.", schema(["board": board]))
        case .pageAdd:
            return ("Add a page to a board.", schema([
                "name": text("The page's name. Default: the next \"Page N\"."),
                "show": flag("Switch the designer's view to the new page. Defaults to false."),
                "board": board,
            ]))
        case .pageShow:
            return ("Show a page of a board.", schema(["page": page("The page to show."), "board": board], required: ["page"]))
        case .pageRename:
            return ("Rename a page.", schema([
                "page": page("The page to rename."),
                "name": text("Its new name."),
                "board": board,
            ], required: ["page", "name"]))
        case .canvasSpawn:
            return ("Add a canvas showing a look or a web page; give look or url.", schema([
                "look": text("A look folder. A relative path is from the board file's folder."),
                "url": text("A web page to show instead of a look."),
                "output": choice("Which of the look's outputs to draw. Default: its first.", OutputKind.allCases.map(\.rawValue)),
                "preset": preset,
                "size": pair("[width, height] in canvas pixels. Default: the look's first size preset."),
                "position": pair("[x, y] of the top-left corner in board units. Default: beside the other canvases."),
                "dials": object("Starting dial values by id. A value of the wrong type is refused and nothing is added."),
                "page": page("The page to put it on. Default: the page showing."),
                "select": flag("Select the new canvas and bring it into view. Defaults to false while the designer has another canvas selected, so their fiddling isn't interrupted; the canvas is marked as new from Claude instead."),
                "wait": flag("Answer once the canvas is ready or failed, or after 10 s."),
                "board": board,
            ]))
        case .canvasClose:
            return ("Close a canvas, removing it from its board.", onCanvas())
        case .canvasMove:
            return ("Move a canvas to a position, a page, or both.", onCanvas([
                "position": pair("[x, y] of the top-left corner in board units."),
                "page": page("The page to move it to."),
            ]))
        case .canvasResize:
            return ("Resize a canvas to a size preset or to pixels.", onCanvas([
                "preset": preset,
                "size": pair("[width, height] in canvas pixels."),
            ]))
        case .canvasSelect:
            return ("Select a canvas, so its dials show in the Dials pane.", onCanvas())
        case .canvasScreenshot:
            return ("Write a lossless PNG of a canvas's own pixels and answer with its path.", onCanvas([
                "path": text("Where to write it; must end in .png and may only replace a PNG. Default: the app's screenshots folder."),
            ]))
        case .canvasReload:
            return ("Reload a canvas, starting its clock over.", onCanvas([
                "wait": flag("Answer once the canvas is ready or failed, or after 10 s."),
            ]))
        case .canvasLogs:
            return ("What a canvas's page logged and the app's notes about it, oldest first.", onCanvas([
                "level": text("Only lines at this level, such as \"error\". Missing means every level."),
                "limit": count("Most recent lines to return. Defaults to 50; the app keeps the last 100.", minimum: 1),
            ]))
        case .dialsGet:
            return ("A canvas's dial specs, base values, locked dials, driven dials and the values it draws with.", onCanvas())
        case .dialsSet:
            return ("Set dial values on a canvas; numbers are clamped, values of the wrong type refused.", onCanvas([
                "values": object("Dial values by id, like {\"stripes\": 30, \"ink1\": \"#ff48b0\"}."),
            ], required: ["values"]))
        case .dialsRoll:
            return ("Roll dials to new values in their sweet spots.", onCanvas([
                "dials": ids("Dial ids to roll. Default: every live, visible dial that isn't locked, held or driven."),
            ]))
        case .dialsReset:
            return ("Reset dials to the look's defaults.", onCanvas([
                "dials": ids("Dial ids to reset, locked ones included. Default: every dial that isn't locked."),
            ]))
        case .dialsLock:
            return ("Lock or unlock dials, so a roll and a reset leave them alone.", onCanvas([
                "dials": ids("Dial ids to lock or unlock."),
                "locked": flag("true locks them, false unlocks them."),
            ], required: ["dials", "locked"]))
        case .graphGet:
            return ("A canvas's node view: nodes with their dial specs and values, and wires.", onCanvas())
        case .statesGet:
            return ("A canvas's inputs with their values, its states, and each layer's state and progress.", onCanvas())
        case .inputsSet:
            return ("Set input values on a canvas, which can start transitions.", onCanvas([
                "values": object("Input values by id: numbers, choices and bools."),
            ], required: ["values"]))
        case .inputsTrigger:
            return ("Fire a trigger input on a canvas.", onCanvas([
                "input": text("The trigger input's id."),
            ], required: ["input"]))
        case .activityList:
            return ("What changed on a board and who changed it, oldest first.", schema([
                "board": board,
                "since": text("The cursor from an earlier activity.list. Missing means everything still listed (the last 500 changes)."),
            ]))
        case .lookCheck:
            return ("Check a look folder without opening it: decode errors, problems and unknown keys.", schema([
                "path": text("A look folder, or its look.json."),
            ], required: ["path"]))
        }
    }

    // MARK: - Schema pieces

    private static func schema(_ properties: [String: JSONValue] = [:], required: [String] = []) -> JSONValue {
        ["type": "object", "properties": .object(properties), "required": .array(required.map(JSONValue.string))]
    }

    /// A command on one canvas: `canvas` is required, `board` isn't.
    private static func onCanvas(_ more: [String: JSONValue] = [:], required: [String] = []) -> JSONValue {
        var properties = more
        properties["canvas"] = text("The canvas id, as board.list shows it.")
        properties["board"] = board
        return schema(properties, required: ["canvas"] + required)
    }

    private static let board = text("The board: its name, file name or path, as app.status lists them. Needed when several boards are open.")

    private static let preset = choice("A size preset id.", SizePreset.all.map(\.id))

    private static func text(_ description: String) -> JSONValue {
        ["type": "string", "description": .string(description)]
    }

    private static func page(_ description: String) -> JSONValue {
        text(description + " A page id or name.")
    }

    private static func flag(_ description: String) -> JSONValue {
        ["type": "boolean", "description": .string(description)]
    }

    private static func count(_ description: String, minimum: Int = 0) -> JSONValue {
        ["type": "integer", "description": .string(description), "minimum": .number(Double(minimum))]
    }

    private static func object(_ description: String) -> JSONValue {
        ["type": "object", "description": .string(description)]
    }

    private static func choice(_ description: String, _ options: [String]) -> JSONValue {
        ["type": "string", "description": .string(description), "enum": .array(options.map(JSONValue.string))]
    }

    private static func pair(_ description: String) -> JSONValue {
        ["type": "array", "description": .string(description), "items": ["type": "number"], "minItems": 2, "maxItems": 2]
    }

    private static func ids(_ description: String) -> JSONValue {
        ["type": "array", "description": .string(description), "items": ["type": "string"]]
    }
}
