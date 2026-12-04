import AppKit
import ImageIO
import UniformTypeIdentifiers
import LayerThingEngine

/// Canvas pixels in and out: exact sizing and lossless PNG.
enum CanvasImage {
    static let sRGB = CGColorSpace(name: CGColorSpace.sRGB)!

    /// The image at exactly `size` pixels. Already-exact images pass through untouched.
    static func exactly(_ image: CGImage, size: CGSize) throws -> CGImage {
        let w = Int(size.width), h = Int(size.height)
        if image.width == w && image.height == h { return image }
        guard let context = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: sRGB,
                                      bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
        else { throw CommandError("Can't make a \(w)×\(h) bitmap") }
        context.interpolationQuality = .high
        context.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
        guard let out = context.makeImage() else { throw CommandError("Can't make a \(w)×\(h) bitmap") }
        return out
    }

    /// The image scaled to `maxSide` pixels on its long side, smoothly.
    static func scaled(_ image: CGImage, maxSide: CGFloat) throws -> CGImage {
        let scale = min(1, maxSide / CGFloat(max(image.width, image.height)))
        let size = CGSize(width: max(1, (CGFloat(image.width) * scale).rounded()), height: max(1, (CGFloat(image.height) * scale).rounded()))
        return try exactly(image, size: size)
    }

    /// BGRA bytes, top row first, as a CGImage. Alpha is ignored: canvases show opaque.
    static func fromBGRA(_ data: Data, width: Int, height: Int) throws -> CGImage {
        guard let provider = CGDataProvider(data: data as CFData),
              let image = CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: width * 4,
                                  space: sRGB,
                                  bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue),
                                  provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
        else { throw CommandError("Can't wrap \(width)×\(height) pixels as an image") }
        return image
    }

    static func writePNG(_ image: CGImage, to url: URL) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        guard let destination = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil) else {
            throw CommandError("Can't write \(url.path)")
        }
        CGImageDestinationAddImage(destination, image, nil)
        guard CGImageDestinationFinalize(destination) else { throw CommandError("Can't write \(url.path)") }
    }
}
