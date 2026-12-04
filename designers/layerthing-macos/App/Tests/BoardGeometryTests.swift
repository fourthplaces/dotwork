import AppKit
import Testing

/// The board's viewport maths: the zoom ladder, fitting, revealing, and scroll gestures.
@MainActor
struct BoardGeometryTests {
    // MARK: Zoom ladder

    @Test func zoomInAndOutStepAlongTheLadder() {
        #expect(BoardGeometry.zoomStep(from: 1, up: true) == 1.5)
        #expect(BoardGeometry.zoomStep(from: 1, up: false) == 0.67)
        #expect(BoardGeometry.zoomStep(from: 0.75, up: true) == 1)
        #expect(BoardGeometry.zoomStep(from: 0.75, up: false) == 0.67)
        #expect(BoardGeometry.zoomStep(from: 0.3, up: true) == 0.33)
        #expect(BoardGeometry.zoomStep(from: 0.3, up: false) == 0.25)
    }

    @Test func aZoomAHairOffAStepCountsAsOnIt() {
        #expect(BoardGeometry.zoomStep(from: 0.3300001, up: true) == 0.5)
        #expect(BoardGeometry.zoomStep(from: 0.4999999, up: false) == 0.33)
    }

    @Test func theLadderStopsAtItsEnds() {
        #expect(BoardGeometry.zoomStep(from: 0.02, up: false) == nil)
        #expect(BoardGeometry.zoomStep(from: 8, up: true) == nil)
        #expect(BoardGeometry.zoomStep(from: 0.01, up: true) == 0.02)
    }

    @Test func steppingUpFromTheBottomVisitsEveryStep() {
        var visited: [CGFloat] = [0.02]
        while let next = BoardGeometry.zoomStep(from: visited.last!, up: true) { visited.append(next) }
        #expect(visited.map { Int(($0 * 100).rounded()) } == [2, 5, 10, 25, 33, 50, 67, 100, 150, 200, 300, 400, 600, 800])
        #expect(BoardView.zoomLimits.lowerBound == visited.first && BoardView.zoomLimits.upperBound == visited.last)
    }

    // MARK: Fit

    @Test func fitLeavesTheMarginAndCaptionRoom() throws {
        let rect = CGRect(x: 100, y: 200, width: 1080, height: 1350)
        let size = CGSize(width: 1000, height: 700)
        let fit = try #require(BoardGeometry.fit(rect, in: size, margin: 40, captionRoom: 24, zoomLimits: 0.02...8, maxZoom: 8))
        #expect(abs(rect.height * fit.zoom - (700 - 80 - 24)) < 0.001)
        // The caption room sits above, so the middle of rect plus captions is at the view's middle.
        let top = (rect.minY - fit.center.y) * fit.zoom - 24
        let bottom = (rect.maxY - fit.center.y) * fit.zoom
        #expect(abs(top + bottom) < 0.001)
    }

    @Test func fitHonoursMaxZoomAndRefusesAnEmptyView() {
        let small = CGRect(x: 0, y: 0, width: 10, height: 10)
        #expect(BoardGeometry.fit(small, in: CGSize(width: 1000, height: 700), margin: 40, captionRoom: 24, zoomLimits: 0.02...8, maxZoom: 1)?.zoom == 1)
        #expect(BoardGeometry.fit(small, in: CGSize(width: 60, height: 60), margin: 40, captionRoom: 24, zoomLimits: 0.02...8, maxZoom: 1) == nil)
    }

    @Test func showGivesTheSameViewOnEveryPress() {
        let board = BoardView(frame: NSRect(x: 0, y: 0, width: 1000, height: 700))
        let rect = CGRect(x: -300, y: 500, width: 1080, height: 1350)
        var results: [(CGPoint, CGFloat)] = []
        for start in [0.1, 3, 8] as [CGFloat] {
            board.setViewport(center: CGPoint(x: 5000, y: -2000), zoom: start)
            board.show(rect, captionRoom: 24, maxZoom: 8)
            results.append((board.center, board.zoom))
            board.show(rect, captionRoom: 24, maxZoom: 8)
            results.append((board.center, board.zoom))
        }
        for r in results {
            #expect(r.0 == results[0].0)
            #expect(r.1 == results[0].1)
        }
    }

    // MARK: Reveal

    @Test func revealLeavesAShownCanvasAlone() {
        let view = CGRect(x: 0, y: 0, width: 2000, height: 1400)
        #expect(BoardGeometry.revealCenter(for: CGRect(x: 100, y: 100, width: 500, height: 500), visible: view) == nil)
        // Half of it shows: still enough.
        #expect(BoardGeometry.revealCenter(for: CGRect(x: 1750, y: 100, width: 500, height: 500), visible: view) == nil)
    }

    @Test func revealLeavesAZoomedInCanvasAlone() {
        // Zoomed in on part of a big canvas: the view sits inside it.
        let canvas = CGRect(x: 0, y: 0, width: 1080, height: 1350)
        let view = CGRect(x: 300, y: 400, width: 200, height: 150)
        #expect(BoardGeometry.revealCenter(for: canvas, visible: view) == nil)
    }

    @Test func revealCentresACanvasThatIsOffScreenOrBarelyShowing() {
        let view = CGRect(x: 0, y: 0, width: 2000, height: 1400)
        let away = CGRect(x: 5000, y: 0, width: 500, height: 500)
        #expect(BoardGeometry.revealCenter(for: away, visible: view) == CGPoint(x: 5250, y: 250))
        let sliver = CGRect(x: 1950, y: 0, width: 500, height: 500)
        #expect(BoardGeometry.revealCenter(for: sliver, visible: view) == CGPoint(x: 2200, y: 250))
    }

    // MARK: Scroll gestures

    @Test func aTrackpadGestureKeepsItsModeThroughMomentum() {
        var gesture = ScrollGesture()
        #expect(gesture.mode(phase: .began, momentumPhase: [], zoomKeyHeld: true) == .zoom)
        #expect(gesture.mode(phase: .changed, momentumPhase: [], zoomKeyHeld: false) == .zoom)
        #expect(gesture.mode(phase: .ended, momentumPhase: [], zoomKeyHeld: false) == .zoom)
        #expect(gesture.mode(phase: [], momentumPhase: .began, zoomKeyHeld: false) == .zoom)
        #expect(gesture.mode(phase: [], momentumPhase: .changed, zoomKeyHeld: false) == .zoom)
        #expect(gesture.mode(phase: [], momentumPhase: .ended, zoomKeyHeld: false) == .zoom)
        #expect(gesture.current == nil)
        #expect(gesture.mode(phase: .began, momentumPhase: [], zoomKeyHeld: false) == .pan)
        #expect(gesture.mode(phase: .changed, momentumPhase: [], zoomKeyHeld: true) == .pan)
    }

    @Test func aMouseWheelDecidesEachClick() {
        var gesture = ScrollGesture()
        #expect(gesture.mode(phase: [], momentumPhase: [], zoomKeyHeld: true) == .zoom)
        #expect(gesture.mode(phase: [], momentumPhase: [], zoomKeyHeld: false) == .pan)
    }

    // MARK: Thumbnails

    @Test func aCanvasNeverOnScreenStillGetsAThumbnail() {
        #expect(CanvasItem.shouldTakeThumbnail(isActive: false, hasThumbnail: false))
        #expect(!CanvasItem.shouldTakeThumbnail(isActive: false, hasThumbnail: true))
        #expect(CanvasItem.shouldTakeThumbnail(isActive: true, hasThumbnail: true))
    }
}
