import AppKit
import CoreGraphics
import ImageIO
import LayerThingEngine
import UniformTypeIdentifiers

/// Pictures of canvases: made from raw pixels, resized, and written as PNG.
enum CanvasImage {
    private static let space = CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()

    /// The image drawn at exactly `size` pixels (a web view's snapshot comes at the screen's scale).
    static func exactly(_ image: CGImage, size: CGSize) throws -> CGImage {
        let width = max(1, Int(size.width.rounded())), height = max(1, Int(size.height.rounded()))
        if image.width == width && image.height == height { return image }
        return try redraw(image, width: width, height: height)
    }

    /// The image shrunk so its longer side is at most `maxSide` pixels, keeping its shape.
    static func scaled(_ image: CGImage, maxSide: CGFloat) throws -> CGImage {
        let longest = CGFloat(max(image.width, image.height))
        guard maxSide > 0, longest > maxSide else { return image }
        let factor = maxSide / longest
        let width = max(1, Int((CGFloat(image.width) * factor).rounded()))
        let height = max(1, Int((CGFloat(image.height) * factor).rounded()))
        return try redraw(image, width: width, height: height)
    }

    /// An opaque image from tightly packed BGRA bytes, top row first. Alpha is ignored.
    static func fromBGRA(_ data: Data, width: Int, height: Int) throws -> CGImage {
        guard width > 0, height > 0, data.count >= width * height * 4,
              let provider = CGDataProvider(data: data as CFData) else {
            throw CommandError("The canvas gave no pixels.")
        }
        let info = CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
        guard let image = CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: width * 4,
                                  space: space, bitmapInfo: info, provider: provider, decode: nil,
                                  shouldInterpolate: true, intent: .defaultIntent) else {
            throw CommandError("Couldn't make a picture of \(width) × \(height) pixels.")
        }
        return image
    }

    /// Writes the image as a PNG, making the folder if needed.
    static func writePNG(_ image: CGImage, to url: URL) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        guard let destination = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil) else {
            throw CommandError("Can't write \(url.path).")
        }
        CGImageDestinationAddImage(destination, image, nil)
        guard CGImageDestinationFinalize(destination) else { throw CommandError("Couldn't write the PNG to \(url.path).") }
    }

    private static func redraw(_ image: CGImage, width: Int, height: Int) throws -> CGImage {
        let info = CGImageAlphaInfo.premultipliedLast.rawValue
        guard let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
                                      space: space, bitmapInfo: info) else {
            throw CommandError("Couldn't make a picture of \(width) × \(height) pixels.")
        }
        context.interpolationQuality = .high
        context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        guard let result = context.makeImage() else { throw CommandError("Couldn't resize the picture.") }
        return result
    }
}
