import Foundation
import Testing
@testable import LayerThingEngine

// The native StateMachine against the same pinned answers the bridge's port is checked on
// (Bridge/states.test.js): every case, run and time in Bridge/states.vectors.json. The vectors were
// written by the engine itself, so a difference here means the engine's rules moved; regenerate the
// vectors (and recheck the bridge) when that's on purpose. Curves and clamps are left to the JS runner.

private struct Vectors: Decodable { var cases: [VectorCase] }
private struct VectorCase: Decodable { var name: String; var look: Look; var runs: [VectorRun] }
private struct VectorRun: Decodable { var run: VectorRunInput; var expect: [Expected] }
private struct VectorRunInput: Decodable {
    var inputs: [String: JSONValue]?
    var events: [StateMachine.InputEvent]?
    var base: [String: JSONValue]?
}
private struct Expected: Decodable {
    var time: Double
    var values: [String: JSONValue]
    var layers: [String: LayerStatus]
}
/// A layer's status as the vectors write it. `state` is optional in the engine too and is compared
/// as-is: no state (null) and an empty state ("") are different answers.
private struct LayerStatus: Decodable, Equatable {
    var state: String?
    var progress: Double
}

@Test func nativeStateMachineMatchesSharedVectors() throws {
    let url = repoFolder.appendingPathComponent("Bridge/states.vectors.json")
    let vectors = try JSONDecoder().decode(Vectors.self, from: Data(contentsOf: url))
    #expect(!vectors.cases.isEmpty)

    var failures: [String] = []
    var checks = 0
    func check<T: Equatable>(_ got: T?, _ want: T?, _ what: @autoclosure () -> String) {
        checks += 1
        if got != want { failures.append("\(what()): got \(got.map { "\($0)" } ?? "absent"), engine \(want.map { "\($0)" } ?? "absent")") }
    }

    for c in vectors.cases {
        for (i, vr) in c.runs.enumerated() {
            for want in vr.expect {
                let got = StateMachine.evaluate(look: c.look, inputs: vr.run.inputs ?? [:], events: vr.run.events ?? [],
                                                time: want.time, base: vr.run.base)
                let what = "\(c.name), run \(i + 1), t=\(want.time)"
                for id in Set(got.values.keys).union(want.values.keys).sorted() {
                    check(got.values[id], want.values[id], "\(what), value \(id)")
                }
                let layers = got.layers.mapValues { LayerStatus(state: $0.state, progress: $0.progress) }
                for id in Set(layers.keys).union(want.layers.keys).sorted() {
                    check(layers[id], want.layers[id], "\(what), layer \(id.isEmpty ? "(default)" : id)")
                }
            }
        }
    }

    // One issue with the first few differences, not one per mismatch: a rule change can touch thousands.
    if !failures.isEmpty {
        let shown: String = Array(failures.prefix(25)).joined(separator: "\n")
        Issue.record("states: \(failures.count) of \(checks) checks differ:\n\(shown)")
    }
}
