import AppKit

@MainActor
protocol BoardViewDelegate: AnyObject {
    /// Pan or zoom moved the board. Called on every step, so keep it cheap.
    func boardViewDidChangeViewport(_ board: BoardView)
    /// The canvas whose caption is under a point in the board view's coordinates.
    func boardView(_ board: BoardView, titleAt point: CGPoint) -> String?
    /// The topmost canvas under a board point.
    func boardView(_ board: BoardView, canvasAt boardPoint: CGPoint) -> String?
    func boardView(_ board: BoardView, select id: String?)
    /// A drag on a canvas passed the 3-point threshold.
    func boardView(_ board: BoardView, beginMoving id: String)
    /// The drag moved the canvas by `delta` board units.
    func boardView(_ board: BoardView, move id: String, by delta: CGSize)
    /// The drag ended; cancelled (Escape) puts the canvas back where it started.
    func boardView(_ board: BoardView, endMoving id: String, cancelled: Bool)
    /// Arrow keys: move the selected canvas by `delta` board units.
    func boardView(_ board: BoardView, nudgeBy delta: CGSize)
    /// Tab and Shift-Tab: select the next or previous canvas and show it. False when there are none,
    /// so the key moves the focus on instead.
    func boardView(_ board: BoardView, selectNext backwards: Bool) -> Bool
    func boardViewDeleteSelection(_ board: BoardView)
    /// One accessibility element per canvas, in board order.
    func boardViewAccessibilityChildren(_ board: BoardView) -> [Any]
    /// The right-click menu for a canvas, which the board has already selected.
    func boardView(_ board: BoardView, menuFor id: String) -> NSMenu?
    /// Help text for a canvas's caption: where its look or page lives.
    func boardView(_ board: BoardView, toolTipFor id: String) -> String?
}

/// The endless board. Canvases live in one world view at board coordinates (1 unit = 1 canvas pixel).
/// Pan and zoom only change the world view's bounds (AppKit's own scale and scroll), so no canvas resizes
/// or redraws while the board moves. Titles and the selection ring sit in an overlay at screen scale.
///
/// The board takes every mouse event itself (see `hitTest`): canvases are pictures here, not pages to click.
/// A press on a canvas selects it; dragging it (or its caption) 3 points or more moves it, and Escape
/// puts it back. With the board focused, arrow keys nudge the selection and Tab walks the canvases.
final class BoardView: NSView {
    static let zoomLimits: ClosedRange<CGFloat> = 0.02...8
    /// How far a press has to travel before it moves the canvas instead of just selecting it.
    static let dragThreshold: CGFloat = 3

    let world = FlippedView()
    let overlay = BoardOverlay()
    weak var delegate: BoardViewDelegate?

    /// The board point shown at the middle of the unobscured area.
    private(set) var center: CGPoint = .zero
    private(set) var zoom: CGFloat = 0.5

    private enum Drag {
        case none
        case pan(last: CGPoint)
        /// Pressed on a canvas; not yet far enough to move it. `start` is in view points (for the
        /// threshold), `startBoard` the board point under the press.
        case pending(id: String, start: CGPoint, startBoard: CGPoint)
        /// Moving a canvas. Tracked in board points, so the canvas stays under the pointer even if the
        /// view pans or zooms during the drag.
        case move(id: String, lastBoard: CGPoint)
        /// Escape cancelled the drag; ignore the rest of it until the button comes up.
        case cancelled
    }
    private var drag = Drag.none
    private var spaceHeld = false
    private var scrollGesture = ScrollGesture()
    /// The press that is bringing the window forward. It may select or move a canvas, but a click on
    /// empty board that only activates the window keeps the selection.
    private var activatingClick: Int?

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layerContentsRedrawPolicy = .onSetNeedsDisplay
        layer?.masksToBounds = true
        world.wantsLayer = true
        world.frame = bounds
        world.autoresizingMask = [.width, .height]
        addSubview(world)
        overlay.frame = bounds
        overlay.autoresizingMask = [.width, .height]
        addSubview(overlay)
        setAccessibilityElement(true)
        setAccessibilityRole(.layoutArea)
        setAccessibilityLabel("Board")
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override var isFlipped: Bool { true }
    override var wantsUpdateLayer: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        if let event, window?.isKeyWindow != true { activatingClick = event.eventNumber }
        return true
    }

    override func updateLayer() {
        layer?.backgroundColor = NSColor.underPageBackgroundColor.cgColor
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        frame.contains(point) && !isHidden ? self : nil
    }

    // MARK: - Geometry

    /// The view point that shows `center`: the middle of the area the title bar doesn't cover.
    private var focus: CGPoint {
        let safe = safeAreaRect
        return CGPoint(x: safe.midX, y: safe.midY)
    }

    /// Where board point (0, 0) sits in the view, snapped to device pixels so canvases stay crisp.
    var offset: CGPoint {
        let scale = window?.backingScaleFactor ?? 2
        let f = focus
        return CGPoint(x: ((f.x - center.x * zoom) * scale).rounded() / scale,
                       y: ((f.y - center.y * zoom) * scale).rounded() / scale)
    }

    func viewPoint(_ p: CGPoint) -> CGPoint {
        let o = offset
        return CGPoint(x: p.x * zoom + o.x, y: p.y * zoom + o.y)
    }

    func boardPoint(_ p: CGPoint) -> CGPoint {
        let o = offset
        return CGPoint(x: (p.x - o.x) / zoom, y: (p.y - o.y) / zoom)
    }

    func viewRect(_ r: CGRect) -> CGRect {
        let o = viewPoint(r.origin)
        return CGRect(x: o.x, y: o.y, width: r.width * zoom, height: r.height * zoom)
    }

    /// The part of the board the view shows, title bar area included.
    var visibleBoardRect: CGRect {
        let a = boardPoint(bounds.origin), b = boardPoint(CGPoint(x: bounds.maxX, y: bounds.maxY))
        return CGRect(x: a.x, y: a.y, width: b.x - a.x, height: b.y - a.y)
    }

    /// The part of the board the view shows clear of the title bar.
    var safeBoardRect: CGRect {
        let safe = safeAreaRect
        let a = boardPoint(safe.origin), b = boardPoint(CGPoint(x: safe.maxX, y: safe.maxY))
        return CGRect(x: a.x, y: a.y, width: b.x - a.x, height: b.y - a.y)
    }

    // MARK: - Viewport

    func setViewport(center: CGPoint, zoom: CGFloat) {
        self.center = center
        self.zoom = min(max(zoom, Self.zoomLimits.lowerBound), Self.zoomLimits.upperBound)
        if window != nil { focusInWindow = convert(focus, to: nil) }
        applyTransform()
    }

    /// Move the board by a distance in view points.
    func pan(by delta: CGSize) {
        setViewport(center: CGPoint(x: center.x - delta.width / zoom, y: center.y - delta.height / zoom), zoom: zoom)
    }

    /// Zoom so the board point under `anchor` (a view point) stays put.
    func zoom(to newZoom: CGFloat, around anchor: CGPoint) {
        let z = min(max(newZoom, Self.zoomLimits.lowerBound), Self.zoomLimits.upperBound)
        let pinned = boardPoint(anchor)
        let f = focus
        // After zooming, anchor = pinned * z + (f - center * z), so solve for center.
        setViewport(center: CGPoint(x: pinned.x - (anchor.x - f.x) / z, y: pinned.y - (anchor.y - f.y) / z), zoom: z)
    }

    /// Fit a board rect into the unobscured area with `margin` view points round it and `captionRoom`
    /// more above, no closer than `maxZoom`. The same rect always gives the same view.
    func show(_ rect: CGRect, margin: CGFloat = 40, captionRoom: CGFloat = 0, maxZoom: CGFloat = 1) {
        guard let fit = BoardGeometry.fit(rect, in: safeAreaRect.size, margin: margin, captionRoom: captionRoom,
                                          zoomLimits: Self.zoomLimits, maxZoom: maxZoom) else { return }
        setViewport(center: fit.center, zoom: fit.zoom)
    }

    /// Pan and zoom as the world's bounds: board point b shows at view point (b - origin) * zoom.
    private func applyTransform() {
        let o = offset
        let target = CGRect(x: -o.x / zoom, y: -o.y / zoom, width: bounds.width / zoom, height: bounds.height / zoom)
        if world.frame != bounds { world.frame = bounds }
        if world.bounds != target { world.bounds = target }
        delegate?.boardViewDidChangeViewport(self)
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        keepContentStill()
        applyTransform()
    }

    override func setFrameOrigin(_ newOrigin: NSPoint) {
        super.setFrameOrigin(newOrigin)
        keepContentStill()
        applyTransform()
    }

    override func layout() {
        super.layout()
        keepContentStill()
        applyTransform()
    }

    /// Where `focus` sat in the window when the viewport was last settled.
    private var focusInWindow: CGPoint?

    /// When the board's frame changes (the sidebar or dials open, close or change width, the window resizes),
    /// canvases stay where they are on screen: the viewport shifts by however far the board's middle moved
    /// in the window, instead of re-centring the same board point in the new frame.
    private func keepContentStill() {
        guard window != nil else { focusInWindow = nil; return }
        let now = convert(focus, to: nil)
        if let before = focusInWindow, before != now {
            let was = convert(before, from: nil)
            let f = focus
            center = CGPoint(x: center.x + (f.x - was.x) / zoom, y: center.y + (f.y - was.y) / zoom)
        }
        focusInWindow = now
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        applyTransform()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        applyTransform()
    }

    // MARK: - Pointer

    override func scrollWheel(with event: NSEvent) {
        let precise = event.hasPreciseScrollingDeltas
        let zoomKey = event.modifierFlags.contains(.command) || event.modifierFlags.contains(.control)
        if scrollGesture.mode(phase: event.phase, momentumPhase: event.momentumPhase, zoomKeyHeld: zoomKey) == .zoom {
            let dy = precise ? event.scrollingDeltaY : event.scrollingDeltaY * 8
            zoom(to: zoom * exp(dy * 0.01), around: convert(event.locationInWindow, from: nil))
        } else {
            let k: CGFloat = precise ? 1 : 12
            pan(by: CGSize(width: event.scrollingDeltaX * k, height: event.scrollingDeltaY * k))
        }
    }

    override func magnify(with event: NSEvent) {
        zoom(to: zoom * (1 + event.magnification), around: convert(event.locationInWindow, from: nil))
    }

    override func mouseDown(with event: NSEvent) {
        let activating = activatingClick == event.eventNumber
        activatingClick = nil
        // Control-click is a right click. AppKit usually routes it to the menu itself; this covers the rest.
        if event.modifierFlags.contains(.control), let menu = menu(for: event) {
            NSMenu.popUpContextMenu(menu, with: event, for: self)
            return
        }
        window?.makeFirstResponder(self)
        let p = convert(event.locationInWindow, from: nil)
        if spaceHeld {
            drag = .pan(last: p)
            NSCursor.closedHand.set()
        } else if let id = canvas(at: p) {
            delegate?.boardView(self, select: id)
            drag = .pending(id: id, start: p, startBoard: boardPoint(p))
        } else {
            if !activating { delegate?.boardView(self, select: nil) }
            drag = .none
        }
    }

    /// The canvas whose caption or picture is under a view point, topmost first.
    private func canvas(at p: CGPoint) -> String? {
        delegate?.boardView(self, titleAt: p) ?? delegate?.boardView(self, canvasAt: boardPoint(p))
    }

    /// Right-click on a canvas: select it, focus the board, and offer the canvas's commands.
    override func menu(for event: NSEvent) -> NSMenu? {
        guard let id = canvas(at: convert(event.locationInWindow, from: nil)) else { return nil }
        window?.makeFirstResponder(self)
        delegate?.boardView(self, select: id)
        return delegate?.boardView(self, menuFor: id)
    }

    override func mouseDragged(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        switch drag {
        case .pan(let last):
            drag = .pan(last: p)
            pan(by: CGSize(width: p.x - last.x, height: p.y - last.y))
        case .pending(let id, let start, let startBoard):
            guard hypot(p.x - start.x, p.y - start.y) >= Self.dragThreshold else { return }
            delegate?.boardView(self, beginMoving: id)
            NSCursor.closedHand.set()
            let b = boardPoint(p)
            drag = .move(id: id, lastBoard: b)
            delegate?.boardView(self, move: id, by: CGSize(width: b.x - startBoard.x, height: b.y - startBoard.y))
        case .move(let id, let last):
            let b = boardPoint(p)
            drag = .move(id: id, lastBoard: b)
            delegate?.boardView(self, move: id, by: CGSize(width: b.x - last.x, height: b.y - last.y))
        case .none, .cancelled:
            break
        }
    }

    override func mouseUp(with event: NSEvent) {
        if case .move(let id, _) = drag { delegate?.boardView(self, endMoving: id, cancelled: false) }
        drag = .none
        updateCursor(at: convert(event.locationInWindow, from: nil))
    }

    // MARK: - Keys

    override func keyDown(with event: NSEvent) {
        let shift = event.modifierFlags.contains(.shift)
        let step: CGFloat = shift ? 10 : 1
        switch event.keyCode {
        case 49: // space: hold to pan
            if !event.isARepeat {
                spaceHeld = true
                if case .none = drag { NSCursor.openHand.set() }
            }
        case 53: // escape: cancel a drag or a press that might become one, else clear the selection
            switch drag {
            case .move(let id, _):
                delegate?.boardView(self, endMoving: id, cancelled: true)
                drag = .cancelled
                NSCursor.arrow.set()
            case .pending:
                drag = .cancelled
            default:
                delegate?.boardView(self, select: nil)
            }
        case 51, 117: // delete, forward delete
            delegate?.boardViewDeleteSelection(self)
        case 123: delegate?.boardView(self, nudgeBy: CGSize(width: -step, height: 0))
        case 124: delegate?.boardView(self, nudgeBy: CGSize(width: step, height: 0))
        case 125: delegate?.boardView(self, nudgeBy: CGSize(width: 0, height: step))
        case 126: delegate?.boardView(self, nudgeBy: CGSize(width: 0, height: -step))
        case 48 where !event.modifierFlags.contains(.control): // tab; control-tab still leaves the board
            // With no canvases to walk, Tab moves the focus on like anywhere else.
            if delegate?.boardView(self, selectNext: shift) != true {
                if shift { window?.selectKeyView(preceding: self) } else { window?.selectKeyView(following: self) }
            }
        default:
            super.keyDown(with: event)
        }
    }

    override func keyUp(with event: NSEvent) {
        guard event.keyCode == 49 else { return super.keyUp(with: event) }
        spaceHeld = false
        if case .pan = drag { return }
        NSCursor.arrow.set()
    }

    // MARK: - Focus

    override func becomeFirstResponder() -> Bool {
        noteFocusRingMaskChanged()
        return super.becomeFirstResponder()
    }

    override func resignFirstResponder() -> Bool {
        spaceHeld = false
        noteFocusRingMaskChanged()
        return super.resignFirstResponder()
    }

    /// A focus ring round the whole board only helps someone moving by keyboard, so it shows only with
    /// keyboard navigation on, and inside the part the toolbar doesn't cover.
    override var focusRingMaskBounds: NSRect {
        NSApp.isFullKeyboardAccessEnabled ? safeAreaRect.insetBy(dx: 3, dy: 3) : .zero
    }

    override func drawFocusRingMask() {
        guard NSApp.isFullKeyboardAccessEnabled else { return }
        safeAreaRect.insetBy(dx: 3, dy: 3).fill()
    }

    /// A key-up lost to another window would leave Space-pan stuck on.
    override func viewWillMove(toWindow newWindow: NSWindow?) {
        super.viewWillMove(toWindow: newWindow)
        NotificationCenter.default.removeObserver(self, name: NSWindow.didResignKeyNotification, object: nil)
        guard let newWindow else { return }
        NotificationCenter.default.addObserver(self, selector: #selector(windowDidResignKey), name: NSWindow.didResignKeyNotification, object: newWindow)
    }

    @objc private func windowDidResignKey(_ note: Notification) {
        spaceHeld = false
        if case .pan = drag { drag = .none }
    }

    // MARK: - Cursor

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.cursorUpdate, .mouseMoved, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    override func cursorUpdate(with event: NSEvent) {
        updateCursor(at: convert(event.locationInWindow, from: nil))
    }

    override func mouseMoved(with event: NSEvent) {
        updateCursor(at: convert(event.locationInWindow, from: nil))
    }

    /// Open hand over captions (they're the handles) and while Space is held; closed while dragging.
    /// Over a caption, the help tag says where the canvas's look or page lives.
    private func updateCursor(at point: CGPoint) {
        let caption = delegate?.boardView(self, titleAt: point)
        let tip = caption.flatMap { delegate?.boardView(self, toolTipFor: $0) }
        if toolTip != tip { toolTip = tip }
        switch drag {
        case .pan, .move: NSCursor.closedHand.set()
        default:
            if spaceHeld || caption != nil { NSCursor.openHand.set() } else { NSCursor.arrow.set() }
        }
    }

    // MARK: - Accessibility

    override func accessibilityChildren() -> [Any]? { delegate?.boardViewAccessibilityChildren(self) }

    override func accessibilitySelectedChildren() -> [Any]? {
        delegate?.boardViewAccessibilityChildren(self).filter { ($0 as? NSAccessibilityElement)?.isAccessibilitySelected() ?? false }
    }

    nonisolated override func accessibilityHitTest(_ point: NSPoint) -> Any? {
        // AppKit asks on the main thread.
        nonisolated(unsafe) var hit: Any? = nil
        MainActor.assumeIsolated {
            hit = self
            guard let window else { return }
            let p = convert(window.convertPoint(fromScreen: point), from: nil)
            guard let id = delegate?.boardView(self, canvasAt: boardPoint(p)) else { return }
            if let element = delegate?.boardViewAccessibilityChildren(self).first(where: { ($0 as? CanvasAccessibilityElement)?.canvasID == id }) {
                hit = element
            }
        }
        return hit
    }
}

class FlippedView: NSView {
    override var isFlipped: Bool { true }
}

/// Captions, error plates and the selection ring, drawn at screen scale above the world.
final class BoardOverlay: FlippedView {
    let ring = CALayer()
    /// The ring sits fully outside the canvas, 2 points wide, 3 under Increase Contrast.
    private(set) var ringWidth: CGFloat = 2
    /// The ring width changed (Increase Contrast), so the ring and captions need placing again.
    var onRingWidthChange: (() -> Void)?
    /// False while the window isn't key: the ring turns grey, like any inactive selection.
    var isEmphasized = true {
        didSet { if isEmphasized != oldValue { needsDisplay = true } }
    }

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        ring.isHidden = true
        ring.actions = ["position": NSNull(), "bounds": NSNull(), "hidden": NSNull(), "borderColor": NSNull(), "borderWidth": NSNull()]
        layer?.addSublayer(ring)
        updateRingWidth()
        NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(displayOptionsChanged),
                                                          name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override var wantsUpdateLayer: Bool { true }

    override func updateLayer() {
        ring.borderColor = (isEmphasized ? NSColor.controlAccentColor : NSColor.secondaryLabelColor).cgColor
    }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    /// Ring a canvas shown at `rect` (overlay coordinates).
    func placeRing(around rect: CGRect?) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if let rect {
            ring.frame = backingAlignedRect(rect.insetBy(dx: -ringWidth, dy: -ringWidth), options: .alignAllEdgesNearest)
            ring.isHidden = false
        } else {
            ring.isHidden = true
        }
        CATransaction.commit()
    }

    @objc private func displayOptionsChanged() {
        let old = ringWidth
        updateRingWidth()
        needsDisplay = true
        if ringWidth != old { onRingWidthChange?() }
    }

    private func updateRingWidth() {
        ringWidth = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast ? 3 : 2
        ring.borderWidth = ringWidth
    }
}
