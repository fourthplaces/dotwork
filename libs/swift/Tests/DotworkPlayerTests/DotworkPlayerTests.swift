import CoreGraphics
import DotworkPlayer
import Foundation
import Metal
import Testing

private func pixelBytes(of image: CGImage) -> [UInt8] {
    let w = image.width
    let h = image.height
    var bytes = [UInt8](repeating: 0, count: w * h * 4)
    let cs = CGColorSpaceCreateDeviceRGB()
    let info = CGImageAlphaInfo.premultipliedLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue
    let ctx = CGContext(data: &bytes, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4, space: cs, bitmapInfo: info)!
    ctx.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
    return bytes
}

private func isNonBlankAndVaried(_ bytes: [UInt8]) -> Bool {
    guard bytes.count >= 16 else { return false }
    var nonZeroRGB = 0
    var minLuma = 255
    var maxLuma = 0
    var i = 0
    while i + 3 < bytes.count {
        let r = Int(bytes[i])
        let g = Int(bytes[i + 1])
        let b = Int(bytes[i + 2])
        if r > 0 || g > 0 || b > 0 { nonZeroRGB += 1 }
        let luma = (r * 3 + g * 6 + b) / 10
        if luma < minLuma { minLuma = luma }
        if luma > maxLuma { maxLuma = luma }
        i += 4
    }
    return nonZeroRGB > (bytes.count / 16) && (maxLuma - minLuma) > 20
}

@Test func currentsBundleLoadsInspectsAndRendersRealMetalPixels() throws {
    let url = try #require(Bundle.module.url(forResource: "currents", withExtension: "dotwork", subdirectory: "Resources"))
    let bundle = try DotworkBundle(url: url)

    let preflight = try DotworkSession.preflight(bundleJSON: bundle.bundleJSON)
    #expect(preflight.playable)
    #expect(preflight.missing.isEmpty)

    let session = try DotworkSession(bundle: bundle)
    #expect(session.interface.params.count >= 25)
    #expect(session.interface.roles.contains(where: { $0.role == "ink" }))
    #expect(session.interface.scenes.contains(where: { $0.id == "currents-classic" }))
    #expect(session.interface.drivers.contains(where: { $0.id == "scroll" }))
    #expect(session.interface.cues.contains(where: { $0.id == "tap" }))

    let renderer = try DotworkMetalRenderer(session: session)
    #expect(renderer.planInfo.passCount == 1)

    // Render full frame at scroll = 0
    try session.setDriver("scroll", value: 0.0)
    let img0 = try renderer.renderOffscreen(width: 256, height: 256, scale: 1.0)
    let px0 = pixelBytes(of: img0)
    #expect(isNonBlankAndVaried(px0), "Currents Metal render at scroll=0 must draw visible artwork")

    // Render with explicit stopAtPass ("main")
    let imgStop = try renderer.renderOffscreen(width: 256, height: 256, scale: 1.0, stopAtPass: "main")
    let pxStop = pixelBytes(of: imgStop)
    #expect(isNonBlankAndVaried(pxStop), "stopAtPass render must draw visible artwork")

    // Render at scroll = 1.0 and confirm pixels visibly change
    try session.setDriver("scroll", value: 1.0)
    session.advance(dt: 0.5)
    let img1 = try renderer.renderOffscreen(width: 256, height: 256, scale: 1.0)
    let px1 = pixelBytes(of: img1)
    #expect(isNonBlankAndVaried(px1))
    var diffCount = 0
    for idx in stride(from: 0, to: min(px0.count, px1.count), by: 4) {
        if abs(Int(px0[idx]) - Int(px1[idx])) + abs(Int(px0[idx + 1]) - Int(px1[idx + 1])) + abs(Int(px0[idx + 2]) - Int(px1[idx + 2])) > 12 {
            diffCount += 1
        }
    }
    #expect(diffCount > 500, "Scrolling 0 -> 1 must visibly change the rendered Currents image (diff pixels: \(diffCount))")
}
