import AppKit
import SwiftUI

/// Pans and zooms a node view with AppKit's own scroll view, so the live controls on the nodes keep
/// working at any zoom: scroll, drag the background or Space-drag to pan; pinch or Command-scroll to zoom,
/// as on the board. The view fits itself to each new canvas, and comes back to where it was when the
/// graph returns to the same canvas.
struct GraphScrollView: NSViewRepresentable {
    let canvas: CanvasModel
    let viewport: GraphViewport

    func makeCoordinator() -> Coordinator { Coordinator(viewport: viewport) }

    func makeNSView(context: Context) -> GraphScrollNSView {
        let coordinator = context.coordinator
        let scroll = GraphScrollNSView()
        coordinator.scroll = scroll
        coordinator.show(canvas)
        let host = NSHostingView(rootView: content(coordinator))
        host.sizingOptions = []   // the layout sets the document's size
        scroll.documentView = host
        coordinator.host = host
        scroll.onBoundsChange = { [weak coordinator] magnification, origin in
            coordinator?.boundsChanged(magnification: magnification, origin: origin)
        }
        scroll.onResize = { [weak viewport] size in viewport?.paneDidResize(size) }
        viewport.attach(scroll)
        return scroll
    }

    /// The canvas observes itself, so the content only needs replacing when it's another canvas.
    func updateNSView(_ scroll: GraphScrollNSView, context: Context) {
        let coordinator = context.coordinator
        guard coordinator.canvas !== canvas else { return }
        coordinator.show(canvas)
        coordinator.host?.rootView = content(coordinator)
    }

    private func content(_ coordinator: Coordinator) -> AnyView {
        AnyView(
            GraphCanvas(canvas: canvas, viewport: viewport) { size, measured in
                coordinator.layoutChanged(size: size, measured: measured)
            } onFocus: {
                coordinator.takeFocus()
            } onPan: { phase in
                coordinator.pan(phase)
            }
            .id(ObjectIdentifier(canvas))   // fresh measurements per canvas
            .controlSize(.small)
        )
    }

    final class Coordinator {
        enum Pending { case fit, restore(magnification: CGFloat, origin: CGPoint), none }

        weak var scroll: GraphScrollNSView?
        weak var host: NSHostingView<AnyView>?
        private(set) weak var canvas: CanvasModel?
        private var canvasID: String?
        private let viewport: GraphViewport
        /// What to do once the new canvas's nodes are measured.
        private var pending = Pending.fit

        init(viewport: GraphViewport) { self.viewport = viewport }

        /// Show a canvas: back where the view last was on it, else fitted. The same canvas rebuilt (a board
        /// revert) keeps the view as it is.
        func show(_ canvas: CanvasModel) {
            self.canvas = canvas
            guard canvas.id != canvasID else { return }
            canvasID = canvas.id
            if let place = viewport.remembered, place.canvasID == canvas.id {
                pending = .restore(magnification: place.magnification, origin: place.origin)
            } else {
                pending = .fit
            }
        }

        func takeFocus() {
            guard let scroll else { return }
            scroll.window?.makeFirstResponder(scroll)
        }

        func pan(_ phase: GraphCanvas.PanPhase) {
            switch phase {
            case .began: scroll?.beginPan()
            case .changed: scroll?.continuePan()
            case .ended: scroll?.endPan()
            }
        }

        func layoutChanged(size: CGSize, measured: Bool) {
            guard let host, let scroll else { return }
            if host.frame.size != size { host.setFrameSize(size) }
            let action = pending
            if measured { pending = .none }
            switch action {
            case .none: return
            case .fit: DispatchQueue.main.async { scroll.fit() }
            case .restore(let magnification, let origin): DispatchQueue.main.async { scroll.restore(magnification: magnification, origin: origin) }
            }
        }

        func boundsChanged(magnification: CGFloat, origin: CGPoint) {
            viewport.zoomDidChange(magnification)
            // Only once settled: the view passes through other places while it fits or comes back.
            guard case .none = pending, let canvasID else { return }
            viewport.remember(canvasID: canvasID, magnification: magnification, origin: origin)
        }
    }
}

/// Zoom commands for the drawer's buttons, the zoom they show, and the pane's shape for the layout.
/// Each changes only when its value does, so panning doesn't redraw the graph.
@Observable
final class GraphViewport {
    struct Place {
        var canvasID: String
        var magnification: CGFloat
        var origin: CGPoint
    }

    private(set) var magnification: CGFloat = 1
    /// Cards show their title only. Changes only when the zoom crosses `GraphZoom.compactBelow`.
    private(set) var isCompact = false
    /// The pane's width over its height, updated when it changes by more than a little.
    private(set) var aspect: CGFloat = 3
    /// Where the view last was, so switching tabs and back keeps zoom and scroll.
    @ObservationIgnored private(set) var remembered: Place?
    @ObservationIgnored private weak var scroll: GraphScrollNSView?

    var canZoomIn: Bool { GraphZoom.step(from: magnification, up: true) != nil }
    var canZoomOut: Bool { GraphZoom.step(from: magnification, up: false) != nil }

    func attach(_ scroll: GraphScrollNSView) {
        self.scroll = scroll
        zoomDidChange(scroll.magnification)
    }

    func zoomIn() { scroll?.zoomStep(up: true) }
    func zoomOut() { scroll?.zoomStep(up: false) }
    func fit() { scroll?.fit() }

    func zoomDidChange(_ value: CGFloat) {
        if abs(value - magnification) > 0.0001 { magnification = value }
        let compact = GraphZoom.isCompact(value)
        if compact != isCompact { isCompact = compact }
    }

    func paneDidResize(_ size: CGSize) {
        guard size.width > 0, size.height > 0 else { return }
        let fresh = size.width / size.height
        if abs(log(fresh / aspect)) > 0.1 { aspect = fresh }
    }

    func remember(canvasID: String, magnification: CGFloat, origin: CGPoint) {
        remembered = Place(canvasID: canvasID, magnification: magnification, origin: origin)
    }
}

/// The scroll view behind the node view. Small graphs sit centred. Clicking the background makes it first
/// responder, so the View menu's zoom commands act on the graph instead of the board. Its focus ring shows
/// only with keyboard navigation on.
final class GraphScrollNSView: NSScrollView, NSMenuItemValidation {
    /// Magnification and scroll origin, on every scroll and zoom step.
    var onBoundsChange: ((CGFloat, CGPoint) -> Void)?
    var onResize: ((CGSize) -> Void)?

    /// Space is down: a drag anywhere pans, over the cards too.
    private var spaceHeld = false {
        didSet { if spaceHeld != oldValue { window?.invalidateCursorRects(for: self) } }
    }
    /// The pointer and the scroll origin when a pan began.
    private var panStart: (pointer: NSPoint, origin: NSPoint)?

    override init(frame: NSRect) {
        super.init(frame: frame)
        contentView = CenteringClipView()
        contentView.postsBoundsChangedNotifications = true
        allowsMagnification = true
        minMagnification = GraphZoom.range.lowerBound
        maxMagnification = GraphZoom.range.upperBound
        hasHorizontalScroller = true
        hasVerticalScroller = true
        autohidesScrollers = true
        borderType = .noBorder
        drawsBackground = true
        backgroundColor = .underPageBackgroundColor
        NotificationCenter.default.addObserver(self, selector: #selector(boundsChanged), name: NSView.boundsDidChangeNotification,
                                               object: contentView)
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    @objc private func boundsChanged() { onBoundsChange?(magnification, contentView.bounds.origin) }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        onResize?(newSize)
    }

    // MARK: Focus

    override var acceptsFirstResponder: Bool { true }

    override func becomeFirstResponder() -> Bool {
        noteFocusRingMaskChanged()
        return true
    }

    override func resignFirstResponder() -> Bool {
        spaceHeld = false
        noteFocusRingMaskChanged()
        return true
    }

    override var focusRingMaskBounds: NSRect { NSApp.isFullKeyboardAccessEnabled ? bounds : .zero }
    override func drawFocusRingMask() {
        if NSApp.isFullKeyboardAccessEnabled { bounds.fill() }
    }

    // MARK: Pan

    override func keyDown(with event: NSEvent) {
        guard event.keyCode == 49 else { return super.keyDown(with: event) }   // Space
        spaceHeld = true
    }

    override func keyUp(with event: NSEvent) {
        guard event.keyCode == 49 else { return super.keyUp(with: event) }
        spaceHeld = false
    }

    /// With Space down, the scroll view takes the clicks itself, so a drag over a card pans.
    override func hitTest(_ point: NSPoint) -> NSView? {
        if spaceHeld, let superview, bounds.contains(convert(point, from: superview)) { return self }
        return super.hitTest(point)
    }

    override func resetCursorRects() {
        super.resetCursorRects()
        if spaceHeld { addCursorRect(bounds, cursor: panStart == nil ? .openHand : .closedHand) }
    }

    /// The margin around a small graph, or anywhere with Space down: focus the graph and pan.
    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        beginPan()
    }

    override func mouseDragged(with event: NSEvent) { continuePan() }
    override func mouseUp(with event: NSEvent) { endPan() }

    func beginPan() {
        panStart = (NSEvent.mouseLocation, contentView.bounds.origin)
        window?.invalidateCursorRects(for: self)
    }

    func continuePan() {
        guard let start = panStart else { return }
        let pointer = NSEvent.mouseLocation
        let scale = max(magnification, 0.01)
        // Screen points run up, the node view's run down.
        var bounds = contentView.bounds
        bounds.origin = NSPoint(x: start.origin.x - (pointer.x - start.pointer.x) / scale,
                                y: start.origin.y + (pointer.y - start.pointer.y) / scale)
        contentView.scroll(to: contentView.constrainBoundsRect(bounds).origin)
        reflectScrolledClipView(contentView)
    }

    func endPan() {
        panStart = nil
        window?.invalidateCursorRects(for: self)
    }

    // MARK: View menu

    @objc func zoomIn(_ sender: Any?) { zoomStep(up: true) }
    @objc func zoomOut(_ sender: Any?) { zoomStep(up: false) }
    @objc func zoomToFit(_ sender: Any?) { fit() }

    @objc func zoomToActualSize(_ sender: Any?) {
        let b = contentView.bounds
        setMagnification(1, centeredAt: NSPoint(x: b.midX, y: b.midY))
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        switch item.action {
        case #selector(zoomIn(_:)): GraphZoom.step(from: magnification, up: true) != nil
        case #selector(zoomOut(_:)): GraphZoom.step(from: magnification, up: false) != nil
        case #selector(zoomToActualSize(_:)): abs(magnification - 1) > 0.001
        default: true
        }
    }

    /// Command- or Control-scroll zooms around the pointer, as on the board.
    override func scrollWheel(with event: NSEvent) {
        guard event.modifierFlags.contains(.command) || event.modifierFlags.contains(.control) else {
            return super.scrollWheel(with: event)
        }
        let dy = event.hasPreciseScrollingDeltas ? event.scrollingDeltaY : event.scrollingDeltaY * 8
        setMagnification(magnification * exp(dy * 0.01), centeredAt: contentView.convert(event.locationInWindow, from: nil))
    }

    /// Zoom In and Zoom Out: the next step of the shared ladder, around the middle of the view.
    func zoomStep(up: Bool) {
        guard let zoom = GraphZoom.step(from: magnification, up: up) else { return }
        let b = contentView.bounds
        setMagnification(zoom, centeredAt: NSPoint(x: b.midX, y: b.midY))
    }

    /// The whole graph in view, no larger than actual size.
    func fit() {
        guard let document = documentView, document.bounds.width > 0, bounds.width > 0 else { return }
        magnify(toFit: document.bounds)
        onBoundsChange?(magnification, contentView.bounds.origin)
    }

    /// Back to a zoom and scroll position the view had before.
    func restore(magnification zoom: CGFloat, origin: CGPoint) {
        magnification = zoom
        var bounds = contentView.bounds
        bounds.origin = origin
        contentView.scroll(to: contentView.constrainBoundsRect(bounds).origin)
        reflectScrolledClipView(contentView)
        onBoundsChange?(magnification, contentView.bounds.origin)
    }
}

/// Centres a document smaller than the view instead of pinning it to a corner.
private final class CenteringClipView: NSClipView {
    override func constrainBoundsRect(_ proposedBounds: NSRect) -> NSRect {
        var rect = super.constrainBoundsRect(proposedBounds)
        guard let document = documentView else { return rect }
        if rect.width > document.frame.width { rect.origin.x = (document.frame.width - rect.width) / 2 }
        if rect.height > document.frame.height { rect.origin.y = (document.frame.height - rect.height) / 2 }
        return rect
    }
}
