import Compression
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

    @Test("Canonical inline skin.book without legacy interface derives the host interface from the book")
    func canonicalBookDerivesInterface() throws {
        let manifest = """
        {
          "format": "dotwork.bundle",
          "version": 1,
          "runtimeClass": "brushwork",
          "skin": {
            "document": {
              "schema": "render-document/v2",
              "id": "voyage",
              "interface": { "drivers": [{ "id": "scroll", "kind": "scroll", "min": 0, "max": 1 }] }
            },
            "book": {
              "name": "Voyage",
              "interface": { "cues": [{ "id": "arrive", "label": "Arrive" }] },
              "entities": {
                "boat": { "label": "Little Boat", "forms": { "sailing": {}, "main": {} } },
                "gull": { "forms": { "lifting": {} } }
              },
              "scenes": [{ "name": "harbor" }, { "holds": {} }]
            }
          }
        }
        """
        let iface = try #require(try DotworkBundle(data: Data(manifest.utf8)).brushworkInterface)
        #expect(iface.title == "Voyage")
        #expect(iface.scenes == [
            DotworkBrushworkSceneDescriptor(id: "harbor", label: "harbor", index: 0),
            DotworkBrushworkSceneDescriptor(id: "scene-1", label: "scene-1", index: 1),
        ])
        #expect(iface.entities == [
            DotworkBrushworkEntityDescriptor(id: "boat", label: "Little Boat", forms: ["main", "sailing"]),
            DotworkBrushworkEntityDescriptor(id: "gull", label: "gull", forms: ["lifting"]),
        ])
        #expect(iface.cues == [DotworkBrushworkCueDescriptor(id: "arrive", label: "Arrive")])
        // `book.interface` wins over `skin.document.interface`, so its absent drivers stay empty.
        #expect(iface.drivers.isEmpty)

        let documentOnly = manifest.replacingOccurrences(
            of: #""interface": { "cues": [{ "id": "arrive", "label": "Arrive" }] },"#,
            with: ""
        )
        let fromDocument = try #require(try DotworkBundle(data: Data(documentOnly.utf8)).brushworkInterface)
        #expect(fromDocument.cues.isEmpty)
        #expect(fromDocument.drivers == [DotworkBrushworkDriverDescriptor(id: "scroll", label: "scroll", min: 0, max: 1)])
    }

    @Test("Legacy top-level interface still wins over a canonical inline skin.book")
    func legacyInterfaceWinsOverInlineBook() throws {
        let manifest = """
        {
          "format": "dotwork.bundle",
          "version": 1,
          "runtimeClass": "brushwork",
          "title": "Header Title",
          "interface": { "scenes": [{ "id": "only", "label": "Only", "index": 0 }], "cues": [], "drivers": [], "entities": [] },
          "skin": { "book": { "name": "Voyage", "entities": { "orb": {} }, "scenes": [{ "name": "a" }, { "name": "b" }] } }
        }
        """
        let iface = try #require(try DotworkBundle(data: Data(manifest.utf8)).brushworkInterface)
        #expect(iface.title == "Header Title")
        #expect(iface.scenes.map(\.id) == ["only"])
        #expect(iface.entities.isEmpty)
    }

    @Test("Resolves canonical PackedBundle ZIP assets and PNG poster through baked.assets[key].chunk")
    func loadCanonicalPackedZipAssets() throws {
        let posterHex = String(repeating: "a", count: 64)
        let imageHex = String(repeating: "b", count: 64)
        let posterKey = "sha256:\(posterHex)"
        let imageKey = "sha256:\(imageHex)"
        let poster = Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x01])
        let image = Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x02, 0x03])
        let manifest = """
        {
          "format": "dotwork.bundle",
          "version": 1,
          "runtimeClass": "brushwork",
          "capabilities": ["brushwork-gpu"],
          "skin": { "book": { "name": "Packed", "entities": {}, "scenes": [] } },
          "baked": {
            "poster": "\(posterKey)",
            "assets": {
              "\(posterKey)": { "mimeType": "image/png", "hash": "\(posterKey)", "chunk": "assets/\(posterHex).png", "bytes": \(poster.count) },
              "\(imageKey)": { "mimeType": "image/png", "hash": "\(imageKey)", "chunk": "assets/\(imageHex).png", "bytes": \(image.count) }
            }
          }
        }
        """
        let behavior = "export default { update() {} };"
        let zip = makeTestZip([
            ("bundle.json", Data(manifest.utf8)),
            ("behavior.js", Data(behavior.utf8)),
            ("assets/\(posterHex).png", poster),
            ("assets/\(imageHex).png", image),
        ])

        let bundle = try DotworkBundle(data: zip)
        #expect(bundle.kind == .brushwork)
        #expect(bundle.posterData == poster)
        #expect(bundle.assetData(forKey: posterKey) == poster)
        #expect(bundle.assetData(forKey: imageKey) == image)
        #expect(bundle.assetData(forKey: "assets/\(imageHex).png") == image)
        #expect(bundle.assetData(forKey: "\(imageHex).png") == image)
        #expect(bundle.assetData(forKey: "sha256:\(String(repeating: "c", count: 64))") == nil)
        #expect(bundle.behaviorJS == behavior)
        let bookData = try #require(bundle.brushworkBookJSON)
        let bookObj = try #require(try JSONSerialization.jsonObject(with: bookData) as? [String: Any])
        #expect(bookObj["name"] as? String == "Packed")
    }

    @Test("Canonical WebP poster chunk resolves by baked.poster and legacy poster.webp fallback stays")
    func loadCanonicalWebpPoster() throws {
        let hex = String(repeating: "d", count: 64)
        let key = "sha256:\(hex)"
        let poster = Data([0x52, 0x49, 0x46, 0x46, 0x00, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50])
        let canonical = """
        {
          "format": "dotwork.bundle",
          "version": 1,
          "baked": {
            "poster": "\(key)",
            "assets": { "\(key)": { "mimeType": "image/webp", "hash": "\(key)", "chunk": "poster.webp", "bytes": \(poster.count) } }
          }
        }
        """
        let bundle = try DotworkBundle(data: makeTestZip([
            ("bundle.json", Data(canonical.utf8)),
            ("poster.webp", poster),
        ]))
        #expect(bundle.posterData == poster)
        #expect(bundle.assetData(forKey: key) == poster)

        let legacy = try DotworkBundle(data: makeTestZip([
            ("bundle.json", Data(#"{"format":"dotwork","version":1}"#.utf8)),
            ("poster.webp", poster),
        ]))
        #expect(legacy.posterData == poster)
    }

    @Test("Native Metal Brushwork engine decodes paintings, morphs scenes via storyboard driver, and renders non-blank Metal pixels")
    func nativeMetalBrushworkRendersRealPixels() throws {
        let strokesMsl = """
        #include <metal_stdlib>
        using namespace metal;
        struct FrameUniforms { float2 resolution; float time; float dt; };
        struct BrushworkParams { float3 ground_rgb; float darker; float smaller; float dark_from; float dark_over; float glow; };
        struct InstanceIn {
            float2 p0 [[attribute(0)]];
            float2 p1 [[attribute(1)]];
            float2 size_depth [[attribute(2)]];
            float4 color [[attribute(3)]];
            float4 brush [[attribute(4)]];
        };
        struct VsOut { float4 clip_pos [[position]]; float2 local_px; float radius; float4 color; };
        vertex VsOut vs_main(uint vid [[vertex_id]], InstanceIn inst [[stage_in]], constant FrameUniforms& frame [[buffer(0)]]) {
            const float2 corners[6] = {
                float2(-1.0, -1.0), float2(1.0, -1.0), float2(-1.0, 1.0),
                float2(-1.0,  1.0), float2(1.0, -1.0), float2( 1.0, 1.0)
            };
            float r = max(2.0, inst.size_depth.x);
            float2 local = corners[vid] * (r + 1.5);
            float2 px = inst.p1 + local;
            float2 ndc = float2((px.x / max(frame.resolution.x, 1.0)) * 2.0 - 1.0, 1.0 - (px.y / max(frame.resolution.y, 1.0)) * 2.0);
            VsOut out;
            out.clip_pos = float4(ndc, 0.0, 1.0);
            out.local_px = local;
            out.radius = r;
            out.color = inst.color;
            return out;
        }
        fragment float4 fs_main(VsOut in [[stage_in]]) {
            float d = length(in.local_px) - in.radius;
            float a = clamp(in.color.a * (1.0 - smoothstep(-0.75, 0.75, d)), 0.0, 1.0);
            return float4(in.color.rgb * a, a);
        }
        """
        let presentMsl = """
        #include <metal_stdlib>
        using namespace metal;
        struct BrushworkParams { float3 ground_rgb; float darker; float smaller; float dark_from; float dark_over; float glow; };
        struct PresentOut { float4 pos [[position]]; float2 uv; };
        vertex PresentOut vs_main(uint vid [[vertex_id]]) {
            float2 pos[3] = { float2(-1.0, -1.0), float2(3.0, -1.0), float2(-1.0, 3.0) };
            float2 uvs[3] = { float2(0.0, 1.0), float2(2.0, 1.0), float2(0.0, -1.0) };
            PresentOut out; out.pos = float4(pos[vid], 0.0, 1.0); out.uv = uvs[vid]; return out;
        }
        fragment float4 fs_main(PresentOut in [[stage_in]], constant BrushworkParams& params [[buffer(1)]], texture2d<float> src [[texture(0)]], sampler samp [[sampler(0)]]) {
            float4 acc = src.sample(samp, in.uv);
            float3 rgb = clamp(params.ground_rgb * (1.0 - acc.a) + acc.rgb, float3(0.0), float3(1.0));
            return float4(rgb, 1.0);
        }
        """

        let bookJSON = """
        {
          "name": "BoatMetalTest",
          "palette": { "ground": "#0e121c" },
          "paintings": {
            "boat.v135": {
              "width": 100, "height": 100,
              "palette": ["#e8c47a", "#c85a3a"],
              "x": [45, 50, 55, 50], "y": [45, 50, 55, 40],
              "c": [0, 1, 0, 1], "p": [0, 0, 0, 0], "a": [20, 40, 60, 80], "w": [140, 140, 140, 140], "rl": [12, 14, 10, 16]
            },
            "bird.starry": {
              "width": 100, "height": 100,
              "palette": ["#f6f1e6", "#4e7a9e"],
              "x": [30, 50, 70, 50], "y": [30, 35, 30, 50],
              "c": [0, 1, 0, 1], "p": [0, 0, 0, 0], "a": [0, 45, 90, 135], "w": [150, 150, 150, 150], "rl": [14, 14, 14, 14]
            }
          },
          "entities": {
            "boat": { "density": 2, "brush": 1.0, "forms": { "main": { "painting": "boat.v135" } } },
            "her":  { "density": 2, "brush": 1.0, "forms": { "lifting": { "painting": "bird.starry" } } }
          },
          "scenes": [
            { "name": "boat", "holds": { "boat": { "as": "main", "at": [0.0, 0.0], "size": 0.8 } } },
            { "name": "gull, lifting", "holds": { "her": { "as": "lifting", "at": [0.0, 0.0], "size": 0.8 } } }
          ]
        }
        """

        let passes = [
            DotworkPortablePassDescriptor(
                id: "brushwork-strokes",
                metalMsl: strokesMsl,
                blend: .premultipliedAlpha,
                loadOp: .clear,
                isFinalPresent: false,
                instanceStrideBytes: 32,
                instanceAttributes: [
                    DotworkInstanceAttributeDescriptor(location: 0, format: .f32x2, offsetBytes: 0),
                    DotworkInstanceAttributeDescriptor(location: 1, format: .f32x2, offsetBytes: 8),
                    DotworkInstanceAttributeDescriptor(location: 2, format: .f32x2, offsetBytes: 16),
                    DotworkInstanceAttributeDescriptor(location: 3, format: .unorm8x4, offsetBytes: 24),
                    DotworkInstanceAttributeDescriptor(location: 4, format: .unorm8x4, offsetBytes: 28),
                ]
            ),
            DotworkPortablePassDescriptor(
                id: "brushwork-present",
                metalMsl: presentMsl,
                blend: .none,
                loadOp: .clear,
                isFinalPresent: true
            ),
        ]

        let renderer = try DotworkPortableGpuRenderer(passes: passes)
        let engine = try DotworkBrushworkMetalEngine(bookData: Data(bookJSON.utf8), maxInstances: 1024)
        #expect(engine.sceneNames == ["boat", "gull, lifting"])

        let renderAt: (Double) throws -> [UInt8] = { sb in
            try renderer.renderOffscreenRGBA8(width: 128, height: 128, frames: 2) { idx in
                let t = Double(idx) / 60.0
                let out = engine.step(time: t, dt: 1.0 / 60.0, width: 128, height: 128, storyboard: sb)
                var frameU: [Float] = [128, 128, Float(t), Float(1.0 / 60.0)]
                let frameData = Data(bytes: &frameU, count: frameU.count * MemoryLayout<Float>.stride)
                return (frameData, out.paramsUniforms, out.instanceBytes, out.instanceCount)
            }
        }

        let boatPixels = try renderAt(0.0)
        let gullPixels = try renderAt(1.0)
        #expect(boatPixels.count == 128 * 128 * 4)
        #expect(boatPixels != gullPixels)
        // Confirm vibrant bright brushstroke pixels painted over the dark #0e121c ground.
        let brightBoatPixels = stride(from: 0, to: boatPixels.count, by: 4).filter { i in
            boatPixels[i] > 140 || boatPixels[i + 1] > 140
        }.count
        #expect(brightBoatPixels > 10)
    }

    @Test("Brushwork params uniform block always carries the exported float count, including fallbacks")
    func brushworkParamsBlockUsesExportedLength() throws {
        // The exported count is the single source of truth (24 floats today); never a hard-coded 8/32.
        #expect(DotworkBrushworkMetalEngine.paramsFloatCount > 8)
        #expect(DotworkBrushworkMetalEngine.paramsByteCount
            == DotworkBrushworkMetalEngine.paramsFloatCount * MemoryLayout<Float>.size)

        let book = #"""
        {
          "paintings": { "dot": { "width": 10, "height": 10, "palette": ["#ffffff"],
            "x": [5], "y": [5], "c": [0], "a": [0], "w": [100], "rl": [4] } },
          "entities": { "dot": { "density": 1, "forms": { "main": { "painting": "dot" } } } },
          "scenes": [{ "name": "only", "holds": { "dot": { "as": "main", "at": [0, 0], "size": 0.5 } } }]
        }
        """#
        let engine = try DotworkBrushworkMetalEngine(bookData: Data(book.utf8), maxInstances: 1024)
        let out = engine.step(time: 0.1, dt: 1.0 / 60.0, width: 64, height: 64)
        #expect(out.paramsUniforms.count == DotworkBrushworkMetalEngine.paramsByteCount)

        // Unknown scene ids still evaluate a frame; whatever path is taken, the params block
        // handed to the renderer has the exported length.
        engine.withSteppedFrame(time: 0.2, dt: 1.0 / 60.0, width: 64, height: 64, sceneId: "missing") {
            _, _, params, _, _ in
            #expect(params.count == DotworkBrushworkMetalEngine.paramsByteCount)
        }
    }

    @Test("Bundle engine constructor resolves baked DWPT chunks and builds from the bundle's book")
    func bundleEngineConstructorResolvesDwptAssets() throws {
        let dwptHex = String(repeating: "e", count: 64)
        let pngHex = String(repeating: "f", count: 64)
        let dwptKey = "sha256:\(dwptHex)"
        let pngKey = "sha256:\(pngHex)"
        let dwpt = Data("DWPT".utf8) + Data([0x01, 0x02, 0x03])
        let png = Data([0x89, 0x50, 0x4E, 0x47])
        let manifest = """
        {
          "format": "dotwork.bundle",
          "version": 1,
          "runtimeClass": "brushwork",
          "capabilities": ["brushwork-gpu"],
          "skin": { "book": { "name": "Assets", "entities": {}, "scenes": [] } },
          "baked": {
            "assets": {
              "\(dwptKey)": { "mimeType": "application/x-dotwork-dwpt", "hash": "\(dwptKey)", "chunk": "assets/\(dwptHex).dwpt", "bytes": \(dwpt.count) },
              "\(pngKey)": { "mimeType": "image/png", "hash": "\(pngKey)", "chunk": "assets/\(pngHex).png", "bytes": \(png.count) }
            }
          }
        }
        """
        let packed = try DotworkBundle(data: makeTestZip([
            ("bundle.json", Data(manifest.utf8)),
            ("assets/\(dwptHex).dwpt", dwpt),
            ("assets/\(pngHex).png", png),
        ]))
        // Only DWPT chunks are handed to the engine, keyed by their manifest key.
        #expect(DotworkBrushworkMetalEngine.brushworkAssets(in: packed) == [dwptKey: dwpt])

        // The bundle constructor builds from the bundle's own book (inline skin.book here).
        let book = #"""
        {
          "paintings": { "dot": { "width": 10, "height": 10, "palette": ["#ffffff"],
            "x": [5], "y": [5], "c": [0], "a": [0], "w": [100], "rl": [4] } },
          "entities": { "dot": { "density": 1, "forms": { "main": { "painting": "dot" } } } },
          "scenes": [{ "name": "only", "holds": { "dot": { "as": "main", "at": [0, 0], "size": 0.5 } } }]
        }
        """#
        let inline = """
        { "format": "dotwork.bundle", "version": 1, "runtimeClass": "brushwork",
          "capabilities": ["brushwork-gpu"], "skin": { "book": \(book) } }
        """
        let engine = try DotworkBrushworkMetalEngine(bundle: try DotworkBundle(data: Data(inline.utf8)))
        #expect(engine.sceneNames == ["only"])
    }

    @Test("DEFLATE ZIP entries round-trip, reject truncated uncompSize lies, and reject CRC-32 corruption")
    func deflateZipValidationAndCrc32() throws {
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
        func deflateRaw(_ data: Data) -> Data {
            let src = [UInt8](data)
            var dst = [UInt8](repeating: 0, count: max(src.count + 64, 128))
            let written = src.withUnsafeBufferPointer { sb in
                dst.withUnsafeMutableBufferPointer { db in
                    compression_encode_buffer(db.baseAddress!, db.count, sb.baseAddress!, sb.count, nil, COMPRESSION_ZLIB)
                }
            }
            return Data(dst.prefix(written))
        }
        func makeDeflateZip(
            _ files: [(name: String, raw: Data, claimedUncompSize: Int?, corruptCrc: Bool)]
        ) -> Data {
            func u16(_ v: UInt16) -> Data { Data([UInt8(v & 0xFF), UInt8((v >> 8) & 0xFF)]) }
            func u32(_ v: UInt32) -> Data {
                Data([UInt8(v & 0xFF), UInt8((v >> 8) & 0xFF), UInt8((v >> 16) & 0xFF), UInt8((v >> 24) & 0xFF)])
            }
            var body = Data()
            var central = Data()
            for f in files {
                let nameBytes = Data(f.name.utf8)
                let comp = deflateRaw(f.raw)
                let crc = f.corruptCrc ? (crc32(f.raw) ^ 0xDEAD_BEEF) : crc32(f.raw)
                let uncomp = UInt32(f.claimedUncompSize ?? f.raw.count)
                let localOffset = UInt32(body.count)

                body.append(u32(0x0403_4B50))
                body.append(u16(20)); body.append(u16(0)); body.append(u16(8))
                body.append(u16(0)); body.append(u16(0))
                body.append(u32(crc)); body.append(u32(UInt32(comp.count))); body.append(u32(uncomp))
                body.append(u16(UInt16(nameBytes.count))); body.append(u16(0))
                body.append(nameBytes); body.append(comp)

                central.append(u32(0x0201_4B50))
                central.append(u16(20)); central.append(u16(20)); central.append(u16(0)); central.append(u16(8))
                central.append(u16(0)); central.append(u16(0))
                central.append(u32(crc)); central.append(u32(UInt32(comp.count))); central.append(u32(uncomp))
                central.append(u16(UInt16(nameBytes.count))); central.append(u16(0)); central.append(u16(0))
                central.append(u16(0)); central.append(u16(0)); central.append(u32(0)); central.append(u32(localOffset))
                central.append(nameBytes)
            }
            var out = Data()
            out.append(body); out.append(central)
            out.append(u32(0x0605_4B50)); out.append(u16(0)); out.append(u16(0))
            out.append(u16(UInt16(files.count))); out.append(u16(UInt16(files.count)))
            out.append(u32(UInt32(central.count))); out.append(u32(UInt32(body.count))); out.append(u16(0))
            return out
        }

        let manifest = Data("""
        {"format":"dotwork.bundle","version":1,"runtimeClass":"brushwork","capabilities":["brushwork-gpu"],"id":"deflate-test","skin":{"book":{"scenes":[{"name":"S1","holds":{}}]}}}
        """.utf8)

        let goodZip = makeDeflateZip([("bundle.json", manifest, nil, false)])
        let loaded = try DotworkBundle(data: goodZip)
        #expect(loaded.kind == .brushwork)
        #expect(loaded.brushworkBookJSON != nil)
        #expect(loaded.brushworkInterface?.scenes.map(\.id) == ["S1"])

        // Tampered DEFLATE claiming uncompSize 10 bytes smaller must NOT silently truncate!
        let truncatedZip = makeDeflateZip([("bundle.json", manifest, manifest.count - 10, false)])
        #expect(throws: DotworkError.self) {
            _ = try DotworkBundle(data: truncatedZip)
        }

        // Corrupted CRC-32 must be rejected.
        let badCrcZip = makeDeflateZip([("bundle.json", manifest, nil, true)])
        #expect(throws: DotworkError.self) {
            _ = try DotworkBundle(data: badCrcZip)
        }
    }

    @Test("Engine refuses brushwork-js bundles without brushwork-gpu at the Metal engine boundary")
    func brushworkJsCapabilityRefusedByMetalEngine() throws {
        let jsOnlyManifest = Data("""
        {"format":"dotwork.bundle","version":1,"runtimeClass":"brushwork","capabilities":["brushwork-js"],"id":"js-only-plane","skin":{"book":{"scenes":[{"name":"S1","holds":{}}]}}}
        """.utf8)
        let bundle = try DotworkBundle(data: jsOnlyManifest)
        #expect(bundle.kind == .brushwork)
        #expect(bundle.requiresBrushworkJs == true)
        #expect(throws: DotworkError.self) {
            _ = try DotworkBrushworkMetalEngine(bundle: bundle)
        }
    }
}
