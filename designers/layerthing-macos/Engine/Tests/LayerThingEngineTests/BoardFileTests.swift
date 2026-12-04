import Foundation
import Testing
@testable import LayerThingEngine

/// A board written by hand in the style of the ones in examples/, with a few keys this build doesn't know.
let handWrittenBoard = """
{
  "format": "layerthing.board",
  "version": 1,
  "canvases": [
    { "id": "c1", "look": "../flux", "output": "web", "size": [1080, 1350], "position": [0, 0] },
    {
      "id": "c2",
      "name": "Night dots",
      "look": "../riso-dots",
      "output": "metal",
      "size": [1080, 1080],
      "position": [1180, 135.5],
      "dials": { "bloom": 0.25, "ink": "#ff48b0", "seed": "riso" },
      "locked": ["ink"],
      "pinned": true
    },
    { "id": "c3", "url": "http://localhost:5173/", "size": [1200, 630], "position": [-1300, 0] }
  ],
  "viewport": { "center": [1130, 675], "zoom": 0.4 },
  "notes": { "by": "The designer", "tags": ["warm", "print"] }
}

"""

@Test func handWrittenBoardsSurviveReadAndWrite() throws {
    let board = try LookFile.decodeBoard(Data(handWrittenBoard.utf8))
    #expect(board.canvases.map(\.id) == ["c1", "c2", "c3"])
    #expect(board.canvases[1].name == "Night dots")
    #expect(board.canvases[0].name == nil)
    #expect(board.canvases[1].unknown == ["pinned": true])
    #expect(board.unknown == ["notes": ["by": "The designer", "tags": ["warm", "print"]]])
    let written = String(decoding: try LookFile.encode(board), as: UTF8.self)
    #expect(written == handWrittenBoard)
    #expect(try LookFile.decodeBoard(Data(written.utf8)) == board)
}

@Test func theExampleBoardsWriteBackUnchanged() throws {
    let files = try FileManager.default.contentsOfDirectory(at: examplesFolder, includingPropertiesForKeys: nil)
        .filter { $0.hasDirectoryPath }
        .flatMap { try FileManager.default.contentsOfDirectory(at: $0, includingPropertiesForKeys: nil) }
        .filter { $0.pathExtension == LookFile.boardExtension }
    #expect(!files.isEmpty)
    for url in files {
        let board = try LookFile.loadBoard(url)
        let once = try LookFile.encodeBoard(board)
        // A board the app wrote before numbers were rounded holds 16-digit values, so the first write may
        // differ from the file. Writing must settle after that.
        #expect(try LookFile.encodeBoard(LookFile.decodeBoard(once)) == once, "\(url.lastPathComponent)")
    }
}

@Test func boardsWriteKeysInAFixedOrderWithoutFloatNoise() throws {
    var canvas = CanvasSpec(id: "c1", look: ".", size: [1080, 1350], position: [Double(0.1) + Double(0.2), Double(1) / Double(3)])
    let dials: [String: JSONValue] = ["zeta": 1, "alpha": JSONValue.number(Double(0.1) + Double(0.2)), "mid": "#00ff00"]
    canvas.dials = dials
    let board = Board(canvases: [canvas], viewport: Viewport(center: [540, 675], zoom: 0.5))
    let text = String(decoding: try LookFile.encodeBoard(board), as: UTF8.self)
    #expect(text == """
    {
      "format": "layerthing.board",
      "version": 1,
      "canvases": [
        {
          "id": "c1",
          "look": ".",
          "size": [1080, 1350],
          "position": [0.3, 0.333333333333],
          "dials": { "alpha": 0.3, "mid": "#00ff00", "zeta": 1 }
        }
      ],
      "viewport": { "center": [540, 675], "zoom": 0.5 }
    }

    """)
    #expect(StableJSON.number(1e-5) == "1e-05")
    #expect(StableJSON.number(-0.0) == "0")
    #expect(StableJSON.number(1080) == "1080")
    #expect(StableJSON.string("a/b \"c\"") == #""a/b \"c\"""#)
}

@Test func newerBoardsAreRefusedWithAPlainError() throws {
    let newer = Data(#"{"format": "layerthing.board", "version": 2, "canvases": [], "layout": "grid"}"#.utf8)
    #expect(throws: CommandError("This board was saved by a newer LayerThing (board version 2). This build reads version 1.")) {
        try LookFile.decodeBoard(newer)
    }
    #expect(try LookFile.decodeBoard(Data(#"{"version": 1, "canvases": []}"#.utf8)).version == 1)
}

@Test func canvasNamesAreOptional() throws {
    let named = CanvasSpec(id: "c1", name: "Flux at night", look: ".", size: [1, 1], position: [0, 0])
    let data = try JSONEncoder().encode(named)
    #expect(try JSONDecoder().decode(CanvasSpec.self, from: data) == named)
    let bare = try JSONDecoder().decode(CanvasSpec.self, from: Data(#"{"id": "c1", "size": [1, 1], "position": [0, 0]}"#.utf8))
    #expect(bare.name == nil)
    #expect(!String(decoding: try JSONEncoder().encode(bare), as: UTF8.self).contains("name"))
}

@Test func pagesAreOptionalAndWrittenBeforeCanvases() throws {
    let plain = try LookFile.decodeBoard(Data(#"{ "canvases": [{ "id": "c1", "url": "http://x/", "size": [1, 1], "position": [0, 0] }] }"#.utf8))
    #expect(plain.pages == nil)
    #expect(plain.canvases[0].page == nil)
    #expect(!String(decoding: try LookFile.encodeBoard(plain), as: UTF8.self).contains("page"))

    let text = #"""
    {
      "pages": [{ "id": "p1", "name": "Posters", "viewport": { "center": [1, 2], "zoom": 0.5 }, "tint": "red" }, { "id": "p2" }],
      "page": "p2",
      "canvases": [{ "id": "c1", "page": "p2", "url": "http://x/", "size": [1, 1], "position": [0, 0] }]
    }
    """#
    let board = try LookFile.decodeBoard(Data(text.utf8))
    #expect(board.pages?.map(\.name) == ["Posters", "p2"])
    #expect(board.page == "p2")
    #expect(board.canvases[0].page == "p2")
    let written = String(decoding: try LookFile.encodeBoard(board), as: UTF8.self)
    // Unknown keys on a page are kept.
    #expect(written.contains(#""tint": "red""#))
    let order = ["\"pages\"", "\"page\": \"p2\"", "\"canvases\""].compactMap { written.range(of: $0)?.lowerBound }
    #expect(order.count == 3 && order == order.sorted())
    #expect(try LookFile.decodeBoard(Data(written.utf8)) == board)
}
