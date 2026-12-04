import CoreGraphics
import Foundation
import ImageIO
import Metal
import UniformTypeIdentifiers

/// Draws a look's Metal output to pixels with no app and no window, the way a Metal canvas draws it
/// (see "Metal calling convention" in docs/CONTRACT.md): the same source from `MetalSource`, the same
/// `.bgra8Unorm` target cleared to black, one full-screen triangle, `LTFrame` and `LTDials` packed the
/// same way, and the same PNG writing as `canvas.screenshot`. Inputs are the look's dial values, a
/// state to start in, and a time on the canvas clock; no input has changed, so `LTFrame.seconds`
/// equals `LTFrame.time`.
public enum Render {
    /// What to draw. `dials` holds only the values to change from the look's defaults.
    public struct Request: Sendable {
        public var width: Int
        public var height: Int
        public var dials: [String: JSONValue]
        /// A state id: its layer starts in that state instead of its initial one.
        public var state: String?
        /// Seconds on the canvas clock. Nil means 0 when `state` is given, else the moment the look comes to rest.
        public var time: Double?

        public init(width: Int, height: Int, dials: [String: JSONValue] = [:], state: String? = nil, time: Double? = nil) {
            self.width = width
            self.height = height
            self.dials = dials
            self.state = state
            self.time = time
        }
    }

    /// Pixels as the GPU wrote them: BGRA, 8 bits each, top row first, alpha ignored.
    public struct Picture: Hashable, Sendable {
        public var width: Int
        public var height: Int
        public var bgra: Data

        /// Blue, green, red at a pixel, 0-255.
        public func pixel(_ x: Int, _ y: Int) -> (b: UInt8, g: UInt8, r: UInt8) {
            let i = (y * width + x) * 4
            return (bgra[i], bgra[i + 1], bgra[i + 2])
        }
    }

    /// The largest side a Metal texture can have on Apple GPUs.
    public static let maxSide = 16384
    /// How far `restTime` looks ahead, in seconds, and in what steps.
    static let restSearch = (limit: 60.0, step: 0.05)

    // MARK: - Values

    /// The dial values the renderer gets: defaults, then `request.dials`, then the look's states at the
    /// request's time. Refuses dial ids the look doesn't have and values of the wrong type.
    public static func values(look: Look, request: Request) throws -> (values: [String: JSONValue], time: Double) {
        for (id, value) in request.dials.sorted(by: { $0.key < $1.key }) {
            guard let spec = look.dial(id) else {
                throw CommandError("\(look.name) has no dial \"\(id)\". Its dials: \(look.dials.map(\.id).joined(separator: ", ")).")
            }
            if let problem = Dials.check(spec, value) { throw CommandError(problem + ".") }
        }
        let base = Dials.resolved(specs: look.dials, overrides: request.dials)
        let (started, inputs) = try starting(look, in: request.state)
        let time = request.time ?? (request.state == nil ? restTime(look: started, inputs: inputs, base: base) : 0)
        guard time.isFinite, time >= 0 else { throw CommandError("The time must be 0 or more seconds.") }
        // A canvas with no states draws its dial values as they are, as the app does.
        guard !(look.states ?? []).isEmpty else { return (base, time) }
        let evaluated = StateMachine.values(look: started, inputs: inputs, time: time, base: base)
        return (base.merging(evaluated) { _, new in new }, time)
    }

    /// The look with `state`'s layer starting in it, and the inputs that start with it. A state on a
    /// blend layer sets the blend's input to that state's stop instead, since a blend has no clock.
    static func starting(_ look: Look, in state: String?) throws -> (Look, [String: JSONValue]) {
        guard let state else { return (look, [:]) }
        let states = look.states ?? []
        guard let spec = states.first(where: { $0.id == state }) else {
            let known = states.map(\.id)
            throw CommandError(known.isEmpty ? "\(look.name) has no states."
                               : "\(look.name) has no state \"\(state)\". Its states: \(known.joined(separator: ", ")).")
        }
        let declared = Set((look.layers ?? []).map(\.id))
        let layerID = spec.layer.flatMap { declared.contains($0) ? $0 : nil } ?? ""
        var copy = look
        if let index = look.layers?.firstIndex(where: { $0.id == layerID }) {
            let layer = look.layers![index]
            if let blend = layer.blend {
                guard let stop = blend.stops.first(where: { $0.count == 2 && $0[1].string == state }), let at = stop[0].number else {
                    throw CommandError("\(state) is on the blend layer \(layer.id), but none of its stops names it.")
                }
                return (look, [blend.input: .number(at)])
            }
            copy.layers![index].initial = state
        } else {
            // The default layer starts in its first state, so put this one first.
            var reordered = states
            reordered.insert(reordered.remove(at: states.firstIndex(of: spec)!), at: 0)
            copy.states = reordered
        }
        return (copy, [:])
    }

    /// The first moment, in steps of 0.05 s, at which no layer is mid-transition: what a canvas shows
    /// once its load animation ends. 0 for a look that is still moving after 60 s, such as a loop.
    public static func restTime(look: Look, inputs: [String: JSONValue] = [:], base: [String: JSONValue]? = nil) -> Double {
        guard !(look.states ?? []).isEmpty else { return 0 }
        var step = 0
        while Double(step) * restSearch.step <= restSearch.limit {
            let time = Double(step) * restSearch.step
            let layers = StateMachine.evaluate(look: look, inputs: inputs, time: time, base: base).layers
            if layers.values.allSatisfy({ $0.progress >= 1 }) { return time }
            step += 1
        }
        return 0
    }

    // MARK: - Drawing

    /// Draws a look folder's Metal output. `spices` is the spice drawer (the folder holding `metal/`).
    public static func look(folder: URL, spices: URL?, request: Request) throws -> Picture {
        let look = try LookFile.loadLook(folder: folder)
        guard let output = look.output(.metal) else {
            throw CommandError("\(look.name) has no Metal output; render draws Metal looks only.")
        }
        let (values, time) = try values(look: look, request: request)
        let source = try MetalSource.build(look: look, output: output, lookFolder: folder, spicesFolder: spices)
        return try draw(source: source, specs: look.dials, values: values, width: request.width, height: request.height,
                        time: time, seconds: time)
    }

    /// Compiles `source` and draws it once. `seconds` fills `LTFrame.seconds`: time since the latest input.
    public static func draw(source: String, specs: [DialSpec], values: [String: JSONValue], width: Int, height: Int,
                            time: Double, seconds: Double) throws -> Picture {
        guard (1...maxSide).contains(width), (1...maxSide).contains(height) else {
            throw CommandError("The size must be 1 to \(maxSide) pixels each way, not \(width)x\(height).")
        }
        guard let device = MTLCreateSystemDefaultDevice(), let queue = device.makeCommandQueue() else {
            throw CommandError("No Metal GPU to draw on.")
        }
        let pipeline = try compile(source, on: device)

        let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: width, height: height, mipmapped: false)
        descriptor.usage = [.renderTarget]
        descriptor.storageMode = .shared
        guard let texture = device.makeTexture(descriptor: descriptor), let buffer = queue.makeCommandBuffer() else {
            throw CommandError("Can't make a \(width)x\(height) texture.")
        }
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = texture
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 1)
        pass.colorAttachments[0].storeAction = .store
        guard let encoder = buffer.makeRenderCommandEncoder(descriptor: pass) else {
            throw CommandError("Can't start drawing on the GPU.")
        }
        encoder.setRenderPipelineState(pipeline)
        // LTFrame { float2 size; float time; float seconds; }
        var frame = SIMD4<Float>(Float(width), Float(height), Float(time), Float(seconds))
        encoder.setFragmentBytes(&frame, length: MemoryLayout<SIMD4<Float>>.stride, index: 0)
        let dials = MetalSource.pack(values: values, specs: specs)
        dials.withUnsafeBytes { encoder.setFragmentBytes($0.baseAddress!, length: $0.count, index: 1) }
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
        buffer.commit()
        buffer.waitUntilCompleted()
        if let error = buffer.error { throw CommandError("The GPU failed drawing: \(error.localizedDescription)") }

        var data = Data(count: width * height * 4)
        data.withUnsafeMutableBytes { bytes in
            texture.getBytes(bytes.baseAddress!, bytesPerRow: width * 4, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
        }
        return Picture(width: width, height: height, bgra: data)
    }

    /// The pipeline for `lt_vertex` and `look_main`. Compiler output comes back as is: MetalSource's
    /// `#line` marks already name the look or spice file and its line.
    static func compile(_ source: String, on device: any MTLDevice) throws -> any MTLRenderPipelineState {
        let library: any MTLLibrary
        do {
            library = try device.makeLibrary(source: source, options: MTLCompileOptions())
        } catch {
            var text = (error as NSError).localizedDescription
            if text.hasPrefix("Compilation failed:") { text = String(text.dropFirst("Compilation failed:".count)) }
            throw CommandError(text.trimmingCharacters(in: .whitespacesAndNewlines))
        }
        guard let vertex = library.makeFunction(name: "lt_vertex") else { throw CommandError("No lt_vertex function.") }
        guard let fragment = library.makeFunction(name: "look_main") else {
            throw CommandError("The look has no fragment function named look_main.")
        }
        let descriptor = MTLRenderPipelineDescriptor()
        descriptor.vertexFunction = vertex
        descriptor.fragmentFunction = fragment
        descriptor.colorAttachments[0].pixelFormat = .bgra8Unorm
        return try device.makeRenderPipelineState(descriptor: descriptor)
    }

    // MARK: - PNG

    static let sRGB = CGColorSpace(name: CGColorSpace.sRGB)!

    /// The picture as an opaque sRGB image, the same wrapping the app gives a Metal canvas's pixels.
    public static func image(_ picture: Picture) throws -> CGImage {
        guard let provider = CGDataProvider(data: picture.bgra as CFData),
              let image = CGImage(width: picture.width, height: picture.height, bitsPerComponent: 8, bitsPerPixel: 32,
                                  bytesPerRow: picture.width * 4, space: sRGB,
                                  bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue),
                                  provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
        else { throw CommandError("Can't wrap \(picture.width)x\(picture.height) pixels as an image.") }
        return image
    }

    /// Lossless PNG, written the way `canvas.screenshot` writes one. Makes the folder if needed.
    public static func writePNG(_ picture: Picture, to url: URL) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        guard let destination = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil) else {
            throw CommandError("Can't write \(url.path).")
        }
        CGImageDestinationAddImage(destination, try image(picture), nil)
        guard CGImageDestinationFinalize(destination) else { throw CommandError("Can't write \(url.path).") }
    }

    /// A PNG's pixels as BGRA, for comparing with a fresh picture.
    public static func readPNG(_ url: URL) throws -> Picture {
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else { throw CommandError("Can't read \(url.path).") }
        let width = image.width, height = image.height
        var data = Data(count: width * height * 4)
        let drawn = data.withUnsafeMutableBytes { bytes -> Bool in
            guard let context = CGContext(data: bytes.baseAddress, width: width, height: height, bitsPerComponent: 8,
                                          bytesPerRow: width * 4, space: sRGB,
                                          bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
            else { return false }
            context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
            return true
        }
        guard drawn else { throw CommandError("Can't read \(url.path).") }
        return Picture(width: width, height: height, bgra: data)
    }

    // MARK: - Sizes

    /// "1080x1350" (or with "×"), or a size preset id such as "4:5".
    public static func size(_ text: String) -> (width: Int, height: Int)? {
        if let preset = SizePreset.named(text) { return (Int(preset.width), Int(preset.height)) }
        let parts = text.lowercased().replacingOccurrences(of: "×", with: "x").split(separator: "x")
        guard parts.count == 2, let w = Int(parts[0]), let h = Int(parts[1]) else { return nil }
        return (w, h)
    }

    /// The look's first size preset, else 1:1.
    public static func defaultSize(for look: Look) -> (width: Int, height: Int) {
        let preset = look.presets?.lazy.compactMap(SizePreset.named).first ?? SizePreset.named("1:1")!
        return (Int(preset.width), Int(preset.height))
    }
}
