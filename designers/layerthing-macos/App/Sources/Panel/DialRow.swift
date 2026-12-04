import AppKit
import SwiftUI
import LayerThingEngine

/// One dial in the panel or on a graph node: label, cost badge, value, roll and lock on one line. A
/// slider gets a full-width line under it, so it has the whole width to travel; so do segments too
/// wide to fit. Every control is a system control at the small size. While a state sets the dial, it
/// shows the rendered value, read-only. Rows Claude just changed glow for a few seconds, and rows
/// for a hovered graph node (or the hovered row's node) are highlighted in both places.
struct DialRow: View {
    let spec: DialSpec
    let canvas: CanvasModel

    /// How long a row stays tinted after Claude changes it.
    static let claudeTint: Duration = .seconds(4)

    @State private var flash = false
    @State private var fromClaude = false
    @State private var hovering = false
    /// The value a sideways drag on the name started from.
    @State private var scrubStart: Double?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.showsDialHighlight) private var showsHighlight

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if let driver = canvas.dialDrivers[spec.id] {
                drivenRow(driver)
            } else if usesSegments {
                // Segments on the label line, else on their own line, else a pop-up menu.
                ViewThatFits(in: .horizontal) {
                    labelLine { segments }
                    VStack(alignment: .leading, spacing: 4) {
                        labelLine { EmptyView() }
                        segments
                    }
                    labelLine { inlineControl }
                }
            } else if spec.type == .color {
                // The sweet-spot colours sit in the row, beside the well, while they fit. When the row
                // runs short the hex field goes first, then swatches from the end, three at least.
                ViewThatFits(in: .horizontal) {
                    if !sweetColors.isEmpty {
                        labelLine { HStack(spacing: 6) { swatches(6); hexField; inlineControl } }
                        labelLine { HStack(spacing: 6) { swatches(6); inlineControl } }
                        if sweetColors.count > 5 { labelLine { HStack(spacing: 6) { swatches(5); inlineControl } } }
                        if sweetColors.count > 4 { labelLine { HStack(spacing: 6) { swatches(4); inlineControl } } }
                        if sweetColors.count > 3 { labelLine { HStack(spacing: 6) { swatches(3); inlineControl } } }
                    }
                    labelLine { HStack(spacing: 6) { hexField; inlineControl } }
                    labelLine { inlineControl }
                }
            } else {
                labelLine { inlineControl }
                if spec.type == .number { slider }
            }
        }
        .background {
            RoundedRectangle(cornerRadius: 6)
                .fill(.tint.opacity(fromClaude ? 0.14 : isHighlighted ? 0.08 : 0))
                .padding(-5)
        }
        .contextMenu { menu }
        .onHover { inside in
            hovering = inside
            if inside { canvas.highlightedDials = [spec.id] } else if canvas.highlightedDials == [spec.id] { canvas.highlightedDials = [] }
        }
        .task(id: canvas.lastChanges[spec.id]?.date) { await glowIfClaude() }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(spec.displayLabel)
        .accessibilityValue(accessibilityState)
        .accessibilityAction(named: "Reset to Default") { canvas.reset([spec.id]) }
    }

    /// Highlighted from elsewhere: a hovered graph node, or this dial's row in the other view.
    /// The row under the pointer doesn't light itself.
    private var isHighlighted: Bool { showsHighlight && canvas.highlightedDials.contains(spec.id) && !hovering }

    private var accessibilityState: String {
        [isChanged ? "Changed" : nil, fromClaude ? "Changed by Claude" : nil,
         isWaiting ? "Claude’s value waits for you to let go" : nil].compactMap(\.self).joined(separator: ", ")
    }

    /// Claude set this dial while the designer holds it; the value lands on release.
    private var isWaiting: Bool { canvas.isWaiting(spec.id) }

    /// Tint the row while Claude's latest change to it is recent.
    private func glowIfClaude() async {
        guard let change = canvas.lastChanges[spec.id], change.origin == .claude else { return }
        let left = Self.claudeTint - .seconds(Date().timeIntervalSince(change.date))
        guard left > .zero else { return }
        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.2)) { fromClaude = true }
        try? await Task.sleep(for: left)
        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.8)) { fromClaude = false }
    }

    private func labelLine(@ViewBuilder value: () -> some View) -> some View {
        HStack(spacing: 6) {
            name
            if !spec.isLive, let cost = spec.cost { CostBadge(cost: cost) }
            Spacer(minLength: 4)
            value()
            actions
        }
    }

    /// The dial's name, with a dot while it differs from the default. Double-click it to reset.
    private var name: some View {
        HStack(spacing: 4) {
            Text(spec.displayLabel)
                .font(.subheadline)
                .lineLimit(1)
            if isChanged {
                Circle()
                    .fill(.tint)
                    .frame(width: 5, height: 5)
                    .accessibilityHidden(true)
            }
            if fromClaude || isWaiting {
                // The glow says it too, but not to everyone: this mark doesn't rest on colour alone. While
                // The designer holds the dial, it says Claude's value is waiting for their release.
                Image(systemName: "sparkle")
                    .font(.caption2)
                    .foregroundStyle(.tint)
                    .help(isWaiting ? "Claude set this; it lands when you let go" : "Claude changed this")
                    .accessibilityHidden(true)
                    .transition(.opacity)
            }
        }
        .contentShape(.rect)
        .onTapGesture(count: 2) { if isChanged { canvas.reset([spec.id]) } }
        .gesture(scrub, isEnabled: spec.type == .number)
        .pointerStyle(spec.type == .number ? .columnResize : .default)
        .help(nameHelp)
    }

    /// What the dial does, when the look says, then how to reset or scrub it.
    private var nameHelp: String {
        var lines: [String] = []
        if let help = spec.help, !help.isEmpty { lines.append(help) }
        if isChanged { lines.append("Changed. Double-click to reset.") }
        if spec.type == .number { lines.append("Drag sideways to change. Shift is coarse, Option is fine.") }
        return lines.joined(separator: "\n")
    }

    /// Drag a number dial's name sideways to change it: two points a step, Shift ten times as far,
    /// Option a tenth. The whole drag is one undo step, like a slider drag.
    private var scrub: some Gesture {
        DragGesture(minimumDistance: 3)
            .onChanged { drag in
                if scrubStart == nil {
                    scrubStart = number
                    canvas.beginInteractiveEdit(spec.id)
                }
                let flags = NSEvent.modifierFlags
                let factor = flags.contains(.shift) ? 10.0 : flags.contains(.option) ? 0.1 : 1.0
                let size = PanelNumber.stepSize(step: spec.step, digits: fractionDigits) * factor
                let steps = (drag.translation.width / 2).rounded()
                let target = PanelNumber.tidy((scrubStart ?? number) + steps * size)
                canvas.set([spec.id: .number(Swift.min(Swift.max(target, range.lowerBound), range.upperBound))])
            }
            .onEnded { _ in
                scrubStart = nil
                canvas.endInteractiveEdit(spec.id)
            }
    }

    @ViewBuilder private var menu: some View {
        if canvas.dialDrivers[spec.id] == nil {
            Button("Roll") { canvas.roll([spec.id]) }
                .disabled(isLocked)
            Button(isLocked ? "Unlock" : "Lock") { canvas.toggleLock(spec.id) }
        }
        Button("Reset to Default") { canvas.reset([spec.id]) }
            .disabled(!isChanged)
        Divider()
        Button("Copy Value") {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(PanelText.plain(canvas.renderedValues[spec.id] ?? value), forType: .string)
        }
    }

    /// A dial a state is setting right now: what the canvas shows, and which state sets it.
    private func drivenRow(_ driver: DialDriver) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 6) {
                Text(spec.displayLabel)
                    .font(.subheadline)
                    .lineLimit(1)
                if !spec.isLive, let cost = spec.cost { CostBadge(cost: cost) }
                Spacer(minLength: 4)
                renderedValue
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
            Text("Set by \(canvas.stateLabel(driver.state)) (\(canvas.layerLabel(driver.layer)))")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private var renderedValue: some View {
        let shown = canvas.renderedValues[spec.id] ?? value
        switch spec.type {
        case .number:
            Text(format(shown.number ?? 0)).monospacedDigit()
        case .color:
            let hex = shown.string ?? "#000000"
            HStack(spacing: 4) {
                RoundedRectangle(cornerRadius: 3)
                    .fill(Self.color(hex))
                    .overlay(RoundedRectangle(cornerRadius: 3).strokeBorder(.separator))
                    .frame(width: 18, height: 12)
                    .accessibilityHidden(true)
                Text(hex).monospaced()
            }
        case .bool:
            Text(shown.bool == true ? "On" : "Off")
        case .choice:
            Text(PanelText.optionLabel(shown.string ?? ""))
        case .seed:
            Text(shown.string ?? "")
        }
    }

    // MARK: Controls

    /// The value on the label line.
    @ViewBuilder private var inlineControl: some View {
        switch spec.type {
        case .number:
            CommitField(label: spec.displayLabel, value: format(number), step: { from, steps in
                // From what the field shows, so the first press always moves the shown number.
                let size = PanelNumber.stepSize(step: spec.step, digits: fractionDigits)
                setNumber(PanelNumber.stepped(PanelNumber.parse(from) ?? number, by: steps, size: size, origin: spec.min ?? 0))
            }) { text in
                if let n = PanelNumber.parse(text) { setNumber(n) }
            }
            .frame(width: 56)
            .multilineTextAlignment(.trailing)
            .monospacedDigit()
            .background(.tint.opacity(flash ? 0.3 : 0), in: .rect(cornerRadius: 5))
        case .color:
            ColorPicker(spec.displayLabel, selection: colorBinding, supportsOpacity: hasAlpha)
                .labelsHidden()
        case .bool:
            Toggle(spec.displayLabel, isOn: Binding { value.bool ?? false } set: { canvas.set([spec.id: .bool($0)]) })
                .labelsHidden()
                .toggleStyle(.switch)
        case .choice:
            choicePicker.pickerStyle(.menu).fixedSize()
        case .seed:
            CommitField(label: spec.displayLabel, value: value.string ?? "") { text in
                let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
                if !text.isEmpty { canvas.set([spec.id: .string(text)]) }
            }
            .frame(width: 88)
            .fontDesign(.monospaced)
        }
    }

    /// Full width under the label line. Updates the canvas live while dragging.
    private var slider: some View {
        // A drag is one undo step, and holds Claude's sets to this dial until it's let go.
        Slider(value: Binding { number } set: { canvas.set([spec.id: .number($0)]) }, in: range) {
            Text(spec.displayLabel)
        } onEditingChanged: { editing in
            if editing { canvas.beginInteractiveEdit(spec.id) } else { canvas.endInteractiveEdit(spec.id) }
        }
        .labelsHidden()
        .background {
            if let sweet = sweetRange { SweetBand(range: range, sweet: sweet) }
        }
        .accessibilityValue(format(number))
        .help(sweetRange.map { "Sweet spot \(format($0.lowerBound))–\(format($0.upperBound))" } ?? "")
        // A state taking the dial over, or the canvas going away, mid-drag: the drag never reports its
        // end, so end the hold here and let Claude's waiting set land.
        .onDisappear { canvas.endInteractiveEdit(spec.id) }
    }

    /// The colour as text, for typing or pasting one. Return or leaving the field applies it.
    private var hexField: some View {
        CommitField(label: "\(spec.displayLabel) hex", value: hex) { text in
            if let typed = PanelText.canonicalHex(text) { canvas.set([spec.id: .string(typed)]) }
        }
        .frame(width: hasAlpha ? 78 : 62)
        .fontDesign(.monospaced)
    }

    private var usesSegments: Bool { spec.type == .choice && PanelText.usesSegments(options.count) }

    private var segments: some View {
        choicePicker.pickerStyle(.segmented).fixedSize()
    }

    private var choicePicker: some View {
        Picker(spec.displayLabel, selection: Binding { value.string ?? "" } set: { canvas.set([spec.id: .string($0)]) }) {
            // Options a roll doesn't land on are dimmed. Pop-up menus show it; segmented controls draw
            // their own labels, so segments get the help tag below instead.
            ForEach(options, id: \.self) { option in
                if sweetOptions.isEmpty || sweetOptions.contains(option) {
                    Text(PanelText.optionLabel(option)).tag(option)
                } else {
                    Text(PanelText.optionLabel(option)).foregroundStyle(.tertiary).tag(option)
                }
            }
        }
        .labelsHidden()
        .help(sweetOptions.isEmpty ? "" : "Rolls pick \(sweetOptions.map(PanelText.optionLabel).formatted(.list(type: .or)))")
    }

    /// The first `limit` colours a roll picks from. Click one to use it.
    private func swatches(_ limit: Int) -> some View {
        HStack(spacing: 0) {
            ForEach(sweetColors.prefix(limit), id: \.self) { hex in
                let current = hex.lowercased() == self.hex.lowercased()
                Button {
                    canvas.set([spec.id: .string(hex)])
                } label: {
                    Circle()
                        .fill(Self.color(hex))
                        .overlay(Circle().strokeBorder(.separator))
                        .frame(width: 10, height: 10)
                        .padding(2)
                        .overlay {
                            if current { Circle().strokeBorder(.tint, lineWidth: 1.5) }
                        }
                        .frame(width: 20, height: 20)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .help(hex)
                .accessibilityLabel(PanelText.colorName(hex) ?? hex)
                .accessibilityValue(hex)
                .accessibilityAddTraits(current ? .isSelected : [])
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(spec.displayLabel) sweet spot")
    }

    /// Roll just this dial, and the lock that every roll respects.
    private var actions: some View {
        HStack(spacing: 0) {
            Button {
                canvas.roll([spec.id])
            } label: {
                Label { Text("Roll \(spec.displayLabel)") } icon: { Self.target("dice") }
            }
            .accessibilityLabel("Roll \(spec.displayLabel)")
            .help(spec.sweet == nil ? "Pick a value at random" : "Pick a value at random from the sweet spot")
            .disabled(isLocked)
            Toggle(isOn: Binding { isLocked } set: { if $0 != isLocked { canvas.toggleLock(spec.id) } }) {
                Label { Text("Lock \(spec.displayLabel)") } icon: { Self.target(isLocked ? "lock.fill" : "lock.open") }
            }
            .toggleStyle(.button)
            .accessibilityLabel("Lock \(spec.displayLabel)")
            .help(isLocked ? "Unlock to roll this dial again" : "Lock to keep this value when rolling")
        }
        .labelStyle(.iconOnly)
        .buttonStyle(.borderless)
    }

    /// A symbol in a 22-point square, so small icon buttons are easy to hit. The fixed slot also
    /// keeps the row still when lock.open (wider) swaps for lock.fill.
    private static func target(_ symbol: String) -> some View {
        Image(systemName: symbol)
            .frame(width: 22, height: 22)
            .contentShape(.rect)
    }

    /// Set a typed or stepped number. One that lands outside the dial's range shows where it went.
    private func setNumber(_ n: Double) {
        let applied = canvas.set([spec.id: .number(n)])[spec.id]?.number
        if let applied, abs(applied - n) > 1e-9 { clamped(to: applied) }
    }

    private func clamped(to applied: Double) {
        AccessibilityNotification.Announcement("\(spec.displayLabel) set to \(format(applied)), its limit").post()
        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.15)) { flash = true }
        Task {
            try? await Task.sleep(for: .seconds(0.8))
            withAnimation(reduceMotion ? nil : .easeOut(duration: 0.4)) { flash = false }
        }
    }

    // MARK: Values

    private var value: JSONValue { canvas.values[spec.id] ?? Dials.clamp(spec, spec.default) }

    private var isLocked: Bool { canvas.locked.contains(spec.id) }

    private var options: [String] { spec.options ?? [] }

    private var isChanged: Bool { !canvas.isAtDefault(spec.id) }

    /// Choice options a roll lands on. Empty means all of them.
    private var sweetOptions: [String] { spec.type == .choice ? (spec.sweet ?? []).compactMap(\.string) : [] }

    /// Colours a roll picks from, as written in look.json.
    private var sweetColors: [String] {
        (spec.sweet ?? []).compactMap(\.string).filter { HexColor.parse($0) != nil }
    }

    private var number: Double { value.number ?? 0 }

    /// The slider's range. Without a min or max the contract's roll range (0 to 1) stands in,
    /// stretched to reach the current value.
    private var range: ClosedRange<Double> {
        let lo = spec.min ?? Swift.min(0, number)
        let hi = spec.max ?? Swift.max(1, number)
        return hi > lo ? lo...hi : lo...(lo + 1)
    }

    private var sweetRange: ClosedRange<Double>? {
        guard let sweet = spec.sweet, sweet.count == 2, let a = sweet[0].number, let b = sweet[1].number else { return nil }
        let lo = Swift.max(Swift.min(a, b), range.lowerBound)
        let hi = Swift.min(Swift.max(a, b), range.upperBound)
        return lo <= hi ? lo...hi : nil
    }

    private var fractionDigits: Int {
        PanelNumber.fractionDigits(step: spec.step, span: range.upperBound - range.lowerBound)
    }

    private func format(_ n: Double) -> String { PanelNumber.format(n, digits: fractionDigits) }

    private var hex: String { value.string ?? "#000000" }

    /// Show opacity only for `#rrggbbaa` colours, so a six-digit dial stays six digits.
    private var hasAlpha: Bool {
        [hex, spec.default.string ?? ""].contains { $0.trimmingCharacters(in: .whitespaces).trimmingPrefix("#").count == 8 }
    }

    static func color(_ hex: String) -> SwiftUI.Color {
        let c = HexColor.parse(hex) ?? (0, 0, 0, 1)
        return SwiftUI.Color(.sRGB, red: c.r, green: c.g, blue: c.b, opacity: c.a)
    }

    private var colorBinding: Binding<SwiftUI.Color> {
        Binding {
            Self.color(hex)
        } set: { color in
            let ns = NSColor(color).usingColorSpace(.sRGB) ?? .black
            func byte(_ x: CGFloat) -> String { String(format: "%02x", Int((Swift.min(Swift.max(x, 0), 1) * 255).rounded())) }
            let rgb = byte(ns.redComponent) + byte(ns.greenComponent) + byte(ns.blueComponent)
            canvas.set([spec.id: .string("#" + rgb + (hasAlpha ? byte(ns.alphaComponent) : ""))])
        }
    }
}

extension EnvironmentValues {
    /// Off inside the graph node under the pointer, whose own rows needn't light up.
    @Entry var showsDialHighlight = true
}

/// A small badge naming what changing a dial costs, such as "Rebake".
private struct CostBadge: View {
    let cost: String
    @Environment(\.colorSchemeContrast) private var contrast

    var body: some View {
        Text(LabelText.fromID(cost))
            .font(.caption.weight(.medium))
            .lineLimit(1)
            .foregroundStyle(.primary.opacity(contrast == .increased ? 1 : 0.8))
            .padding(.horizontal, 6)
            .padding(.vertical, 1)
            .background(.quaternary, in: .capsule)
            .overlay {
                if contrast == .increased { Capsule().strokeBorder(.secondary) }
            }
            .fixedSize()   // the dial's name truncates first
            .help(help)
    }

    /// What changing the dial costs. A look explains its own words in its About text.
    private var help: String {
        cost == "rebake" ? "Changing this re-runs the bake, which can take seconds" : "Slow to change. About says why."
    }
}

/// The sweet spot as a tinted band behind a slider's track, from where the knob's centre sits at
/// the band's low end to where it sits at the high end.
private struct SweetBand: View {
    let range: ClosedRange<Double>
    let sweet: ClosedRange<Double>
    @Environment(\.colorSchemeContrast) private var contrast

    var body: some View {
        GeometryReader { geo in
            let travel = geo.size.width - SliderKnob.leadingInset - SliderKnob.trailingInset
            let span = range.upperBound - range.lowerBound
            let x0 = SliderKnob.leadingInset + travel * (sweet.lowerBound - range.lowerBound) / span
            let x1 = SliderKnob.leadingInset + travel * (sweet.upperBound - range.lowerBound) / span
            Capsule()
                .fill(.tint.opacity(contrast == .increased ? 0.5 : 0.25))
                .frame(width: Swift.max(x1 - x0, 6), height: 8)
                .position(x: (x0 + x1) / 2, y: geo.size.height / 2)
        }
        .accessibilityHidden(true)
    }
}

/// Where a small system slider's knob centre sits at each end of its travel, measured from
/// NSSliderCell so the sweet band follows whatever the system draws.
enum SliderKnob {
    static let leadingInset: CGFloat = measured.leading
    static let trailingInset: CGFloat = measured.trailing

    private static let measured: (leading: CGFloat, trailing: CGFloat) = {
        let width: CGFloat = 200
        let slider = NSSlider(value: 0, minValue: 0, maxValue: 1, target: nil, action: nil)
        slider.controlSize = .small
        slider.frame = NSRect(x: 0, y: 0, width: width, height: 20)
        guard let cell = slider.cell as? NSSliderCell else { return (8, 8) }
        let start = cell.knobRect(flipped: true).midX
        slider.doubleValue = 1
        let end = cell.knobRect(flipped: true).midX
        return (start, width - end)
    }()
}
