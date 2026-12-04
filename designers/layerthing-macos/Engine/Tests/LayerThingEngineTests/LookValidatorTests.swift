import Foundation
import Metal
import Testing
@testable import LayerThingEngine

/// The example look from docs/CONTRACT.md.
let contractLook = """
{
  "format": "layerthing.look",
  "version": 1,
  "name": "Flux",
  "about": "Striped riso posters from one winding path.",
  "outputs": [
    { "kind": "web", "entry": "outputs/web/index.html" },
    { "kind": "metal", "entry": "outputs/metal/look.metal", "spices": ["hash", "noise"] }
  ],
  "dials": [
    { "id": "stripes", "label": "Stripes", "type": "number", "min": 2, "max": 80, "step": 1,
      "default": 24, "sweet": [12, 40], "group": "Field" },
    { "id": "ink1", "label": "Ink 1", "type": "color", "default": "#1d3fbb",
      "sweet": ["#1d3fbb", "#ff48b0", "#00a95c"] },
    { "id": "press", "type": "bool", "default": true },
    { "id": "mode", "type": "choice", "options": ["in", "out"], "default": "in" },
    { "id": "seed", "type": "seed", "default": "a1" },
    { "id": "spacing", "type": "number", "min": 0, "max": 1, "default": 0.5, "cost": "rebake" }
  ],
  "inputs": [ { "id": "photo", "kind": "image", "optional": true } ],
  "states": [],
  "transitions": [],
  "presets": ["4:5", "1:1"]
}
"""

func decodeLook(_ json: String) throws -> Look {
    try JSONDecoder().decode(Look.self, from: Data(json.utf8))
}

func look(_ dials: [DialSpec], outputs: [LookOutput] = [LookOutput(kind: .metal, entry: "look.metal")]) -> Look {
    Look(name: "Test", outputs: outputs, dials: dials)
}

@Test func contractExampleHasNoProblems() throws {
    #expect(LookValidator.problems(try decodeLook(contractLook)) == [])
}

@Test func findsDuplicateAndBadIds() {
    let problems = LookValidator.problems(look([
        DialSpec(id: "a", type: .bool, default: true),
        DialSpec(id: "a", type: .bool, default: false),
        DialSpec(id: "my-dial", type: .bool, default: true),
        DialSpec(id: "2fast", type: .bool, default: true),
        DialSpec(id: "", type: .bool, default: true),
        DialSpec(id: "café", type: .bool, default: true),
        DialSpec(id: "half", type: .bool, default: true),
        DialSpec(id: "_ok_9", type: .bool, default: true),
        DialSpec(id: "uint", type: .bool, default: true),
    ]))
    #expect(problems == [
        "Dial id \"a\" is used 2 times; ids must be unique.",
        "Dial id \"my-dial\" isn't a valid identifier: use letters, digits and _, and don't start with a digit.",
        "Dial id \"2fast\" isn't a valid identifier: use letters, digits and _, and don't start with a digit.",
        "Dial id \"\" isn't a valid identifier: use letters, digits and _, and don't start with a digit.",
        "Dial id \"café\" isn't a valid identifier: use letters, digits and _, and don't start with a digit.",
        "Dial id \"half\" is a Metal keyword, so the generated LTDials struct won't compile. Rename it.",
    ])
}

@Test func findsNumberProblems() {
    let problems = LookValidator.problems(look([
        DialSpec(id: "high", type: .number, min: 0, max: 10, default: 12),
        DialSpec(id: "low", type: .number, min: 0, max: 10, default: -1),
        DialSpec(id: "text", type: .number, min: 0, max: 10, default: "5"),
        DialSpec(id: "flipped", type: .number, min: 10, max: 0, default: 5),
        DialSpec(id: "wide", type: .number, min: 0, max: 10, default: 5, sweet: [-2, 12]),
        DialSpec(id: "backwards", type: .number, min: 0, max: 10, default: 5, sweet: [8, 2]),
        DialSpec(id: "few", type: .number, min: 0, max: 10, default: 5, sweet: [3]),
        DialSpec(id: "fine", type: .number, min: 0, max: 1, default: 0.25, sweet: [0.1, 0.9]),
        DialSpec(id: "open", type: .number, default: 1e6),
    ]))
    #expect(problems == [
        "Dial \"high\": default 12 is above max 10.",
        "Dial \"low\": default -1 is below min 0.",
        "Dial \"text\": default \"5\" should be a number.",
        "Dial \"flipped\": min 10 is above max 0.",
        "Dial \"flipped\": default 5 is below min 10.",
        "Dial \"wide\": sweet spot [-2, 12] goes below min 0.",
        "Dial \"wide\": sweet spot [-2, 12] goes past max 10.",
        "Dial \"backwards\": sweet spot [8, 2] runs high to low.",
        "Dial \"few\": sweet should be [low, high], not [3].",
    ])
}

@Test func findsColorBoolChoiceAndSeedProblems() {
    let problems = LookValidator.problems(look([
        DialSpec(id: "ink", type: .color, default: "blue", sweet: ["#ff48b0", "#zzzzzz", "00a95c"]),
        DialSpec(id: "ink2", type: .color, default: "#1d3fbb80"),
        DialSpec(id: "press", type: .bool, default: 1),
        DialSpec(id: "mode", type: .choice, default: "sideways", sweet: ["in", "up"], options: ["in", "out"]),
        DialSpec(id: "mode2", type: .choice, default: 0, options: ["in", "out"]),
        DialSpec(id: "empty", type: .choice, default: "x"),
        DialSpec(id: "seed", type: .seed, default: 7),
    ]))
    #expect(problems == [
        "Dial \"ink\": default \"blue\" isn't a colour; use \"#rrggbb\" or \"#rrggbbaa\".",
        "Dial \"ink\": sweet colour \"#zzzzzz\" isn't a colour; use \"#rrggbb\" or \"#rrggbbaa\".",
        "Dial \"ink\": sweet colour \"00a95c\" isn't a colour; use \"#rrggbb\" or \"#rrggbbaa\".",
        "Dial \"press\": default 1 should be true or false.",
        "Dial \"mode\": default \"sideways\" isn't one of its options (in, out).",
        "Dial \"mode\": sweet option \"up\" isn't one of its options (in, out).",
        "Dial \"mode2\": default 0 should be one of its options (in, out).",
        "Dial \"empty\" is a choice with no options.",
        "Dial \"seed\": default 7 should be a string, like \"a1\".",
    ])
}

@Test func findsOutputProblems() {
    #expect(LookValidator.problems(look([], outputs: [])) == ["The look has no outputs, so no canvas can draw it."])
    #expect(LookValidator.problems(look([], outputs: [LookOutput(kind: .web, entry: " ")]))
        == ["The web output has no entry file."])
}

/// The reserved and macro lists must match what the Metal compiler actually rejects as a struct field.
@Test(.enabled(if: hasGPU, "needs a Metal device"))
func metalReservedWordsReallyBreakTheStruct() throws {
    let device = try #require(MTLCreateSystemDefaultDevice())
    func compiles(_ ids: [String], reading id: String) -> Bool {
        let source = MetalSource.prelude + MetalSource.dialsStruct(ids.map { DialSpec(id: $0, type: .number, default: 0) })
            + "fragment float4 probe(constant LTDials& d [[buffer(0)]]) { return d.\(id); }\n"
        return (try? device.makeLibrary(source: source, options: nil)) != nil
    }
    for word in LookValidator.metalReserved.union(LookValidator.metalMacros).sorted() {
        #expect(!(compiles([word, "x"], reading: "x") && compiles(["x", word], reading: word)),
                "\(word) compiles fine as a field, so it shouldn't be flagged")
    }
    for word in ["uint", "texture", "sampler", "float2", "time", "uv", "seed", "in", "out", "d", "M_PI", "NULL", "DBL_MAX"] {
        #expect(compiles([word, "x"], reading: word) && compiles(["x", word], reading: word), "\(word) should compile as a field")
    }
    // float4 alone, or last, compiles; any dial after it doesn't, so it's flagged.
    #expect(compiles(["x", "float4"], reading: "float4"))
    #expect(!compiles(["float4", "x"], reading: "x"))
}

@Test func findsMetalNamesStepsSizesOutputsAndInputs() throws {
    let look = try LookFile.decodeLook(Data("""
    {
      "name": "More",
      "outputs": [{ "kind": "metal", "entry": "a.metal" }, { "kind": "web", "entry": "index.html" },
                  { "kind": "metal", "entry": "b.metal" }],
      "dials": [
        { "id": "FLT_MAX", "type": "number", "default": 0 },
        { "id": "float4", "type": "number", "default": 0 },
        { "id": "flat", "type": "number", "min": 0, "max": 1, "step": 0, "default": 0 },
        { "id": "back", "type": "number", "min": 0, "max": 1, "step": -0.1, "default": 0 }
      ],
      "inputs": [
        { "id": "photo", "kind": "image" },
        { "id": "slide", "kind": "slider" },
        { "id": "theme", "kind": "choice" },
        { "id": "mood", "kind": "choice", "options": [] },
        { "id": "scroll", "kind": "number", "min": 1, "max": 0 }
      ],
      "sizes": ["4:5", "b5"]
    }
    """.utf8))
    let presets = SizePreset.all.map(\.id).joined(separator: ", ")
    #expect(LookValidator.problems(look) == [
        "Dial id \"FLT_MAX\" is a Metal macro, so the generated LTDials struct won't compile. Rename it.",
        "Dial id \"float4\" is the type of every LTDials field, so the struct won't compile once another dial follows it. Rename it.",
        "Dial \"flat\": step 0 should be above 0.",
        "Dial \"back\": step -0.1 should be above 0.",
        "The look has 2 metal outputs; a canvas only ever uses the first.",
        "Size \"b5\" isn't a size preset; use \(presets).",
        "Input \"slide\" has kind \"slider\"; use image, number, choice, trigger, bool.",
        "Input \"theme\" is a choice with no options.",
        "Input \"mood\" is a choice with no options.",
        "Input \"scroll\": min 1 is above max 0.",
    ])
}

@Test func findsStateProblems() throws {
    let look = try LookFile.decodeLook(Data("""
    {
      "name": "Broken states",
      "outputs": [{ "kind": "metal", "entry": "look.metal" }],
      "dials": [
        { "id": "bloom", "type": "number", "min": 0, "max": 1, "default": 0 },
        { "id": "drift", "type": "number", "min": 0, "max": 1, "default": 0 },
        { "id": "ink", "type": "color", "default": "#000000" },
        { "id": "mode", "type": "choice", "options": ["in", "out"], "default": "in" }
      ],
      "inputs": [
        { "id": "tap", "kind": "trigger" },
        { "id": "theme", "kind": "choice", "options": ["purple", "green"] },
        { "id": "scroll", "kind": "number" }
      ],
      "states": [
        { "id": "closed", "layer": "motion", "values": { "bloom": 0 } },
        { "id": "open", "layer": "motion", "values": { "bloom": 1, "drift": 1, "glow": 1, "mode": "sideways" } },
        { "id": "top", "layer": "scroll", "values": { "drift": 0 } },
        { "id": "loose", "values": { "bloom": 1, "ink": "red" } },
        { "id": "lost", "layer": "nowhere", "values": {} }
      ],
      "transitions": [
        { "from": "closed", "to": "open", "layer": "motion", "when": "tap", "duration": 1, "curve": "boing" },
        { "from": "open", "to": "shut", "layer": "motion", "when": "tapp" },
        { "from": "*", "to": "open", "layer": "motion", "when": "theme == pruple" },
        { "from": "open", "to": "closed", "layer": "motion", "when": "tap == true", "duration": -1 },
        { "from": "top", "to": "closed", "layer": "motion", "when": "two words" },
        { "from": "top", "to": "top", "layer": "scroll", "curve": "spring(0.3)" },
        { "from": "closed", "to": "open", "layer": "ghost" }
      ],
      "layers": [
        { "id": "motion", "dials": ["bloom", "sparkle"], "initial": "top" },
        { "id": "scroll", "dials": ["drift", "bloom"], "initial": "nope",
          "blend": { "input": "tap", "stops": [[0, "top"], [1, "closed"], ["x"]] } }
      ]
    }
    """.utf8))
    #expect(LookValidator.problems(look) == [
        "Layer \"motion\" owns \"sparkle\", which isn't a dial.",
        "Layer \"motion\" starts in \"top\", but that state is on layer \"scroll\".",
        "Dial \"bloom\" is owned by two layers, \"motion\" and \"scroll\"; it can belong to one.",
        "Layer \"scroll\" starts in \"nope\", which isn't a state.",
        "Layer \"scroll\" blends on input \"tap\", which is a trigger, not a number.",
        "Layer \"scroll\" has a blend stop at 1 for \"closed\", but that state is on layer \"motion\".",
        "Layer \"scroll\" has a blend stop [\"x\"]; use [position, \"state\"].",
        "State \"open\" is on layer \"motion\" but sets \"drift\", which layer \"scroll\" owns.",
        "State \"open\" sets \"glow\", which isn't a dial.",
        "State \"open\" is on layer \"motion\" but sets \"mode\", which that layer doesn't own.",
        "State \"open\" sets \"mode\" to \"sideways\", which isn't one of its options (in, out).",
        "State \"loose\" has no layer but sets \"bloom\", which layer \"motion\" owns.",
        "State \"loose\" sets \"ink\" to \"red\", which isn't a \"#rrggbb\" or \"#rrggbbaa\" colour.",
        "State \"lost\" is on layer \"nowhere\", which isn't declared in layers.",
        "Transition from \"closed\" to \"open\" has curve \"boing\"; use linear, easeIn, easeOut, easeInOut, cubic(x1, y1, x2, y2) or spring(bounce).",
        "Transition from \"open\" to \"shut\": there's no state \"shut\".",
        "Transition from \"open\" to \"shut\" waits on input \"tapp\", which isn't declared in inputs.",
        "Transition from \"*\" to \"open\" compares \"theme\" with \"pruple\", which isn't one of its options (purple, green).",
        "Transition from \"open\" to \"closed\" has a negative duration.",
        "Transition from \"open\" to \"closed\" compares trigger \"tap\"; a trigger only fires, so use when \"tap\".",
        "Transition from \"top\" to \"closed\" is on layer \"motion\", but state \"top\" is on layer \"scroll\".",
        "Transition from \"top\" to \"closed\" has when \"two words\", which can't be read; use an input id, or a comparison like \"theme == purple\".",
        "Transition from \"top\" to \"top\" is on layer \"scroll\", which follows a blend, so it never runs.",
        "Transition from \"closed\" to \"open\" is on layer \"ghost\", which isn't declared in layers.",
    ])
}

@Test func findsDuplicateStateModelIds() throws {
    let look = try LookFile.decodeLook(Data("""
    {
      "name": "Twice", "outputs": [{ "kind": "web", "entry": "index.html" }],
      "dials": [{ "id": "a", "type": "number", "default": 0 }],
      "inputs": [{ "id": "tap", "kind": "trigger" }, { "id": "tap", "kind": "trigger" }],
      "states": [{ "id": "s", "values": {} }, { "id": "s", "values": {} }],
      "layers": [{ "id": "l", "dials": [] }, { "id": "l", "dials": [] }]
    }
    """.utf8))
    #expect(LookValidator.problems(look) == [
        "Input id \"tap\" is used 2 times; ids must be unique.",
        "Layer id \"l\" is used 2 times; ids must be unique.",
        "State id \"s\" is used 2 times; ids must be unique.",
    ])
}

@Test func findsGraphProblems() throws {
    let look = try decodeLook(contractLook)
    let graph = GraphSpec(nodes: [
        .init(id: "field", title: "Field", dials: ["stripes", "seed", "glow"]),
        .init(id: "inks", title: "Inks", dials: ["ink1", "seed", "ink1"], position: [10]),
        .init(id: "inks", title: "Inks again"),
    ], wires: [
        .init(from: "field", to: "print"),
        .init(from: "ghost", to: "ghost"),
        .init(from: "field", to: "inks"),
    ])
    #expect(LookValidator.graphProblems(graph, look: look) == [
        "Graph node id \"inks\" is used 2 times; ids must be unique.",
        "Graph node \"field\" shows \"glow\", which isn't a dial.",
        "Dial \"seed\" is on two graph nodes, \"field\" and \"inks\"; it can be on one.",
        "Graph node \"inks\" has position [10]; use [x, y].",
        "Graph wire from \"field\" to \"print\": there's no node \"print\".",
        "Graph wire from \"ghost\" to \"ghost\": there's no node \"ghost\".",
    ])
    #expect(LookValidator.problems(look, graph: nil) == LookValidator.problems(look))
    #expect(LookValidator.problems(look, graph: graph).count == 6)
}

@Test func curveNamesParseOrNot() {
    #expect(StateMachine.Curve.parse("") == .linear)
    #expect(StateMachine.Curve.parse("linear") == .linear)
    #expect(StateMachine.Curve.parse("ease In") == .cubic(0.42, 0, 1, 1))
    #expect(StateMachine.Curve.parse("cubic(0.2, 0, 0.2, 1)") == .cubic(0.2, 0, 0.2, 1))
    #expect(StateMachine.Curve.parse("spring(0.3)") == .spring(bounce: 0.3))
    #expect(StateMachine.Curve.parse("boing") == nil)
    #expect(StateMachine.Curve.parse("cubic(1, 2)") == nil)
    #expect(StateMachine.Curve("boing") == .linear)
}
