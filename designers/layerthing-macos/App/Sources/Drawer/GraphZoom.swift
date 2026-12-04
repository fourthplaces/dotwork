import Foundation

/// The graph's zoom range and the steps Zoom In and Zoom Out take, the same ladder as the board's.
enum GraphZoom {
    /// The shared zoom ladder, in percent of actual size.
    static let ladder: [CGFloat] = [2, 5, 10, 25, 33, 50, 67, 100, 150, 200, 300, 400, 600, 800].map { $0 / 100 }
    /// Below this, cards show their title only, so the range can go further out than the rows stay legible.
    static let range: ClosedRange<CGFloat> = 0.25...1
    /// Below this zoom, cards show their title only and their rows take no clicks.
    static let compactBelow: CGFloat = 0.6

    /// The next ladder entry strictly above (or below) `zoom` inside `range`, or nil when there's none.
    static func step(from zoom: CGFloat, up: Bool, in range: ClosedRange<CGFloat> = range) -> CGFloat? {
        // A hair of slack, so a zoom that sits on an entry (0.67 after rounding) steps past it.
        let slack: CGFloat = 0.001
        let next = up ? ladder.first { $0 > zoom + slack } : ladder.last { $0 < zoom - slack }
        guard let next else { return nil }
        let clamped = min(max(next, range.lowerBound), range.upperBound)
        return abs(clamped - zoom) > slack ? clamped : nil
    }

    static func isCompact(_ zoom: CGFloat) -> Bool { zoom < compactBelow - 0.001 }
}
