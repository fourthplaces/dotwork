import Foundation
import LayerThingEngine
import QuartzCore

/// A canvas's clock and how far its states have been evaluated.
///
/// Each evaluation starts from `carry` at `epoch` (canvas seconds) with the inputs as they stood then, and
/// consumes the input events up to the moment it evaluates; that moment becomes the next epoch. Events
/// stay in canvas time until consumed, so a frame for an earlier moment leaves later ones waiting.
struct StateRun {
    /// Host time (`CACurrentMediaTime`) the clock started; nil while it is stopped (time stays 0).
    var start: CFTimeInterval?
    var epoch: Double = 0
    var epochInputs: [String: JSONValue] = [:]
    var carry: [String: StateMachine.Carry] = [:]
    var events: [StateMachine.InputEvent] = []
    /// Canvas time of the newest input.
    var lastInput: Double = 0
}

extension CanvasModel {
    // MARK: - Clock

    /// Seconds since the canvas clock started, at a host time; 0 while it is stopped.
    func canvasTime(at hostTime: CFTimeInterval = CACurrentMediaTime()) -> Double {
        guard let start = run.start else { return 0 }
        return max(0, hostTime - start)
    }

    func secondsSinceInput(at hostTime: CFTimeInterval = CACurrentMediaTime()) -> Double {
        max(0, canvasTime(at: hostTime) - run.lastInput)
    }

    var clockRunning: Bool { run.start != nil }

    /// Some layer is between states. A blend layer follows its input with no clock, so it never counts.
    var isTransitioning: Bool {
        let blends = Set((look?.layers ?? []).filter { $0.blend != nil }.map(\.id))
        return layerStatus.contains { !blends.contains($0.key) && $0.value.progress < 1 }
    }

    /// Back to time 0 and the initial states. Inputs keep their values.
    func stopClock() {
        let inputs = run.epochInputs
        run = StateRun()
        run.epochInputs = inputs
        refreshRendered(push: true)
    }

    func startClock() {
        guard run.start == nil else { return }
        run.start = CACurrentMediaTime() - run.epoch
        if refreshRendered(push: true) { onNeedsTicks?() }
    }

    // MARK: - Evaluating

    /// Evaluates the states at a host time and publishes the rendered values, layer status and drivers.
    /// With `push`, the host hears which rendered values changed. Returns whether anything still moves (a
    /// transition runs, or input events wait for a later moment), so a ticker knows to keep going.
    @discardableResult
    func refreshRendered(at hostTime: CFTimeInterval = CACurrentMediaTime(), push: Bool = true) -> Bool {
        guard let look else {
            publish(rendered: values, layers: [:], push: push)
            if !dialDrivers.isEmpty { dialDrivers = [:] }
            run.events.removeAll()
            return false
        }
        let time = max(canvasTime(at: hostTime), run.epoch)
        var due: [StateMachine.InputEvent] = []
        var later: [StateMachine.InputEvent] = []
        for event in run.events {
            if event.time <= time { due.append(event) } else { later.append(event) }
        }
        let epoch = run.epoch
        let relative = due.map { StateMachine.InputEvent(time: $0.time - epoch, input: $0.input, value: $0.value) }
        let result = StateMachine.evaluate(look: look, inputs: run.epochInputs, events: relative, time: time - epoch,
                                           base: values, carry: run.carry)
        run.carry = result.carry
        run.epoch = time
        run.events = later
        for event in due where inputSpec(event.input)?.kind != .trigger {
            run.epochInputs[event.input] = event.value
        }
        let inputs = shownInputs
        if inputValues != inputs { inputValues = inputs }
        publish(rendered: result.values, layers: result.layers, push: push)
        let drivers = currentDrivers()
        if dialDrivers != drivers { dialDrivers = drivers }
        return isTransitioning || !run.events.isEmpty
    }

    private func publish(rendered: [String: JSONValue], layers: [String: StateMachine.LayerStatus], push: Bool) {
        if layerStatus != layers { layerStatus = layers }
        var merged = values
        for (id, value) in rendered { merged[id] = value }
        let ids = Set(merged.keys).union(renderedValues.keys)
        let changed = orderedIDs(ids.filter { merged[$0] != renderedValues[$0] })
        guard !changed.isEmpty else { return }
        renderedValues = merged
        if push {
            host?.dialsDidChange(changed)
            onDialsChanged?(changed)
        }
    }

    /// Non-trigger inputs with the values they have now.
    private var shownInputs: [String: JSONValue] {
        var shown: [String: JSONValue] = [:]
        for input in look?.inputs ?? [] where input.kind != .trigger {
            if let value = run.epochInputs[input.id] { shown[input.id] = value }
        }
        return shown
    }

    // MARK: - Driven dials

    /// Each dial a state can set, with the layer that owns it: a layer owns the dials it lists, and the
    /// default layer ("") owns the rest of what its states name.
    var stateOwnedDials: [String: String] {
        guard let look else { return [:] }
        var owners: [String: String] = [:]
        for layer in look.layers ?? [] {
            for dial in layer.dials where owners[dial] == nil { owners[dial] = layer.id }
        }
        for state in look.states ?? [] where (state.layer ?? "").isEmpty {
            for dial in state.values.keys where owners[dial] == nil { owners[dial] = "" }
        }
        return owners
    }

    /// The dials states are setting right now. At rest, a layer drives what its current state names; mid
    /// transition, everything its states name; a blend, what the states on either side of its input name.
    private func currentDrivers() -> [String: DialDriver] {
        guard let look, let states = look.states, !states.isEmpty else { return [:] }
        let owners = stateOwnedDials
        var drivers: [String: DialDriver] = [:]
        for (layerID, status) in layerStatus {
            let ownStates = states.filter { ($0.layer ?? "") == layerID }
            var named = Set<String>()
            var stateID = status.state ?? ""
            if let blend = look.layers?.first(where: { $0.id == layerID })?.blend {
                let bracket = blendBracket(blend)
                for id in bracket {
                    if let state = states.first(where: { $0.id == id }) { named.formUnion(state.values.keys) }
                }
                if stateID.isEmpty, let first = bracket.first { stateID = first }
            } else if status.progress < 1 {
                for state in ownStates { named.formUnion(state.values.keys) }
            } else if let current = status.state,
                      let state = ownStates.first(where: { $0.id == current }) ?? states.first(where: { $0.id == current }) {
                named.formUnion(state.values.keys)
            }
            for dial in named where owners[dial] == layerID {
                drivers[dial] = DialDriver(layer: layerID, state: stateID)
            }
        }
        return drivers
    }

    /// The blend's stops in order of position, as (position, state).
    private func blendStops(_ blend: BlendSpec) -> [(Double, String)] {
        blend.stops.compactMap { pair -> (Double, String)? in
            guard pair.count >= 2, let position = pair[0].number, let state = pair[1].string else { return nil }
            return (position, state)
        }.sorted { $0.0 < $1.0 }
    }

    /// The states on either side of the blend input's value (one when it sits on or past a stop).
    private func blendBracket(_ blend: BlendSpec) -> [String] {
        let stops = blendStops(blend)
        guard let first = stops.first, let last = stops.last else { return [] }
        let x = inputNumber(blend.input)
        if x <= first.0 { return [first.1] }
        if x >= last.0 { return [last.1] }
        for (a, b) in zip(stops, stops.dropFirst()) where x >= a.0 && x <= b.0 {
            if x == a.0 { return [a.1] }
            if x == b.0 { return [b.1] }
            return [a.1, b.1]
        }
        return [last.1]
    }

    private func inputNumber(_ id: String) -> Double {
        run.epochInputs[id]?.number ?? inputSpec(id)?.min ?? 0
    }

    /// For each blend layer whose input sits strictly between its first and last stops, how far along
    /// (0 to 1).
    var blendPositions: [String: Double] {
        var positions: [String: Double] = [:]
        for layer in look?.layers ?? [] {
            guard let blend = layer.blend else { continue }
            let points = blend.stops.compactMap { $0.first?.number }
            guard let low = points.min(), let high = points.max(), high > low else { continue }
            let x = inputValues[blend.input]?.number ?? inputSpec(blend.input)?.min ?? 0
            if x > low && x < high { positions[layer.id] = (x - low) / (high - low) }
        }
        return positions
    }

    // MARK: - Inputs

    func inputSpec(_ id: String) -> InputSpec? { look?.inputs?.first { $0.id == id } }

    /// New input values, as events at the current canvas moment. They are consumed at once, so values set
    /// while a loop runs never pile up.
    func setInputs(_ values: [String: JSONValue]) {
        guard !values.isEmpty else { return }
        let now = CACurrentMediaTime()
        let time = max(canvasTime(at: now), run.epoch)
        for id in values.keys.sorted() {
            guard var value = values[id] else { continue }
            if let input = inputSpec(id), input.kind == .number, let n = value.number, n.isFinite {
                value = .number(min(max(n, input.min ?? 0), input.max ?? 1))
            }
            run.events.append(StateMachine.InputEvent(time: time, input: id, value: value))
        }
        run.lastInput = time
        if refreshRendered(at: now) { onNeedsTicks?() }
    }

    /// Fires a trigger input. True when some layer answered it. The host hears of every trigger taken,
    /// once, whether or not a layer answered it.
    func trigger(_ input: String) -> Bool {
        guard inputSpec(input)?.kind == .trigger else { return false }
        let now = CACurrentMediaTime()
        refreshRendered(at: now)
        let before = layerStatus
        let time = max(canvasTime(at: now), run.epoch)
        run.events.append(StateMachine.InputEvent(time: time, input: input))
        run.lastInput = time
        if refreshRendered(at: now) { onNeedsTicks?() }
        host?.triggerDidFire(input)
        return layerStatus != before
    }

    /// Refuses input values of the wrong kind, naming every problem; nothing is set.
    func checkInputs(_ values: [String: JSONValue]) throws {
        let inputs = look?.inputs ?? []
        var problems: [String] = []
        for id in values.keys.sorted() {
            guard let input = inputSpec(id), let value = values[id] else { throw noInput(id, inputs) }
            if let problem = Self.inputProblem(input, value) { problems.append(problem) }
        }
        if !problems.isEmpty { throw CommandError(problems.joined(separator: "; ") + ". Nothing was changed.") }
    }

    func checkTrigger(_ id: String) throws {
        guard let input = inputSpec(id) else { throw noInput(id, look?.inputs ?? []) }
        guard input.kind == .trigger else { throw CommandError("\(id) isn't a trigger. Set it with inputs.set.") }
    }

    private func noInput(_ id: String, _ inputs: [InputSpec]) -> CommandError {
        if inputs.isEmpty { return CommandError("\(title) has no inputs.") }
        return CommandError("No input \(id). Inputs: \(inputs.map(\.id).joined(separator: ", "))")
    }

    static func inputProblem(_ input: InputSpec, _ value: JSONValue) -> String? {
        switch input.kind {
        case .number:
            guard let n = value.number, n.isFinite else { return "\(input.id) takes a number" }
            return nil
        case .bool:
            return value.bool == nil ? "\(input.id) takes true or false" : nil
        case .choice:
            let options = input.options ?? []
            guard let word = value.string, options.contains(word) else {
                return "\(input.id) takes one of: \(options.joined(separator: ", "))"
            }
            return nil
        case .image:
            return value.string == nil ? "\(input.id) takes an image path or URL" : nil
        case .trigger:
            return "\(input.id) is a trigger. Fire it with inputs.trigger"
        case .unknown(let word):
            return "\(input.id) is a \(word) input, which this build doesn't know"
        }
    }

    // MARK: - Graph and warnings

    /// Reads graph.json again (only the node view changes) and checks the look with it.
    func reloadGraph() {
        loadGraph()
        refreshWarnings()
    }

    /// graph.json, if the look has one. One that can't be read is logged, and the last good one stays.
    func loadGraph() {
        guard spec.url == nil, let folder = lookFolder else {
            if graph != nil { graph = nil }
            return
        }
        do {
            let new = try LookFile.loadGraph(folder: folder)
            if graph != new { graph = new }
        } catch {
            log(level: "error", text: "Can't read \(LookFile.graphName): \(BoardModel.describe(error))")
        }
    }

    func refreshWarnings() {
        let new = look.map { LookValidator.problems($0, graph: graph) } ?? []
        if warnings != new { warnings = new }
    }

    /// The node view: graph.json when there is one, else one the look's dials suggest.
    var viewGraph: GraphSpec {
        if let graph { return graph }
        var base = look ?? Look(name: title, outputs: [], dials: [])
        base.dials = dialSpecs
        return GraphSpec.fallback(for: base)
    }
}
