import Foundation
import Testing
@testable import DotworkPlayer

/// Minimal deterministic stored-mode ZIP writer for pure-Swift unit tests.
private func makeTestZip(_ files: [(name: String, data: Data)]) -> Data {
    func crc32(_ data: Data) -> UInt32 {
        var crc: UInt32 = 0xFFFF_FFFF
        for b in data {
            crc ^= UInt32(b)
            for _ in 0..<8 {
                crc = (crc & 1) != 0 ? ((crc >> 1) ^ 0xEDB8_8320) : (crc >> 1)
            }
        }
        return ~crc
    }
    func u16(_ v: UInt16) -> Data { Data([UInt8(v & 0xFF), UInt8((v >> 8) & 0xFF)]) }
    func u32(_ v: UInt32) -> Data {
        Data([UInt8(v & 0xFF), UInt8((v >> 8) & 0xFF), UInt8((v >> 16) & 0xFF), UInt8((v >> 24) & 0xFF)])
    }

    var body = Data()
    var central = Data()
    for (name, payload) in files {
        let nameBytes = Data(name.utf8)
        let crc = crc32(payload)
        let localOffset = UInt32(body.count)

        body.append(u32(0x0403_4B50))
        body.append(u16(20))
        body.append(u16(0))
        body.append(u16(0)) // stored
        body.append(u16(0))
        body.append(u16(0))
        body.append(u32(crc))
        body.append(u32(UInt32(payload.count)))
        body.append(u32(UInt32(payload.count)))
        body.append(u16(UInt16(nameBytes.count)))
        body.append(u16(0))
        body.append(nameBytes)
        body.append(payload)

        central.append(u32(0x0201_4B50))
        central.append(u16(20))
        central.append(u16(20))
        central.append(u16(0))
        central.append(u16(0))
        central.append(u16(0))
        central.append(u16(0))
        central.append(u32(crc))
        central.append(u32(UInt32(payload.count)))
        central.append(u32(UInt32(payload.count)))
        central.append(u16(UInt16(nameBytes.count)))
        central.append(u16(0))
        central.append(u16(0))
        central.append(u16(0))
        central.append(u16(0))
        central.append(u32(0))
        central.append(u32(localOffset))
        central.append(nameBytes)
    }

    let cdOffset = UInt32(body.count)
    let cdSize = UInt32(central.count)
    var out = Data()
    out.append(body)
    out.append(central)
    out.append(u32(0x0605_4B50))
    out.append(u16(0))
    out.append(u16(0))
    out.append(u16(UInt16(files.count)))
    out.append(u16(UInt16(files.count)))
    out.append(u32(cdSize))
    out.append(u32(cdOffset))
    out.append(u16(0))
    return out
}

@Suite("Brushwork .dotwork Bundle & Bridge")
struct DotworkBrushworkBundleTests {
    @Test("Loads kind=brushwork ZIP bundle with typed scenes, cues, drivers, and poster")
    func loadBrushworkBundle() throws {
        let manifest = """
        {
          "format": "dotwork",
          "version": 1,
          "kind": "brushwork",
          "requiredCapabilities": ["brushwork-js"],
          "title": "Finding Light",
          "interface": {
            "title": "Finding Light",
            "scenes": [
              { "id": "zero", "label": "Zero · Brilliant Nothing", "index": 0 },
              { "id": "takecare", "label": "Take Care · The Golden Thread", "index": 1 }
            ],
            "cues": [
              { "id": "bloom_takecare", "label": "Bloom Take Care", "scene": "takecare", "manner": "bloom" }
            ],
            "drivers": [
              { "id": "scroll", "label": "Scroll", "min": 0, "max": 1, "default": 0 }
            ],
            "entities": [
              { "id": "butterfly", "label": "Butterfly", "forms": ["main", "lifting"] }
            ]
          },
          "brushwork": {
            "bookPath": "book.json"
          }
        }
        """
        let book = #"{"title":"Finding Light","entities":{},"scenes":[]}"#
        let poster = Data([0x89, 0x50, 0x4E, 0x47])
        let zip = makeTestZip([
            ("bundle.json", Data(manifest.utf8)),
            ("book.json", Data(book.utf8)),
            ("poster.png", poster),
            ("behavior.js", Data("export default { update() {} };".utf8)),
        ])

        let bundle = try DotworkBundle(data: zip)
        #expect(bundle.kind == .brushwork)
        #expect(bundle.brushworkBookJSON == Data(book.utf8))
        #expect(bundle.posterData == poster)
        #expect(bundle.behaviorJS != nil)
        #expect(bundle.brushworkInterface?.title == "Finding Light")
        #expect(bundle.brushworkInterface?.scenes.count == 2)
        #expect(bundle.brushworkInterface?.cues.first?.id == "bloom_takecare")
        #expect(bundle.brushworkInterface?.drivers.first?.id == "scroll")
        #expect(bundle.brushworkInterface?.entities.first?.forms == ["main", "lifting"])
    }

    @Test("Serializes Brushwork bridge commands deterministically")
    func serializeBridgeCommands() {
        let cmd = DotworkBrushworkBridgeCommand.goToScene(id: "takecare", manner: "bloom")
        #expect(cmd.toJSONString() == #"{"kind":"goToScene","manner":"bloom","scene":"takecare"}"#)

        let drv = DotworkBrushworkBridgeCommand.setDriver(id: "scroll", value: 0.5)
        #expect(drv.toJSONString() == #"{"driver":"scroll","kind":"setDriver","value":0.5}"#)

        let cue = DotworkBrushworkBridgeCommand.fireCue(id: "open_door")
        #expect(cue.toJSONString() == #"{"cueId":"open_door","kind":"fireCue"}"#)
    }

    @Test("Loads canonical dotwork.bundle runtimeClass=brushwork with inline skin.book")
    func loadCanonicalBrushworkBundle() throws {
        let manifest = """
        {
          "format": "dotwork.bundle",
          "version": 1,
          "runtimeClass": "brushwork",
          "capabilities": ["brushwork-gpu"],
          "skinHash": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
          "skin": {
            "document": { "schema": "render-document/v2", "id": "voyage" },
            "book": { "name": "Voyage", "entities": { "orb": { "x": 0.5, "y": 0.5 } }, "scenes": [] }
          }
        }
        """
        let bundle = try DotworkBundle(data: Data(manifest.utf8))
        #expect(bundle.kind == .brushwork)
        let bookData = try #require(bundle.brushworkBookJSON)
        let bookObj = try #require(try JSONSerialization.jsonObject(with: bookData) as? [String: Any])
        #expect(bookObj["name"] as? String == "Voyage")
    }
}
