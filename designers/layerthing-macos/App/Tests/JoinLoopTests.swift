import Foundation
import LayerThingEngine
import QuartzCore
import Testing

/// A look that loops never comes to rest, and input changes made while it runs must not pile up.
@MainActor
struct JoinLoopTests {
    /// a -> b -> c -> a forever, plus a number input nothing listens to and a bool that stops the loop.
    static func loopingCanvas() throws -> CanvasModel {
        let look = try LookFile.decodeLook(Data("""
        {"name": "Loop", "outputs": [{"kind": "web", "entry": "index.html"}],
         "dials": [{"id": "size", "type": "number", "min": 0, "max": 100, "default": 10}],
         "inputs": [{"id": "scroll", "kind": "number"}, {"id": "stop", "kind": "bool"}],
         "states": [{"id": "a", "values": {"size": 0}}, {"id": "b", "values": {"size": 100}}, {"id": "c", "values": {"size": 40}}],
         "transitions": [{"from": "a", "to": "b", "duration": 0.5}, {"from": "b", "to": "c", "duration": 0.25},
                         {"from": "c", "to": "a", "duration": 1, "when": "stop == false"}]}
        """.utf8))
        let canvas = ModelFixtures.canvas(look: look)
        canvas.startClock()
        canvas.setInputs(["stop": false])
        return canvas
    }

    @Test func inputsWhileLoopingDontPileUp() throws {
        let canvas = try Self.loopingCanvas()
        #expect(canvas.isTransitioning)
        for i in 0..<500 {
            canvas.setInputs(["scroll": .number(Double(i) / 500)])
            #expect(canvas.run.events.count <= 1)
        }
        #expect(canvas.isTransitioning)
        #expect(canvas.run.events.isEmpty)
    }

    @Test func theLoopStillAnswersInputsAfterSettling() throws {
        let canvas = try Self.loopingCanvas()
        for i in 0..<50 { canvas.setInputs(["scroll": .number(Double(i))]) }
        // Stop it: it finishes the lap into c and stays.
        canvas.setInputs(["stop": true])
        let later = CACurrentMediaTime() + 5
        canvas.refreshRendered(at: later, push: false)
        #expect(!canvas.isTransitioning)
        #expect(canvas.layerStatus[""]?.state == "c")
        #expect(canvas.renderedValues["size"] == 40)
    }

    @Test func eventsAfterTheEvaluatedMomentStay() throws {
        let canvas = try Self.loopingCanvas()
        canvas.setInputs(["scroll": 0.5])
        let past = (canvas.run.start ?? 0) + max(0, canvas.canvasTime() - 10)
        // A frame for an earlier moment than the newest event leaves that event for later.
        canvas.run.events.append(StateMachine.InputEvent(time: canvas.canvasTime() + 1, input: "scroll", value: 0.6))
        canvas.refreshRendered(at: past, push: false)
        #expect(canvas.run.events.count == 1)
    }
}
