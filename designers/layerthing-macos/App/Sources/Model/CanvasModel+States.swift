import Foundation
import QuartzCore
import LayerThingEngine

/// The states runtime's bookkeeping for one canvas. See "States" in docs/CONTRACT.md.
///
/// The canvas clock reads seconds since the canvas showed its first frame and restarts on reload, so
/// load animations play. Input changes are kept as events at canvas time and replayed through
/// `StateMachine.evaluate` from an epoch. Once an evaluation has taken in the events, the epoch moves up
/// to that moment, carrying where each layer stood (at rest or mid-transition) and the inputs, so the
/// history never grows, even while a look loops and never rests (a long scroll scrub would otherwise
/// replay thousands of events every frame).
struct StateRun {
    /// Host time (CACurrentMediaTime) at which the canvas clock read 0. Nil while loading: time holds at 0.
    var start: CFTimeInterval?
    /// Canvas time the event log counts from.
    var epoch: Double = 0
    /// Inputs as they stood at the epoch, for layers with no carry.
    var epochInputs: [String: JSONValue] = [:]
    /// Where each layer stood at the epoch, by layer id. Empty at load: layers start at `initial`.
    var carry: [String: StateMachine.Carry] = [:]
    /// Input changes and taps since the epoch, at canvas time.
    var events: [StateMachine.InputEvent] = []
    /// Canvas time of the latest input change or tap.
    var lastInput: Double = 0
    /// A layer is mid-transition.
    var transitioning = false
}

extension CanvasModel {
    // MARK: - Clock

    /// Seconds on the canvas clock at a host time. 0 until the clock starts.
    func canvasTime(at hostTime: CFTimeInterval = CACurrentMediaTime()) -> Double {
        guard let start = run.start else { return 0 }
        return max(0, hostTime - start)
    }

    /// Seconds since the latest input change or tap, or since the clock started.
    func secondsSinceInput(at hostTime: CFTimeInterval = CACurrentMediaTime()) -> Double {
        max(0, canvasTime(at: hostTime) - run.lastInput)
    }

    var clockRunning: Bool { run.start != nil }

    /// A layer is mid-transition, as of the last evaluation.
    var isTransitioning: Bool { run.transitioning }

    /// The renderer is loading: hold time at 0 and drop the history, keeping the current inputs.
    func stopClock() {
        run = StateRun(epochInputs: inputValues)
        refreshRendered(push: false)
    }

    /// The renderer shows its first frame: start time at 0 now.
    func startClock() {
        run = StateRun(start: CACurrentMediaTime(), epochInputs: inputValues)
        refreshRendered()
    }

    // MARK: - Evaluation

    /// Bring `renderedValues` and `layerStatus` to a host time (now by default), push what changed to
    /// the renderer, and ask for ticks while a layer moves. Returns whether ticks should continue.
    @discardableResult
    func refreshRendered(at hostTime: CFTimeInterval = CACurrentMediaTime(), push: Bool = true) -> Bool {
        let time = canvasTime(at: hostTime)
        let (rendered, layers, moving, carry) = evaluateStates(at: time)
        let changed = Set(renderedValues.keys).union(rendered.keys).filter { renderedValues[$0] != rendered[$0] }
        if !changed.isEmpty { renderedValues = rendered }
        if layers != layerStatus { layerStatus = layers }
        let drivers = drivers(layers)
        if drivers != dialDrivers { dialDrivers = drivers }
        run.transitioning = moving
        if run.events.contains(where: { $0.time <= time }) { settle(at: time, carry: carry) }
        if push && !changed.isEmpty { host?.dialsDidChange(changed.sorted()) }
        let ticking = moving && clockRunning
        if ticking { onNeedsTicks?() }
        return ticking
    }

    /// `values` with the states applied, each layer's status, whether any layer is mid-transition, and where
    /// each layer stands (see `settle`). The default layer "" is left out of the status unless it has states.
    private func evaluateStates(at time: Double)
        -> ([String: JSONValue], [String: StateMachine.LayerStatus], Bool, [String: StateMachine.Carry]) {
        guard let look, !(look.states ?? []).isEmpty else { return (values, [:], false, [:]) }
        let events = run.events.map { event -> StateMachine.InputEvent in
            var e = event
            e.time -= run.epoch
            return e
        }
        let evaluation = StateMachine.evaluate(look: look, inputs: run.epochInputs, events: events,
                                               time: time - run.epoch, base: values, carry: run.carry)
        var rendered = values
        for (id, value) in evaluation.values { rendered[id] = value }
        var layers = evaluation.layers
        if layers[""]?.state == nil { layers[""] = nil }
        return (rendered, layers, layers.values.contains { $0.progress < 1 }, evaluation.carry)
    }

    /// The events up to `time` are taken in: move the epoch to `time`, carrying where each layer stands, so
    /// the event log starts empty again. Events after `time` stay.
    private func settle(at time: Double, carry: [String: StateMachine.Carry]) {
        run.epoch = time
        run.epochInputs = inputValues
        run.carry = carry
        run.events.removeAll { $0.time <= time }
    }

    // MARK: - Inputs

    /// Dials some state of a layer names, mapped to the layer id ("" for the default layer): the dials a
    /// state may set. Which ones a state is setting right now is `dialDrivers`.
    var stateOwnedDials: [String: String] {
        guard let look else { return [:] }
        let dialIDs = Set(look.dials.map(\.id))
        let declared = look.layers ?? []
        var owner: [String: String] = [:]
        for layer in declared {
            for dial in layer.dials where dialIDs.contains(dial) && owner[dial] == nil { owner[dial] = layer.id }
        }
        let layerIDs = Set(declared.map(\.id))
        var driven: [String: String] = [:]
        for state in look.states ?? [] {
            let layer = state.layer.flatMap { layerIDs.contains($0) ? $0 : nil } ?? ""
            for dial in state.values.keys where dialIDs.contains(dial) && (owner[dial] ?? "") == layer {
                driven[dial] = layer
            }
        }
        return driven
    }

    /// Set look inputs (numbers, choices, bools) by id, as events at the current canvas time.
    /// Values `checkInputs` would refuse are skipped.
    func setInputs(_ values: [String: JSONValue]) {
        let time = canvasTime()
        var changed = false
        for (id, value) in values.sorted(by: { $0.key < $1.key }) {
            guard let spec = inputSpec(id), (try? Self.check(value, for: spec)) != nil, inputValues[id] != value else { continue }
            inputValues[id] = value
            run.events.append(StateMachine.InputEvent(time: time, input: id, value: value))
            changed = true
        }
        guard changed else { return }
        run.lastInput = time
        refreshRendered()
    }

    /// Fire a trigger input, such as a tap, at the current canvas time.
    /// Returns false when no transition fired (no state answers this trigger right now).
    @discardableResult
    func trigger(_ input: String) -> Bool {
        guard inputSpec(input)?.kind == .trigger else { return false }
        refreshRendered()
        let before = layerStatus
        let time = canvasTime()
        run.events.append(StateMachine.InputEvent(time: time, input: input))
        run.lastInput = time
        refreshRendered()
        return layerStatus.contains { id, status in
            guard let was = before[id] else { return true }
            return status.state != was.state || status.progress < was.progress
        }
    }

    /// Dials a state is setting given each layer's status (see `dialDrivers`). A layer at rest drives only
    /// the dials its state names; mid-transition it drives every dial its states name.
    private func drivers(_ layerStatus: [String: StateMachine.LayerStatus]) -> [String: DialDriver] {
        guard let look else { return [:] }
        let states = look.states ?? []
        let declared = Set((look.layers ?? []).map(\.id))
        var drivers: [String: DialDriver] = [:]
        for (dial, layer) in stateOwnedDials {
            guard let status = layerStatus[layer], let state = status.state else { continue }
            let named = states.contains { candidate in
                candidate.id == state && (candidate.layer.flatMap { declared.contains($0) ? $0 : nil } ?? "") == layer
                    && candidate.values[dial] != nil
            }
            if named || status.progress < 1 { drivers[dial] = DialDriver(layer: layer, state: state) }
        }
        return drivers
    }

    /// Where each blend layer sits along its stops, 0 at the first stop and 1 at the last, by layer id.
    var blendPositions: [String: Double] {
        var positions: [String: Double] = [:]
        for layer in look?.layers ?? [] {
            guard let blend = layer.blend else { continue }
            let stops = blend.stops.compactMap { $0.first?.number }.sorted()
            guard let first = stops.first, let last = stops.last else { continue }
            let x = inputValues[blend.input]?.number ?? first
            positions[layer.id] = last > first ? min(1, max(0, (x - first) / (last - first))) : 0
        }
        return positions
    }

    func inputSpec(_ id: String) -> InputSpec? { look?.inputs?.first { $0.id == id } }

    /// Why `setInputs` would refuse these values, as a plain error.
    func checkInputs(_ values: [String: JSONValue]) throws {
        for (id, value) in values.sorted(by: { $0.key < $1.key }) {
            let spec = try knownInput(id)
            if spec.kind == .trigger { throw CommandError("\(id) is a trigger. Fire it with inputs.trigger.") }
            try Self.check(value, for: spec)
        }
    }

    /// Why `trigger` would refuse this input, as a plain error.
    func checkTrigger(_ id: String) throws {
        let spec = try knownInput(id)
        guard spec.kind == .trigger else { throw CommandError("\(id) isn't a trigger. Set it with inputs.set.") }
    }

    private func knownInput(_ id: String) throws -> InputSpec {
        let inputs = look?.inputs ?? []
        guard !inputs.isEmpty else { throw CommandError("\(self.id) has no inputs.") }
        guard let spec = inputs.first(where: { $0.id == id }) else {
            throw CommandError("No input \(id) on \(self.id). Inputs: \(inputs.map(\.id).joined(separator: ", "))")
        }
        return spec
    }

    private static func check(_ value: JSONValue, for spec: InputSpec) throws {
        switch spec.kind {
        case .number:
            guard let n = value.number, n.isFinite else { throw CommandError("\(spec.id) takes a number.") }
        case .bool:
            guard value.bool != nil else { throw CommandError("\(spec.id) takes true or false.") }
        case .choice:
            let options = spec.options ?? []
            guard let s = value.string, options.isEmpty || options.contains(s) else {
                throw CommandError("\(spec.id) takes one of: \(options.joined(separator: ", ")).")
            }
        case .trigger:
            throw CommandError("\(spec.id) is a trigger. Fire it with inputs.trigger.")
        case .image:
            throw CommandError("\(spec.id) is an image input, which can't be set yet.")
        case .unknown:
            break
        }
    }

    // MARK: - Node view

    /// Read graph.json again. A file that doesn't parse keeps the last good graph and logs why.
    func reloadGraph() {
        guard let folder = lookFolder else {
            graph = nil
            return
        }
        do {
            let fresh = try LookFile.loadGraph(folder: folder)
            if fresh != graph { graph = fresh }
        } catch {
            log(level: "error", text: "graph.json: \(BoardModel.describe(error))")
        }
        refreshWarnings()
    }

    /// Ask LookValidator about the look and its graph again.
    func refreshWarnings() {
        let fresh = look.map { LookValidator.problems($0, graph: graph) } ?? []
        if fresh != warnings { warnings = fresh }
    }

    /// The node view to show: graph.json, or one node per dial group, with positions filled in.
    var viewGraph: GraphSpec {
        (graph ?? GraphSpec.fallback(for: look ?? Look(name: title, outputs: [], dials: dialSpecs))).laidOut()
    }
}
