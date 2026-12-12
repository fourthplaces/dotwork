import SwiftUI

/// Host-side stage viewport shared by every stage surface.
///
/// - Always measures the viewport and reports size changes (`onResize`) so Rust owns `stageViewport`.
/// - `transformsContent == true` (Metal, native SwiftUI): applies the committed workspace
///   `screen = world * zoom + pan` transform, and runs pinch / hand-drag as *local transient* state
///   (no store traffic mid-gesture) with exactly one `onCommit(zoom, pan)` when the gesture ends.
///   It also reports the content's world-space bounds (`onContentBounds`) for Fit.
/// - `transformsContent == false` (HTML): the surface pans/scales itself from `NativeCanvasInput`,
///   so the viewport only measures.
///
/// Pure presentation: no tool or zoom policy lives here beyond clamping to the Rust zoom bounds.
struct NativeCanvasViewport<Content: View>: View {
    let zoom: Double
    let pan: CGPoint
    let tool: DesignerWorkspaceTool
    let transformsContent: Bool
    let onResize: @MainActor (CGSize) -> Void
    let onCommit: @MainActor (Double, CGPoint) -> Void
    let onContentBounds: @MainActor (CGRect) -> Void
    private let content: () -> Content

    /// Gesture-local viewport (`nil` when idle: the committed workspace values are shown).
    @State private var live: ViewportTransform?
    /// Committed viewport captured when the current gesture began.
    @State private var gestureBase: ViewportTransform?

    init(
        zoom: Double,
        pan: CGPoint,
        tool: DesignerWorkspaceTool,
        transformsContent: Bool,
        onResize: @escaping @MainActor (CGSize) -> Void,
        onCommit: @escaping @MainActor (Double, CGPoint) -> Void,
        onContentBounds: @escaping @MainActor (CGRect) -> Void,
        @ViewBuilder content: @escaping () -> Content
    ) {
        self.zoom = zoom
        self.pan = pan
        self.tool = tool
        self.transformsContent = transformsContent
        self.onResize = onResize
        self.onCommit = onCommit
        self.onContentBounds = onContentBounds
        self.content = content
    }

    private var committed: ViewportTransform {
        ViewportTransform(zoom: Self.sanitize(zoom), pan: pan)
    }

    var body: some View {
        GeometryReader { proxy in
            let size = proxy.size
            Group {
                if transformsContent {
                    transformed(size: size)
                } else {
                    content()
                        .frame(width: size.width, height: size.height)
                }
            }
            .onAppear { onResize(size) }
            .onChange(of: size) { newSize in
                onResize(newSize)
            }
        }
        .clipped()
    }

    @ViewBuilder
    private func transformed(size: CGSize) -> some View {
        let shown = live ?? committed
        ZStack(alignment: .topLeading) {
            content()
                .background(
                    GeometryReader { contentProxy in
                        Color.clear.preference(
                            key: NativeCanvasContentBoundsKey.self,
                            value: CGRect(origin: .zero, size: contentProxy.size)
                        )
                    }
                )
                // World space: content is laid out at 100% against the viewport, then transformed.
                .frame(width: size.width, height: size.height, alignment: .topLeading)
                .scaleEffect(shown.zoom, anchor: .topLeading)
                .offset(x: shown.pan.x, y: shown.pan.y)
                .allowsHitTesting(tool != .hand)

            if tool == .hand {
                Color.clear
                    .contentShape(Rectangle())
                    .gesture(handDrag)
                    .accessibilityHidden(true)
            }
        }
        .frame(width: size.width, height: size.height, alignment: .topLeading)
        .contentShape(Rectangle())
        .modifier(NativeCanvasPinch(size: size, onChanged: pinchChanged, onEnded: endGesture))
        .onPreferenceChange(NativeCanvasContentBoundsKey.self) { [report = onContentBounds] bounds in
            guard let bounds else { return }
            MainActor.assumeIsolated { report(bounds) }
        }
    }

    // MARK: Gestures (transient until end)

    private var handDrag: some Gesture {
        DragGesture(minimumDistance: 1)
            .onChanged { drag in
                let base = gestureBase ?? committed
                gestureBase = base
                let current = live ?? base
                live = ViewportTransform(
                    zoom: current.zoom,
                    pan: CGPoint(x: base.pan.x + drag.translation.width, y: base.pan.y + drag.translation.height)
                )
            }
            .onEnded { _ in endGesture() }
    }

    private func pinchChanged(scale: CGFloat, anchor: CGPoint) {
        let base = gestureBase ?? committed
        gestureBase = base
        let nextZoom = Self.sanitize(base.zoom * Double(scale))
        let ratio = CGFloat(nextZoom / base.zoom)
        live = ViewportTransform(
            zoom: nextZoom,
            pan: CGPoint(
                x: anchor.x - (anchor.x - base.pan.x) * ratio,
                y: anchor.y - (anchor.y - base.pan.y) * ratio
            )
        )
    }

    private func endGesture() {
        if let final = live, final != gestureBase {
            onCommit(final.zoom, final.pan)
        }
        live = nil
        gestureBase = nil
    }

    private static func sanitize(_ zoom: Double) -> Double {
        guard zoom.isFinite, zoom > 0 else { return DesignerWorkspaceConstants.defaultStageZoom }
        return min(max(zoom, DesignerWorkspaceConstants.minStageZoom), DesignerWorkspaceConstants.maxStageZoom)
    }
}

private struct ViewportTransform: Equatable {
    var zoom: Double
    var pan: CGPoint
}

private struct NativeCanvasContentBoundsKey: PreferenceKey {
    static let defaultValue: CGRect? = nil

    static func reduce(value: inout CGRect?, nextValue: () -> CGRect?) {
        if let next = nextValue() { value = next }
    }
}

/// Pinch zoom anchored at the gesture's start location (viewport-center fallback on older iOS).
private struct NativeCanvasPinch: ViewModifier {
    let size: CGSize
    let onChanged: @MainActor (CGFloat, CGPoint) -> Void
    let onEnded: @MainActor () -> Void

    @ViewBuilder
    func body(content: Content) -> some View {
        if #available(macOS 14, iOS 17, *) {
            content.simultaneousGesture(
                MagnifyGesture()
                    .onChanged { value in onChanged(value.magnification, value.startLocation) }
                    .onEnded { _ in onEnded() }
            )
        } else {
            let center = CGPoint(x: size.width / 2, y: size.height / 2)
            content.simultaneousGesture(
                MagnificationGesture()
                    .onChanged { scale in onChanged(scale, center) }
                    .onEnded { _ in onEnded() }
            )
        }
    }
}
