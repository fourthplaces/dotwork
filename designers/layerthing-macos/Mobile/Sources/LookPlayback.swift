import Foundation
import LayerThingEngine

/// The canvas clock: seconds the player has been running, held still while the app is in the background.
struct PlayerClock {
    private var banked = 0.0
    private var runningSince: Double?

    var isRunning: Bool { runningSince != nil }

    mutating func start(now: Double) {
        if runningSince == nil { runningSince = now }
    }

    mutating func stop(now: Double) {
        guard let since = runningSince else { return }
        banked += max(0, now - since)
        runningSince = nil
    }

    func time(now: Double) -> Double {
        banked + (runningSince.map { max(0, now - $0) } ?? 0)
    }
}

/// A look's states run live with the engine's `StateMachine`: taps on its trigger input go in as events,
/// and each frame reads the dial values at the canvas clock. Each evaluation hands its `carry` to the next,
/// so the events never pile up; once every layer rests, the values are kept and nothing is evaluated
/// until the next tap or preset.
struct LookPlayback {
    /// What a frame draws with.
    struct Frame {
        var values: [String: JSONValue]
        var layers: [String: StateMachine.LayerStatus]
        /// False when the values are the kept ones from an earlier frame.
        var fresh: Bool

        var isResting: Bool { layers.values.allSatisfy { $0.progress >= 1 } }
        func number(_ dial: String) -> Double? { values[dial]?.number }
        func state(_ layer: String) -> String? { layers[layer]?.state ?? nil }
    }

    let look: Look
    /// The input a tap fires: the look's first trigger.
    let trigger: InputSpec?
    private(set) var base: [String: JSONValue]
    /// Canvas time of the last tap.
    private(set) var lastTap: Double?
    private var carry: [String: StateMachine.Carry] = [:]
    /// The canvas time the carry counts from.
    private var carriedAt = 0.0
    /// Taps since the carry, timed from `carriedAt`.
    private var pending: [StateMachine.InputEvent] = []
    private var resting: Frame?

    init(look: Look, dials: [String: JSONValue] = [:]) {
        self.look = look
        trigger = look.inputs?.first(where: { $0.kind == .trigger })
        base = Dials.resolved(specs: look.dials, overrides: dials)
    }

    /// A preset's values under the states. Where the layers are is kept.
    mutating func use(dials: [String: JSONValue]) {
        base = Dials.resolved(specs: look.dials, overrides: dials)
        resting = nil
    }

    /// Sets one dial's base value under the states, fitted by `Dials.clamp` as the look declares it. The
    /// kept frame is dropped so the next frame draws with it. Returns the fitted value, or nil when the
    /// look has no such dial.
    @discardableResult
    mutating func set(dial id: String, to value: JSONValue) -> JSONValue? {
        guard let spec = look.dials.first(where: { $0.id == id }) else { return nil }
        let fitted = Dials.clamp(spec, value)
        base[id] = fitted
        resting = nil
        return fitted
    }

    /// Fires the trigger at canvas time `time`. False when the look has no trigger.
    @discardableResult
    mutating func tap(at time: Double) -> Bool {
        guard let trigger else { return false }
        pending.append(StateMachine.InputEvent(time: max(0, time - carriedAt), input: trigger.id))
        lastTap = time
        resting = nil
        return true
    }

    /// `LTFrame.seconds`: since the last tap, else since the clock started.
    func seconds(at time: Double) -> Double {
        max(0, time - (lastTap ?? 0))
    }

    mutating func frame(at time: Double) -> Frame {
        if var kept = resting {
            kept.fresh = false
            return kept
        }
        let elapsed = max(0, time - carriedAt)
        let evaluation = StateMachine.evaluate(look: look, events: pending, time: elapsed, base: base, carry: carry)
        carry = evaluation.carry
        carriedAt += elapsed
        pending = []
        let frame = Frame(values: evaluation.values, layers: evaluation.layers, fresh: true)
        resting = frame.isResting ? frame : nil
        return frame
    }

    /// Where the layers are, as the look labels its states: "Stirred", or "Calm" while heading there.
    func describe(_ frame: Frame) -> String {
        let states = look.states ?? []
        return frame.layers.keys.sorted().compactMap { layer in
            guard let id = frame.layers[layer]?.state else { return nil }
            return states.first(where: { $0.id == id && ($0.layer ?? "") == layer })?.displayLabel ?? LabelText.fromID(id)
        }.joined(separator: ", ")
    }
}
