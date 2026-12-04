import AppKit
import Foundation
import LayerThingEngine
import Testing

/// Every trigger a canvas takes reaches its host once, whether or not a state answered it, so a web page
/// hears it as the bridge's `trigger` event; other inputs and unknown ids don't.
@MainActor
struct TriggerEventTests {
    /// Records the triggers a canvas hands its host.
    @MainActor
    final class TriggerHost: CanvasHosting {
        let view = NSView(frame: .zero)
        var isActive = true
        var isFrozen = false
        var onStale: (() -> Void)?
        var onFrame: (() -> Void)?
        private(set) var triggers: [String] = []

        func triggerDidFire(_ input: String) { triggers.append(input) }
        func reload(restartClock: Bool) {}
        func dialsDidChange(_ ids: [String]) {}
        func lookDidReload(changed: [String]) {}
        func filesDidChange(_ paths: Set<String>) {}
        func sizeDidChange() {}
        func snapshot() async throws -> CGImage { throw CommandError("no picture") }
        func thumbnail(maxSide: CGFloat) async throws -> CGImage { throw CommandError("no picture") }
        func tearDown() {}
        func freeze() async { isFrozen = true }
        func thaw() { isFrozen = false }
    }

    /// `tap` stirs and calms `stir`; `poke` is a trigger no transition answers; `scroll` is a number.
    static let lookJSON = #"""
    {
      "name": "Trigger Look",
      "outputs": [{ "kind": "web", "entry": "index.html" }],
      "dials": [{ "id": "stir", "type": "number", "min": 0, "max": 1, "default": 0 }],
      "inputs": [
        { "id": "tap", "kind": "trigger" },
        { "id": "poke", "kind": "trigger" },
        { "id": "scroll", "kind": "number" }
      ],
      "states": [{ "id": "calm", "values": { "stir": 0 } }, { "id": "stirred", "values": { "stir": 1 } }],
      "transitions": [
        { "from": "calm", "to": "stirred", "when": "tap", "duration": 1 },
        { "from": "stirred", "to": "calm", "when": "tap", "duration": 1 }
      ]
    }
    """#

    private static func canvas() -> (CanvasModel, TriggerHost) {
        let look = try! LookFile.decodeLook(Data(lookJSON.utf8))
        let canvas = ModelFixtures.canvas(look: look)
        let host = TriggerHost()
        canvas.host = host
        return (canvas, host)
    }

    @Test func eachTriggerTakenReachesTheHostOnce() {
        let (canvas, host) = Self.canvas()
        #expect(canvas.trigger("tap"))
        #expect(host.triggers == ["tap"])
        // Straight after, mid transition: a second tap is still a tap.
        _ = canvas.trigger("tap")
        #expect(host.triggers == ["tap", "tap"])
    }

    @Test func aTriggerNoStateAnswersStillReachesTheHost() {
        let (canvas, host) = Self.canvas()
        canvas.refreshRendered()
        let rendered = canvas.renderedValues
        // Rapid, and nothing rendered changes: each one still counts.
        #expect(!canvas.trigger("poke"))
        #expect(!canvas.trigger("poke"))
        #expect(!canvas.trigger("poke"))
        #expect(canvas.renderedValues == rendered)
        #expect(host.triggers == ["poke", "poke", "poke"])
    }

    @Test func otherInputsAndUnknownIDsDontReachTheHost() {
        let (canvas, host) = Self.canvas()
        canvas.setInputs(["scroll": .number(0.5)])
        #expect(!canvas.trigger("scroll"))
        #expect(!canvas.trigger("nope"))
        #expect(host.triggers.isEmpty)
    }
}
