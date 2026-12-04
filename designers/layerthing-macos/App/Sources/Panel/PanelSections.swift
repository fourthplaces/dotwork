import AppKit
import LayerThingEngine

// The Dials pane's parts above the dial rows: the fixed header, the notes, and the States section.

/// The top of the pane, fixed above the dials: what the canvas is, its size, and Roll and Reset.
/// About, problems and the page's errors scroll with the dials (see PanelNotesView).
final class PanelHeaderView: NSView {
    private let canvas: CanvasModel
    private let title = PanelStyle.label("", font: PanelStyle.headline)
    private let kind = PanelStyle.label("", color: .secondaryLabelColor)
    private let size = NSPopUpButton(frame: .zero, pullsDown: false)
    private let roll = NSButton(title: "Roll", image: PanelStyle.symbol("dice"), target: nil, action: nil)
    private let reset = NSButton(title: "Reset", image: PanelStyle.symbol("arrow.counterclockwise"), target: nil, action: nil)
    private let buttons: NSStackView

    private struct Shown: Equatable {
        var title: String
        var help: String
        var kind: String
        var width: Double
        var height: Double
        var sizeText: String
        var presets: [String]
        var hasDials: Bool
        var canRoll: Bool
        var canReset: Bool
    }
    private var shown: Shown?

    init(canvas: CanvasModel) {
        self.canvas = canvas
        buttons = PanelStyle.row([roll, reset], spacing: 8)
        super.init(frame: .zero)
        title.lineBreakMode = .byTruncatingMiddle
        size.controlSize = .small
        size.isBordered = false
        size.font = PanelStyle.subheadline
        size.toolTip = "Canvas size in pixels"
        size.setAccessibilityLabel("Size")
        size.target = self
        size.action = #selector(pickSize(_:))
        // No keyboard shortcuts here: the Canvas menu owns ⇧⌘R and ⌥⌘R.
        for (button, help, action) in [(roll, "Roll unlocked dials, except slow ones", #selector(rollAll(_:))),
                                       (reset, "Reset unlocked dials to their defaults", #selector(resetAll(_:)))] {
            button.controlSize = .small
            button.bezelStyle = .push
            button.imagePosition = .imageLeading
            button.toolTip = help
            button.target = self
            button.action = action
        }
        let kindLine = PanelStyle.row([kind, size, PanelStyle.spacer(minimum: 0)], spacing: 4, alignment: .firstBaseline)
        let names = PanelStyle.column([title, kindLine], spacing: 2)
        let stack = PanelStyle.column([names, buttons], spacing: 10)
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        let inset = PanelStyle.inset
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: inset), stack.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -inset),
            stack.topAnchor.constraint(equalTo: topAnchor, constant: PanelStyle.headerTop),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -PanelStyle.sectionPadding),
            names.widthAnchor.constraint(equalTo: stack.widthAnchor), title.widthAnchor.constraint(lessThanOrEqualTo: names.widthAnchor),
            kindLine.widthAnchor.constraint(equalTo: names.widthAnchor),
        ])
        track({ [weak self] in self?.read() }, { [weak self] in self?.show($0) })
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    private func read() -> Shown {
        Shown(title: canvas.panelTitle, help: canvas.panelTitleHelp, kind: canvas.kindName,
              width: canvas.spec.width, height: canvas.spec.height, sizeText: canvas.sizeText,
              presets: canvas.look?.presets ?? [],
              hasDials: StatesModel.shows(canvas) || canvas.dialSpecs.contains { $0.hidden != true },
              canRoll: canvas.canRoll, canReset: canvas.canReset)
    }

    private func show(_ new: Shown) {
        guard new != shown else { return }
        let old = shown
        shown = new
        title.stringValue = new.title
        title.toolTip = new.help
        kind.stringValue = new.kind
        buttons.isHidden = !new.hasDials
        roll.isEnabled = new.canRoll
        reset.isEnabled = new.canReset
        if old?.width != new.width || old?.height != new.height || old?.presets != new.presets { fillSizes(new) }
    }

    /// The canvas's size as a pop-up: the look's own presets first, then the rest.
    private func fillSizes(_ shown: Shown) {
        let current = SizePreset.all.first { $0.width == shown.width && $0.height == shown.height }
        let preferred = shown.presets.compactMap(SizePreset.named)
        let others = SizePreset.all.filter { !preferred.contains($0) }
        size.removeAllItems()
        func add(_ preset: SizePreset) {
            size.addItem(withTitle: "\(preset.label) · \(Int(preset.width)) × \(Int(preset.height))")
            size.lastItem?.representedObject = preset.id
        }
        if current == nil {
            size.addItem(withTitle: shown.sizeText)
            size.lastItem?.representedObject = ""
            size.menu?.addItem(.separator())
        }
        if !preferred.isEmpty {
            preferred.forEach(add)
            size.menu?.addItem(.separator())
        }
        others.forEach(add)
        let id = current?.id ?? ""
        if let index = size.itemArray.firstIndex(where: { $0.representedObject as? String == id }) { size.selectItem(at: index) }
    }

    @objc private func pickSize(_ sender: NSPopUpButton) {
        guard let id = sender.selectedItem?.representedObject as? String, let preset = SizePreset.named(id) else { return }
        canvas.resize(to: [preset.width, preset.height])
    }

    @objc private func rollAll(_ sender: Any?) { canvas.roll(canvas.rollableDialIDs) }

    @objc private func resetAll(_ sender: Any?) { canvas.reset(canvas.resettableDialIDs) }
}

/// What to know about a canvas before its dials: About, loading or what failed, the look's warnings,
/// and the page's newest error. It scrolls with the dials, so a long About or a long error never
/// pushes them out of view.
final class PanelNotesView: NSView {
    private let canvas: CanvasModel
    private let stack = PanelStyle.column([], spacing: 8)
    private var showsAbout = false

    private struct Shown: Equatable {
        var about: String
        var status: CanvasModel.Status
        var warnings: [String]
        var newestError: String?
        var errorCount: Int
    }
    private var shown: Shown?

    /// True when there's anything to show.
    static func shows(_ canvas: CanvasModel) -> Bool {
        if case .ready = canvas.status {
            return !(canvas.look?.about ?? "").isEmpty || !canvas.warnings.isEmpty || !canvas.errorsSinceLoad.isEmpty
        }
        return true
    }

    private lazy var top = stack.topAnchor.constraint(equalTo: topAnchor, constant: PanelStyle.sectionPadding)
    private lazy var bottom = stack.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -PanelStyle.sectionPadding)

    init(canvas: CanvasModel) {
        self.canvas = canvas
        super.init(frame: .zero)
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        let inset = PanelStyle.inset
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: inset), stack.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -inset),
            top, bottom,
        ])
        track({ [weak self] in self?.read() }, { [weak self] in self?.show($0) })
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    private func read() -> Shown {
        let errors = canvas.errorsSinceLoad
        return Shown(about: canvas.look?.about ?? "", status: canvas.status, warnings: canvas.warnings,
                     newestError: errors.last?.text, errorCount: errors.count)
    }

    private func show(_ new: Shown) {
        guard new != shown else { return }
        shown = new
        rebuild(new)
    }

    private func add(_ view: NSView) {
        stack.addArrangedSubview(view)
        view.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
    }

    private func rebuild(_ shown: Shown) {
        stack.arrangedSubviews.forEach { stack.removeArrangedSubview($0); $0.removeFromSuperview() }
        if !shown.about.isEmpty {
            let disclosure = NSButton(title: "", target: self, action: #selector(toggleAbout(_:)))
            disclosure.bezelStyle = .disclosure
            disclosure.setButtonType(.pushOnPushOff)
            disclosure.controlSize = .small
            disclosure.state = showsAbout ? .on : .off
            disclosure.setAccessibilityLabel("About")
            // Styled as the section headings are, since it heads the About text.
            let name = NSButton(title: "About", target: self, action: #selector(toggleAbout(_:)))
            name.isBordered = false
            name.controlSize = .small
            name.attributedTitle = NSAttributedString(string: "About", attributes: [
                .font: PanelStyle.sectionHeading, .foregroundColor: NSColor.secondaryLabelColor,
            ])
            name.setAccessibilityElement(false)
            add(PanelStyle.row([disclosure, name, PanelStyle.spacer(minimum: 0)], spacing: 2))
            if showsAbout {
                add(PanelStyle.wrapping(shown.about, font: PanelStyle.caption, color: .secondaryLabelColor, selectable: true))
            }
        }
        switch shown.status {
        case .ready:
            break
        case .loading:
            let spinner = NSProgressIndicator()
            spinner.style = .spinning
            spinner.controlSize = .mini
            spinner.startAnimation(nil)
            add(PanelStyle.row([spinner, PanelStyle.label("Loading…", color: .secondaryLabelColor), PanelStyle.spacer(minimum: 0)]))
        case .failed(let message):
            // A long compiler log scrolls in place so the dials stay near.
            add(problem(.error, content: ScrollingText(message, font: PanelStyle.monoSubheadline, maxHeight: 120)))
            let reload = NSButton(title: "Reload", image: PanelStyle.symbol("arrow.clockwise"), target: self, action: #selector(reload(_:)))
            reload.controlSize = .small
            reload.bezelStyle = .push
            reload.imagePosition = .imageLeading
            reload.toolTip = "Read the look again and redraw"
            add(PanelStyle.row([reload, PanelStyle.spacer(minimum: 0)]))
        }
        if !shown.warnings.isEmpty {
            let lines = PanelStyle.column(shown.warnings.map { PanelStyle.wrapping($0, selectable: true) }, spacing: 4)
            add(problem(.warning, content: lines))
        }
        if let newest = shown.newestError {
            let text = PanelStyle.wrapping(newest, selectable: true)
            text.maximumNumberOfLines = 3
            var foot: [NSView] = []
            if shown.errorCount > 1 { foot.append(PanelStyle.label("\(shown.errorCount) errors", color: .secondaryLabelColor)) }
            let log = NSButton(title: "Show Log", target: nil, action: #selector(BoardWindowController.showLog(_:)))
            log.isBordered = false
            log.font = PanelStyle.subheadline
            log.contentTintColor = .linkColor
            log.attributedTitle = NSAttributedString(string: "Show Log", attributes: [.foregroundColor: NSColor.linkColor, .font: PanelStyle.subheadline])
            foot.append(log)
            foot.append(PanelStyle.spacer(minimum: 0))
            add(problem(.error, label: "Page error", content: PanelStyle.column([text, PanelStyle.row(foot)], spacing: 4)))
        }
        // A collapsed About alone is one short line, so it takes half a section's padding.
        let aboutOnly = !shown.about.isEmpty && stack.arrangedSubviews.count == 1
        let padding = aboutOnly ? PanelStyle.sectionPadding / 2 : PanelStyle.sectionPadding
        top.constant = padding
        bottom.constant = -padding
    }

    private func problem(_ kind: ProblemSymbol.Kind, label: String? = nil, content: NSView) -> NSView {
        PanelStyle.row([ProblemImage.view(kind, label: label), content], alignment: .top)
    }

    @objc private func toggleAbout(_ sender: Any?) {
        showsAbout.toggle()
        if let shown { rebuild(shown) }
    }

    @objc private func reload(_ sender: Any?) { canvas.requestReload() }
}

/// Selectable text that grows to its content, then scrolls in place past a height.
final class ScrollingText: NSScrollView {
    private let text = NSTextView()
    private let maxHeight: CGFloat
    private var height: NSLayoutConstraint?

    init(_ string: String, font: NSFont, maxHeight: CGFloat) {
        self.maxHeight = maxHeight
        super.init(frame: .zero)
        drawsBackground = false
        hasVerticalScroller = true
        autohidesScrollers = true
        borderType = .noBorder
        text.string = string
        text.font = font
        text.textColor = .labelColor
        text.isEditable = false
        text.isSelectable = true
        text.drawsBackground = false
        text.textContainerInset = .zero
        text.textContainer?.lineFragmentPadding = 0
        text.textContainer?.widthTracksTextView = true
        text.isVerticallyResizable = true
        text.autoresizingMask = [.width]
        documentView = text
        height = heightAnchor.constraint(equalToConstant: 16)
        height?.isActive = true
        setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        setContentHuggingPriority(.defaultLow, for: .horizontal)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func layout() {
        super.layout()
        guard let container = text.textContainer, let manager = text.layoutManager else { return }
        text.frame.size.width = contentSize.width
        manager.ensureLayout(for: container)
        let wanted = min(ceil(manager.usedRect(for: container).height), maxHeight)
        if height?.constant != wanted { height?.constant = max(wanted, 14) }
    }
}

/// What the States section reads from a look.
enum StatesModel {
    /// Inputs the pane can set. Image inputs aren't played from here.
    static func inputs(of canvas: CanvasModel) -> [InputSpec] {
        (canvas.look?.inputs ?? []).filter { [.trigger, .number, .choice, .bool].contains($0.kind) }
    }

    static func shows(_ canvas: CanvasModel) -> Bool {
        !inputs(of: canvas).isEmpty || !(canvas.look?.states ?? []).isEmpty
    }
}

/// The pane's States section: the look's inputs to play with, and where each layer stands.
/// See "States" in docs/CONTRACT.md. Shown only for looks with inputs or states.
final class PanelStatesView: NSView {
    private let canvas: CanvasModel
    private let stack = PanelStyle.column([], spacing: PanelStyle.rowSpacing)
    private var inputRows: [String: InputRowView] = [:]
    private var layerRows: [String: LayerRowView] = [:]

    private struct Shape: Equatable {
        var inputs: [InputSpec]
        var layers: [String]
    }
    private struct Shown: Equatable {
        var shape: Shape
        var values: [String: JSONValue]
        var layerText: [String: String]
        var progress: [String: Double]
    }
    private var shown: Shown?

    init(canvas: CanvasModel) {
        self.canvas = canvas
        super.init(frame: .zero)
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        let inset = PanelStyle.inset, padding = PanelStyle.sectionPadding
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: inset), stack.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -inset),
            stack.topAnchor.constraint(equalTo: topAnchor, constant: padding), stack.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -padding),
        ])
        track({ [weak self] in self?.read() }, { [weak self] in self?.show($0) })
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    /// Layers the state machine reports, in look order, then any others (the default layer).
    private var layerIDs: [String] {
        let declared = (canvas.look?.layers ?? []).map(\.id).filter { canvas.layerStatus[$0] != nil }
        let others = canvas.layerStatus.keys.filter { !declared.contains($0) }.sorted()
        return declared + others
    }

    private func read() -> Shown {
        let layers = layerIDs
        var text: [String: String] = [:]
        var progress: [String: Double] = [:]
        for id in layers {
            guard let status = canvas.layerStatus[id] else { continue }
            text[id] = stateText(layer: id, status: status)
            progress[id] = status.progress
        }
        return Shown(shape: Shape(inputs: StatesModel.inputs(of: canvas), layers: layers),
                     values: canvas.inputValues, layerText: text, progress: progress)
    }

    /// The layer's state, or for a blend where it sits between its first and last stops: "Top → Bottom 62%".
    private func stateText(layer id: String, status: StateMachine.LayerStatus) -> String {
        if let position = canvas.blendPositions[id],
           let stops = canvas.look?.layers?.first(where: { $0.id == id })?.blend?.stops,
           let first = stops.min(by: { ($0.first?.number ?? 0) < ($1.first?.number ?? 0) })?.last?.string,
           let last = stops.max(by: { ($0.first?.number ?? 0) < ($1.first?.number ?? 0) })?.last?.string {
            return "\(canvas.stateLabel(first)) → \(canvas.stateLabel(last)) \(position.formatted(.percent.precision(.fractionLength(0))))"
        }
        return status.state.map(canvas.stateLabel) ?? "None"
    }

    private func show(_ new: Shown) {
        guard new != shown else { return }
        if new.shape != shown?.shape { rebuild(new.shape) }
        shown = new
        for (id, row) in inputRows { row.show(new.values[id]) }
        for (id, row) in layerRows { row.show(state: new.layerText[id] ?? "None", progress: new.progress[id] ?? 1) }
    }

    private func add(_ view: NSView) {
        stack.addArrangedSubview(view)
        view.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
    }

    private func heading(_ text: String, caption: Bool) -> NSTextField {
        guard caption else { return PanelStyle.heading(text) }
        let label = PanelStyle.label(text, font: PanelStyle.caption, color: .secondaryLabelColor)
        label.setAccessibilityRole(.staticText)
        label.setAccessibilitySubrole(nil)
        return label
    }

    private func rebuild(_ shape: Shape) {
        stack.arrangedSubviews.forEach { stack.removeArrangedSubview($0); $0.removeFromSuperview() }
        inputRows = [:]
        layerRows = [:]
        // Looks often name a blend layer after its input ("scroll"), so say which is which when both show.
        let captioned = !shape.inputs.isEmpty && !shape.layers.isEmpty
        add(heading("States", caption: false))
        if captioned { add(heading("Inputs", caption: true)) }
        for input in shape.inputs {
            let row = InputRowView(input: input, canvas: canvas)
            inputRows[input.id] = row
            add(row)
        }
        if captioned {
            let layers = heading("Layers", caption: true)
            if let last = stack.arrangedSubviews.last { stack.setCustomSpacing(PanelStyle.rowSpacing + 4, after: last) }
            add(layers)
        }
        for id in shape.layers {
            let row = LayerRowView(name: canvas.layerLabel(id))
            layerRows[id] = row
            add(row)
        }
    }
}

/// One look input: a button for a trigger, a slider for a number, a picker for a choice, a switch
/// for a bool. Changes go to the canvas as they happen.
final class InputRowView: NSView {
    private let input: InputSpec
    private let canvas: CanvasModel
    private let body = PanelStyle.column([], spacing: 4)
    private var slider: NSSlider?
    private var numberLabel: NSTextField?
    private var toggle: NSSwitch?
    private var popup: NSPopUpButton?
    private var segments: NSSegmentedControl?
    private var unanswered: NSTextField?
    private var line: NSStackView?
    private var fittedWidth: CGFloat = -1

    init(input: InputSpec, canvas: CanvasModel) {
        self.input = input
        self.canvas = canvas
        super.init(frame: .zero)
        body.translatesAutoresizingMaskIntoConstraints = false
        addSubview(body)
        NSLayoutConstraint.activate([
            body.leadingAnchor.constraint(equalTo: leadingAnchor), body.trailingAnchor.constraint(equalTo: trailingAnchor),
            body.topAnchor.constraint(equalTo: topAnchor), body.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        build()
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    private func fill(_ view: NSView) {
        body.addArrangedSubview(view)
        view.widthAnchor.constraint(equalTo: body.widthAnchor).isActive = true
    }

    private func build() {
        var views: [NSView] = [PanelStyle.label(input.displayLabel), PanelStyle.spacer()]
        switch input.kind {
        case .trigger:
            let note = PanelStyle.label("No transition", color: .secondaryLabelColor)
            note.alphaValue = 0
            unanswered = note
            let button = NSButton(title: "Trigger", target: self, action: #selector(fire(_:)))
            button.controlSize = .small
            button.bezelStyle = .push
            button.setAccessibilityLabel("Trigger \(input.displayLabel)")
            // Voice Control: people say what they see, and several rows can show "Trigger".
            button.setAccessibilityUserInputLabels(["Trigger \(input.displayLabel)", input.displayLabel, "Trigger"])
            views += [note, button]
        case .number:
            let value = PanelStyle.label("", font: PanelStyle.digits, color: .secondaryLabelColor)
            value.setContentCompressionResistancePriority(.required, for: .horizontal)
            value.setAccessibilityElement(false)
            numberLabel = value
            views.append(value)
        case .choice:
            let options = input.options ?? []
            let menu = NSPopUpButton(frame: .zero, pullsDown: false)
            menu.controlSize = .small
            menu.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
            for option in options {
                menu.addItem(withTitle: PanelText.optionLabel(option))
                menu.lastItem?.representedObject = option
            }
            menu.target = self
            menu.action = #selector(pickOption(_:))
            menu.setAccessibilityLabel(input.displayLabel)
            menu.setContentCompressionResistancePriority(.required, for: .horizontal)
            popup = menu
            views.append(menu)
            // The same rule as choice dials: segments for four options or fewer, while they fit.
            if PanelText.usesSegments(options.count) {
                let control = NSSegmentedControl(labels: options.map(PanelText.optionLabel), trackingMode: .selectOne,
                                                 target: self, action: #selector(pickSegment(_:)))
                control.controlSize = .small
                control.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
                control.setAccessibilityLabel(input.displayLabel)
                control.setContentCompressionResistancePriority(.required, for: .horizontal)
                segments = control
                views.append(control)
            }
        default:
            let control = NSSwitch()
            control.controlSize = .small
            control.target = self
            control.action = #selector(flip(_:))
            control.setAccessibilityLabel(input.displayLabel)
            toggle = control
            views.append(control)
        }
        let row = PanelStyle.row(views)
        line = row
        fill(row)
        if input.kind == .number {
            let control = NSSlider(value: 0, minValue: range.lowerBound, maxValue: range.upperBound, target: self, action: #selector(slide(_:)))
            control.controlSize = .small
            control.isContinuous = true
            control.setAccessibilityLabel(input.displayLabel)
            slider = control
            fill(control)
        }
    }

    override func layout() {
        super.layout()
        guard let segments, let popup, bounds.width != fittedWidth, bounds.width > 0 else { return }
        fittedWidth = bounds.width
        let label = line?.arrangedSubviews.first?.fittingSize.width ?? 0
        let fits = label + 4 + 12 + segments.fittingSize.width <= bounds.width
        segments.isHidden = !fits
        popup.isHidden = fits
    }

    func show(_ value: JSONValue?) {
        switch input.kind {
        case .number:
            let number = min(max(value?.number ?? range.lowerBound, range.lowerBound), range.upperBound)
            let span = range.upperBound - range.lowerBound
            let text = number.formatted(.number.precision(.fractionLength(span >= 100 ? 0 : span >= 10 ? 1 : 2)).grouping(.never))
            numberLabel?.stringValue = text
            if NSApp.currentEvent?.type != .leftMouseDragged || slider?.doubleValue != number { slider?.doubleValue = number }
            slider?.setAccessibilityValue(text)
        case .choice:
            let options = input.options ?? []
            let current = value?.string ?? options.first ?? ""
            let index = options.firstIndex(of: current) ?? -1
            if index >= 0 { popup?.selectItem(at: index) }
            segments?.selectedSegment = index
        case .trigger:
            break
        default:
            toggle?.state = value?.bool == true ? .on : .off
        }
    }

    /// The look's range, or 0 to 1 like a scroll position.
    private var range: ClosedRange<Double> {
        let lo = input.min ?? 0
        let hi = input.max ?? 1
        return hi > lo ? lo...hi : lo...(lo + 1)
    }

    /// Fire the trigger. When no state answers it right now, say so for a moment.
    @objc private func fire(_ sender: Any?) {
        guard !canvas.trigger(input.id) else { return }
        PanelStyle.announce("No transition")
        unanswered?.animator().alphaValue = 1
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(2))
            self?.unanswered?.animator().alphaValue = 0
        }
    }

    @objc private func slide(_ sender: NSSlider) { canvas.setInputs([input.id: .number(sender.doubleValue)]) }

    @objc private func flip(_ sender: NSSwitch) { canvas.setInputs([input.id: .bool(sender.state == .on)]) }

    @objc private func pickOption(_ sender: NSPopUpButton) {
        if let option = sender.selectedItem?.representedObject as? String { canvas.setInputs([input.id: .string(option)]) }
    }

    @objc private func pickSegment(_ sender: NSSegmentedControl) {
        let options = input.options ?? []
        guard options.indices.contains(sender.selectedSegment) else { return }
        canvas.setInputs([input.id: .string(options[sender.selectedSegment])])
    }
}

/// A layer's current state, with a thin bar while a transition into it runs.
final class LayerRowView: NSView {
    private let state = PanelStyle.label("", color: .secondaryLabelColor)
    private let bar = NSProgressIndicator()
    private let name: String

    init(name: String) {
        self.name = name
        super.init(frame: .zero)
        bar.style = .bar
        bar.controlSize = .mini
        bar.isIndeterminate = false
        bar.minValue = 0
        bar.maxValue = 1
        bar.widthAnchor.constraint(equalToConstant: 64).isActive = true
        bar.setAccessibilityElement(false)
        state.setContentCompressionResistancePriority(.defaultHigh, for: .horizontal)
        let row = PanelStyle.row([PanelStyle.label(name), PanelStyle.spacer(), bar, state], spacing: 8)
        row.translatesAutoresizingMaskIntoConstraints = false
        addSubview(row)
        NSLayoutConstraint.activate([
            row.leadingAnchor.constraint(equalTo: leadingAnchor), row.trailingAnchor.constraint(equalTo: trailingAnchor),
            row.topAnchor.constraint(equalTo: topAnchor), row.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        setAccessibilityElement(true)
        setAccessibilityRole(.staticText)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    func show(state text: String, progress: Double) {
        state.stringValue = text
        bar.isHidden = progress >= 1
        bar.doubleValue = max(progress, 0)
        setAccessibilityLabel("\(name), \(text)")
    }
}
