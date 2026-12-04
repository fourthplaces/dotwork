import Foundation

/// Builds the Metal source for a look's metal output, per the calling convention in docs/CONTRACT.md:
/// prelude, generated `LTDials`, spices in order, then the look's own file.
public enum MetalSource {
    public static let prelude = """
    #include <metal_stdlib>
    using namespace metal;

    struct LTVertexOut { float4 position [[position]]; float2 uv; };
    struct LTFrame { float2 size; float time; float seconds; };

    vertex LTVertexOut lt_vertex(uint vid [[vertex_id]]) {
        float2 p = float2((vid << 1) & 2, vid & 2);
        LTVertexOut o;
        o.position = float4(p * 2.0 - 1.0, 0.0, 1.0);
        o.uv = float2(p.x, 1.0 - p.y);
        return o;
    }

    """

    /// The full source string to hand to `makeLibrary(source:options:)`.
    /// Spices resolve from `<lookFolder>/spices/metal/<name>.metal` first, then `spicesFolder/metal/<name>.metal`.
    /// A spice listed twice is included once. `#line` marks make compile errors name the spice or look
    /// file and its own line numbers, not a line in the combined string.
    public static func build(look: Look, output: LookOutput, lookFolder: URL, spicesFolder: URL?) throws -> String {
        var parts = [prelude, dialsStruct(look.dials)]
        var seen = Set<String>()
        for name in output.spices ?? [] where seen.insert(name).inserted {
            // A spice is named, not pathed: ".." would reach outside the look's and the shared spice folders.
            if name.split(separator: "/", omittingEmptySubsequences: false).contains("..") {
                throw CommandError("Spice names can't contain \"..\": \"\(name)\".")
            }
            let localName = "spices/metal/\(name).metal"
            let local = lookFolder.appendingPathComponent(localName)
            let shared = spicesFolder?.appendingPathComponent("metal/\(name).metal")
            let url: URL
            if FileManager.default.fileExists(atPath: local.path) {
                url = local
            } else if let shared, FileManager.default.fileExists(atPath: shared.path) {
                url = shared
            } else {
                let drawer = shared.map { " or \($0.path)" } ?? " (no spice drawer given)"
                throw CommandError("No spice \"\(name)\": looked for \(local.path)\(drawer).")
            }
            let label = url == local ? localName : url.path
            parts.append("// spice: \(name)\n#line 1 \"\(escaped(label))\"\n" + (try String(contentsOf: url, encoding: .utf8)))
        }
        let entry = lookFolder.appendingPathComponent(output.entry)
        guard let code = try? String(contentsOf: entry, encoding: .utf8) else {
            throw CommandError("Couldn't read the Metal entry file \(entry.path).")
        }
        parts.append("// look: \(output.entry)\n#line 1 \"\(escaped(output.entry))\"\n" + code)
        return parts.joined(separator: "\n")
    }

    static func escaped(_ path: String) -> String {
        path.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"")
    }

    /// `struct LTDials { float4 <id>; ... };` in look.json order.
    public static func dialsStruct(_ specs: [DialSpec]) -> String {
        let fields = specs.map { "    float4 \(identifier($0.id));" }
        return "struct LTDials {\n" + (fields.isEmpty ? ["    float4 _unused;"] : fields).joined(separator: "\n") + "\n};\n"
    }

    /// One float4 per dial, in spec order, packed as the contract says.
    public static func pack(values: [String: JSONValue], specs: [DialSpec]) -> [SIMD4<Float>] {
        if specs.isEmpty { return [.zero] }
        return specs.map { spec in
            let v = values[spec.id] ?? spec.default
            switch spec.type {
            case .number: return SIMD4(Float(v.number ?? 0), 0, 0, 0)
            case .bool: return SIMD4(v.bool == true ? 1 : 0, 0, 0, 0)
            case .color:
                let c = HexColor.parse(v.string ?? "") ?? (0, 0, 0, 1)
                return SIMD4(Float(c.r), Float(c.g), Float(c.b), Float(c.a))
            case .choice:
                let i = spec.options?.firstIndex(of: v.string ?? "") ?? 0
                return SIMD4(Float(i), 0, 0, 0)
            case .seed: return seedFloats(v.string ?? "")
            }
        }
    }

    /// Four floats in 0-1 from a seed string (FNV-1a, then split).
    public static func seedFloats(_ seed: String) -> SIMD4<Float> {
        var h: UInt64 = 0xcbf29ce484222325
        for b in seed.utf8 { h = (h ^ UInt64(b)) &* 0x100000001b3 }
        func f(_ shift: UInt64) -> Float { Float((h >> shift) & 0xffff) / 65535 }
        return SIMD4(f(0), f(16), f(32), f(48))
    }

    static func identifier(_ id: String) -> String {
        let cleaned = String(id.map { $0.isLetter || $0.isNumber || $0 == "_" ? $0 : "_" })
        return cleaned.first?.isNumber == true ? "_" + cleaned : cleaned
    }
}
