#if DEBUG
import Foundation
import LayerThingEngine

/// A board with one canvas whose look covers every dial type, inputs, states and a node view,
/// for previews.
enum DialPanelSample {
    static func board(status: CanvasModel.Status = .ready, selected: Bool = true) -> BoardModel {
        let look = try! JSONDecoder().decode(Look.self, from: Data(lookJSON.utf8))
        let spec = CanvasSpec(id: "c1", look: ".", output: .metal, size: [1080, 1350], position: [0, 0],
                              dials: ["stripes": 30], locked: ["ink1"])
        let canvas = CanvasModel(spec: spec, lookFolder: nil, look: look)
        canvas.status = status
        canvas.graph = graph
        let board = BoardModel(board: Board(), fileURL: nil)
        board.canvases = [canvas]
        board.selectedID = selected ? canvas.id : nil
        return board
    }

    static let graph = GraphSpec(
        nodes: [
            .init(id: "field", title: "Field", note: "Stripes along one winding path.",
                  dials: ["stripes", "angle", "spacing", "mode"]),
            .init(id: "inks", title: "Inks", dials: ["ink1", "ink2", "blend"]),
            .init(id: "print", title: "Print", dials: ["press", "dither", "seed", "bloom"]),
            .init(id: "canvas", title: "Canvas"),
        ],
        wires: [
            .init(from: "field", to: "print", label: "stripes"),
            .init(from: "inks", to: "print", label: "inks"),
            .init(from: "print", to: "canvas"),
        ])

    private static let lookJSON = """
    {
      "format": "layerthing.look", "version": 1, "name": "Flux",
      "about": "Striped riso posters from one winding path.",
      "outputs": [ { "kind": "metal", "entry": "outputs/metal/look.metal", "spices": ["hash", "noise"] } ],
      "dials": [
        { "id": "stripes", "label": "Stripes", "type": "number", "min": 2, "max": 80, "step": 1,
          "default": 24, "sweet": [12, 40], "group": "Field" },
        { "id": "angle", "label": "Angle", "type": "number", "min": 0, "max": 360, "default": 30,
          "sweet": [15, 75], "group": "Field" },
        { "id": "spacing", "label": "Spacing", "type": "number", "min": 0, "max": 1, "step": 0.01,
          "default": 0.5, "group": "Field", "cost": "rebake" },
        { "id": "mode", "label": "Mode", "type": "choice", "options": ["in", "out"], "default": "in", "group": "Field" },
        { "id": "ink1", "label": "Ink 1", "type": "color", "default": "#1d3fbb",
          "sweet": ["#1d3fbb", "#ff48b0", "#00a95c"], "group": "Ink" },
        { "id": "ink2", "label": "Ink 2", "type": "color", "default": "#ff48b0cc", "group": "Ink" },
        { "id": "blend", "label": "Blend", "type": "choice", "default": "multiply",
          "options": ["multiply", "screen", "overlay", "darken", "lighten", "difference"], "group": "Ink" },
        { "id": "press", "label": "Press", "type": "bool", "default": true },
        { "id": "dither", "label": "Dither", "type": "choice", "default": "ordered",
          "options": ["none", "ordered", "blue noise", "diffusion"], "sweet": ["ordered", "diffusion"] },
        { "id": "seed", "label": "Seed", "type": "seed", "default": "a1" },
        { "id": "bloom", "label": "Bloom", "type": "number", "min": 0, "max": 1, "default": 0 },
        { "id": "drift", "type": "number", "min": 0, "max": 1, "default": 0, "hidden": true },
        { "id": "debug", "type": "bool", "default": false, "hidden": true }
      ],
      "inputs": [
        { "id": "tap", "kind": "trigger" },
        { "id": "scroll", "kind": "number" },
        { "id": "theme", "kind": "choice", "options": ["day", "night"] },
        { "id": "hover", "kind": "bool" }
      ],
      "states": [
        { "id": "closed", "layer": "motion", "values": { "bloom": 0 } },
        { "id": "open", "layer": "motion", "values": { "bloom": 1 } },
        { "id": "top", "layer": "scroll", "values": { "drift": 0 } },
        { "id": "bottom", "layer": "scroll", "values": { "drift": 1 } }
      ],
      "transitions": [
        { "from": "closed", "to": "open", "layer": "motion", "when": "tap", "duration": 1.2, "curve": "easeInOut" },
        { "from": "open", "to": "closed", "layer": "motion", "when": "tap", "duration": 0.8, "curve": "easeInOut" }
      ],
      "layers": [
        { "id": "motion", "dials": ["bloom"], "initial": "closed" },
        { "id": "scroll", "dials": ["drift"], "blend": { "input": "scroll", "stops": [[0, "top"], [1, "bottom"]] } }
      ]
    }
    """
}
#endif
