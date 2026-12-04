import Foundation
import Testing
@testable import LayerThingEngine

/// A look with a number, a colour, a choice, a bool and a seed, plus whatever state model `extra` adds.
func stateLook(_ extra: String) throws -> Look {
    try decodeLook("""
    {
      "format": "layerthing.look",
      "version": 1,
      "name": "States",
      "outputs": [{ "kind": "metal", "entry": "look.metal" }],
      "dials": [
        { "id": "size", "type": "number", "min": 0, "max": 100, "default": 10 },
        { "id": "ink", "type": "color", "default": "#000000" },
        { "id": "mode", "type": "choice", "options": ["in", "out"], "default": "in" },
        { "id": "press", "type": "bool", "default": false },
        { "id": "seed", "type": "seed", "default": "a1" },
        { "id": "grain", "type": "number", "min": 0, "max": 1, "default": 0.2 }
      ],
      \(extra)
    }
    """)
}

/// closed <-> open on a tap, one second, linear. `open` covers every dial but grain.
let tapLook = """
"inputs": [{ "id": "tap", "kind": "trigger" }],
"states": [
  { "id": "closed", "values": { "size": 0 } },
  { "id": "open", "values": { "size": 100, "ink": "#ffffff", "mode": "out", "press": true, "seed": "b2" } }
],
"transitions": [
  { "from": "closed", "to": "open", "when": "tap", "duration": 1 },
  { "from": "open", "to": "closed", "when": "tap", "duration": 1 }
]
"""

@Test func noStatesMeansTheBaseValues() throws {
    let look = try stateLook(#""states": []"#)
    let base: [String: JSONValue] = ["size": 42, "ink": "#ff48b0", "mode": "out", "press": true, "seed": "zz", "grain": 0.5]
    #expect(StateMachine.values(look: look, time: 3, base: base) == base)
    #expect(StateMachine.values(look: look, time: 0) == Dials.resolved(specs: look.dials, overrides: nil))
}

@Test func initialStateIsPartialOverBase() throws {
    let look = try stateLook(tapLook)
    let values = StateMachine.values(look: look, time: 0, base: ["grain": 0.7, "ink": "#123456"])
    #expect(values["size"] == 0)            // from the closed state
    #expect(values["grain"] == 0.7)         // closed doesn't name it: the canvas value shows through
    #expect(values["ink"] == "#123456")
    let status = StateMachine.evaluate(look: look, time: 0).layers[""]
    #expect(status == StateMachine.LayerStatus(state: "closed", progress: 1))
}

@Test func transitionInterpolatesNumbersAndColoursAndJumpsTheRest() throws {
    let look = try stateLook(tapLook)
    let tap = [StateMachine.InputEvent(time: 1, input: "tap")]

    let before = StateMachine.values(look: look, events: tap, time: 0.99)
    #expect(before["size"] == 0)
    #expect(before["mode"] == "in")

    let half = StateMachine.evaluate(look: look, events: tap, time: 1.5)
    #expect(half.values["size"] == 50)
    #expect(half.values["ink"] == "#808080")     // sRGB halfway between black and white
    #expect(half.values["mode"] == "out")        // choices, bools and seeds jump as it starts
    #expect(half.values["press"] == true)
    #expect(half.values["seed"] == "b2")
    #expect(half.values["grain"] == 0.2)
    #expect(half.layers[""] == StateMachine.LayerStatus(state: "open", progress: 0.5))

    let done = StateMachine.evaluate(look: look, events: tap, time: 5)
    #expect(done.values["size"] == 100)
    #expect(done.values["ink"] == "#ffffff")
    #expect(done.layers[""] == StateMachine.LayerStatus(state: "open", progress: 1))
}

@Test func interruptionCarriesOnFromCurrentValues() throws {
    let look = try stateLook(tapLook)
    // Open at 0, tap again halfway: it turns back from 50 toward 0 over a second.
    let taps = [StateMachine.InputEvent(time: 0, input: "tap"), StateMachine.InputEvent(time: 0.5, input: "tap")]
    #expect(StateMachine.values(look: look, events: taps, time: 0.5)["size"] == 50)
    #expect(StateMachine.values(look: look, events: taps, time: 1.0)["size"] == 25)
    #expect(StateMachine.values(look: look, events: taps, time: 1.5)["size"] == 0)
    #expect(StateMachine.values(look: look, events: taps, time: 1.0)["mode"] == "in")

    // Not interruptible: the second tap is ignored.
    let stubborn = try stateLook(tapLook.replacingOccurrences(of: #""duration": 1 },"#, with: #""duration": 1, "interruptible": false },"#))
    #expect(StateMachine.values(look: stubborn, events: taps, time: 1.0)["size"] == 100)
    #expect(StateMachine.evaluate(look: stubborn, events: taps, time: 1.0).layers[""]?.state == "open")
}

@Test func colourWithAlphaInterpolates() throws {
    let look = try stateLook("""
    "inputs": [{ "id": "tap", "kind": "trigger" }],
    "states": [{ "id": "a", "values": { "ink": "#ff000000" } }, { "id": "b", "values": { "ink": "#0000ffff" } }],
    "transitions": [{ "from": "a", "to": "b", "when": "tap", "duration": 2 }]
    """)
    let values = StateMachine.values(look: look, events: [.init(time: 0, input: "tap")], time: 1)
    #expect(values["ink"] == "#80008080")
}

@Test func levelConditionsAndAnyState() throws {
    let look = try stateLook("""
    "inputs": [{ "id": "theme", "kind": "choice", "options": ["purple", "green"] }],
    "states": [{ "id": "purple", "values": { "ink": "#800080" } }, { "id": "green", "values": { "ink": "#00ff00" } }],
    "transitions": [
      { "from": "*", "to": "purple", "when": "theme == purple", "duration": 0 },
      { "from": "*", "to": "green", "when": "theme == 'green'", "duration": 0 }
    ]
    """)
    #expect(StateMachine.values(look: look, inputs: ["theme": "green"], time: 0)["ink"] == "#00ff00")
    let events = [StateMachine.InputEvent(time: 1, input: "theme", value: "purple"),
                  StateMachine.InputEvent(time: 2, input: "theme", value: "green")]
    #expect(StateMachine.values(look: look, inputs: ["theme": "green"], events: events, time: 1.5)["ink"] == "#800080")
    #expect(StateMachine.values(look: look, inputs: ["theme": "green"], events: events, time: 2)["ink"] == "#00ff00")
}

@Test func automaticTransitionsChainOnArrival() throws {
    let look = try stateLook("""
    "states": [{ "id": "intro", "values": { "size": 0 } }, { "id": "rise", "values": { "size": 80 } },
               { "id": "idle", "values": { "size": 40 } }],
    "transitions": [
      { "from": "intro", "to": "rise", "duration": 2 },
      { "from": "rise", "to": "idle", "duration": 1, "curve": "easeInOut" }
    ]
    """)
    #expect(StateMachine.values(look: look, time: 1)["size"] == 40)
    #expect(StateMachine.values(look: look, time: 2)["size"] == 80)
    #expect(StateMachine.values(look: look, time: 2.5)["size"] == 60)   // easeInOut is halfway at half time
    #expect(StateMachine.evaluate(look: look, time: 10).layers[""] == StateMachine.LayerStatus(state: "idle", progress: 1))
}

@Test func blendFollowsANumberInputWithNoClock() throws {
    let look = try stateLook("""
    "inputs": [{ "id": "scroll", "kind": "number" }],
    "states": [
      { "id": "closed", "layer": "page", "values": { "size": 0, "ink": "#000000", "mode": "in" } },
      { "id": "half", "layer": "page", "values": { "size": 20 } },
      { "id": "open", "layer": "page", "values": { "size": 100, "ink": "#ffffff", "mode": "out" } }
    ],
    "layers": [{ "id": "page", "dials": ["size", "ink", "mode"],
                 "blend": { "input": "scroll", "stops": [[0, "closed"], [0.5, "half"], [1, "open"]] } }]
    """)
    func at(_ scroll: Double) -> [String: JSONValue] { StateMachine.values(look: look, inputs: ["scroll": .number(scroll)], time: 0) }
    #expect(at(-1)["size"] == 0)
    #expect(at(0.25)["size"] == 10)
    #expect(at(0.75)["size"] == 60)
    #expect(at(2)["size"] == 100)
    #expect(at(0.25)["mode"] == "in")
    #expect(at(0.3)["mode"] == "in")    // half doesn't name mode, so it keeps the base "in"
    #expect(at(0.8)["mode"] == "out")   // nearer to open
    #expect(at(0.75)["ink"] == "#808080")
    // Scrolling over time is just input events; time itself doesn't matter.
    let events = [StateMachine.InputEvent(time: 3, input: "scroll", value: 1)]
    #expect(StateMachine.values(look: look, inputs: ["scroll": 0], events: events, time: 2.9)["size"] == 0)
    #expect(StateMachine.values(look: look, inputs: ["scroll": 0], events: events, time: 3)["size"] == 100)
}

@Test func layersOwnDifferentDialsAndRunTogether() throws {
    let look = try stateLook("""
    "inputs": [{ "id": "tap", "kind": "trigger" }, { "id": "scroll", "kind": "number" }],
    "states": [
      { "id": "calm", "layer": "motion", "values": { "size": 0 } },
      { "id": "wild", "layer": "motion", "values": { "size": 100, "ink": "#ffffff" } },
      { "id": "dark", "layer": "tone", "values": { "ink": "#000000" } },
      { "id": "light", "layer": "tone", "values": { "ink": "#ffffff" } }
    ],
    "transitions": [{ "from": "calm", "to": "wild", "when": "tap", "duration": 2 }],
    "layers": [
      { "id": "motion", "dials": ["size"], "initial": "calm" },
      { "id": "tone", "dials": ["ink"], "blend": { "input": "scroll", "stops": [[0, "dark"], [1, "light"]] } }
    ]
    """)
    let result = StateMachine.evaluate(look: look, inputs: ["scroll": 0.5], events: [.init(time: 0, input: "tap")], time: 1)
    #expect(result.values["size"] == 50)
    #expect(result.values["ink"] == "#808080")   // tone owns ink: wild's ink is ignored
    #expect(result.values["grain"] == 0.2)       // owned by no layer: the base
    #expect(result.layers["motion"] == StateMachine.LayerStatus(state: "wild", progress: 0.5))
    #expect(result.layers["tone"]?.state == "light")
    #expect(result.layers[""] != nil)            // the default layer holds grain, mode, press, seed
}

@Test func resultsAreClampedToEachDial() throws {
    let look = try stateLook("""
    "inputs": [{ "id": "tap", "kind": "trigger" }],
    "states": [{ "id": "a", "values": { "size": 0 } }, { "id": "b", "values": { "size": 100, "grain": 7 } }],
    "transitions": [{ "from": "a", "to": "b", "when": "tap", "duration": 1, "curve": "spring(0.6)" }]
    """)
    let tap = [StateMachine.InputEvent(time: 0, input: "tap")]
    // The spring overshoots past 100 partway; the value stops at max.
    let samples = stride(from: 0.0, through: 1.0, by: 0.01).map { StateMachine.values(look: look, events: tap, time: $0)["size"]?.number ?? -1 }
    #expect(samples.allSatisfy { $0 >= 0 && $0 <= 100 })
    #expect(samples.contains(100))
    #expect(StateMachine.values(look: look, events: tap, time: 2)["grain"] == 1)
}

@Test func zeroLengthLoopsStop() throws {
    let look = try stateLook("""
    "inputs": [{ "id": "on", "kind": "bool" }],
    "states": [{ "id": "a", "values": { "size": 1 } }, { "id": "b", "values": { "size": 2 } }],
    "transitions": [{ "from": "a", "to": "b", "when": "on" }, { "from": "b", "to": "a", "when": "on" }]
    """)
    // It flips a, b, a, ... until the 10,000 step cap, an even count, so it ends back in a.
    let evaluation = StateMachine.evaluate(look: look, inputs: ["on": true], time: 1)
    #expect(evaluation.values["size"] == 1)
    #expect(evaluation.layers[""] == StateMachine.LayerStatus(state: "a", progress: 1))
    #expect(StateMachine.evaluate(look: look, inputs: ["on": true], time: 1) == evaluation)
}

@Test func conditionsParse() {
    typealias C = StateMachine.Condition
    let inputs: [String: JSONValue] = ["scroll": 0.6, "theme": "purple", "dark": true, "count": 0]
    func holds(_ text: String, trigger: String? = nil) -> Bool {
        C(text)?.holds(inputs: inputs, trigger: trigger, triggers: ["tap"]) ?? false
    }
    #expect(holds("scroll > 0.5"))
    #expect(!holds("scroll <= 0.5"))
    #expect(holds("scroll>=0.6"))
    #expect(holds("theme == purple"))
    #expect(holds("theme == \"purple\""))
    #expect(holds("theme != green"))
    #expect(holds("dark == true"))
    #expect(holds("dark"))
    #expect(!holds("count"))
    #expect(!holds("missing"))
    #expect(!holds("missing == 1"))
    #expect(holds("tap", trigger: "tap"))
    #expect(!holds("tap"))
    #expect(C("two words") == nil)
    #expect(C("== 3") == nil)
}

@Test func curvesHitTheirEnds() {
    typealias Curve = StateMachine.Curve
    for name in ["linear", "easeIn", "easeOut", "easeInOut", "cubic(0.25, 0.1, 0.25, 1)", "spring", "spring(0.4)", "nonsense"] {
        let curve = Curve(name)
        #expect(curve(0) == 0, "\(name)")
        #expect(curve(1) == 1, "\(name)")
        #expect(curve(-1) == 0 && curve(2) == 1, "\(name)")
    }
    #expect(Curve("nonsense") == .linear)
    #expect(Curve(nil) == .linear)
    #expect(Curve("cubic(1, 2)") == .linear)
    #expect(abs(Curve("easeInOut")(0.5) - 0.5) < 1e-6)
    #expect(Curve("easeIn")(0.25) < 0.25)
    #expect(Curve("easeOut")(0.25) > 0.25)
    // CSS `ease` at x = 0.5 is about 0.8024.
    #expect(abs(Curve("cubic(0.25, 0.1, 0.25, 1)")(0.5) - 0.8024) < 1e-3)
    // Without bounce a spring never overshoots; with bounce it does, then settles near 1.
    let still = stride(from: 0.0, through: 1.0, by: 0.01).map { Curve("spring")($0) }
    #expect(still.allSatisfy { $0 <= 1 })
    let bouncy = stride(from: 0.0, through: 1.0, by: 0.01).map { Curve("spring(0.5)")($0) }
    #expect(bouncy.contains { $0 > 1 })
    #expect(abs(Curve("spring(0.5)")(0.99) - 1) < 0.02)
}

@Test func sameArgumentsSameAnswer() throws {
    let look = try stateLook(tapLook)
    let taps = (0..<10).map { StateMachine.InputEvent(time: Double($0) * 0.37, input: "tap") }
    let a = StateMachine.evaluate(look: look, events: taps, time: 2.9)
    let b = StateMachine.evaluate(look: look, events: taps.reversed(), time: 2.9)
    #expect(a == b)
}

@Test func inputEventsDecodeWithoutAValue() throws {
    let events = try JSONDecoder().decode([StateMachine.InputEvent].self, from: Data("""
    [{ "time": 0.5, "input": "tap" },
     { "time": 1, "input": "scroll", "value": 0.25 },
     { "time": 2, "input": "theme", "value": "purple" },
     { "time": 3, "input": "dark", "value": null }]
    """.utf8))
    #expect(events == [
        .init(time: 0.5, input: "tap"),
        .init(time: 1, input: "scroll", value: 0.25),
        .init(time: 2, input: "theme", value: "purple"),
        .init(time: 3, input: "dark", value: .null),
    ])
    #expect(events[0].value == true)
    // Encoding writes the value out, and reads back the same.
    let again = try JSONDecoder().decode([StateMachine.InputEvent].self, from: JSONEncoder().encode(events))
    #expect(again == events)
    #expect(throws: (any Error).self) {
        try JSONDecoder().decode(StateMachine.InputEvent.self, from: Data(#"{"input": "tap"}"#.utf8))
    }
}

/// Prints itself in over two seconds on load, and again after each tap: back to blank in 0.35 s,
/// then printed again. The shape of a look that animates on load and on a tap.
@Test func aPrintInLookReplaysOnEachTap() throws {
    let look = try stateLook("""
    "inputs": [{ "id": "tap", "kind": "trigger" }],
    "states": [{ "id": "blank", "layer": "motion", "values": { "grain": 0 } },
               { "id": "printed", "layer": "motion", "values": { "grain": 1 } }],
    "transitions": [
      { "from": "blank", "to": "printed", "layer": "motion", "duration": 2, "curve": "easeInOut" },
      { "from": "printed", "to": "blank", "layer": "motion", "when": "tap", "duration": 0.35, "curve": "easeIn" }
    ],
    "layers": [{ "id": "motion", "dials": ["grain"], "initial": "blank" }]
    """)
    #expect(StateMachine.values(look: look, time: 0)["grain"] == 0)
    #expect(StateMachine.values(look: look, time: 1)["grain"] == 0.5)
    #expect(StateMachine.values(look: look, time: 2)["grain"] == 1)
    let tap = [StateMachine.InputEvent(time: 5, input: "tap")]
    #expect(StateMachine.values(look: look, events: tap, time: 5.35)["grain"] == 0)
    #expect(StateMachine.values(look: look, events: tap, time: 6.35)["grain"] == 0.5)
    #expect(StateMachine.values(look: look, events: tap, time: 9)["grain"] == 1)
}

/// Opens on load, a tap closes it, another opens it again; a second layer follows scroll.
@Test func aTapToggleRunsBesideAScrollBlend() throws {
    let look = try stateLook("""
    "inputs": [{ "id": "tap", "kind": "trigger" }, { "id": "scroll", "kind": "number" }],
    "states": [
      { "id": "blank", "layer": "motion", "values": { "grain": 0 } },
      { "id": "open", "layer": "motion", "values": { "grain": 1 } },
      { "id": "closed", "layer": "motion", "values": { "grain": 0 } },
      { "id": "top", "layer": "scroll", "values": { "size": 0 } },
      { "id": "bottom", "layer": "scroll", "values": { "size": 100 } }
    ],
    "transitions": [
      { "from": "blank", "to": "open", "layer": "motion", "duration": 1.2, "curve": "easeOut" },
      { "from": "open", "to": "closed", "layer": "motion", "when": "tap", "duration": 0.6, "curve": "easeIn" },
      { "from": "closed", "to": "open", "layer": "motion", "when": "tap", "duration": 1.2, "curve": "easeOut" }
    ],
    "layers": [
      { "id": "motion", "dials": ["grain"], "initial": "blank" },
      { "id": "scroll", "dials": ["size"], "blend": { "input": "scroll", "stops": [[0, "top"], [1, "bottom"]] } }
    ]
    """)
    #expect(StateMachine.values(look: look, time: 2)["grain"] == 1)
    let taps = [StateMachine.InputEvent(time: 3, input: "tap"), StateMachine.InputEvent(time: 5, input: "tap")]
    #expect(StateMachine.evaluate(look: look, events: taps, time: 4).layers["motion"]?.state == "closed")
    #expect(StateMachine.values(look: look, events: taps, time: 4)["grain"] == 0)
    #expect(StateMachine.values(look: look, events: taps, time: 7)["grain"] == 1)
    #expect(StateMachine.values(look: look, inputs: ["scroll": 0.4], time: 0)["size"] == 40)
}

/// a -> b -> c -> a on their own, forever: half a second, a quarter, then a whole second.
let loopLook = """
"states": [{ "id": "a", "values": { "size": 0 } }, { "id": "b", "values": { "size": 100 } },
           { "id": "c", "values": { "size": 40 } }],
"transitions": [
  { "from": "a", "to": "b", "duration": 0.5 },
  { "from": "b", "to": "c", "duration": 0.25 },
  { "from": "c", "to": "a", "duration": 1 }
]
"""

@Test func loopingTransitionsKeepRunningAtAnyAge() throws {
    let look = try stateLook(loopLook)
    // One lap is 1.75 s. Halfway from a to b, a quarter of a lap in, at any lap count, including far
    // past the old cap of 10,000 steps.
    for laps in [0.0, 1, 2, 100, 10_000, 1_000_000] {
        let time = laps * 1.75 + 0.25
        let evaluation = StateMachine.evaluate(look: look, time: time)
        #expect(evaluation.values["size"] == 50, "lap \(laps)")
        #expect(evaluation.layers[""] == StateMachine.LayerStatus(state: "b", progress: 0.5), "lap \(laps)")
    }
    // Halfway from c back to a, a second into the lap.
    #expect(StateMachine.values(look: look, time: 1_000 * 1.75 + 1.25)["size"] == 20)
}

@Test func aLoopStillAnswersEventsLateInItsLife() throws {
    let stoppable = loopLook.replacingOccurrences(of: #"{ "from": "c", "to": "a", "duration": 1 }"#,
                                                  with: #"{ "from": "c", "to": "a", "duration": 1, "when": "stop == false" }"#)
    #expect(stoppable != loopLook)
    let look = try stateLook(stoppable + #", "inputs": [{ "id": "stop", "kind": "bool" }]"#)
    let late = 1_000_000 * 1.75
    let events = [StateMachine.InputEvent(time: late, input: "stop", value: true)]
    // Stopped at a lap's start: it finishes the lap into c, then stays.
    let evaluation = StateMachine.evaluate(look: look, inputs: ["stop": false], events: events, time: late + 10)
    #expect(evaluation.layers[""] == StateMachine.LayerStatus(state: "c", progress: 1))
    #expect(evaluation.values["size"] == 40)
}

@Test func anUnsetChoiceInputReadsAsItsFirstOption() throws {
    let look = try stateLook("""
    "inputs": [{ "id": "theme", "kind": "choice", "options": ["purple", "green"] }],
    "states": [{ "id": "plain", "values": {} }, { "id": "purple", "values": { "ink": "#800080" } }],
    "transitions": [{ "from": "*", "to": "purple", "when": "theme == purple", "duration": 0 }]
    """)
    // Nobody set theme, and the panel shows purple, so the condition holds.
    #expect(StateMachine.values(look: look, time: 0)["ink"] == "#800080")
    #expect(StateMachine.values(look: look, inputs: ["theme": "green"], time: 0)["ink"] == "#000000")
}

/// Evaluating in steps, each from the last step's carry with only the events since, gives what one
/// evaluation of the whole history gives.
func steppedMatchesWhole(_ look: Look, inputs: [String: JSONValue], events: [StateMachine.InputEvent],
                         steps: [Double], base: [String: JSONValue]? = nil) -> Bool {
    var carry: [String: StateMachine.Carry] = [:]
    var epoch = 0.0
    var pending = events
    for time in steps {
        let since = pending.filter { $0.time <= time }.map { StateMachine.InputEvent(time: $0.time - epoch, input: $0.input, value: $0.value) }
        let stepped = StateMachine.evaluate(look: look, inputs: inputs, events: since, time: time - epoch, base: base, carry: carry)
        let whole = StateMachine.evaluate(look: look, inputs: inputs, events: events, time: time, base: base)
        // The same up to float rounding: times counted from a later epoch round a little differently.
        func close(_ a: JSONValue?, _ b: JSONValue?) -> Bool {
            if let x = a?.number, let y = b?.number { return abs(x - y) < 1e-6 }
            return a == b
        }
        guard Set(stepped.values.keys) == Set(whole.values.keys), whole.values.keys.allSatisfy({ close(stepped.values[$0], whole.values[$0]) }),
              stepped.layers.mapValues(\.state) == whole.layers.mapValues(\.state),
              whole.layers.keys.allSatisfy({ abs(stepped.layers[$0]!.progress - whole.layers[$0]!.progress) < 1e-6 }) else { return false }
        carry = stepped.carry
        epoch = time
        pending.removeAll { $0.time <= time }
    }
    return true
}

@Test func aCarryGoesOnAsTheWholeHistoryWould() throws {
    // Taps that interrupt transitions midway, evaluated at times that land mid-transition and at rest.
    let look = try stateLook(tapLook)
    let taps = [0.3, 0.5, 2.2, 2.9, 3.0, 6.0].map { StateMachine.InputEvent(time: $0, input: "tap") }
    #expect(steppedMatchesWhole(look, inputs: [:], events: taps, steps: [0.1, 0.4, 0.45, 1.2, 2.5, 2.95, 3.0, 3.7, 5.0, 6.5, 9]))
}

@Test func aCarryGoesOnThroughALoopAndItsInputs() throws {
    let stoppable = loopLook.replacingOccurrences(of: #"{ "from": "c", "to": "a", "duration": 1 }"#,
                                                  with: #"{ "from": "c", "to": "a", "duration": 1, "when": "stop == false" }"#)
    let look = try stateLook(stoppable + #", "inputs": [{ "id": "stop", "kind": "bool" }]"#)
    let events = [StateMachine.InputEvent(time: 4.1, input: "stop", value: true),
                  StateMachine.InputEvent(time: 4.6, input: "stop", value: false),
                  StateMachine.InputEvent(time: 30, input: "stop", value: true)]
    #expect(steppedMatchesWhole(look, inputs: ["stop": false], events: events,
                                steps: [0.2, 1.0, 4.0, 4.3, 4.6, 5.9, 7.77, 29.9, 31, 40]))
}

@Test func aCarryForAStateTheLookLostIsIgnored() throws {
    let look = try stateLook(tapLook)
    let carry = StateMachine.evaluate(look: look, events: [.init(time: 0, input: "tap")], time: 2).carry
    #expect(StateMachine.evaluate(look: look, time: 0, carry: carry).layers[""]?.state == "open")
    let renamed = try stateLook(tapLook.replacingOccurrences(of: "\"open\"", with: "\"wide\""))
    #expect(StateMachine.evaluate(look: renamed, time: 0, carry: carry).layers[""]?.state == "closed")
}

@Test func aCarryGoesOnForLayersAndBlends() throws {
    let look = try stateLook("""
    "inputs": [{ "id": "tap", "kind": "trigger" }, { "id": "scroll", "kind": "number" }],
    "states": [
      { "id": "open", "layer": "motion", "values": { "grain": 1 } },
      { "id": "closed", "layer": "motion", "values": { "grain": 0 } },
      { "id": "top", "layer": "scroll", "values": { "size": 0 } },
      { "id": "bottom", "layer": "scroll", "values": { "size": 100 } }
    ],
    "transitions": [
      { "from": "open", "to": "closed", "layer": "motion", "when": "tap", "duration": 0.6, "curve": "easeIn" },
      { "from": "closed", "to": "open", "layer": "motion", "when": "tap", "duration": 1.2, "curve": "spring(0.3)" }
    ],
    "layers": [
      { "id": "motion", "dials": ["grain"], "initial": "open" },
      { "id": "scroll", "dials": ["size"], "blend": { "input": "scroll", "stops": [[0, "top"], [1, "bottom"]] } }
    ]
    """)
    let events = [StateMachine.InputEvent(time: 0.5, input: "scroll", value: 0.2), StateMachine.InputEvent(time: 1, input: "tap"),
                  StateMachine.InputEvent(time: 1.3, input: "scroll", value: 0.7), StateMachine.InputEvent(time: 1.4, input: "tap"),
                  StateMachine.InputEvent(time: 2, input: "scroll", value: 0.9)]
    #expect(steppedMatchesWhole(look, inputs: ["scroll": 0], events: events, steps: [0.6, 1.1, 1.35, 1.5, 2.1, 4]))
}
