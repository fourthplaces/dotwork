import Foundation
import SwiftUI
import XCTest
@testable import DotworkPlayer

final class DotworkLottieViewTests: XCTestCase {
    @MainActor
    func testParsesBakedProceduralBodymovinJson() throws {
        let bakedJson = """
        {
          "v": "5.12.2",
          "fr": 60,
          "ip": 0,
          "op": 96,
          "w": 128,
          "h": 128,
          "nm": "breathing-dot",
          "layers": [
            {
              "ind": 1,
              "ty": 4,
              "nm": "core",
              "ip": 0,
              "op": 96,
              "ks": {
                "p": { "a": 0, "k": [64, 64, 0] },
                "s": {
                  "a": 1,
                  "k": [
                    { "t": 0, "s": [100, 100, 100], "e": [116, 116, 100] },
                    { "t": 48, "s": [116, 116, 100], "e": [100, 100, 100] },
                    { "t": 96, "s": [100, 100, 100] }
                  ]
                },
                "r": { "a": 0, "k": 0 },
                "o": { "a": 0, "k": 100 }
              },
              "shapes": [
                {
                  "ty": "gr",
                  "nm": "Shape Group",
                  "it": [
                    { "ty": "el", "nm": "Ellipse", "p": { "a": 0, "k": [0, 0] }, "s": { "a": 0, "k": [44, 44] } },
                    { "ty": "fl", "nm": "Fill", "c": { "a": 0, "k": [0.32, 1.0, 0.85, 1.0] }, "o": { "a": 0, "k": 100 } }
                  ]
                }
              ]
            }
          ]
        }
        """
        let data = try XCTUnwrap(bakedJson.data(using: .utf8))
        let doc = try XCTUnwrap(DotworkBodymovinParser.parse(data: data))
        XCTAssertEqual(doc.width, 128)
        XCTAssertEqual(doc.height, 128)
        XCTAssertEqual(doc.fps, 60)
        XCTAssertEqual(doc.layers.count, 1)

        let core = doc.layers[0]
        XCTAssertEqual(core.name, "core")
        XCTAssertEqual(core.shapes.count, 1)
        let midScale = core.scale.eval(at: 48, fallback: [100, 100])
        XCTAssertEqual(midScale[0], 116, accuracy: 0.01)

        let view = DotworkLottieView(
            name: "breathing-dot",
            playing: true,
            speed: 1.25,
            loopMode: "loop",
            colorSlots: ["core": "#38bdf8"]
        )
        XCTAssertEqual(view.name, "breathing-dot")
    }
}
