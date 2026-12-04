import Foundation
import Testing
@testable import LayerThingEngine

// Golden images: each Metal spice's simplest use, drawn at 64 x 64 and compared with a stored PNG in
// RenderGolden/, so a spice edit that changes pixels is caught. A channel may differ by up to 2
// levels, for GPU and compiler rounding between Macs; anything more fails.
//
// After a spice change that is meant to change pixels, look at the new pictures, then write them:
//   LT_GOLDEN_UPDATE=1 swift test --filter spiceMatchesItsGoldenImage

/// What each spice draws for its golden image, and the spices it needs first.
let goldenUses: [String: (needs: [String], body: String)] = [
    "blend": ([], "return float4(blend_softLight(float3(in.uv.x), float3(in.uv.y, 0.3, 0.7)), 1);"),
    "color": ([], """
        float3 a = color_toLinear(float3(1, 0.2, 0.1)), b = color_toLinear(float3(0.1, 0.3, 1));
        return float4(color_toSRGB(color_mixOKLab(a, b, in.uv.x)), 1);
        """),
    "dither": ([], "return float4(float3(step(dither_bayer8(int2(in.position.xy)), in.uv.x)), 1);"),
    "halftone": ([], "return float4(float3(1 - halftone_round(in.uv.x, in.position.xy, 0.26, 8, 1)), 1);"),
    "hash": ([], "return float4(float3(hash_12(floor(in.position.xy / 4))), 1);"),
    "noise": (["hash"], "return float4(float3(noise_value2(in.uv * 6)), 1);"),
    "paper": (["hash", "noise"], """
        float2 P = in.position.xy * 4;
        return float4(paper_sheet(P, paper_stock(P), float3(0.9, 0.88, 0.84), 0.8), 1);
        """),
]

let goldenFolder = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("RenderGolden")

@Test func everyMetalSpiceHasAGoldenImage() {
    #expect(Set(goldenUses.keys) == Set(metalSpices))
}

@Test(.enabled(if: hasGPU, "needs a Metal device"), arguments: metalSpices)
func spiceMatchesItsGoldenImage(_ name: String) throws {
    let use = try #require(goldenUses[name], "Add a golden use for the \(name) spice")
    let fixture = LookFixture()
    defer { fixture.cleanUp() }
    try fixture.write("""
    fragment float4 look_main(LTVertexOut in [[stage_in]]) {
        \(use.body)
    }
    """, to: "look.metal", in: fixture.folder)
    let output = LookOutput(kind: .metal, entry: "look.metal", spices: use.needs + [name])
    let look = Look(name: name, outputs: [output], dials: [])
    let source = try MetalSource.build(look: look, output: output, lookFolder: fixture.folder, spicesFolder: spicesFolder)
    let picture = try Render.draw(source: source, specs: [], values: [:], width: 64, height: 64, time: 0, seconds: 0)

    let golden = goldenFolder.appendingPathComponent("\(name).png")
    if ProcessInfo.processInfo.environment["LT_GOLDEN_UPDATE"] == "1" {
        try Render.writePNG(picture, to: golden)
        return
    }
    let stored = try Render.readPNG(golden)
    try #require(stored.width == picture.width && stored.height == picture.height)
    var worst = 0, far = 0
    for i in 0..<picture.bgra.count where i % 4 != 3 {
        let d = abs(Int(picture.bgra[i]) - Int(stored.bgra[i]))
        worst = max(worst, d)
        if d > 2 { far += 1 }
    }
    #expect(far == 0, "\(name): \(far) channels differ by more than 2 (worst \(worst)) from RenderGolden/\(name).png")
    // A picture with no detail would pass without testing the spice.
    #expect(Set(stride(from: 0, to: picture.bgra.count, by: 4).map { picture.bgra[$0 + 2] }).count > 1, "\(name) draws flat")
}
