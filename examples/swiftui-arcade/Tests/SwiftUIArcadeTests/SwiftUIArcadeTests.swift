import CoreGraphics
import SwiftUI
import XCTest
@testable import SwiftUIArcadeLib

@MainActor
final class SwiftUIArcadeTests: XCTestCase {
    func testControllerGameplayScoringNovaAndReset() {
        let ctrl = ArcadeController()
        XCTAssertEqual(ctrl.wave, 1)
        XCTAssertEqual(ctrl.score, 0)
        XCTAssertFalse(ctrl.asteroids.isEmpty)
        XCTAssertFalse(ctrl.drones.isEmpty)

        // Fire plasma volley and step simulation
        ctrl.fireVolley()
        XCTAssertEqual(ctrl.bolts.count, 3)
        for _ in 0..<10 {
            ctrl.step(dt: 1.0 / 60.0)
        }
        XCTAssertGreaterThan(ctrl.elapsed, 0.1)

        // Trigger Nova Pulse when charged -> blasts drones & asteroids cleanly and scores
        ctrl.novaCharge = 100
        ctrl.triggerNovaPulse()
        XCTAssertGreaterThan(ctrl.score, 0)
        XCTAssertTrue(ctrl.sortedLeaderboard.contains { $0.isCurrentPilot })

        // Switch to Dreadnought Boss mission -> spawns boss drone
        ctrl.selectMission(.dreadnought)
        XCTAssertTrue(ctrl.drones.contains { $0.isBoss })
        XCTAssertEqual(ctrl.score, 0)
    }

    func testPaperclipGeneratedSwiftUIViewsRenderNonEmptyPixels() {
        let ctrl = ArcadeController()
        ctrl.selectMission(.dreadnought)
        ctrl.fireVolley()
        ctrl.step(dt: 0.05)

        let view = ArcadeRootView(controller: ctrl, metalBundleURL: nil, animateLive: false)
            .frame(width: 960, height: 600)
        let renderer = ImageRenderer(content: view)
        renderer.scale = 1.0
        guard let img = renderer.cgImage else {
            XCTFail("Expected ImageRenderer to render ArcadeRootView")
            return
        }
        XCTAssertEqual(img.width, 960)
        XCTAssertEqual(img.height, 600)

        // Verify pixels are non-uniform (real UI + Star Drifter canvas rendered)
        let provider = img.dataProvider
        let data = provider?.data as Data?
        XCTAssertNotNil(data)
        if let bytes = data {
            var uniqueSample = Set<UInt8>()
            for idx in stride(from: 0, to: bytes.count, by: 97) {
                uniqueSample.insert(bytes[idx])
            }
            XCTAssertGreaterThan(uniqueSample.count, 30, "Rendered SwiftUI frame should contain rich UI/game pixel variance")
        }
    }
}
