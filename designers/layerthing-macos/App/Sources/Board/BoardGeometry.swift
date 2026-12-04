import AppKit

/// The board's viewport maths, apart from any view so tests can pin it. Board rects are in board units
/// (1 unit = 1 canvas pixel); view sizes and margins are in view points.
enum BoardGeometry {
    /// Zoom In and Zoom Out step along these, as fractions of 1 (2% to 800%).
    static let zoomLadder: [CGFloat] = [0.02, 0.05, 0.1, 0.25, 0.33, 0.5, 0.67, 1, 1.5, 2, 3, 4, 6, 8]

    /// The next ladder step strictly above (`up`) or below the zoom, or nil past the ends.
    /// A zoom within a hair of a step counts as on it, so 0.3300001 steps up to 0.5, not to 0.33.
    static func zoomStep(from zoom: CGFloat, up: Bool) -> CGFloat? {
        let hair: CGFloat = 0.0005
        return up ? zoomLadder.first { $0 > zoom + hair } : zoomLadder.last { $0 < zoom - hair }
    }

    /// The viewport that fits `rect` into a view of `size`, leaving `margin` on every side plus
    /// `captionRoom` above for the captions. It depends only on the rect and the view, never on the
    /// current zoom, so pressing Zoom to Fit again changes nothing. Nil when nothing fits.
    static func fit(_ rect: CGRect, in size: CGSize, margin: CGFloat, captionRoom: CGFloat,
                    zoomLimits: ClosedRange<CGFloat>, maxZoom: CGFloat) -> (center: CGPoint, zoom: CGFloat)? {
        let width = size.width - margin * 2, height = size.height - margin * 2 - captionRoom
        guard rect.width > 0, rect.height > 0, width > 0, height > 0 else { return nil }
        let z = min(max(min(width / rect.width, height / rect.height, maxZoom), zoomLimits.lowerBound), zoomLimits.upperBound)
        // The captions and the rect sit together in the middle: the block is captionRoom taller on top.
        return (CGPoint(x: rect.midX, y: rect.midY - captionRoom / (2 * z)), z)
    }

    /// A canvas counts as on screen when at least this share of it shows, or it fills this share of
    /// the view (zoomed in on part of a big canvas).
    static let meaningfulShare: CGFloat = 1.0 / 3

    static func isMeaningfullyVisible(_ canvas: CGRect, in visible: CGRect) -> Bool {
        let shown = canvas.intersection(visible)
        guard !shown.isNull, shown.width > 0, shown.height > 0 else { return false }
        let area = shown.width * shown.height
        return area >= canvas.width * canvas.height * meaningfulShare
            || area >= visible.width * visible.height * meaningfulShare
    }

    /// Where to centre the view to bring a canvas into it, or nil to leave the view alone because enough
    /// of the canvas already shows. Revealing never zooms; it only pans.
    static func revealCenter(for canvas: CGRect, visible: CGRect) -> CGPoint? {
        isMeaningfullyVisible(canvas, in: visible) ? nil : CGPoint(x: canvas.midX, y: canvas.midY)
    }
}

/// Keeps one scroll gesture in one mode. Trackpad gestures and their momentum arrive as phases: the
/// mode is chosen when the fingers start (Command or Control held means zoom) and kept until the
/// momentum ends, so letting go of Command mid-flick doesn't turn a zoom into a pan. A mouse wheel has
/// no phases, so each click decides for itself.
struct ScrollGesture {
    enum Mode { case zoom, pan }
    private(set) var current: Mode?

    mutating func mode(phase: NSEvent.Phase, momentumPhase: NSEvent.Phase, zoomKeyHeld: Bool) -> Mode {
        let chosen: Mode = zoomKeyHeld ? .zoom : .pan
        if phase.isEmpty && momentumPhase.isEmpty {
            current = nil
            return chosen
        }
        if phase.contains(.began) || phase.contains(.mayBegin) || current == nil {
            current = chosen
        }
        let mode = current ?? chosen
        if momentumPhase.contains(.ended) || momentumPhase.contains(.cancelled) || phase.contains(.cancelled) {
            current = nil
        }
        return mode
    }
}
