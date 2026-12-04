import Foundation

/// The Metal calling convention: the source a Metal output compiles as, and the dial values it reads.
/// See "Metal outputs" in docs/CONTRACT.md.
public enum MetalSource {
    /// What every Metal look starts with: the standard library, the vertex output and frame structs, and
    /// a vertex function drawing one triangle over the whole target. uv is 0,0 at the top left.
    public static let prelude = """
    #include <metal_stdlib>
    using namespace metal;

    struct LTVertexOut { float4 position [[position]]; float2 uv; };
    struct LTFrame { float2 size; float time; float seconds; };

    // One triangle past the corners of the target: vertices 0, 1, 2 sit at (0,0), (2,0), (0,2) in unit
    // space, so the square from 0 to 1 is covered once.
    vertex LTVertexOut lt_vertex(uint vid [[vertex_id]]) {
        float2 p = float2(float((vid << 1) & 2u), float(vid & 2u));
        LTVertexOut out;
        out.position = float4(p * 2.0 - 1.0, 0.0, 1.0);
        out.uv = float2(p.x, 1.0 - p.y);
        return out;
    }

    """

    /// The whole source for a Metal output: prelude, `LTDials`, each spice once in the order listed (the
    /// look's own copy first, else the drawer's), then the look's file. `#line` marks make a compile error
    /// name the spice or look file and its own line.
    public static func build(look: Look, output: LookOutput, lookFolder: URL, spicesFolder: URL?) throws -> String {
        var parts = [prelude, dialsStruct(look.dials)]
        for name in LookValidator.once(output.spices ?? []) {
            parts.append(try spice(name, lookFolder: lookFolder, drawer: spicesFolder))
        }
        let entry = lookFolder.appendingPathComponent(output.entry)
        guard let code = try? String(contentsOf: entry, encoding: .utf8) else {
            throw CommandError("Couldn't read the Metal entry file \(entry.path).")
        }
        parts.append("// look: \(output.entry)\n#line 1 \"\(escaped(output.entry))\"\n" + code)
        return parts.joined(separator: "\n")
    }

    /// One spice's part of the source, with the file it came from.
    private static func spice(_ name: String, lookFolder: URL, drawer: URL?) throws -> String {
        try checkSpiceName(name)
        let file = "metal/\(name).metal"
        let local = lookFolder.appendingPathComponent("spices/" + file)
        let source: (code: String, label: String)
        if let code = try? String(contentsOf: local, encoding: .utf8) {
            source = (code, "spices/" + file)
        } else if let drawer {
            let shared = drawer.appendingPathComponent(file)
            guard let code = try? String(contentsOf: shared, encoding: .utf8) else {
                throw CommandError("No spice \"\(name)\": looked for \(local.path) or \(shared.path).")
            }
            source = (code, shared.path)
        } else {
            throw CommandError("No spice \"\(name)\": looked for \(local.path) (no spice drawer given).")
        }
        return "// spice: \(name)\n#line 1 \"\(escaped(source.label))\"\n" + source.code
    }

    /// A spice name stays inside the spice folders: no `..` part and no leading `/`.
    static func checkSpiceName(_ name: String) throws {
        if name.split(separator: "/", omittingEmptySubsequences: false).contains("..") {
            throw CommandError("Spice names can't contain \"..\": \"\(name)\".")
        }
        if name.hasPrefix("/") {
            throw CommandError("Spice names can't start with \"/\": \"\(name)\".")
        }
    }

    /// One `float4` per dial in look order, named by id. No dials still makes one field, as Metal
    /// refuses an empty struct.
    public static func dialsStruct(_ dials: [DialSpec]) -> String {
        let fields = dials.isEmpty ? ["_unused"] : dials.map { identifier($0.id) }
        return "struct LTDials {\n" + fields.map { "    float4 \($0);\n" }.joined() + "};\n"
    }

    /// The dial values as `LTDials` holds them: number → (v, 0, 0, 0), bool → (0 or 1, 0, 0, 0),
    /// colour → (r, g, b, a) in 0–1, choice → (index, 0, 0, 0), seed → its hash. Missing or unreadable
    /// values use the dial's default.
    public static func pack(values: [String: JSONValue], specs: [DialSpec]) -> [SIMD4<Float>] {
        guard !specs.isEmpty else { return [.zero] }
        return specs.map { spec in
            let value = Dials.clamp(spec, values[spec.id] ?? spec.default)
            switch spec.type {
            case .number:
                return SIMD4(Float(value.number ?? 0), 0, 0, 0)
            case .bool:
                return SIMD4(value.bool == true ? 1 : 0, 0, 0, 0)
            case .color:
                guard let bytes = HexColor.bytes(value.string ?? "") else { return .zero }
                return SIMD4(Float(bytes[0]) / 255, Float(bytes[1]) / 255, Float(bytes[2]) / 255, Float(bytes[3]) / 255)
            case .choice:
                let index = value.string.flatMap { spec.options?.firstIndex(of: $0) } ?? 0
                return SIMD4(Float(index), 0, 0, 0)
            case .seed:
                return seedFloats(value.string ?? "")
            }
        }
    }

    /// Four floats in 0–1 from a seed string: FNV-1a (64-bit) over its UTF-8 bytes, cut into four 16-bit
    /// parts from the low end, each over 65535.
    public static func seedFloats(_ seed: String) -> SIMD4<Float> {
        var hash: UInt64 = 0xcbf2_9ce4_8422_2325
        for byte in seed.utf8 {
            hash ^= UInt64(byte)
            hash &*= 0x0000_0100_0000_01b3
        }
        var out = SIMD4<Float>()
        for lane in 0..<4 {
            out[lane] = Float((hash >> UInt64(16 * lane)) & 0xffff) / 65535
        }
        return out
    }

    /// A dial id as a field name: anything but ASCII letters, digits and `_` becomes `_`, and a leading
    /// digit gets a `_` in front.
    public static func identifier(_ id: String) -> String {
        var out = ""
        for scalar in id.unicodeScalars {
            let v = scalar.value
            let keep = (48...57).contains(v) || (65...90).contains(v) || (97...122).contains(v) || v == 95
            out.unicodeScalars.append(keep ? scalar : "_")
        }
        if out.isEmpty { return "_" }
        if let first = out.unicodeScalars.first, (48...57).contains(first.value) { out = "_" + out }
        return out
    }

    /// Text safe inside a C string literal.
    static func escaped(_ text: String) -> String {
        text.replacingOccurrences(of: "\\", with: "\\\\")
            .replacingOccurrences(of: "\"", with: "\\\"")
            .replacingOccurrences(of: "\n", with: "\\n")
    }
}
