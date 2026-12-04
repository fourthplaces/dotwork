import Foundation
import LayerThingEngine

/// Synthetic looks and boards for the model tests. Nothing here reads examples/ or any real board.
@MainActor
enum ModelFixtures {
    /// A look with three number dials (Ink, Size, Grain), a colour dial (Tint) and, when `states` is set,
    /// one state on the default layer that sets Ink.
    static func lookJSON(dials: [String] = ["ink", "size", "grain", "tint"], states: Bool = false) -> String {
        let all: [String: String] = [
            "ink": #"{"id": "ink", "label": "Ink", "type": "number", "min": 0, "max": 10, "default": 5}"#,
            "size": #"{"id": "size", "label": "Size", "type": "number", "min": 0, "max": 10, "default": 5}"#,
            "grain": #"{"id": "grain", "label": "Grain", "type": "number", "min": 0, "max": 10, "default": 5}"#,
            "tint": ##"{"id": "tint", "label": "Tint", "type": "color", "default": "#FF0000"}"##,
        ]
        let list = dials.compactMap { all[$0] }.joined(separator: ", ")
        let stateList = states ? #", "states": [{"id": "on", "values": {"ink": 1}}]"# : ""
        return #"{"name": "Test Look", "outputs": [{"kind": "web", "entry": "index.html"}], "dials": ["# + list + "]" + stateList + "}"
    }

    static func look(dials: [String] = ["ink", "size", "grain", "tint"], states: Bool = false) -> Look {
        try! LookFile.decodeLook(Data(lookJSON(dials: dials, states: states).utf8))
    }

    /// A canvas showing `look` with no board around it.
    static func canvas(id: String = "c1", look: Look = ModelFixtures.look(), dials: [String: JSONValue]? = nil) -> CanvasModel {
        CanvasModel(spec: CanvasSpec(id: id, look: "look", output: .web, size: [100, 100], position: [0, 0], dials: dials),
                    lookFolder: nil, look: look)
    }

    /// An empty untitled board with its own undo manager.
    static func board() -> (BoardModel, UndoManager) {
        let board = BoardModel(board: Board(), fileURL: nil)
        let undo = UndoManager()
        undo.groupsByEvent = false
        board.undoManager = undo
        return (board, undo)
    }

    /// A url canvas spec: it needs no look folder on disk.
    static func webSpec(_ id: String, position: [Double] = [0, 0]) -> CanvasSpec {
        CanvasSpec(id: id, url: "http://localhost:1/", size: [100, 100], position: position)
    }

    /// The same canvas, with an undo manager of its own.
    static func canvasWithUndo(look: Look = ModelFixtures.look(), dials: [String: JSONValue]? = nil) -> (CanvasModel, UndoManager) {
        let canvas = canvas(look: look, dials: dials)
        let undo = UndoManager()
        undo.groupsByEvent = false
        canvas.undoManager = undo
        return (canvas, undo)
    }

    /// Add a look canvas to `board`, its look.json in a fresh temporary folder. Remove the folder after.
    static func addLookCanvas(to board: BoardModel, json: String = lookJSON(), origin: EditOrigin = .designer) throws -> (CanvasModel, URL) {
        let folder = try lookFolder(json)
        let spec = CanvasSpec(id: board.nextCanvasID(), look: folder.path, output: .web, size: [100, 100], position: [0, 0])
        return (board.add(spec, origin: origin), folder)
    }

    /// A fresh folder in the temporary directory with a look.json in it.
    static func lookFolder(_ json: String) throws -> URL {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("lt-model-tests-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try Data(json.utf8).write(to: folder.appendingPathComponent(LookFile.lookName))
        return folder
    }
}
