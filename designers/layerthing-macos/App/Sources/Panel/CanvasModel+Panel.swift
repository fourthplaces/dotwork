import LayerThingEngine

/// What Roll and Reset cover, shared by the panel and the menus so they agree on what's enabled.
extension CanvasModel {
    /// Roll covers visible live dials that no state is setting right now and the designer isn't holding. The model
    /// skips locked ones.
    var rollableDialIDs: [String] {
        let driven = dialDrivers
        return dialSpecs.filter { $0.hidden != true && $0.isLive && driven[$0.id] == nil && !isHeld($0.id) }.map(\.id)
    }

    /// Reset covers visible, unlocked dials that no state is setting right now and the designer isn't holding.
    /// Hidden ones are Claude's; locked ones are being kept.
    var resettableDialIDs: [String] {
        let driven = dialDrivers
        return dialSpecs.filter { $0.hidden != true && !locked.contains($0.id) && driven[$0.id] == nil && !isHeld($0.id) }.map(\.id)
    }

    /// Some dial Roll covers isn't locked.
    var canRoll: Bool { rollableDialIDs.contains { !locked.contains($0) } }

    /// Some dial Reset covers isn't at its default.
    var canReset: Bool { resettableDialIDs.contains { !isAtDefault($0) } }

    /// Compares clamped values on both sides, as the board file does: "#FF0000" is the default "#ff0000",
    /// and a default outside the dial's range counts as the value it clamps to.
    func isAtDefault(_ id: String) -> Bool {
        guard let spec = spec(for: id) else { return true }
        return Dials.clamp(spec, values[id] ?? spec.default) == Dials.clamp(spec, spec.default)
    }

    /// A layer's name as the panel shows it: its label, or its id with a capital. The default layer has no id.
    func layerLabel(_ id: String) -> String {
        if id.isEmpty { return "Default" }
        return look?.layers?.first { $0.id == id }?.displayLabel ?? LabelText.fromID(id)
    }

    /// A state's name as the panel shows it.
    func stateLabel(_ id: String) -> String {
        look?.states?.first { $0.id == id }?.displayLabel ?? LabelText.fromID(id)
    }
}
