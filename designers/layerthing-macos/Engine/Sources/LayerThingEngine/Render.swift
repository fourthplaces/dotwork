import CoreGraphics
import Foundation
import ImageIO
import Metal
import UniformTypeIdentifiers

/// Drawing a Metal look offline, the way a Metal canvas draws it: the same source, a `.bgra8Unorm` target
/// cleared to black, one full-screen triangle, `LTFrame` at fragment buffer 0 and `LTDials` at 1.
public enum Render {
    /// The largest side Metal draws.
    public static let maxSide = 16384
    /// How far and how finely to look for the moment a look comes to rest.
    static let restSearch = (limit: 60.0, step: 0.05)

    /// What to draw: a size, dial values over the look's defaults, a state to start in, and a time.
    public struct Request: Hashable, Sendable {
        public var width: Int
        public var height: Int
        public var dials: [String: JSONValue]
        /// Start the state's layer in this state. Nil starts the look as it loads.
        public var state: String?
        /// Seconds on the canvas clock. Nil means 0 with a state, else the moment the look comes to rest.
        public var time: Double?

        public init(width: Int, height: Int, dials: [String: JSONValue] = [:], state: String? = nil, time: Double? = nil) {
            self.width = width
            self.height = height
            self.dials = dials
            self.state = state
            self.time = time
        }
    }

    /// Pixels in BGRA order, 8 bits a channel, top row first.
    public struct Picture: Hashable, Sendable {
        public var width: Int
        public var height: Int
        public var bgra: Data

        public init(width: Int, height: Int, bgra: Data) {
            self.width = width
            self.height = height
            self.bgra = bgra
        }

        public func pixel(_ x: Int, _ y: Int) -> (r: UInt8, g: UInt8, b: UInt8, a: UInt8) {
            let at = bgra.startIndex + (y * width + x) * 4
            return (bgra[at + 2], bgra[at + 1], bgra[at], bgra[at + 3])
        }
    }

    // MARK: - Values

    /// The dial values and clock time a request draws with. Refuses dials the look doesn't have, values
    /// of the wrong type and unknown states; clamps out-of-range numbers as a canvas does.
    public static func values(look: Look, request: Request) throws -> (values: [String: JSONValue], time: Double) {
        var specs: [String: DialSpec] = [:]
        for spec in look.dials where specs[spec.id] == nil { specs[spec.id] = spec }
        for id in request.dials.keys.sorted() {
            guard let spec = specs[id] else {
                throw CommandError("\(look.name) has no dial \"\(id)\". Its dials: \(look.dials.map(\.id).joined(separator: ", ")).")
            }
            if let problem = Dials.check(spec, request.dials[id] ?? .null) { throw CommandError(problem + ".") }
        }

        var shown = look
        var inputs: [String: JSONValue] = [:]
        if let state = request.state {
            let states = look.states ?? []
            guard !states.isEmpty else { throw CommandError("\(look.name) has no states.") }
            guard states.contains(where: { $0.id == state }) else {
                throw CommandError("\(look.name) has no state \"\(state)\". Its states: \(states.map(\.id).joined(separator: ", ")).")
            }
            shown = starting(state, in: look, inputs: &inputs)
        }
        let base = Dials.resolved(specs: look.dials, overrides: request.dials)
        let time = request.time ?? (request.state == nil ? restTime(look: shown, inputs: inputs, base: base) : 0)
        return (StateMachine.values(look: shown, inputs: inputs, time: time, base: base), time)
    }

    /// The look changed so that `state` is where its layer starts: a blend layer's input is set to the
    /// state's stop; a clock layer starts in it.
    static func starting(_ stateID: String, in look: Look, inputs: inout [String: JSONValue]) -> Look {
        var look = look
        guard let state = look.states?.first(where: { $0.id == stateID }) else { return look }
        let layerID = state.layer.flatMap { $0.isEmpty ? nil : $0 }
        if let layerID {
            guard let index = look.layers?.firstIndex(where: { $0.id == layerID }), var layer = look.layers?[index] else { return look }
            if let blend = layer.blend {
                for stop in blend.stops where stop.count >= 2 && stop[1].string == stateID {
                    if let position = stop[0].number {
                        inputs[blend.input] = .number(position)
                        break
                    }
                }
            } else {
                layer.initial = stateID
                look.layers?[index] = layer
            }
        } else if var states = look.states, let index = states.firstIndex(where: { $0.id == stateID }) {
            // The default layer starts in its first state, so this one goes first.
            let moved = states.remove(at: index)
            states.insert(moved, at: 0)
            look.states = states
        }
        return look
    }

    /// The first moment, on a 0.05 s grid up to a minute, when every layer is at rest. A look that never
    /// rests (a loop) gives 0.
    public static func restTime(look: Look, inputs: [String: JSONValue] = [:], base: [String: JSONValue]? = nil) -> Double {
        let count = Int((restSearch.limit / restSearch.step).rounded())
        for index in 0...count {
            let time = Double(index) * restSearch.step
            let layers = StateMachine.evaluate(look: look, inputs: inputs, time: time, base: base).layers
            if layers.values.allSatisfy({ $0.progress >= 1 }) { return time }
        }
        return 0
    }

    // MARK: - Drawing

    /// The look's Metal output drawn at the request's size and moment.
    public static func look(folder: URL, spices: URL?, request: Request) throws -> Picture {
        let look = try LookFile.loadLook(folder: folder)
        guard let output = look.output(.metal) else {
            throw CommandError("\(look.name) has no Metal output, so it can't be drawn offline.")
        }
        let moment = try values(look: look, request: request)
        let source = try MetalSource.build(look: look, output: output, lookFolder: folder, spicesFolder: spices)
        return try draw(source: source, specs: look.dials, values: moment.values, width: request.width, height: request.height,
                        time: moment.time, seconds: moment.time)
    }

    /// `LTFrame` as Metal lays it out: 16 bytes.
    struct Frame {
        var size: SIMD2<Float>
        var time: Float
        var seconds: Float
    }

    /// Compiles `source` and draws its `look_main` once.
    public static func draw(source: String, specs: [DialSpec], values: [String: JSONValue], width: Int, height: Int,
                            time: Double, seconds: Double) throws -> Picture {
        guard (1...maxSide).contains(width), (1...maxSide).contains(height) else {
            throw CommandError("The size must be 1 to \(maxSide) pixels each way, not \(width)x\(height).")
        }
        guard let device = MTLCreateSystemDefaultDevice() else {
            throw CommandError("This Mac has no Metal device, so it can't draw a Metal look.")
        }
        let library = try compile(source, on: device)
        guard let vertex = library.makeFunction(name: "lt_vertex") else {
            throw CommandError("The source has no lt_vertex function; it should come from the prelude.")
        }
        guard let fragment = library.makeFunction(name: "look_main") else {
            throw CommandError("The look has no fragment function named look_main.")
        }
        let pipelineDescriptor = MTLRenderPipelineDescriptor()
        pipelineDescriptor.vertexFunction = vertex
        pipelineDescriptor.fragmentFunction = fragment
        pipelineDescriptor.colorAttachments[0].pixelFormat = .bgra8Unorm
        let pipeline: any MTLRenderPipelineState
        do {
            pipeline = try device.makeRenderPipelineState(descriptor: pipelineDescriptor)
        } catch {
            throw CommandError("Metal couldn't build the pipeline: \(error.localizedDescription)")
        }

        let targetDescriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: width, height: height,
                                                                        mipmapped: false)
        targetDescriptor.usage = [.renderTarget]
        targetDescriptor.storageMode = device.hasUnifiedMemory ? .shared : .managed
        guard let target = device.makeTexture(descriptor: targetDescriptor),
              let queue = device.makeCommandQueue(),
              let commands = queue.makeCommandBuffer() else {
            throw CommandError("Metal couldn't make a \(width)x\(height) target to draw into.")
        }

        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = target
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 1)
        pass.colorAttachments[0].storeAction = .store
        guard let encoder = commands.makeRenderCommandEncoder(descriptor: pass) else {
            throw CommandError("Metal couldn't start drawing.")
        }
        var frame = Frame(size: SIMD2(Float(width), Float(height)), time: Float(time), seconds: Float(seconds))
        let packed = MetalSource.pack(values: values, specs: specs)
        let dialBytes = packed.count * MemoryLayout<SIMD4<Float>>.stride
        encoder.setRenderPipelineState(pipeline)
        encoder.setFragmentBytes(&frame, length: MemoryLayout<Frame>.stride, index: 0)
        if dialBytes <= 4096 {
            packed.withUnsafeBytes { encoder.setFragmentBytes($0.baseAddress!, length: $0.count, index: 1) }
        } else {
            guard let buffer = packed.withUnsafeBytes({ device.makeBuffer(bytes: $0.baseAddress!, length: $0.count) }) else {
                encoder.endEncoding()
                throw CommandError("Metal couldn't hold \(packed.count) dials.")
            }
            encoder.setFragmentBuffer(buffer, offset: 0, index: 1)
        }
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
        if target.storageMode == .managed, let blit = commands.makeBlitCommandEncoder() {
            blit.synchronize(resource: target)
            blit.endEncoding()
        }
        commands.commit()
        commands.waitUntilCompleted()
        if let error = commands.error {
            throw CommandError("The GPU couldn't draw the look: \(error.localizedDescription)")
        }

        var bytes = Data(count: width * height * 4)
        bytes.withUnsafeMutableBytes { raw in
            target.getBytes(raw.baseAddress!, bytesPerRow: width * 4, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
        }
        return Picture(width: width, height: height, bgra: bytes)
    }

    /// The library, or the compiler's messages as a plain error.
    static func compile(_ source: String, on device: any MTLDevice) throws -> any MTLLibrary {
        do {
            return try device.makeLibrary(source: source, options: nil)
        } catch {
            var message = error.localizedDescription
            let prefix = "Compilation failed:"
            if message.hasPrefix(prefix) { message = String(message.dropFirst(prefix.count)) }
            throw CommandError(message.trimmingCharacters(in: .whitespacesAndNewlines))
        }
    }

    // MARK: - PNG

    static var sRGB: CGColorSpace { CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB() }

    /// BGRA in memory: 32-bit little-endian words with the unused alpha byte first.
    static var layout: CGBitmapInfo {
        CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
    }

    /// The picture as an sRGB image; throws when its pixels don't cover its size.
    public static func image(_ picture: Picture) throws -> CGImage {
        guard picture.width > 0, picture.height > 0,
              picture.bgra.count >= picture.width * picture.height * 4,
              let provider = CGDataProvider(data: picture.bgra as CFData),
              let image = CGImage(width: picture.width, height: picture.height, bitsPerComponent: 8, bitsPerPixel: 32,
                                  bytesPerRow: picture.width * 4, space: sRGB, bitmapInfo: layout, provider: provider,
                                  decode: nil, shouldInterpolate: false, intent: .defaultIntent) else {
            throw CommandError("Couldn't make an image of \(picture.width)x\(picture.height) pixels.")
        }
        return image
    }

    /// A lossless sRGB PNG, making the folder it goes in.
    public static func writePNG(_ picture: Picture, to url: URL) throws {
        let image = try Self.image(picture)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        guard let destination = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil) else {
            throw CommandError("Couldn't write \(url.path).")
        }
        CGImageDestinationAddImage(destination, image, nil)
        guard CGImageDestinationFinalize(destination) else { throw CommandError("Couldn't write \(url.path).") }
    }

    /// Any image file, as sRGB BGRA pixels.
    public static func readPNG(_ url: URL) throws -> Picture {
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else {
            throw CommandError("Couldn't read \(url.path) as an image.")
        }
        let width = image.width, height = image.height
        var bytes = Data(count: width * height * 4)
        let drew = bytes.withUnsafeMutableBytes { raw -> Bool in
            guard let context = CGContext(data: raw.baseAddress, width: width, height: height, bitsPerComponent: 8,
                                          bytesPerRow: width * 4, space: sRGB, bitmapInfo: layout.rawValue) else { return false }
            context.interpolationQuality = .none
            context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
            return true
        }
        guard drew else { throw CommandError("Couldn't read the pixels of \(url.path).") }
        return Picture(width: width, height: height, bgra: bytes)
    }

    // MARK: - Sizes

    /// A size preset id, or pixels as `WxH` (`×` works too).
    public static func size(_ text: String) -> (width: Int, height: Int)? {
        let trimmed = text.trimmingCharacters(in: .whitespaces)
        if let preset = SizePreset.named(trimmed) { return (Int(preset.width), Int(preset.height)) }
        let parts = trimmed.split(omittingEmptySubsequences: false) { $0 == "x" || $0 == "X" || $0 == "×" }
        guard parts.count == 2, let width = Int(parts[0]), let height = Int(parts[1]), width > 0, height > 0 else { return nil }
        return (width, height)
    }

    /// The look's first size preset, else square.
    public static func defaultSize(for look: Look) -> (width: Int, height: Int) {
        for id in look.presets ?? [] {
            if let preset = SizePreset.named(id) { return (Int(preset.width), Int(preset.height)) }
        }
        return (1080, 1080)
    }
}
