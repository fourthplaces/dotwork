import AppKit
import LayerThingEngine

/// One dial in the Dials pane: label, cost badge, value, roll and lock on one line. A slider gets a
/// full-width line under it, so it has the whole width to travel; so do segments too wide to fit.
/// Every control is a system control at the small size. While a state sets the dial, the row shows
/// the rendered value, read-only. Rows Claude just changed glow for a few seconds, and the row for a
/// hovered graph node's dial is highlighted.
final class DialRowView: NSView {
    let spec: DialSpec
    let canvas: CanvasModel

    /// How long a row stays tinted after Claude changes it.
    static let claudeTint: TimeInterval = 4

    /// Everything the row shows. The row redraws only when this changes.
    private struct Shown: Equatable {
        var value: JSONValue
        var rendered: JSONValue?
        var locked: Bool
        var changed: Bool
        var waiting: Bool
        var highlighted: Bool
        var driver: String?
        var driverText: String
        var claudeDate: Date?
    }

    private var shown: Shown?
    private let glow = TintView()
    private let body = PanelStyle.column([], spacing: 4)
    private var isDriven: Bool?

    // Live row
    private var nameView: DialNameView?
    private var numberField: CommitTextField?
    private var sweetSlider: SweetSlider?
    private var colorWell: NSColorWell?
    private var hexField: CommitTextField?
    private var swatches: [SwatchButton] = []
    private var toggle: NSSwitch?
    private var popup: NSPopUpButton?
    private var segments: NSSegmentedControl?
    private var seedField: CommitTextField?
    private var rollButton: NSButton?
    private var lockButton: NSButton?
    private var labelLine: NSStackView?
    /// Where segments go when they don't fit beside the name.
    private var ownLine: NSStackView?
    private var fittedWidth: CGFloat = -1

    // Driven row
    private var drivenValue: NSTextField?
    private var drivenChip: NSView?
    private var drivenCaption: NSTextField?

    private var hovering = false
    private var holding = false
    private var scrubStart: Double?
    private var glowTask: Task<Void, Never>?

    init(spec: DialSpec, canvas: CanvasModel) {
        self.spec = spec
        self.canvas = canvas
        super.init(frame: .zero)
        glow.cornerRadius = 6
        glow.alphaValue = 0
        addSubview(glow)
        body.translatesAutoresizingMaskIntoConstraints = false
        addSubview(body)
        NSLayoutConstraint.activate([
            body.leadingAnchor.constraint(equalTo: leadingAnchor), body.trailingAnchor.constraint(equalTo: trailingAnchor),
            body.topAnchor.constraint(equalTo: topAnchor), body.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel(spec.displayLabel)
        setAccessibilityCustomActions([NSAccessibilityCustomAction(name: "Reset to Default") { [weak self] in
            guard let self else { return false }
            self.canvas.reset([self.spec.id])
            return true
        }])
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
        track({ [weak self] in self?.read() }, { [weak self] in self?.show($0) })
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    // A state taking the dial over, or the canvas going away, mid-drag: the drag never reports its end,
    // so end the hold here and let Claude's waiting set land.
    override func viewWillMove(toSuperview newSuperview: NSView?) {
        super.viewWillMove(toSuperview: newSuperview)
        if newSuperview == nil {
            endHold()
            glowTask?.cancel()
            if hovering { clearHover() }
        }
    }

    // MARK: Reading the model

    private func read() -> Shown {
        let driver = canvas.dialDrivers[spec.id]
        let change = canvas.lastChanges[spec.id]
        return Shown(
            value: value,
            rendered: canvas.renderedValues[spec.id],
            locked: canvas.locked.contains(spec.id),
            changed: !canvas.isAtDefault(spec.id),
            waiting: canvas.isWaiting(spec.id),
            highlighted: canvas.highlightedDials.contains(spec.id),
            driver: driver?.state,
            driverText: driver.map { "Set by \(canvas.stateLabel($0.state)) (\(canvas.layerLabel($0.layer)))" } ?? "",
            claudeDate: change?.origin == .claude ? change?.date : nil)
    }

    private func show(_ new: Shown) {
        guard new != shown else { return }
        let old = shown
        shown = new
        let driven = new.driver != nil
        if driven != isDriven {
            isDriven = driven
            if driven { endHold() }
            rebuild(driven: driven)
        }
        if driven { refreshDriven(new) } else { refreshLive(new) }
        if new.claudeDate != old?.claudeDate { glowIfClaude(new.claudeDate) }
        updateGlow()
        setAccessibilityValue([new.changed ? "Changed" : nil, fromClaude ? "Changed by Claude" : nil,
                               new.waiting ? "Claude’s value waits for you to let go" : nil].compactMap(\.self).joined(separator: ", "))
    }

    // MARK: Building

    private func rebuild(driven: Bool) {
        body.arrangedSubviews.forEach { body.removeArrangedSubview($0); $0.removeFromSuperview() }
        nameView = nil; numberField = nil; sweetSlider = nil; colorWell = nil; hexField = nil; swatches = []
        toggle = nil; popup = nil; segments = nil; seedField = nil; rollButton = nil; lockButton = nil
        labelLine = nil; ownLine = nil; drivenValue = nil; drivenChip = nil; drivenCaption = nil
        fittedWidth = -1
        if driven { buildDriven() } else { buildLive() }
        needsLayout = true
    }

    private func fill(_ view: NSView) {
        body.addArrangedSubview(view)
        view.widthAnchor.constraint(equalTo: body.widthAnchor).isActive = true
    }

    /// The cost badge's width plus its gap, once built; 0 for a live dial.
    private var badgeWidth: CGFloat = 0

    private var costBadge: NSView? {
        guard !spec.isLive, let cost = spec.cost else { return nil }
        let badge = CostBadgeView(cost: cost)
        badgeWidth = badge.fittingSize.width + 6
        return badge
    }

    /// A dial a state is setting right now: what the canvas shows, and which state sets it.
    private func buildDriven() {
        body.spacing = 2
        let value = PanelStyle.label("", font: spec.type == .number ? PanelStyle.digits : spec.type == .color ? PanelStyle.monoSubheadline : PanelStyle.subheadline,
                                     color: .secondaryLabelColor)
        value.setContentCompressionResistancePriority(.required, for: .horizontal)
        drivenValue = value
        var views: [NSView] = [PanelStyle.label(spec.displayLabel)]
        if let costBadge { views.append(costBadge) }
        views.append(PanelStyle.spacer())
        if spec.type == .color {
            let chip = NSView()
            chip.wantsLayer = true
            chip.layer?.cornerRadius = 3
            chip.layer?.borderWidth = 1
            chip.widthAnchor.constraint(equalToConstant: 18).isActive = true
            chip.heightAnchor.constraint(equalToConstant: 12).isActive = true
            chip.setAccessibilityElement(false)
            drivenChip = chip
            views.append(chip)
            views.append(value)
        } else {
            views.append(value)
        }
        fill(PanelStyle.row(views))
        let caption = PanelStyle.label("", font: PanelStyle.caption, color: .secondaryLabelColor)
        drivenCaption = caption
        fill(caption)
    }

    private func buildLive() {
        body.spacing = 4
        let name = DialNameView(text: spec.displayLabel)
        name.scrubs = spec.type == .number
        name.onDoubleClick = { [weak self] in
            guard let self, self.shown?.changed == true else { return }
            self.canvas.reset([self.spec.id])
        }
        name.onScrubBegan = { [weak self] in self?.scrubBegan() }
        name.onScrub = { [weak self] in self?.scrub($0) }
        name.onScrubEnded = { [weak self] in self?.scrubEnded() }
        nameView = name

        var line: [NSView] = [name]
        if let costBadge { line.append(costBadge) }
        line.append(PanelStyle.spacer())

        switch spec.type {
        case .number:
            let field = CommitTextField(label: spec.displayLabel, width: 56, font: PanelStyle.digits, alignment: .right)
            field.onStep = { [weak self] from, steps in
                guard let self else { return }
                // From what the field shows, so the first press always moves the shown number.
                let size = PanelNumber.stepSize(step: self.spec.step, digits: self.fractionDigits)
                self.setNumber(PanelNumber.stepped(PanelNumber.parse(from) ?? self.number, by: steps, size: size, origin: self.spec.min ?? 0))
            }
            field.onCommit = { [weak self] text in
                if let n = PanelNumber.parse(text) { self?.setNumber(n) }
            }
            numberField = field
            line.append(field)
        case .color:
            for hex in sweetColors.prefix(6) {
                let swatch = SwatchButton(hex: hex, target: self, action: #selector(pickSwatch(_:)))
                swatches.append(swatch)
            }
            if !swatches.isEmpty {
                let strip = PanelStyle.row(swatches, spacing: 0)
                strip.setAccessibilityElement(true)
                strip.setAccessibilityRole(.group)
                strip.setAccessibilityLabel("\(spec.displayLabel) sweet spot")
                strip.setContentCompressionResistancePriority(.required, for: .horizontal)
                line.append(strip)
            }
            let field = CommitTextField(label: "\(spec.displayLabel) hex", width: hasAlpha ? 78 : 62, font: PanelStyle.monoSubheadline)
            field.onCommit = { [weak self] text in
                guard let self, let typed = PanelText.canonicalHex(text) else { return }
                self.canvas.set([self.spec.id: .string(typed)])
            }
            hexField = field
            line.append(field)
            let well = NSColorWell(style: .minimal)
            well.controlSize = .small
            well.supportsAlpha = hasAlpha
            well.target = self
            well.action = #selector(pickColor(_:))
            well.setAccessibilityLabel(spec.displayLabel)
            well.widthAnchor.constraint(equalToConstant: 38).isActive = true
            well.heightAnchor.constraint(equalToConstant: 20).isActive = true
            colorWell = well
            line.append(well)
        case .bool:
            let control = NSSwitch()
            control.controlSize = .small
            control.target = self
            control.action = #selector(flipToggle(_:))
            control.setAccessibilityLabel(spec.displayLabel)
            toggle = control
            line.append(control)
        case .choice:
            let menu = NSPopUpButton(frame: .zero, pullsDown: false)
            menu.controlSize = .small
            menu.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
            for option in options {
                menu.addItem(withTitle: PanelText.optionLabel(option))
                let item = menu.lastItem
                item?.representedObject = option
                // Options a roll doesn't land on are dimmed.
                if !sweetOptions.isEmpty, !sweetOptions.contains(option) {
                    item?.attributedTitle = NSAttributedString(string: PanelText.optionLabel(option),
                                                               attributes: [.foregroundColor: NSColor.tertiaryLabelColor, .font: menu.font as Any])
                }
            }
            menu.target = self
            menu.action = #selector(pickOption(_:))
            menu.toolTip = sweetHelp
            menu.setAccessibilityLabel(spec.displayLabel)
            menu.setContentCompressionResistancePriority(.required, for: .horizontal)
            popup = menu
            line.append(menu)
            if PanelText.usesSegments(options.count) {
                let control = NSSegmentedControl(labels: options.map(PanelText.optionLabel), trackingMode: .selectOne,
                                                 target: self, action: #selector(pickSegment(_:)))
                control.controlSize = .small
                control.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
                control.toolTip = sweetHelp
                control.setAccessibilityLabel(spec.displayLabel)
                control.setContentCompressionResistancePriority(.required, for: .horizontal)
                control.setContentHuggingPriority(.required, for: .horizontal)
                segments = control
                line.append(control)
            }
        case .seed:
            let field = CommitTextField(label: spec.displayLabel, width: 88, font: PanelStyle.monoSubheadline)
            field.onCommit = { [weak self] text in
                guard let self else { return }
                let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
                if !text.isEmpty { self.canvas.set([self.spec.id: .string(text)]) }
            }
            seedField = field
            line.append(field)
        }

        let roll = iconButton("dice", label: "Roll \(spec.displayLabel)", action: #selector(rollDial(_:)))
        roll.toolTip = spec.sweet == nil ? "Pick a value at random" : "Pick a value at random from the sweet spot"
        rollButton = roll
        let lock = iconButton("lock.open", label: "Lock \(spec.displayLabel)", action: #selector(toggleLock(_:)))
        lock.setButtonType(.pushOnPushOff)
        lockButton = lock
        let actions = PanelStyle.row([roll, lock], spacing: 0)
        actions.setContentCompressionResistancePriority(.required, for: .horizontal)
        line.append(actions)

        let stack = PanelStyle.row(line)
        labelLine = stack
        fill(stack)

        if spec.type == .number {
            let control = SweetSlider()
            control.slider.target = self
            control.slider.action = #selector(slide(_:))
            control.slider.setAccessibilityLabel(spec.displayLabel)
            sweetSlider = control
            fill(control)
        }
        if segments != nil {
            let line = PanelStyle.row([])
            line.isHidden = true
            ownLine = line
            fill(line)
        }
    }

    /// A symbol in a 22-point square, so small icon buttons are easy to hit. The fixed slot also keeps
    /// the row still when lock.open (wider) swaps for lock.fill.
    private func iconButton(_ symbol: String, label: String, action: Selector) -> NSButton {
        let button = NSButton(image: PanelStyle.symbol(symbol, label: label), target: self, action: action)
        button.isBordered = false
        button.imagePosition = .imageOnly
        button.controlSize = .small
        button.setAccessibilityLabel(label)
        button.widthAnchor.constraint(equalToConstant: 22).isActive = true
        button.heightAnchor.constraint(equalToConstant: 22).isActive = true
        return button
    }

    // MARK: Refreshing

    private func refreshDriven(_ shown: Shown) {
        let value = shown.rendered ?? shown.value
        switch spec.type {
        case .number: drivenValue?.stringValue = format(value.number ?? 0)
        case .color:
            let hex = value.string ?? "#000000"
            drivenValue?.stringValue = hex
            drivenChip?.layer?.backgroundColor = PanelStyle.color(hex).cgColor
            drivenChip?.layer?.borderColor = NSColor.separatorColor.cgColor
        case .bool: drivenValue?.stringValue = value.bool == true ? "On" : "Off"
        case .choice: drivenValue?.stringValue = PanelText.optionLabel(value.string ?? "")
        case .seed: drivenValue?.stringValue = value.string ?? ""
        }
        drivenCaption?.stringValue = shown.driverText
    }

    private func refreshLive(_ shown: Shown) {
        guard let nameView else { return }
        nameView.showsDot = shown.changed
        nameView.showsSparkle = fromClaude || shown.waiting
        nameView.sparkleHelp = shown.waiting ? "Claude set this; it lands when you let go" : "Claude changed this"
        nameView.toolTip = nameHelp(changed: shown.changed)

        switch spec.type {
        case .number:
            numberField?.value = format(number)
            if let sweetSlider {
                let range = range
                sweetSlider.slider.minValue = range.lowerBound
                sweetSlider.slider.maxValue = range.upperBound
                // The knob follows the model except under the pointer, where the slider already has it.
                if !holding { sweetSlider.slider.doubleValue = number }
                sweetSlider.sweet = sweetRange
                sweetSlider.slider.setAccessibilityValue(format(number))
                sweetSlider.slider.toolTip = sweetRange.map { "Sweet spot \(format($0.lowerBound))–\(format($0.upperBound))" }
            }
        case .color:
            hexField?.value = hex
            if colorWell?.isActive != true { colorWell?.color = PanelStyle.color(hex) }
            for swatch in swatches { swatch.isCurrent = swatch.hex.lowercased() == hex.lowercased() }
        case .bool:
            toggle?.state = shown.value.bool == true ? .on : .off
        case .choice:
            let current = shown.value.string ?? ""
            if let index = options.firstIndex(of: current) {
                popup?.selectItem(at: index)
                segments?.selectedSegment = index
            } else {
                popup?.select(nil)
                segments?.selectedSegment = -1
            }
        case .seed:
            seedField?.value = shown.value.string ?? ""
        }
        rollButton?.isEnabled = !shown.locked
        lockButton?.state = shown.locked ? .on : .off
        lockButton?.image = PanelStyle.symbol(shown.locked ? "lock.fill" : "lock.open", label: "Lock \(spec.displayLabel)")
        lockButton?.toolTip = shown.locked ? "Unlock to roll this dial again" : "Lock to keep this value when rolling"
        // A changed name or value can change what fits.
        fittedWidth = -1
        needsLayout = true
    }

    /// What the dial does, when the look says, then how to reset or scrub it.
    private func nameHelp(changed: Bool) -> String? {
        var lines: [String] = []
        if let help = spec.help, !help.isEmpty { lines.append(help) }
        if changed { lines.append("Changed. Double-click to reset.") }
        if spec.type == .number { lines.append("Drag sideways to change. Shift is coarse, Option is fine.") }
        return lines.isEmpty ? nil : lines.joined(separator: "\n")
    }

    // MARK: Fitting

    override func layout() {
        super.layout()
        glow.frame = bounds.insetBy(dx: -5, dy: -5)
        guard isDriven == false, bounds.width != fittedWidth, bounds.width > 0 else { return }
        fittedWidth = bounds.width
        fit()
    }

    /// Show as much as the width allows. A colour row drops the hex field first, then swatches from the
    /// end, three at least. Segments sit on the label line, else on their own line, else become a menu.
    private func fit() {
        guard let nameView, let labelLine else { return }
        let fixed = nameView.idealWidth + badgeWidth + 4 + 44 + labelLine.spacing * 3
        let room = bounds.width - fixed
        if spec.type == .color, let hexField {
            let hexWidth: CGFloat = hasAlpha ? 78 : 62
            let well: CGFloat = 38 + 6
            let count = swatches.count
            var visible = 0
            var showsHex = false
            let tries: [(Int, Bool)] = count == 0 ? [(0, true), (0, false)]
                : [(count, true), (count, false)] + stride(from: min(count, 6) - 1, through: 3, by: -1).map { ($0, false) } + [(0, true), (0, false)]
            for (n, withHex) in tries {
                let needs = CGFloat(n) * 20 + (n > 0 ? 6 : 0) + (withHex ? hexWidth + 6 : 0) + well
                if needs <= room || (n == 0 && !withHex) {
                    visible = n
                    showsHex = withHex
                    break
                }
            }
            hexField.isHidden = !showsHex
            for (index, swatch) in swatches.enumerated() { swatch.isHidden = index >= visible }
            swatches.first?.superview?.isHidden = visible == 0
        }
        if let segments, let popup, let ownLine {
            let width = segments.fittingSize.width
            let inline = width <= room
            let below = !inline && width <= bounds.width
            if below {
                if segments.superview !== ownLine {
                    labelLine.removeArrangedSubview(segments)
                    segments.removeFromSuperview()
                    ownLine.addArrangedSubview(segments)
                }
            } else if segments.superview !== labelLine {
                ownLine.removeArrangedSubview(segments)
                segments.removeFromSuperview()
                labelLine.insertArrangedSubview(segments, at: max(labelLine.arrangedSubviews.count - 1, 0))
            }
            ownLine.isHidden = !below
            segments.isHidden = !(inline || below)
            popup.isHidden = inline || below
        }
    }

    // MARK: Glow and hover

    private var fromClaude = false

    /// Tint the row while Claude's latest change to it is recent.
    private func glowIfClaude(_ date: Date?) {
        glowTask?.cancel()
        guard let date else {
            fromClaude = false
            return
        }
        let left = Self.claudeTint - Date().timeIntervalSince(date)
        guard left > 0 else {
            fromClaude = false
            return
        }
        fromClaude = true
        glowTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(left))
            guard !Task.isCancelled, let self else { return }
            self.fromClaude = false
            self.updateGlow(duration: 0.8)
            if let shown = self.shown, self.isDriven == false { self.nameView?.showsSparkle = shown.waiting }
        }
    }

    private func updateGlow(duration: TimeInterval = 0.2) {
        // The row under the pointer doesn't light itself.
        let highlighted = shown?.highlighted == true && !hovering
        let strength: CGFloat = fromClaude ? 0.14 : highlighted ? 0.08 : 0
        if strength > 0 { glow.strength = strength }
        NSAnimationContext.runAnimationGroup { context in
            context.duration = PanelStyle.reduceMotion ? 0 : duration
            glow.animator().alphaValue = strength > 0 ? 1 : 0
        }
    }

    override func mouseEntered(with event: NSEvent) {
        hovering = true
        canvas.highlightedDials = [spec.id]
        updateGlow()
    }

    override func mouseExited(with event: NSEvent) {
        clearHover()
        updateGlow()
    }

    private func clearHover() {
        hovering = false
        if canvas.highlightedDials == [spec.id] { canvas.highlightedDials = [] }
    }

    // MARK: Menu

    override func menu(for event: NSEvent) -> NSMenu? {
        let menu = NSMenu()
        let locked = canvas.locked.contains(spec.id)
        if canvas.dialDrivers[spec.id] == nil {
            menu.addItem(item("Roll", #selector(rollDial(_:)), enabled: !locked))
            menu.addItem(item(locked ? "Unlock" : "Lock", #selector(toggleLock(_:))))
        }
        menu.addItem(item("Reset to Default", #selector(resetDial(_:)), enabled: !canvas.isAtDefault(spec.id)))
        menu.addItem(.separator())
        menu.addItem(item("Copy Value", #selector(copyValue(_:))))
        menu.autoenablesItems = false
        return menu
    }

    private func item(_ title: String, _ action: Selector, enabled: Bool = true) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
        item.target = self
        item.isEnabled = enabled
        return item
    }

    // MARK: Actions

    @objc private func rollDial(_ sender: Any?) { canvas.roll([spec.id]) }

    @objc private func toggleLock(_ sender: Any?) { canvas.toggleLock(spec.id) }

    @objc private func resetDial(_ sender: Any?) { canvas.reset([spec.id]) }

    @objc private func copyValue(_ sender: Any?) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(PanelText.plain(canvas.renderedValues[spec.id] ?? value), forType: .string)
    }

    @objc private func pickSwatch(_ sender: SwatchButton) { canvas.set([spec.id: .string(sender.hex)]) }

    @objc private func pickColor(_ sender: NSColorWell) {
        canvas.set([spec.id: .string(PanelStyle.hex(sender.color, alpha: hasAlpha))])
    }

    @objc private func flipToggle(_ sender: NSSwitch) { canvas.set([spec.id: .bool(sender.state == .on)]) }

    @objc private func pickOption(_ sender: NSPopUpButton) {
        if let option = sender.selectedItem?.representedObject as? String { canvas.set([spec.id: .string(option)]) }
    }

    @objc private func pickSegment(_ sender: NSSegmentedControl) {
        guard options.indices.contains(sender.selectedSegment) else { return }
        canvas.set([spec.id: .string(options[sender.selectedSegment])])
    }

    /// Updates the canvas live while dragging. A drag is one undo step, and holds Claude's sets to this
    /// dial until it's let go. Arrow keys on a focused slider are plain sets.
    @objc private func slide(_ sender: NSSlider) {
        let type = NSApp.currentEvent?.type
        if type == .leftMouseDown || type == .leftMouseDragged, !holding {
            holding = true
            canvas.beginInteractiveEdit(spec.id)
        }
        canvas.set([spec.id: .number(sender.doubleValue)])
        if type == .leftMouseUp { endHold() }
    }

    private func endHold() {
        guard holding else { return }
        holding = false
        canvas.endInteractiveEdit(spec.id)
    }

    /// Drag a number dial's name sideways to change it: two points a step, Shift ten times as far,
    /// Option a tenth. The whole drag is one undo step, like a slider drag.
    private func scrubBegan() {
        scrubStart = number
        canvas.beginInteractiveEdit(spec.id)
    }

    private func scrub(_ moved: CGFloat) {
        let flags = NSEvent.modifierFlags
        let factor = flags.contains(.shift) ? 10.0 : flags.contains(.option) ? 0.1 : 1.0
        let size = PanelNumber.stepSize(step: spec.step, digits: fractionDigits) * factor
        let steps = (moved / 2).rounded()
        let target = PanelNumber.tidy((scrubStart ?? number) + steps * size)
        canvas.set([spec.id: .number(min(max(target, range.lowerBound), range.upperBound))])
    }

    private func scrubEnded() {
        scrubStart = nil
        canvas.endInteractiveEdit(spec.id)
    }

    /// Set a typed or stepped number. One that lands outside the dial's range shows where it went.
    private func setNumber(_ n: Double) {
        let applied = canvas.set([spec.id: .number(n)])[spec.id]?.number
        guard let applied, abs(applied - n) > 1e-9 else { return }
        PanelStyle.announce("\(spec.displayLabel) set to \(format(applied)), its limit")
        numberField?.flashLimit()
    }

    // MARK: Values

    private var value: JSONValue { canvas.values[spec.id] ?? Dials.clamp(spec, spec.default) }

    private var options: [String] { spec.options ?? [] }

    /// Choice options a roll lands on. Empty means all of them.
    private var sweetOptions: [String] { spec.type == .choice ? (spec.sweet ?? []).compactMap(\.string) : [] }

    private var sweetHelp: String? {
        sweetOptions.isEmpty ? nil : "Rolls pick \(sweetOptions.map(PanelText.optionLabel).formatted(.list(type: .or)))"
    }

    /// Colours a roll picks from, as written in look.json.
    private var sweetColors: [String] {
        (spec.sweet ?? []).compactMap(\.string).filter { HexColor.parse($0) != nil }
    }

    private var number: Double { value.number ?? 0 }

    /// The slider's range. Without a min or max the contract's roll range (0 to 1) stands in,
    /// stretched to reach the current value.
    private var range: ClosedRange<Double> {
        let lo = spec.min ?? min(0, number)
        let hi = spec.max ?? max(1, number)
        return hi > lo ? lo...hi : lo...(lo + 1)
    }

    private var sweetRange: ClosedRange<Double>? {
        guard let sweet = spec.sweet, sweet.count == 2, let a = sweet[0].number, let b = sweet[1].number else { return nil }
        let lo = max(min(a, b), range.lowerBound)
        let hi = min(max(a, b), range.upperBound)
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
}
