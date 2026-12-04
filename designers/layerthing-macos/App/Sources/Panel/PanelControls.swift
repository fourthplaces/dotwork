import AppKit
import LayerThingEngine

// The small AppKit pieces the Dials pane is built from. Every control is a system control at the
// small size; these add only what the system doesn't have.

/// Fonts and spacing the pane shares.
enum PanelStyle {
    static var subheadline: NSFont { .preferredFont(forTextStyle: .subheadline) }
    static var caption: NSFont { .preferredFont(forTextStyle: .caption1) }
    static var headline: NSFont { .preferredFont(forTextStyle: .headline) }
    static var monoSubheadline: NSFont { .monospacedSystemFont(ofSize: subheadline.pointSize, weight: .regular) }
    static var digits: NSFont { .monospacedDigitSystemFont(ofSize: subheadline.pointSize, weight: .regular) }
    /// A section's heading on both sides of the window, in the secondary label colour; the sidebar's
    /// SwiftUI headings use this font too.
    static var sectionHeading: NSFont {
        .systemFont(ofSize: NSFont.preferredFont(forTextStyle: .callout).pointSize, weight: .semibold)
    }

    /// The pane's surface: its gutter from the column's edges and its corner radius, as the inset sidebar has.
    static let gutter: CGFloat = 8
    static let surfaceRadius: CGFloat = 16
    /// A section's inset from the surface's sides.
    static let inset: CGFloat = 12
    /// Above and below a section's content.
    static let sectionPadding: CGFloat = 12
    /// Between the toolbar's safe area and the header's first line, so the canvas name sits level with
    /// the sidebar's first heading.
    static let headerTop: CGFloat = 6
    /// Between rows in a section.
    static let rowSpacing: CGFloat = 12

    /// A section's heading label.
    static func heading(_ text: String) -> NSTextField {
        let field = label(text, font: sectionHeading, color: .secondaryLabelColor)
        field.setAccessibilityRole(.staticText)
        field.setAccessibilitySubrole(nil)
        return field
    }

    static var reduceMotion: Bool { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    /// A one-line label that truncates before anything beside it does.
    static func label(_ text: String, font: NSFont = subheadline, color: NSColor = .labelColor) -> NSTextField {
        let field = NSTextField(labelWithString: text)
        field.font = font
        field.textColor = color
        field.lineBreakMode = .byTruncatingTail
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        field.setContentHuggingPriority(.defaultHigh, for: .horizontal)
        return field
    }

    /// Text that wraps to the pane's width. Selectable text can be copied.
    static func wrapping(_ text: String, font: NSFont = subheadline, color: NSColor = .labelColor, selectable: Bool = false) -> NSTextField {
        let field = NSTextField(wrappingLabelWithString: text)
        field.font = font
        field.textColor = color
        field.isSelectable = selectable
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        field.setContentHuggingPriority(.defaultLow, for: .horizontal)
        return field
    }

    static func row(_ views: [NSView], spacing: CGFloat = 6, alignment: NSLayoutConstraint.Attribute = .centerY) -> NSStackView {
        let stack = NSStackView(views: views)
        stack.orientation = .horizontal
        stack.spacing = spacing
        stack.alignment = alignment
        stack.distribution = .fill
        return stack
    }

    static func column(_ views: [NSView], spacing: CGFloat) -> NSStackView {
        let stack = NSStackView(views: views)
        stack.orientation = .vertical
        stack.spacing = spacing
        stack.alignment = .leading
        stack.distribution = .fill
        return stack
    }

    /// Takes up the slack in a row, so what follows sits at the trailing edge.
    static func spacer(minimum: CGFloat = 4) -> NSView {
        let view = NSView()
        view.setContentHuggingPriority(.init(1), for: .horizontal)
        view.setContentCompressionResistancePriority(.init(1), for: .horizontal)
        view.widthAnchor.constraint(greaterThanOrEqualToConstant: minimum).isActive = true
        return view
    }

    static func symbol(_ name: String, label: String? = nil) -> NSImage {
        NSImage(systemSymbolName: name, accessibilityDescription: label) ?? NSImage()
    }

    /// Say something to VoiceOver now.
    static func announce(_ text: String) {
        guard let window = NSApp.keyWindow ?? NSApp.mainWindow else { return }
        NSAccessibility.post(element: window, notification: .announcementRequested,
                             userInfo: [.announcement: text, .priority: NSAccessibilityPriorityLevel.high.rawValue])
    }

    static func color(_ hex: String) -> NSColor {
        let c = HexColor.parse(hex) ?? (0, 0, 0, 1)
        return NSColor(srgbRed: c.r, green: c.g, blue: c.b, alpha: c.a)
    }

    static func hex(_ color: NSColor, alpha: Bool) -> String {
        let ns = color.usingColorSpace(.sRGB) ?? .black
        func byte(_ x: CGFloat) -> String { String(format: "%02x", Int((min(max(x, 0), 1) * 255).rounded())) }
        return "#" + byte(ns.redComponent) + byte(ns.greenComponent) + byte(ns.blueComponent) + (alpha ? byte(ns.alphaComponent) : "")
    }
}

/// A view filled with the accent colour at some strength, kept right when the accent or appearance changes.
final class TintView: NSView {
    var strength: CGFloat = 1 { didSet { needsDisplay = true } }
    var cornerRadius: CGFloat = 0 { didSet { needsDisplay = true } }
    /// A circle, whatever the size.
    var isRound = false

    override var wantsUpdateLayer: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func updateLayer() {
        layer?.backgroundColor = NSColor.controlAccentColor.withAlphaComponent(strength).cgColor
        layer?.cornerRadius = isRound ? min(bounds.width, bounds.height) / 2 : cornerRadius
    }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

/// The app's two problem symbols: an error is a red `xmark.octagon.fill`, a warning a multicolour
/// `exclamationmark.triangle.fill`.
enum ProblemImage {
    static func view(_ kind: ProblemSymbol.Kind, label: String? = nil) -> NSImageView {
        let view: NSImageView
        switch kind {
        case .error:
            view = NSImageView(image: PanelStyle.symbol("xmark.octagon.fill", label: label ?? "Error"))
            view.contentTintColor = .systemRed
        case .warning:
            view = NSImageView(image: PanelStyle.symbol("exclamationmark.triangle.fill", label: label ?? "Warning"))
            view.symbolConfiguration = .preferringMulticolor()
        }
        view.setContentHuggingPriority(.required, for: .horizontal)
        view.setContentCompressionResistancePriority(.required, for: .horizontal)
        return view
    }
}

/// A text field that hands its text over on Return or when focus leaves, never per keystroke, so a
/// canvas doesn't redraw for every half-typed number. Escape puts the current value back, and so does
/// a change from elsewhere (the slider, Roll, Reset, Claude) while something is half-typed.
final class CommitTextField: NSTextField, NSTextFieldDelegate {
    /// The dial's current value as text. Shown whenever nothing is being typed.
    var value: String = "" {
        didSet {
            guard value != oldValue || !edited else { return }
            edited = false
            if stringValue != value {
                // Replace a half-typed draft too: the value changed under it.
                currentEditor()?.string = value
                stringValue = value
            }
        }
    }
    /// The Up and Down Arrow keys: the text to step from and how many steps (1 or -1, times 10 with Shift).
    var onStep: ((_ from: String, _ steps: Int) -> Void)?
    var onCommit: ((String) -> Void)?

    /// Something was typed since the last commit.
    private var edited = false
    private let flash = TintView()

    init(label: String, width: CGFloat, font: NSFont, alignment: NSTextAlignment = .natural) {
        super.init(frame: .zero)
        controlSize = .small
        self.font = font
        self.alignment = alignment
        lineBreakMode = .byTruncatingTail
        cell?.isScrollable = true
        cell?.usesSingleLineMode = true
        delegate = self
        setAccessibilityLabel(label)
        widthAnchor.constraint(equalToConstant: width).isActive = true
        setContentHuggingPriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .horizontal)
        flash.strength = 0.3
        flash.cornerRadius = 5
        flash.alphaValue = 0
        flash.autoresizingMask = [.width, .height]
        addSubview(flash)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func layout() {
        super.layout()
        flash.frame = bounds
    }

    func controlTextDidChange(_ notification: Notification) { edited = true }

    func controlTextDidEndEditing(_ notification: Notification) { apply() }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch selector {
        case #selector(NSResponder.moveUp(_:)), #selector(NSResponder.moveDown(_:)),
             #selector(NSResponder.moveUpAndModifySelection(_:)), #selector(NSResponder.moveDownAndModifySelection(_:)):
            guard let onStep else { return false }
            let up = selector == #selector(NSResponder.moveUp(_:)) || selector == #selector(NSResponder.moveUpAndModifySelection(_:))
            let shift = NSApp.currentEvent?.modifierFlags.contains(.shift) == true
            let from = textView.string
            edited = false
            onStep(from, (up ? 1 : -1) * (shift ? 10 : 1))
            return true
        case #selector(NSResponder.cancelOperation(_:)):
            edited = false
            textView.string = value
            stringValue = value
            return true
        default:
            return false
        }
    }

    private func apply() {
        guard edited else { return }
        edited = false
        let typed = stringValue
        // Show the current value until the model answers; a refused entry then reads as put back.
        stringValue = value
        onCommit?(typed)
    }

    private func fade(to alpha: CGFloat, duration: TimeInterval) {
        NSAnimationContext.runAnimationGroup { context in
            context.duration = duration
            flash.animator().alphaValue = alpha
        }
    }

    /// Tint the field for a moment: the number typed landed on the dial's limit.
    func flashLimit() {
        let quick = PanelStyle.reduceMotion
        NSAnimationContext.runAnimationGroup { context in
            context.duration = quick ? 0 : 0.15
            flash.animator().alphaValue = 1
        }
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(0.8))
            self?.fade(to: 0, duration: quick ? 0 : 0.4)
        }
    }
}

/// A dial's name, with a dot while it differs from the default and a sparkle while Claude's change is
/// recent or waiting. Double-click resets; on a number dial a sideways drag scrubs the value.
final class DialNameView: NSView {
    let label: NSTextField
    private let dot = TintView()
    private let sparkle = NSImageView(image: PanelStyle.symbol("sparkle"))
    private let stack: NSStackView

    var scrubs = false { didSet { window?.invalidateCursorRects(for: self) } }
    var onDoubleClick: (() -> Void)?
    var onScrubBegan: (() -> Void)?
    /// Points moved sideways since the drag began.
    var onScrub: ((CGFloat) -> Void)?
    var onScrubEnded: (() -> Void)?

    var showsDot = false { didSet { dot.isHidden = !showsDot } }
    var showsSparkle = false { didSet { sparkle.isHidden = !showsSparkle } }
    var sparkleHelp = "" { didSet { sparkle.toolTip = sparkleHelp } }

    init(text: String) {
        label = PanelStyle.label(text)
        dot.isRound = true
        dot.widthAnchor.constraint(equalToConstant: 5).isActive = true
        dot.heightAnchor.constraint(equalToConstant: 5).isActive = true
        dot.setAccessibilityElement(false)
        sparkle.symbolConfiguration = NSImage.SymbolConfiguration(textStyle: .caption2)
        sparkle.contentTintColor = .controlAccentColor
        sparkle.setAccessibilityElement(false)
        sparkle.setContentHuggingPriority(.required, for: .horizontal)
        sparkle.setContentCompressionResistancePriority(.required, for: .horizontal)
        stack = PanelStyle.row([label, dot, sparkle], spacing: 4)
        super.init(frame: .zero)
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: leadingAnchor), stack.trailingAnchor.constraint(equalTo: trailingAnchor),
            stack.topAnchor.constraint(equalTo: topAnchor), stack.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        setContentHuggingPriority(.defaultHigh, for: .horizontal)
        showsDot = false
        showsSparkle = false
        dot.isHidden = true
        sparkle.isHidden = true
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    /// The width the name wants with nothing truncated.
    var idealWidth: CGFloat { stack.fittingSize.width }

    override func resetCursorRects() {
        if scrubs { addCursorRect(bounds, cursor: .resizeLeftRight) }
    }

    // The label and marks never take the click: the whole name is one target.
    override func hitTest(_ point: NSPoint) -> NSView? {
        guard let hit = super.hitTest(point) else { return nil }
        return hit === sparkle ? hit : self
    }

    override func mouseDown(with event: NSEvent) {
        if event.clickCount == 2 {
            onDoubleClick?()
            return
        }
        guard scrubs, let window else { return }
        let start = event.locationInWindow.x
        var scrubbing = false
        // One loop from press to release, so the drag is one gesture however far it leaves the name.
        while let next = window.nextEvent(matching: [.leftMouseDragged, .leftMouseUp]) {
            if next.type == .leftMouseUp { break }
            let moved = next.locationInWindow.x - start
            if !scrubbing, abs(moved) >= 3 {
                scrubbing = true
                onScrubBegan?()
            }
            if scrubbing { onScrub?(moved) }
        }
        if scrubbing { onScrubEnded?() }
    }
}

/// A small badge naming what changing a dial costs, such as "Rebake".
final class CostBadgeView: NSView {
    private let label: NSTextField

    init(cost: String) {
        label = NSTextField(labelWithString: LabelText.fromID(cost))
        super.init(frame: .zero)
        wantsLayer = true
        let caption = PanelStyle.caption
        label.font = .systemFont(ofSize: caption.pointSize, weight: .medium)
        label.translatesAutoresizingMaskIntoConstraints = false
        addSubview(label)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 6), label.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -6),
            label.topAnchor.constraint(equalTo: topAnchor, constant: 1), label.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -1),
        ])
        // The dial's name truncates first.
        setContentCompressionResistancePriority(.required, for: .horizontal)
        setContentHuggingPriority(.required, for: .horizontal)
        toolTip = cost == "rebake" ? "Changing this re-runs the bake, which can take seconds" : "Slow to change. About says why."
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override var wantsUpdateLayer: Bool { true }

    override func updateLayer() {
        let more = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        layer?.cornerRadius = bounds.height / 2
        layer?.backgroundColor = NSColor.quaternaryLabelColor.cgColor
        layer?.borderWidth = more ? 1 : 0
        layer?.borderColor = NSColor.secondaryLabelColor.cgColor
        label.textColor = more ? .labelColor : .labelColor.withAlphaComponent(0.8)
    }
}

/// One colour a roll picks from. Click it to use it.
final class SwatchButton: NSButton {
    let hex: String
    var isCurrent = false { didSet { needsDisplay = true } }

    init(hex: String, target: AnyObject?, action: Selector) {
        self.hex = hex
        super.init(frame: .zero)
        self.target = target
        self.action = action
        isBordered = false
        title = ""
        toolTip = hex
        widthAnchor.constraint(equalToConstant: 20).isActive = true
        heightAnchor.constraint(equalToConstant: 20).isActive = true
        setAccessibilityLabel(PanelText.colorName(hex) ?? hex)
        setAccessibilityValue(hex)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func draw(_ dirtyRect: NSRect) {
        let dot = NSRect(x: bounds.midX - 5, y: bounds.midY - 5, width: 10, height: 10)
        PanelStyle.color(hex).setFill()
        NSBezierPath(ovalIn: dot).fill()
        NSColor.separatorColor.setStroke()
        NSBezierPath(ovalIn: dot.insetBy(dx: 0.5, dy: 0.5)).stroke()
        if isCurrent {
            let ring = NSBezierPath(ovalIn: dot.insetBy(dx: -2.25, dy: -2.25))
            ring.lineWidth = 1.5
            NSColor.controlAccentColor.setStroke()
            ring.stroke()
        }
    }

    override func isAccessibilitySelected() -> Bool { isCurrent }
}

/// A small slider with the sweet spot as a tinted band behind its track, from where the knob's centre
/// sits at the band's low end to where it sits at the high end.
final class SweetSlider: NSView {
    let slider = NSSlider(value: 0, minValue: 0, maxValue: 1, target: nil, action: nil)
    private let band = TintView()

    var sweet: ClosedRange<Double>? { didSet { needsLayout = true } }

    init() {
        super.init(frame: .zero)
        slider.controlSize = .small
        slider.isContinuous = true
        band.cornerRadius = 4
        band.setAccessibilityElement(false)
        addSubview(band)
        slider.translatesAutoresizingMaskIntoConstraints = false
        addSubview(slider)
        NSLayoutConstraint.activate([
            slider.leadingAnchor.constraint(equalTo: leadingAnchor), slider.trailingAnchor.constraint(equalTo: trailingAnchor),
            slider.topAnchor.constraint(equalTo: topAnchor), slider.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func layout() {
        super.layout()
        guard let sweet, slider.maxValue > slider.minValue else {
            band.isHidden = true
            return
        }
        band.isHidden = false
        band.strength = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast ? 0.5 : 0.25
        let travel = bounds.width - SliderKnob.leadingInset - SliderKnob.trailingInset
        let span = slider.maxValue - slider.minValue
        let x0 = SliderKnob.leadingInset + travel * (sweet.lowerBound - slider.minValue) / span
        let x1 = SliderKnob.leadingInset + travel * (sweet.upperBound - slider.minValue) / span
        let width = max(x1 - x0, 6)
        band.frame = NSRect(x: (x0 + x1) / 2 - width / 2, y: bounds.midY - 4, width: width, height: 8)
    }
}

/// An empty pane the way Apple's own inspectors show one: a short line of secondary text,
/// centred, with an optional hint and buttons.
final class QuietEmptyView: NSView {
    init(title: String, message: String? = nil, buttons: [NSButton] = []) {
        super.init(frame: .zero)
        let titleLabel = NSTextField(labelWithString: title)
        titleLabel.font = .preferredFont(forTextStyle: .title3)
        titleLabel.textColor = .secondaryLabelColor
        titleLabel.alignment = .center
        var views: [NSView] = [titleLabel]
        if let message {
            let hint = PanelStyle.wrapping(message, font: .preferredFont(forTextStyle: .callout), color: .tertiaryLabelColor)
            hint.alignment = .center
            views.append(hint)
        }
        if !buttons.isEmpty { views.append(PanelStyle.row(buttons, spacing: 8)) }
        let stack = NSStackView(views: views)
        stack.orientation = .vertical
        stack.spacing = 6
        stack.alignment = .centerX
        if !buttons.isEmpty { stack.setCustomSpacing(10, after: views[views.count - 2]) }
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: centerXAnchor), stack.centerYAnchor.constraint(equalTo: centerYAnchor),
            stack.leadingAnchor.constraint(greaterThanOrEqualTo: leadingAnchor, constant: PanelStyle.inset),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -PanelStyle.inset),
        ])
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }
}

/// The pane's one surface: system glass inset from the column by a gutter, with continuous corners, as
/// the sidebar floats on the other side. The system adapts it for light and dark, Reduce Transparency
/// and Increase Contrast. Content goes in `content`, which clips to the same corners so scrolled rows
/// never paint past them.
final class PanelSurfaceView: NSGlassEffectView {
    let content = NSView()

    override init(frame: NSRect) {
        super.init(frame: frame)
        cornerRadius = PanelStyle.surfaceRadius
        content.wantsLayer = true
        content.layer?.cornerRadius = PanelStyle.surfaceRadius
        content.layer?.cornerCurve = .continuous
        content.layer?.masksToBounds = true
        contentView = content
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }
}

/// A one-point separator line with a fixed height. NSBox's separator wants five points and takes more
/// when a layout leaves its height open.
final class RuleView: NSView {
    init() {
        super.init(frame: .zero)
        wantsLayer = true
        heightAnchor.constraint(equalToConstant: 1).isActive = true
        setAccessibilityElement(false)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    /// A rule held in from the surface's sides by the section inset, as the sidebar's separators are.
    static func inset() -> NSView {
        let rule = RuleView()
        let holder = NSView()
        rule.translatesAutoresizingMaskIntoConstraints = false
        holder.addSubview(rule)
        NSLayoutConstraint.activate([
            rule.leadingAnchor.constraint(equalTo: holder.leadingAnchor, constant: PanelStyle.inset),
            rule.trailingAnchor.constraint(equalTo: holder.trailingAnchor, constant: -PanelStyle.inset),
            rule.topAnchor.constraint(equalTo: holder.topAnchor), rule.bottomAnchor.constraint(equalTo: holder.bottomAnchor),
        ])
        return holder
    }

    override var wantsUpdateLayer: Bool { true }

    override func updateLayer() { layer?.backgroundColor = NSColor.separatorColor.cgColor }
}
