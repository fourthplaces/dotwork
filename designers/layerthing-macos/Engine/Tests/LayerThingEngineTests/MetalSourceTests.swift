import Foundation
import Metal
import Testing
@testable import LayerThingEngine

/// Whether this Mac has a Metal device. Tests that compile or run Metal are skipped without one.
let hasGPU = MTLCreateSystemDefaultDevice() != nil

/// A throwaway look folder and spice drawer under /tmp, removed by `cleanUp()`.
struct LookFixture {
    let root = URL(fileURLWithPath: "/tmp/lt-test-look-\(UUID().uuidString.prefix(8))")
    var folder: URL { root.appendingPathComponent("look") }
    var drawer: URL { root.appendingPathComponent("Spices") }

    func write(_ text: String, to relative: String, in base: URL) throws {
        let url = base.appendingPathComponent(relative)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try text.write(to: url, atomically: true, encoding: .utf8)
    }

    func cleanUp() { try? FileManager.default.removeItem(at: root) }
}

let fragment = """
fragment float4 look_main(LTVertexOut in [[stage_in]],
                          constant LTFrame& frame [[buffer(0)]],
                          constant LTDials& d [[buffer(1)]]) {
    return float4(d.ink1.rgb * hash_21(in.uv + d.seed.xy), 1);
}
"""

@Test func dialsStructFollowsLookOrder() throws {
    let look = try decodeLook(contractLook)
    #expect(MetalSource.dialsStruct(look.dials) == """
    struct LTDials {
        float4 stripes;
        float4 ink1;
        float4 press;
        float4 mode;
        float4 seed;
        float4 spacing;
    };

    """)
    #expect(MetalSource.dialsStruct([]) == "struct LTDials {\n    float4 _unused;\n};\n")
    #expect(MetalSource.identifier("my-dial") == "my_dial")
    #expect(MetalSource.identifier("2x") == "_2x")
}

@Test func packsEveryDialType() throws {
    let specs = [
        DialSpec(id: "n", type: .number, min: 0, max: 100, default: 24),
        DialSpec(id: "on", type: .bool, default: true),
        DialSpec(id: "off", type: .bool, default: false),
        DialSpec(id: "ink", type: .color, default: "#ff8000"),
        DialSpec(id: "glass", type: .color, default: "#00000080"),
        DialSpec(id: "mode", type: .choice, default: "in", options: ["in", "out", "both"]),
        DialSpec(id: "seed", type: .seed, default: "a1"),
    ]
    let defaults = MetalSource.pack(values: [:], specs: specs)
    #expect(defaults.count == specs.count)
    #expect(defaults[0] == SIMD4(24, 0, 0, 0))
    #expect(defaults[1] == SIMD4(1, 0, 0, 0))
    #expect(defaults[2] == SIMD4(0, 0, 0, 0))
    #expect(defaults[3] == SIMD4(1, Float(128) / 255, 0, 1))
    #expect(defaults[4] == SIMD4(0, 0, 0, Float(128) / 255))
    #expect(defaults[5] == SIMD4(0, 0, 0, 0))
    #expect(defaults[6] == MetalSource.seedFloats("a1"))

    let set = MetalSource.pack(values: ["n": 2.5, "on": false, "ink": "#0000ff", "mode": "both", "seed": "riso"],
                               specs: specs)
    #expect(set[0] == SIMD4(2.5, 0, 0, 0))
    #expect(set[1] == SIMD4(0, 0, 0, 0))
    #expect(set[3] == SIMD4(0, 0, 1, 1))
    #expect(set[5] == SIMD4(2, 0, 0, 0))
    #expect(set[6] == MetalSource.seedFloats("riso"))

    // No dials still makes one float4, to match `_unused`.
    #expect(MetalSource.pack(values: [:], specs: []) == [.zero])
    // The array's stride is what a Metal buffer of float4s expects.
    #expect(MemoryLayout<SIMD4<Float>>.stride == 16)
}

@Test func seedHashIsStable() {
    // FNV-1a 64-bit, worked out separately in Python, then split into four 16-bit parts.
    #expect(MetalSource.seedFloats("a1") == SIMD4<Float>(17703, 46405, 4871, 2204) / 65535)
    #expect(MetalSource.seedFloats("") == SIMD4<Float>(8997, 33826, 40164, 52210) / 65535)
    #expect(MetalSource.seedFloats("riso") == SIMD4<Float>(46718, 63593, 17439, 45595) / 65535)
    #expect(MetalSource.seedFloats("a1") == MetalSource.seedFloats("a1"))
    #expect(MetalSource.seedFloats("a1") != MetalSource.seedFloats("a2"))
    for seed in ["", "a", "zz9", "a very long seed string"] {
        let f = MetalSource.seedFloats(seed)
        #expect(f.min() >= 0 && f.max() <= 1)
    }
}

@Test func spicesPreferTheLooksOwnCopy() throws {
    let fixture = LookFixture()
    defer { fixture.cleanUp() }
    let look = try decodeLook(contractLook)
    let output = LookOutput(kind: .metal, entry: "outputs/metal/look.metal", spices: ["hash", "noise", "hash"])
    try fixture.write("// drawer hash\nfloat hash_21(float2 p) { return 0.0; }\n", to: "metal/hash.metal", in: fixture.drawer)
    try fixture.write("// drawer noise\n", to: "metal/noise.metal", in: fixture.drawer)
    try fixture.write("// local hash\nfloat hash_21(float2 p) { return fract(sin(dot(p, float2(12.9898, 78.233))) * 43758.5453); }\n",
                      to: "spices/metal/hash.metal", in: fixture.folder)
    try fixture.write(fragment, to: "outputs/metal/look.metal", in: fixture.folder)

    let source = try MetalSource.build(look: look, output: output, lookFolder: fixture.folder, spicesFolder: fixture.drawer)
    #expect(source.contains("// local hash"))
    #expect(!source.contains("// drawer hash"))
    #expect(source.contains("// drawer noise"))
    // Listed twice, included once.
    #expect(source.components(separatedBy: "// local hash").count == 2)
    // Order: prelude, struct, spices in order, then the look.
    let order = ["using namespace metal;", "struct LTDials {", "// local hash", "// drawer noise", "fragment float4 look_main"]
    let positions = order.compactMap { source.range(of: $0)?.lowerBound }
    #expect(positions.count == order.count)
    #expect(positions == positions.sorted())
    #expect(source.contains("#line 1 \"spices/metal/hash.metal\""))
    #expect(source.contains("#line 1 \"\(fixture.drawer.path)/metal/noise.metal\""))
    #expect(source.contains("#line 1 \"outputs/metal/look.metal\""))
}

@Test func missingSpiceOrEntrySaysWhereItLooked() throws {
    let fixture = LookFixture()
    defer { fixture.cleanUp() }
    let look = try decodeLook(contractLook)
    try fixture.write(fragment, to: "outputs/metal/look.metal", in: fixture.folder)

    let missing = LookOutput(kind: .metal, entry: "outputs/metal/look.metal", spices: ["grain"])
    #expect(throws: CommandError("No spice \"grain\": looked for \(fixture.folder.path)/spices/metal/grain.metal or \(fixture.drawer.path)/metal/grain.metal.")) {
        try MetalSource.build(look: look, output: missing, lookFolder: fixture.folder, spicesFolder: fixture.drawer)
    }
    #expect(throws: CommandError("No spice \"grain\": looked for \(fixture.folder.path)/spices/metal/grain.metal (no spice drawer given).")) {
        try MetalSource.build(look: look, output: missing, lookFolder: fixture.folder, spicesFolder: nil)
    }
    let noEntry = LookOutput(kind: .metal, entry: "outputs/metal/gone.metal")
    #expect(throws: CommandError("Couldn't read the Metal entry file \(fixture.folder.path)/outputs/metal/gone.metal.")) {
        try MetalSource.build(look: look, output: noEntry, lookFolder: fixture.folder, spicesFolder: fixture.drawer)
    }
}

@Test func spiceNamesCantClimbOutOfTheirFolder() throws {
    let fixture = LookFixture()
    defer { fixture.cleanUp() }
    let look = try decodeLook(contractLook)
    try fixture.write(fragment, to: "outputs/metal/look.metal", in: fixture.folder)
    // A file one level up that "../secret" would otherwise reach from the look's spice folder.
    try fixture.write("// secret", to: "spices/secret.metal", in: fixture.folder)

    for name in ["../secret", "..", "a/../../b"] {
        let output = LookOutput(kind: .metal, entry: "outputs/metal/look.metal", spices: [name])
        #expect(throws: CommandError("Spice names can't contain \"..\": \"\(name)\".")) {
            try MetalSource.build(look: look, output: output, lookFolder: fixture.folder, spicesFolder: fixture.drawer)
        }
    }
}

/// Builds a real source, compiles it, and reads the dials back on the GPU, so the generated
/// struct and `pack` are proven to agree byte for byte.
@Test(.enabled(if: hasGPU, "needs a Metal device"))
func builtSourceCompilesAndDialsReachTheGPU() throws {
    let device = try #require(MTLCreateSystemDefaultDevice())
    let queue = try #require(device.makeCommandQueue())
    let fixture = LookFixture()
    defer { fixture.cleanUp() }
    let look = try decodeLook(contractLook)
    let output = try #require(look.output(.metal))
    try fixture.write("float hash_21(float2 p) { return fract(sin(dot(p, float2(12.9898, 78.233))) * 43758.5453); }\n",
                      to: "metal/hash.metal", in: fixture.drawer)
    try fixture.write("float noise_value2(float2 p) { return hash_21(floor(p)); }\n", to: "metal/noise.metal", in: fixture.drawer)
    let probe = """
    kernel void probe(constant LTDials& d [[buffer(0)]], device float4* out [[buffer(1)]]) {
        out[0] = d.stripes; out[1] = d.ink1; out[2] = d.press; out[3] = d.mode; out[4] = d.seed; out[5] = d.spacing;
    }
    """
    try fixture.write(fragment + "\n" + probe, to: output.entry, in: fixture.folder)

    let source = try MetalSource.build(look: look, output: output, lookFolder: fixture.folder, spicesFolder: fixture.drawer)
    let library = try device.makeLibrary(source: source, options: nil)
    #expect(library.makeFunction(name: "lt_vertex") != nil)
    #expect(library.makeFunction(name: "look_main") != nil)

    let values = Dials.resolved(specs: look.dials, overrides: ["stripes": 31, "ink1": "#ff48b0", "mode": "out", "seed": "riso"])
    let packed = MetalSource.pack(values: values, specs: look.dials)
    let pipeline = try device.makeComputePipelineState(function: try #require(library.makeFunction(name: "probe")))
    let dials = try #require(device.makeBuffer(bytes: packed, length: packed.count * 16))
    let out = try #require(device.makeBuffer(length: packed.count * 16))
    let commands = try #require(queue.makeCommandBuffer())
    let encoder = try #require(commands.makeComputeCommandEncoder())
    encoder.setComputePipelineState(pipeline)
    encoder.setBuffer(dials, offset: 0, index: 0)
    encoder.setBuffer(out, offset: 0, index: 1)
    encoder.dispatchThreads(MTLSize(width: 1, height: 1, depth: 1), threadsPerThreadgroup: MTLSize(width: 1, height: 1, depth: 1))
    encoder.endEncoding()
    commands.commit()
    commands.waitUntilCompleted()
    let read = Array(UnsafeBufferPointer(start: out.contents().bindMemory(to: SIMD4<Float>.self, capacity: packed.count),
                                         count: packed.count))
    #expect(read == packed)
    #expect(read[0] == SIMD4(31, 0, 0, 0))
    #expect(read[3] == SIMD4(1, 0, 0, 0))
}

@Test(.enabled(if: hasGPU, "needs a Metal device"))
func compileErrorsNameTheLooksOwnFileAndLine() throws {
    let device = try #require(MTLCreateSystemDefaultDevice())
    let fixture = LookFixture()
    defer { fixture.cleanUp() }
    let look = Look(name: "Broken", outputs: [LookOutput(kind: .metal, entry: "outputs/metal/look.metal")], dials: [])
    try fixture.write("fragment float4 look_main() {\n    return oops;\n}\n", to: "outputs/metal/look.metal", in: fixture.folder)
    let source = try MetalSource.build(look: look, output: look.outputs[0], lookFolder: fixture.folder, spicesFolder: nil)
    do {
        _ = try device.makeLibrary(source: source, options: nil)
        Issue.record("should not compile")
    } catch {
        #expect(error.localizedDescription.contains("outputs/metal/look.metal:2:12: error"))
    }
}
