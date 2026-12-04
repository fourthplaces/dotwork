import AppKit

/// The line above a canvas: its name in the label colour (accent when selected in the key window), then
/// "New" while Claude's new canvas waits for the designer to look at it, "Error" while it fails, then kind and
/// size in the secondary colour. A spinner leads while it loads; the error symbol while it fails.
/// Lives in the overlay, at screen scale.
final class CanvasCaptionView: FlippedView {
    private let spinner = NSProgressIndicator()
    private let symbol = NSImageView()
    private let label = NSTextField(labelWithString: "")
    private var name = ""
    private var detail = ""
    private var status = CanvasModel.Status.loading
    private var isNew = false
    var isSelected = false {
        didSet { if isSelected != oldValue { render() } }
    }
    /// False while the window isn't key: a selected name goes back to the label colour.
    var isEmphasized = true {
        didSet { if isEmphasized != oldValue { render() } }
    }

    static let font = NSFont.systemFont(ofSize: NSFont.smallSystemFontSize)
    /// The app's error symbol, shown red in captions and error plates.
    static let errorSymbol = NSImage(systemSymbolName: "xmark.octagon.fill", accessibilityDescription: "Error")
    static let iconSize: CGFloat = 12
    static let gap: CGFloat = 4

    override init(frame: NSRect) {
        super.init(frame: frame)
        spinner.style = .spinning
        // The mini spinner fits the 12-point icon slot; the small one is 16 points and would be clipped.
        spinner.controlSize = .mini
        spinner.isDisplayedWhenStopped = false
        spinner.isHidden = true
        symbol.image = CanvasCaptionView.errorSymbol
        symbol.symbolConfiguration = NSImage.SymbolConfiguration(pointSize: Self.font.pointSize, weight: .semibold)
        symbol.contentTintColor = .systemRed
        symbol.isHidden = true
        label.lineBreakMode = .byTruncatingTail
        label.maximumNumberOfLines = 1
        label.cell?.truncatesLastVisibleLine = true
        [spinner, symbol, label].forEach(addSubview)
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    func update(name: String, detail: String, status: CanvasModel.Status, isNew: Bool) {
        self.name = name
        self.detail = detail
        self.status = status
        self.isNew = isNew
        render()
    }

    var height: CGFloat { ceil(label.intrinsicContentSize.height) }

    /// Width of what's drawn, for hit testing: the caption is a drag handle only where there's text.
    var contentWidth: CGFloat { min(bounds.width, leading + label.intrinsicContentSize.width) }

    private var hasIcon: Bool { !spinner.isHidden || !symbol.isHidden }
    private var leading: CGFloat { hasIcon ? Self.iconSize + Self.gap : 0 }

    private func render() {
        let loading = status == .loading
        let failed: Bool = if case .failed = status { true } else { false }
        if spinner.isHidden == loading {
            spinner.isHidden = !loading
            if loading { spinner.startAnimation(nil) } else { spinner.stopAnimation(nil) }
        }
        symbol.isHidden = !failed

        let text = NSMutableAttributedString()
        let nameFont = NSFont.systemFont(ofSize: Self.font.pointSize, weight: .medium)
        let accent = isSelected && isEmphasized
        text.append(NSAttributedString(string: name, attributes: [.font: nameFont, .foregroundColor: accent ? NSColor.controlAccentColor : NSColor.labelColor]))
        // "New" sits right after the name, so truncation takes the size first.
        if isNew {
            text.append(NSAttributedString(string: "  New", attributes: [.font: nameFont, .foregroundColor: NSColor.controlAccentColor]))
        }
        if failed {
            text.append(NSAttributedString(string: "  Error", attributes: [.font: nameFont, .foregroundColor: NSColor.systemRed]))
        }
        text.append(NSAttributedString(string: "  " + detail, attributes: [.font: Self.font, .foregroundColor: NSColor.secondaryLabelColor]))
        label.attributedStringValue = text
        needsLayout = true
    }

    override func layout() {
        super.layout()
        let icon = CGRect(x: 0, y: (bounds.height - Self.iconSize) / 2, width: Self.iconSize, height: Self.iconSize)
        spinner.frame = icon
        symbol.frame = icon
        label.frame = CGRect(x: leading, y: 0, width: max(0, bounds.width - leading), height: bounds.height)
    }
}

/// A canvas's load or compile error across the top of the canvas, in the overlay so it stays readable at
/// any zoom. Always dark (so the red symbol and light text read over any look), opaque under Increase
/// Contrast or Reduce Transparency, symbol first.
final class ErrorPlateView: FlippedView {
    private let symbol = NSImageView()
    private let label = NSTextField(wrappingLabelWithString: "")
    static let font = NSFont.monospacedSystemFont(ofSize: 11, weight: .regular)
    static let pad: CGFloat = 8
    /// Narrower or shorter than this on screen, the plate hides; the caption still says "Error".
    static let minimumSize = CGSize(width: 90, height: 34)

    var message = "" {
        didSet { label.stringValue = message }
    }

    override init(frame: NSRect) {
        super.init(frame: frame)
        appearance = NSAppearance(named: .darkAqua)
        wantsLayer = true
        layer?.cornerRadius = 0
        symbol.image = CanvasCaptionView.errorSymbol
        // Sized to the text, and centred on its first line in `place`.
        symbol.symbolConfiguration = NSImage.SymbolConfiguration(pointSize: Self.font.pointSize, weight: .semibold)
        symbol.contentTintColor = .systemRed
        label.font = Self.font
        label.textColor = .labelColor
        label.isSelectable = false
        label.maximumNumberOfLines = 0
        [symbol, label].forEach(addSubview)
        updateBackground()
        NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(displayOptionsChanged),
                                                          name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    @objc private func displayOptionsChanged() { updateBackground() }

    private func updateBackground() {
        let workspace = NSWorkspace.shared
        let solid = workspace.accessibilityDisplayShouldIncreaseContrast || workspace.accessibilityDisplayShouldReduceTransparency
        layer?.backgroundColor = NSColor.black.withAlphaComponent(solid ? 1 : 0.82).cgColor
    }

    /// Fit across the top of a canvas shown at `canvas` (overlay coordinates); hide when it's too small.
    func place(over canvas: CGRect, visible: Bool) {
        let fits = canvas.width >= Self.minimumSize.width && canvas.height >= Self.minimumSize.height
        let hidden = !visible || !fits
        if isHidden != hidden { isHidden = hidden }
        guard !hidden else { return }
        let pad = Self.pad
        let textX = pad + 18
        let width = max(10, canvas.width - textX - pad)
        label.preferredMaxLayoutWidth = width
        let fit = label.sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude))
        let height = min(ceil(fit.height), max(0, canvas.height - pad * 2))
        let frame = superview?.backingAlignedRect(CGRect(x: canvas.minX, y: canvas.minY, width: canvas.width, height: height + pad * 2),
                                                  options: .alignAllEdgesNearest)
            ?? CGRect(x: canvas.minX, y: canvas.minY, width: canvas.width, height: height + pad * 2)
        if self.frame != frame { self.frame = frame }
        let line = ceil(Self.font.ascender - Self.font.descender + Self.font.leading)
        symbol.frame = CGRect(x: pad, y: pad, width: 14, height: line)
        label.frame = CGRect(x: textX, y: pad, width: width, height: height)
    }
}

/// One canvas to VoiceOver and Full Keyboard Access: a layout item of the board, named by its look,
/// valued with its kind, size and state. Press selects it; Zoom to Canvas, Roll Dials, Reload Canvas
/// and Close Canvas are actions.
/// NSAccessibilityElement's methods are nonisolated, so this class is too; AppKit calls them on the main
/// thread, and each body hops onto the main actor with the (main-actor, so Sendable) objects it needs.
nonisolated final class CanvasAccessibilityElement: NSAccessibilityElement {
    let canvasID: String
    private weak var canvas: CanvasModel?
    weak var board: BoardView?
    /// Whether the board has this canvas selected.
    var isSelected: @MainActor () -> Bool = { false }
    var onSelect: @MainActor () -> Void = {}
    var onZoom: @MainActor () -> Void = {}
    var onRoll: @MainActor () -> Void = {}
    /// Whether Roll Dials has anything to roll right now.
    var canRoll: @MainActor () -> Bool = { false }
    var onClose: @MainActor () -> Void = {}

    @MainActor
    init(canvas: CanvasModel) {
        canvasID = canvas.id
        self.canvas = canvas
        super.init()
    }

    override func accessibilityRole() -> NSAccessibility.Role? { .layoutItem }
    override func accessibilityRoleDescription() -> String? { "canvas" }

    override func accessibilityLabel() -> String? {
        let canvas = canvas
        return MainActor.assumeIsolated { canvas?.title }
    }

    override func accessibilityValue() -> Any? {
        let canvas = canvas
        return MainActor.assumeIsolated { () -> String? in
            guard let canvas else { return nil }
            switch canvas.status {
            case .loading: return canvas.summaryText + ", loading"
            case .ready: return canvas.summaryText
            case .failed(let message): return canvas.summaryText + ", error: " + message
            }
        }
    }

    override func isAccessibilitySelected() -> Bool {
        let isSelected = isSelected
        return MainActor.assumeIsolated { isSelected() }
    }

    override func accessibilityParent() -> Any? { board }

    override func accessibilityFrame() -> NSRect {
        let board = board, canvas = canvas
        return MainActor.assumeIsolated {
            guard let board, let canvas, board.window != nil else { return .zero }
            return NSAccessibility.screenRect(fromView: board, rect: board.viewRect(canvas.boardRect))
        }
    }

    override func accessibilityPerformPress() -> Bool {
        let onSelect = onSelect
        MainActor.assumeIsolated { onSelect() }
        return true
    }

    override func accessibilityCustomActions() -> [NSAccessibilityCustomAction]? {
        let canvas = canvas, onZoom = onZoom, onRoll = onRoll, canRoll = canRoll, onClose = onClose
        var actions = [
            NSAccessibilityCustomAction(name: "Zoom to Canvas") {
                MainActor.assumeIsolated { onZoom() }
                return true
            },
        ]
        if MainActor.assumeIsolated({ canRoll() }) {
            actions.append(NSAccessibilityCustomAction(name: "Roll Dials") {
                MainActor.assumeIsolated { onRoll() }
                return true
            })
        }
        actions += [
            NSAccessibilityCustomAction(name: "Reload Canvas") {
                MainActor.assumeIsolated { canvas?.requestReload() }
                return true
            },
            NSAccessibilityCustomAction(name: "Close Canvas") {
                MainActor.assumeIsolated { onClose() }
                return true
            },
        ]
        return actions
    }
}
