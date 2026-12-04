import AppKit
import Metal
import Testing

/// A Metal canvas shown smaller than its pixels is drawn at full size and shrunk through its mipmaps.
/// These tests pin the drawable size and measure how much less a fine pattern shimmers than when the
/// full-size frame is shrunk the way a layer is (a bilinear pick at each screen pixel).
@MainActor
struct FreezeResamplerTests {
    @Test func theDrawableMatchesWhatShowsUpToTheCanvasPixels() {
        let canvas = CGSize(width: 1080, height: 1350)
        #expect(MetalResampler.drawableSize(canvas: canvas, scale: 0.25 * 2) == CGSize(width: 540, height: 675))
        #expect(MetalResampler.drawableSize(canvas: canvas, scale: 2 * 2) == canvas)
        #expect(MetalResampler.drawableSize(canvas: canvas, scale: 0.02 * 2) == CGSize(width: 44, height: 54))
        #expect(MetalResampler.drawableSize(canvas: canvas, scale: 0) == CGSize(width: 1, height: 1))
        #expect(MetalResampler.drawableSize(canvas: canvas, scale: .nan) == canvas)
    }

    /// 1-pixel diagonal lines and a dot screen in grey: the worst case for shimmer. `shift` moves the
    /// pattern left by that many pixels.
    private static func pattern(width w: Int, height h: Int, shift: Int = 0) -> [UInt8] {
        var gray = [UInt8](repeating: 0, count: w * h)
        for y in 0..<h {
            for x0 in 0..<w {
                let x = x0 + shift
                let cx = Double(x % 18) - 9, cy = Double(y % 18) - 9
                let dot = (cx * cx + cy * cy).squareRoot() < 5.4
                let line = (x + y) % 3 == 0
                gray[y * w + x0] = dot ? 30 : (line ? 110 : 235)
            }
        }
        return gray
    }

    /// The area average of the source under each target pixel: what a perfect shrink shows.
    private static func boxShrink(_ g: [UInt8], _ w: Int, _ h: Int, to tw: Int, _ th: Int) -> [Double] {
        var out = [Double](repeating: 0, count: tw * th)
        let sx = Double(w) / Double(tw), sy = Double(h) / Double(th)
        for j in 0..<th {
            let y0 = Int((Double(j) * sy).rounded()), y1 = max(y0 + 1, Int((Double(j + 1) * sy).rounded()))
            for i in 0..<tw {
                let x0 = Int((Double(i) * sx).rounded()), x1 = max(x0 + 1, Int((Double(i + 1) * sx).rounded()))
                var sum = 0.0
                for y in y0..<min(y1, h) { for x in x0..<min(x1, w) { sum += Double(g[y * w + x]) } }
                out[j * tw + i] = sum / Double((min(y1, h) - y0) * (min(x1, w) - x0))
            }
        }
        return out
    }

    /// A bilinear pick of the full-size frame at each target pixel's centre: a layer shrunk without mipmaps.
    private static func bilinearShrink(_ g: [UInt8], _ w: Int, _ h: Int, to tw: Int, _ th: Int) -> [Double] {
        var out = [Double](repeating: 0, count: tw * th)
        let sx = Double(w) / Double(tw), sy = Double(h) / Double(th)
        for j in 0..<th {
            let v = (Double(j) + 0.5) * sy - 0.5
            let y0 = min(h - 1, max(0, Int(v.rounded(.down)))), y1 = min(h - 1, y0 + 1), fy = v - Double(y0)
            for i in 0..<tw {
                let u = (Double(i) + 0.5) * sx - 0.5
                let x0 = min(w - 1, max(0, Int(u.rounded(.down)))), x1 = min(w - 1, x0 + 1), fx = u - Double(x0)
                let a = Double(g[y0 * w + x0]) * (1 - fx) + Double(g[y0 * w + x1]) * fx
                let b = Double(g[y1 * w + x0]) * (1 - fx) + Double(g[y1 * w + x1]) * fx
                out[j * tw + i] = a * (1 - fy) + b * fy
            }
        }
        return out
    }

    private static func rms(_ a: [Double], _ b: [Double]) -> Double {
        let squares: [Double] = zip(a, b).map { x, y in
            let difference = x - y
            return difference * difference
        }
        return (squares.reduce(0, +) / Double(a.count)).squareRoot()
    }

    private static func mean(_ a: [Double]) -> Double { a.reduce(0, +) / Double(a.count) }

    /// The full-size frame as a mipmapped texture the resampler can read.
    private static func texture(_ gray: [UInt8], _ w: Int, _ h: Int, device: any MTLDevice) throws -> any MTLTexture {
        var bgra = [UInt8](repeating: 255, count: w * h * 4)
        for k in 0..<(w * h) { bgra[k * 4] = gray[k]; bgra[k * 4 + 1] = gray[k]; bgra[k * 4 + 2] = gray[k] }
        let full = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: MetalCanvasView.pixelFormat, width: w, height: h, mipmapped: true)
        full.usage = [.shaderRead, .renderTarget]
        full.storageMode = .shared
        let source = try #require(device.makeTexture(descriptor: full))
        source.replace(region: MTLRegionMake2D(0, 0, w, h), mipmapLevel: 0, withBytes: bgra, bytesPerRow: w * 4)
        return source
    }

    private static func shrink(_ source: any MTLTexture, to tw: Int, _ th: Int, with resampler: MetalResampler,
                               queue: any MTLCommandQueue) throws -> [Double] {
        let small = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: MetalCanvasView.pixelFormat, width: tw, height: th, mipmapped: false)
        small.usage = [.renderTarget]
        small.storageMode = .shared
        let target = try #require(queue.device.makeTexture(descriptor: small))
        let buffer = try #require(queue.makeCommandBuffer())
        MetalResampler.encodeMipmaps(source, into: buffer)
        resampler.encode(from: source, into: target, buffer: buffer)
        buffer.commit()
        buffer.waitUntilCompleted()
        var out = [UInt8](repeating: 0, count: tw * th * 4)
        target.getBytes(&out, bytesPerRow: tw * 4, from: MTLRegionMake2D(0, 0, tw, th), mipmapLevel: 0)
        return (0..<(tw * th)).map { Double(out[$0 * 4 + 1]) }
    }

    /// Two measures over board zooms of 3% to 30% on a 2x screen, in 1% steps (what a pinch passes
    /// through): the error against a perfect area average, and the false flicker when the picture moves
    /// by one canvas pixel (a pan or zoom step): how far the change on screen differs from the change a
    /// perfect area average shows.
    @Test(.enabled(if: MTLCreateSystemDefaultDevice() != nil))
    func mipmappedShrinkingShimmersFarLessThanALayerShrink() throws {
        let device = try #require(MTLCreateSystemDefaultDevice())
        let queue = try #require(device.makeCommandQueue())
        let resampler = try MetalResampler(device: device)
        let w = 1080, h = 1350
        let gray = Self.pattern(width: w, height: h), moved = Self.pattern(width: w, height: h, shift: 1)
        let source = try Self.texture(gray, w, h, device: device), movedSource = try Self.texture(moved, w, h, device: device)

        var errorBefore: [Double] = [], errorAfter: [Double] = []
        var flickerBefore: [Double] = [], flickerAfter: [Double] = []
        var sample: (before: [Double], after: [Double], w: Int, h: Int)?
        for step in 3...30 {
            let size = MetalResampler.drawableSize(canvas: CGSize(width: w, height: h), scale: Double(step) / 100 * 2)
            let tw = Int(size.width), th = Int(size.height)
            let reference = Self.boxShrink(gray, w, h, to: tw, th), referenceMoved = Self.boxShrink(moved, w, h, to: tw, th)
            let layer = Self.bilinearShrink(gray, w, h, to: tw, th), layerMoved = Self.bilinearShrink(moved, w, h, to: tw, th)
            let shrunk = try Self.shrink(source, to: tw, th, with: resampler, queue: queue)
            let shrunkMoved = try Self.shrink(movedSource, to: tw, th, with: resampler, queue: queue)
            errorBefore.append(Self.rms(layer, reference))
            errorAfter.append(Self.rms(shrunk, reference))
            let trueChange = zip(reference, referenceMoved).map { $0 - $1 }
            flickerBefore.append(Self.rms(zip(layer, layerMoved).map { $0 - $1 }, trueChange))
            flickerAfter.append(Self.rms(zip(shrunk, shrunkMoved).map { $0 - $1 }, trueChange))
            if step == 8 { sample = (layer, shrunk, tw, th) }
        }
        func f(_ x: [Double]) -> String { String(format: "%.1f", Self.mean(x)) }
        print("freeze shimmer: RMS error against an area average (0-255), mean over zooms 3-30%: layer shrink \(f(errorBefore)), mipmapped \(f(errorAfter))")
        print("freeze shimmer: RMS false flicker for a 1-pixel move (0-255): layer shrink \(f(flickerBefore)), mipmapped \(f(flickerAfter))")
        #expect(Self.mean(errorAfter) < Self.mean(errorBefore) / 2)
        #expect(Self.mean(flickerAfter) < Self.mean(flickerBefore) / 2)

        // A side-by-side picture at 8% zoom, for a person to look at, when the freeze lane's scratch folder exists.
        if let sample, FileManager.default.fileExists(atPath: "/tmp/lt-freeze") {
            let sw = sample.w * 2 + 4
            var pixels = [UInt8](repeating: 255, count: sw * sample.h)
            for y in 0..<sample.h {
                for x in 0..<sample.w {
                    pixels[y * sw + x] = UInt8(max(0, min(255, sample.before[y * sample.w + x])))
                    pixels[y * sw + sample.w + 4 + x] = UInt8(max(0, min(255, sample.after[y * sample.w + x])))
                }
            }
            let provider = CGDataProvider(data: Data(pixels) as CFData)!
            let image = CGImage(width: sw, height: sample.h, bitsPerComponent: 8, bitsPerPixel: 8, bytesPerRow: sw,
                                space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGBitmapInfo(rawValue: 0),
                                provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)!
            try CanvasImage.writePNG(image, to: URL(fileURLWithPath: "/tmp/lt-freeze/shimmer-8pct-layer-vs-mipmapped.png"))
        }
    }
}
