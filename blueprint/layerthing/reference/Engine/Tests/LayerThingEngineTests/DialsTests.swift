import Testing
@testable import LayerThingEngine

@Test func clampsNumbersToRangeAndStep() {
    let spec = DialSpec(id: "n", type: .number, min: 0, max: 10, step: 1, default: 5)
    #expect(Dials.clamp(spec, 12.4) == .number(10))
    #expect(Dials.clamp(spec, 3.6) == .number(4))
    #expect(Dials.clamp(spec, "x") == .number(5))
}

/// A seeded generator, so rolls are repeatable.
struct SplitMix64: RandomNumberGenerator {
    var state: UInt64
    mutating func next() -> UInt64 {
        state &+= 0x9E3779B97F4A7C15
        var z = state
        z = (z ^ (z >> 30)) &* 0xBF58476D1CE4E5B9
        z = (z ^ (z >> 27)) &* 0x94D049BB133111EB
        return z ^ (z >> 31)
    }
}

@Test func rollSkipsRebakeHiddenAndLockedDialsUnlessNamed() {
    // Every current value sits outside its sweet spot, so any dial that rolls visibly moves.
    let specs = [
        DialSpec(id: "live", type: .number, min: 0, max: 1, default: 0.1, sweet: [0.5, 0.9]),
        DialSpec(id: "rebake", type: .number, min: 0, max: 1, default: 0.1, sweet: [0.5, 0.9], cost: "rebake"),
        DialSpec(id: "explicitLive", type: .number, min: 0, max: 1, default: 0.1, sweet: [0.5, 0.9], cost: "live"),
        DialSpec(id: "hidden", type: .number, min: 0, max: 1, default: 0.1, sweet: [0.5, 0.9], hidden: true),
        DialSpec(id: "locked", type: .number, min: 0, max: 1, default: 0.1, sweet: [0.5, 0.9]),
    ]
    let current = Dials.resolved(specs: specs, overrides: nil)
    func rolled(_ values: [String: JSONValue]) -> Set<String> {
        Set(specs.map(\.id).filter { values[$0] != current[$0] })
    }
    var rng = SplitMix64(state: 1)

    let all = Dials.roll(specs: specs, current: current, locked: ["locked"], using: &rng)
    #expect(rolled(all) == ["live", "explicitLive"])
    for id in ["live", "explicitLive"] {
        let n = all[id]?.number ?? -1
        #expect(n >= 0.5 && n <= 0.9)
    }

    // Named dials roll whatever their cost or visibility; locked still wins.
    let named = Dials.roll(specs: specs, current: current, ids: ["rebake", "hidden", "locked"], locked: ["locked"], using: &rng)
    #expect(rolled(named) == ["rebake", "hidden"])
}

// MARK: - Clamp never traps

@Test(arguments: [1e300, -1e300, 9.3e18, -9.3e18, 2.5, -0.5, Double.infinity, -Double.infinity, Double.nan])
func seedAndChoiceDialsFallBackOnAnyNumber(_ n: Double) {
    let choice = DialSpec(id: "mode", type: .choice, default: "in", options: ["in", "out"])
    let seed = DialSpec(id: "seed", type: .seed, default: "a1")
    #expect(Dials.clamp(choice, .number(n)) == "in")
    #expect(Dials.clamp(seed, .number(n)) == "a1")
}

@Test func wholeNumbersStillWorkForSeedAndChoice() {
    let choice = DialSpec(id: "mode", type: .choice, default: "in", options: ["in", "out"])
    let seed = DialSpec(id: "seed", type: .seed, default: "a1")
    #expect(Dials.clamp(choice, 1) == "out")
    #expect(Dials.clamp(choice, 2) == "in")
    #expect(Dials.clamp(choice, -1) == "in")
    #expect(Dials.clamp(choice, "out") == "out")
    #expect(Dials.clamp(choice, "sideways") == "in")
    #expect(Dials.clamp(seed, 42) == "42")
    #expect(Dials.clamp(seed, -7) == "-7")
    #expect(Dials.clamp(seed, 9_007_199_254_740_992) == "9007199254740992")
}

@Test func numbersThatArentFiniteFallBack() {
    let spec = DialSpec(id: "n", type: .number, min: 0, max: 10, default: 5)
    #expect(Dials.clamp(spec, .number(.infinity)) == 5)
    #expect(Dials.clamp(spec, .number(.nan)) == 5)
    let open = DialSpec(id: "n", type: .number, default: 1)
    #expect(Dials.clamp(open, .number(-.infinity)) == 1)
    #expect(Dials.clamp(open, 1e300) == .number(1e300))
    let toggle = DialSpec(id: "b", type: .bool, default: true)
    #expect(Dials.clamp(toggle, .number(.nan)) == true)
    #expect(Dials.clamp(toggle, 0) == false)
}

@Test func aBadDefaultDoesntLoop() {
    let spec = DialSpec(id: "mode", type: .choice, default: 7, options: ["in"])
    #expect(Dials.clamp(spec, "x") == 7)
}

// MARK: - Steps

@Test func snapsToTheStepThenClamps() {
    // The grid is 0, 0.4, 0.8, 1.2; 1.2 is past max, so max wins.
    let spec = DialSpec(id: "n", type: .number, min: 0, max: 1, step: 0.4, default: 0)
    #expect(Dials.clamp(spec, 0.9) == 0.8)
    #expect(Dials.clamp(spec, 1.0) == 1)
    #expect(Dials.clamp(spec, 5) == 1)
    #expect(Dials.clamp(spec, -5) == 0)
    // The grid starts at min.
    let offset = DialSpec(id: "n", type: .number, min: 1, max: 10, step: 2, default: 1)
    #expect(Dials.clamp(offset, 4.2) == 5)
}

@Test func stepsLeaveNoFloatNoise() {
    let spec = DialSpec(id: "n", type: .number, min: 0, max: 10, step: 0.1, default: 0)
    #expect(Dials.clamp(spec, 0.3) == 0.3)
    #expect("\(Dials.clamp(spec, .number(0.1 + 0.2)).number ?? -1)" == "0.3")
    for i in 0...100 {
        let n = Dials.clamp(spec, .number(Double(i) * 0.1 + 0.03)).number ?? -1
        let text = "\(n)"
        #expect(text.split(separator: ".").last!.count <= 1, "\(text)")
    }
    // A bound finer than the step is kept, not rounded past.
    let fine = DialSpec(id: "n", type: .number, min: 0, max: 1.25, step: 0.1, default: 0)
    #expect(Dials.clamp(fine, 2) == 1.25)
    #expect(Dials.decimals(0.05) == 2)
    #expect(Dials.decimals(1e-5) == 5)
    #expect(Dials.decimals(1.5e-5) == 6)
    #expect(Dials.decimals(3) == 0)
    #expect(Dials.decimals(250) == 0)
}

// MARK: - Colours

@Test func coloursComeOutCanonical() {
    let spec = DialSpec(id: "ink", type: .color, default: "#000000")
    #expect(Dials.clamp(spec, "#FF48B0") == "#ff48b0")
    #expect(Dials.clamp(spec, "ff48b0") == "#ff48b0")
    #expect(Dials.clamp(spec, " #AbCdEf80 ") == "#abcdef80")
    #expect(Dials.clamp(spec, "+fffff") == "#000000")
    #expect(Dials.clamp(spec, "#+fffff") == "#000000")
    #expect(Dials.clamp(spec, "#-12345") == "#000000")
    #expect(Dials.clamp(spec, "#ff48b") == "#000000")
    #expect(Dials.clamp(spec, "#ff48bg") == "#000000")
    #expect(Dials.clamp(spec, 3) == "#000000")
    #expect(HexColor.parse("+fffff") == nil)
    // A default written in capitals comes out canonical too.
    let loud = DialSpec(id: "ink", type: .color, default: "#FF0000")
    #expect(Dials.clamp(loud, "nope") == "#ff0000")
}

@Test func overridesCompareColoursWithoutCase() {
    let specs = [DialSpec(id: "ink", type: .color, default: "#FF0000"),
                 DialSpec(id: "n", type: .number, min: 0, max: 1, step: 0.1, default: 0.3)]
    #expect(Dials.overrides(specs: specs, values: ["ink": "#ff0000", "n": .number(0.1 + 0.2)]) == [:])
    #expect(Dials.overrides(specs: specs, values: ["ink": "#00ff00", "n": 0.5]) == ["ink": "#00ff00", "n": 0.5])
}

// MARK: - Check

@Test func checkNamesTheTypeADialTakes() {
    let number = DialSpec(id: "size", type: .number, min: 0, max: 1, default: 0)
    let toggle = DialSpec(id: "press", type: .bool, default: true)
    let ink = DialSpec(id: "ink", type: .color, default: "#000000")
    let mode = DialSpec(id: "mode", type: .choice, default: "a", options: ["a", "b", "c"])
    let seed = DialSpec(id: "seed", type: .seed, default: "a1")

    #expect(Dials.check(number, 5) == nil)          // out of range is clamped, not refused
    #expect(Dials.check(number, "5") == "size takes a number")
    #expect(Dials.check(number, .number(.nan)) == "size takes a number")
    #expect(Dials.check(toggle, false) == nil)
    #expect(Dials.check(toggle, 1) == "press takes true or false")
    #expect(Dials.check(ink, "#FF0000") == nil)
    #expect(Dials.check(ink, "red") == "ink takes \"#rrggbb\" or \"#rrggbbaa\"")
    #expect(Dials.check(ink, "ff0000") == "ink takes \"#rrggbb\" or \"#rrggbbaa\"")   // the contract writes the #
    #expect(Dials.check(ink, "#+f0000") != nil)
    #expect(Dials.check(mode, "b") == nil)
    #expect(Dials.check(mode, "d") == "mode takes one of: a, b, c")
    #expect(Dials.check(mode, 1) == "mode takes one of: a, b, c")
    #expect(Dials.check(seed, "riso") == nil)
    #expect(Dials.check(seed, 42) == nil)
    #expect(Dials.check(seed, 4.5) == "seed takes a word or a whole number")
    #expect(Dials.check(seed, true) == "seed takes a word or a whole number")
    #expect(Dials.check(seed, 1e300) != nil)            // would trap on its way to a seed string
}

// MARK: - Roll and labels

@Test func rollsWriteRoundedNumbers() {
    let specs = [
        DialSpec(id: "unit", type: .number, min: 0, max: 1, default: 0),
        DialSpec(id: "wide", type: .number, min: 0, max: 100, default: 0, sweet: [10, 90]),
        DialSpec(id: "stepped", type: .number, min: 0, max: 1, step: 0.05, default: 0),
    ]
    func places(_ n: Double) -> Int {
        let text = "\(n)"
        return text.contains("e") ? 99 : (text.split(separator: ".").last.map { $0 == "0" ? 0 : $0.count } ?? 0)
    }
    var rng = SplitMix64(state: 7)
    for _ in 0..<200 {
        let values = Dials.roll(specs: specs, current: [:], using: &rng)
        #expect(places(values["unit"]?.number ?? -1) <= 4)
        #expect(places(values["wide"]?.number ?? -1) <= 2)
        let stepped = values["stepped"]?.number ?? -1
        #expect(places(stepped) <= 2)
        #expect(abs((stepped / 0.05).rounded() * 0.05 - stepped) < 1e-9)
    }
}

@Test func dialLabelsDefaultToSentenceCase() {
    #expect(DialSpec(id: "ink_weight", type: .number, default: 0).displayLabel == "Ink weight")
    #expect(DialSpec(id: "ink_weight", label: "Weight", type: .number, default: 0).displayLabel == "Weight")
}
