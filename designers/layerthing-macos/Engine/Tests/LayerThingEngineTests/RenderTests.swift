import Foundation
import Testing
@testable import LayerThingEngine

// `Render` and `layerthing render` on small synthetic looks whose pixels can be worked out by hand.
// The draw path is the app's (MetalCanvasHost.snapshot): same source, target format, clear colour,
// triangle and packing, so these numbers are what a screenshot of the same canvas holds.

/// A Metal look in a temporary folder. `states` adds a layer `motion` that moves `amount` from
/// 0.2 (`lo`) to 0.6 (`hi`) in one second as the look starts, and a blend layer `scroll` that moves
/// `tint` from 0.2 (`top`) to 0.6 (`bottom`) along the number input `s`.
func renderFixture(fragment: String, states: Bool = false) throws -> LookFixture {
    let fixture = LookFixture()
    var look: [String: JSONValue] = [
        "name": "Probe",
        "outputs": [["kind": "metal", "entry": "outputs/metal/look.metal"]],
        "dials": [
            ["id": "ink", "type": "color", "default": "#ff8000"],
            ["id": "amount", "type": "number", "min": 0, "max": 1, "default": 0.2],
            ["id": "flag", "type": "bool", "default": true],
            ["id": "mode", "type": "choice", "options": ["a", "b", "c"], "default": "c"],
            ["id": "tint", "type": "number", "min": 0, "max": 1, "default": 0],
        ],
        "presets": ["og"],
    ]
    if states {
        look["inputs"] = [["id": "s", "kind": "number"]]
        look["states"] = [
            ["id": "lo", "layer": "motion", "values": ["amount": 0.2]],
            ["id": "hi", "layer": "motion", "values": ["amount": 0.6]],
            ["id": "top", "layer": "scroll", "values": ["tint": 0.2]],
            ["id": "bottom", "layer": "scroll", "values": ["tint": 0.6]],
        ]
        look["transitions"] = [["from": "lo", "to": "hi", "layer": "motion", "duration": 1, "curve": "linear"]]
        look["layers"] = [
            ["id": "motion", "dials": ["amount"], "initial": "lo"],
            ["id": "scroll", "dials": ["tint"], "blend": ["input": "s", "stops": [[0, "top"], [1, "bottom"]]]],
        ]
    }
    let data = try JSONEncoder().encode(JSONValue.object(look))
    try fixture.write(String(decoding: data, as: UTF8.self), to: "look.json", in: fixture.folder)
    try fixture.write(fragment, to: "outputs/metal/look.metal", in: fixture.folder)
    return fixture
}

/// Left half: the ink colour. Right half: amount in red, flag in green, mode's index × 0.2 in blue.
let packingFragment = """
fragment float4 look_main(LTVertexOut in [[stage_in]], constant LTFrame& frame [[buffer(0)]],
                          constant LTDials& d [[buffer(1)]]) {
    if (in.uv.x < 0.5) return float4(d.ink.rgb, 1);
    return float4(d.amount.x, d.flag.x, d.mode.x * 0.2, 1);
}
"""

/// time / 10 in red, seconds / 10 in green, blue full when the size is 32 x 16.
let frameFragment = """
fragment float4 look_main(LTVertexOut in [[stage_in]], constant LTFrame& frame [[buffer(0)]],
                          constant LTDials& d [[buffer(1)]]) {
    return float4(frame.time / 10, frame.seconds / 10, all(frame.size == float2(32, 16)) ? 1 : 0, 1);
}
"""

/// amount in red, tint in green.
let statesFragment = """
fragment float4 look_main(LTVertexOut in [[stage_in]], constant LTFrame& frame [[buffer(0)]],
                          constant LTDials& d [[buffer(1)]]) {
    return float4(d.amount.x, d.tint.x, 0, 1);
}
"""

@Test(.enabled(if: hasGPU, "needs a Metal device"))
func renderPacksDialsAsTheContractSays() throws {
    let fixture = try renderFixture(fragment: packingFragment)
    defer { fixture.cleanUp() }
    let picture = try Render.look(folder: fixture.folder, spices: nil, request: Render.Request(width: 8, height: 4))
    #expect(picture.width == 8 && picture.height == 4 && picture.bgra.count == 8 * 4 * 4)
    let left = picture.pixel(0, 0), right = picture.pixel(7, 3)
    #expect([left.r, left.g, left.b] == [255, 128, 0])
    #expect([right.r, right.g, right.b] == [51, 255, 102])

    let changed = try Render.look(folder: fixture.folder, spices: nil, request: Render.Request(
        width: 8, height: 4, dials: ["ink": "#0000ff", "amount": 0.6, "flag": false, "mode": "a"]))
    let l2 = changed.pixel(0, 0), r2 = changed.pixel(7, 0)
    #expect([l2.r, l2.g, l2.b] == [0, 0, 255])
    #expect([r2.r, r2.g, r2.b] == [153, 0, 0])
}

@Test(.enabled(if: hasGPU, "needs a Metal device"))
func renderFillsTheFrameWithSizeAndTime() throws {
    let fixture = try renderFixture(fragment: frameFragment)
    defer { fixture.cleanUp() }
    let picture = try Render.look(folder: fixture.folder, spices: nil, request: Render.Request(width: 32, height: 16, time: 2))
    let p = picture.pixel(5, 5)
    #expect([p.r, p.g, p.b] == [51, 51, 255])
    // With no states and no time given, the clock reads 0.
    let still = try Render.look(folder: fixture.folder, spices: nil, request: Render.Request(width: 32, height: 16))
    #expect(still.pixel(0, 0).r == 0)
}

@Test func renderRefusesDialsTheLookDoesNotTake() throws {
    let fixture = try renderFixture(fragment: packingFragment)
    defer { fixture.cleanUp() }
    let look = try LookFile.loadLook(folder: fixture.folder)
    #expect(throws: CommandError("Probe has no dial \"nope\". Its dials: ink, amount, flag, mode, tint.")) {
        try Render.values(look: look, request: Render.Request(width: 1, height: 1, dials: ["nope": 1]))
    }
    #expect(throws: CommandError("amount takes a number.")) {
        try Render.values(look: look, request: Render.Request(width: 1, height: 1, dials: ["amount": "lots"]))
    }
    #expect(throws: CommandError("Probe has no states.")) {
        try Render.values(look: look, request: Render.Request(width: 1, height: 1, state: "lo"))
    }
    // Out of range is clamped, as on a canvas.
    #expect(try Render.values(look: look, request: Render.Request(width: 1, height: 1, dials: ["amount": 7])).values["amount"] == 1)
}

@Test func renderStatesStartWhereAsked() throws {
    let fixture = try renderFixture(fragment: statesFragment, states: true)
    defer { fixture.cleanUp() }
    let look = try LookFile.loadLook(folder: fixture.folder)
    func values(state: String? = nil, time: Double? = nil) throws -> (amount: Double?, tint: Double?, time: Double) {
        let out = try Render.values(look: look, request: Render.Request(width: 1, height: 1, state: state, time: time))
        return (out.values["amount"]?.number, out.values["tint"]?.number, out.time)
    }
    // No state, no time: once the lo-to-hi transition has ended.
    let rest = try values()
    #expect(rest.amount == 0.6 && rest.tint == 0.2)
    #expect(rest.time >= 1 && rest.time < 1.1)
    // A state with no time shows that state as it starts.
    #expect(try values(state: "lo").amount == 0.2)
    #expect(try values(state: "lo", time: 0.5).amount == 0.4)
    #expect(try values(state: "hi").amount == 0.6)
    #expect(abs(try #require(try values(time: 0.25).amount) - 0.3) < 1e-9)
    // A state on a blend layer sets the blend's input to its stop.
    #expect(try values(state: "bottom").tint == 0.6)
    #expect(throws: CommandError("Probe has no state \"gone\". Its states: lo, hi, top, bottom.")) { try values(state: "gone") }
}

@Test func restTimeIsZeroForALookThatNeverRests() throws {
    let look = try LookFile.decodeLook(Data("""
    { "name": "Loop", "outputs": [], "dials": [{ "id": "x", "type": "number", "default": 0 }],
      "states": [{ "id": "a", "values": { "x": 0 } }, { "id": "b", "values": { "x": 1 } }],
      "transitions": [{ "from": "a", "to": "b", "duration": 1 }, { "from": "b", "to": "a", "duration": 1 }] }
    """.utf8))
    #expect(Render.restTime(look: look) == 0)
}

@Test(.enabled(if: hasGPU, "needs a Metal device"))
func renderDrawsTheStatesValues() throws {
    let fixture = try renderFixture(fragment: statesFragment, states: true)
    defer { fixture.cleanUp() }
    let at = try Render.look(folder: fixture.folder, spices: nil, request: Render.Request(width: 2, height: 2, state: "lo", time: 0.5))
    #expect([at.pixel(1, 1).r, at.pixel(1, 1).g] == [102, 51])
}

@Test(.enabled(if: hasGPU, "needs a Metal device"))
func renderPNGReadsBackTheSamePixels() throws {
    let fixture = try renderFixture(fragment: packingFragment)
    defer { fixture.cleanUp() }
    let picture = try Render.look(folder: fixture.folder, spices: nil, request: Render.Request(width: 17, height: 9))
    let url = fixture.root.appendingPathComponent("out/shot.png")
    try Render.writePNG(picture, to: url)
    let back = try Render.readPNG(url)
    #expect(back.width == 17 && back.height == 9)
    // Alpha is ignored on both sides; compare colour bytes.
    for i in stride(from: 0, to: picture.bgra.count, by: 4) {
        #expect(picture.bgra[i..<i + 3] == back.bgra[i..<i + 3])
    }
}

@Test func renderSizesReadAsPixelsOrPresets() {
    #expect(Render.size("1080x1350")! == (1080, 1350))
    #expect(Render.size("12×8")! == (12, 8))
    #expect(Render.size("4:5")! == (1080, 1350))
    #expect(Render.size("big") == nil)
    #expect(Render.size("10x") == nil)
    let look = Look(name: "x", outputs: [], dials: [])
    #expect(Render.defaultSize(for: look) == (1080, 1080))
}

@Test func renderRefusesSizesMetalCannotDraw() {
    #expect(throws: CommandError("The size must be 1 to 16384 pixels each way, not 0x10.")) {
        try Render.draw(source: "", specs: [], values: [:], width: 0, height: 10, time: 0, seconds: 0)
    }
}

// MARK: - The CLI

/// Runs `layerthing` with no socket and no app: render and export never talk to one.
func runOffline(_ arguments: [String]) async throws -> Run {
    try await runCLI(arguments, socket: URL(fileURLWithPath: "/tmp/lt-no-app-\(UUID().uuidString.prefix(6)).sock"))
}

@Test(.enabled(if: hasGPU, "needs a Metal device"))
func renderCommandWritesThePNG() async throws {
    let fixture = try renderFixture(fragment: packingFragment)
    defer { fixture.cleanUp() }
    let out = fixture.root.appendingPathComponent("shots/probe.png")
    let run = try await runOffline(["render", fixture.folder.path, "--size", "8x4", "--dials", "{\"amount\": 0.6}", "--out", out.path])
    #expect(run.status == 0, "\(run.err)")
    #expect(run.out.trimmingCharacters(in: .whitespacesAndNewlines) == out.path)
    let picture = try Render.readPNG(out)
    #expect(picture.width == 8 && picture.height == 4)
    #expect(picture.pixel(7, 0).r == 153)
    // The look's first preset when there is no --size.
    let preset = fixture.root.appendingPathComponent("preset.png")
    #expect(try await runOffline(["render", fixture.folder.path, "--out", preset.path]).status == 0)
    #expect(try Render.readPNG(preset).width == 1200)
}

@Test func renderCommandRefusesBadArguments() async throws {
    let fixture = try renderFixture(fragment: packingFragment)
    defer { fixture.cleanUp() }
    let png = fixture.root.appendingPathComponent("x.png").path
    #expect(try await runOffline(["render", fixture.folder.path]).status == 2)                       // no --out
    #expect(try await runOffline(["render", fixture.folder.path, "--out", fixture.root.appendingPathComponent("x.txt").path]).status == 2)
    #expect(try await runOffline(["render", fixture.folder.path, "--out", png, "--size", "huge"]).status == 2)
    #expect(try await runOffline(["render", fixture.folder.path, "--out", png, "--dials", "[1]"]).status == 2)
    #expect(try await runOffline(["render", fixture.folder.path, "--out", png, "--time", "-1"]).status == 2)
    #expect(try await runOffline(["render", fixture.folder.path, "--out", png, "--colour", "red"]).status == 2)
    let wrong = try await runOffline(["render", fixture.folder.path, "--out", png, "--dials", "{\"nope\": 1}"])
    #expect(wrong.status == 1 && wrong.err.contains("no dial \"nope\""))
    // Never over a file that isn't a PNG.
    try fixture.write("notes", to: "notes.png", in: fixture.root)
    #expect(try await runOffline(["render", fixture.folder.path, "--out", fixture.root.appendingPathComponent("notes.png").path]).status == 2)
    #expect(try String(contentsOf: fixture.root.appendingPathComponent("notes.png"), encoding: .utf8) == "notes")
}
