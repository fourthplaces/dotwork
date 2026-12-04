import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// An MCP server over stdio: JSON-RPC 2.0, one message per line. Each command is a tool, named with
/// underscores for dots (`dials_set`). The catalog comes from the running app when it has one, so a CLI
/// older than the app still offers every command.
public final class MCPServer: Sendable {
    /// Runs one command by its wire name; throws to report a failure as the tool's result.
    public typealias Call = @Sendable (String, [String: JSONValue]) throws -> JSONValue
    /// The running app's catalog, or nil to use this build's.
    public typealias Catalog = @Sendable () -> [CommandSpec]?

    public static let protocolVersion = "2025-06-18"
    /// Versions a client may ask for and get; any other gets `protocolVersion`.
    public static let compatibleVersions: Set<String> = ["2024-11-05", "2025-03-26", "2025-06-18"]

    public static let instructions = """
    LayerThing shows looks (designs with dials) as canvases on boards. Start with app_status to see the open \
    boards and canvases, then dials_get or graph_get on a canvas to see its dials. Change a canvas with dials_set, \
    dials_roll and dials_reset, drive its states with inputs_set and inputs_trigger, and look at the result with \
    canvas_screenshot. look_check reads a look folder without the app.
    """

    public let version: String
    let catalog: Catalog
    let call: Call

    public init(version: String = "0.1", catalog: @escaping Catalog = { nil }, call: @escaping Call) {
        self.version = version
        self.catalog = catalog
        self.call = call
    }

    /// Reads messages from stdin and writes each reply to stdout, until stdin ends.
    public func serve() {
        while let line = readLine(strippingNewline: true) {
            guard let reply = reply(to: line) else { continue }
            try? FileHandle.standardOutput.write(contentsOf: Data((reply + "\n").utf8))
        }
    }

    /// The reply line for one message, or nil when it needs none (a notification, or a response).
    public func reply(to line: String) -> String? {
        let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        guard let message = try? JSONDecoder().decode(JSONValue.self, from: Data(trimmed.utf8)) else {
            return Self.encode(Self.error(id: .null, code: -32700, "Parse error: the line isn't JSON."))
        }
        guard case .object(let fields) = message else {
            return Self.encode(Self.error(id: .null, code: -32600, "Invalid request: send one JSON-RPC object per line; batches aren't supported."))
        }
        let id = fields["id"]
        guard let method = fields["method"]?.string else {
            // A response to something we sent, or a request missing its method.
            if fields["result"] != nil || fields["error"] != nil { return nil }
            guard let id else { return nil }
            return Self.encode(Self.error(id: id, code: -32600, "Invalid request: it has no method."))
        }
        guard let id else { return nil }   // notifications need no answer
        return Self.encode(handle(method, params: fields["params"], id: id))
    }

    /// The whole reply for one request.
    func handle(_ method: String, params: JSONValue?, id: JSONValue) -> JSONValue {
        switch method {
        case "initialize":
            let asked = params?["protocolVersion"]?.string
            let agreed = asked.flatMap { Self.compatibleVersions.contains($0) ? $0 : nil } ?? Self.protocolVersion
            return Self.result(id: id, [
                "protocolVersion": .string(agreed),
                "capabilities": ["tools": ["listChanged": false]],
                "serverInfo": ["name": "layerthing", "version": .string(version)],
                "instructions": .string(Self.instructions),
            ])
        case "ping":
            return Self.result(id: id, [:])
        case "tools/list":
            return Self.result(id: id, ["tools": .array((catalog() ?? CommandCatalog.all).map(Self.tool))])
        case "tools/call":
            guard case .object(let fields)? = params, let name = fields["name"]?.string else {
                return Self.error(id: id, code: -32602, "Invalid params: tools/call needs the tool's \"name\".")
            }
            var arguments: [String: JSONValue] = [:]
            switch fields["arguments"] {
            case nil, .null?: break
            case .object(let given)?: arguments = given
            default: return Self.error(id: id, code: -32602, "Invalid params: \"arguments\" must be an object.")
            }
            guard let command = command(forTool: name) else {
                return Self.error(id: id, code: -32602, "Unknown tool \"\(name)\". Tool names use underscores, like dials_set.")
            }
            return Self.result(id: id, run(command, arguments))
        default:
            return Self.error(id: id, code: -32601, "Method not found: \(method).")
        }
    }

    /// One catalog entry as an MCP tool.
    static func tool(_ spec: CommandSpec) -> JSONValue {
        var annotations: [String: JSONValue] = ["readOnlyHint": .bool(spec.readOnly == true), "openWorldHint": false]
        if spec.readOnly != true { annotations["destructiveHint"] = .bool(spec.destructive == true) }
        return [
            "name": .string(CommandCatalog.toolName(spec.name)),
            "description": .string(spec.summary),
            "inputSchema": spec.params,
            "annotations": .object(annotations),
        ]
    }

    /// The command a tool stands for: one this build knows, else one in the app's catalog.
    private func command(forTool tool: String) -> String? {
        if let known = CommandCatalog.command(forTool: tool) { return known.rawValue }
        return catalog()?.first { CommandCatalog.toolName($0.name) == tool }?.name
    }

    /// The tool's result: the command's JSON as text, with the picture itself after a screenshot. A
    /// command that fails is a result marked `isError`, so the model sees why.
    func run(_ command: String, _ arguments: [String: JSONValue]) -> JSONValue {
        do {
            let answer = try call(command, arguments)
            var content: [JSONValue] = [["type": "text", "text": .string(try Self.compactOrThrow(answer))]]
            if command == CommandName.canvasScreenshot.rawValue { content += Self.attachment(for: answer) }
            return ["content": .array(content)]
        } catch {
            return ["content": [["type": "text", "text": .string(Self.message(error))]], "isError": true]
        }
    }

    /// The screenshot as an image, or a line saying why it couldn't come along.
    static func attachment(for answer: JSONValue) -> [JSONValue] {
        guard let path = answer["path"]?.string else { return [] }
        do {
            let preview = try ScreenshotPreview.make(path: path)
            var items: [JSONValue] = [[
                "type": "image",
                "data": .string(preview.data.base64EncodedString()),
                "mimeType": .string(preview.mimeType),
            ]]
            if let note = preview.note { items.append(["type": "text", "text": .string(note)]) }
            return items
        } catch {
            var reason = message(error)
            if let first = reason.first { reason = first.lowercased() + reason.dropFirst() }
            return [["type": "text", "text": .string("Couldn't attach the screenshot: \(reason)")]]
        }
    }

    static func message(_ error: Error) -> String {
        switch error {
        case let error as CommandError: return error.message
        case let error as ControlClientError: return error.message
        default: return error.localizedDescription
        }
    }

    // MARK: - JSON-RPC

    static func result(id: JSONValue, _ value: JSONValue) -> JSONValue {
        ["jsonrpc": "2.0", "id": id, "result": value]
    }

    static func error(id: JSONValue, code: Int, _ message: String) -> JSONValue {
        ["jsonrpc": "2.0", "id": id, "error": ["code": .number(Double(code)), "message": .string(message)]]
    }

    /// One line of JSON: compact, sorted keys, slashes as they are.
    public static func encode(_ value: JSONValue) -> String {
        if let text = try? compactOrThrow(value) { return text }
        let id = value["id"] ?? .null
        let fallback = error(id: id, code: -32603, "Internal error: the reply couldn't be written as JSON.")
        return (try? compactOrThrow(fallback)) ?? #"{"error":{"code":-32603,"message":"Internal error"},"id":null,"jsonrpc":"2.0"}"#
    }

    /// One line of JSON with sorted keys; `null` if the value can't be written (a non-finite number).
    public static func compact(_ value: JSONValue) -> String {
        (try? compactOrThrow(value)) ?? "null"
    }

    /// Indented JSON with sorted keys; `null` if the value can't be written.
    public static func pretty(_ value: JSONValue) -> String {
        (try? prettyOrThrow(value)) ?? "null"
    }

    /// `compact`, saying why when the value can't be written.
    static func compactOrThrow(_ value: JSONValue) throws -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        do {
            return String(decoding: try encoder.encode(value), as: UTF8.self)
        } catch {
            throw CommandError("The result couldn't be written as JSON: \(error.localizedDescription)")
        }
    }

    /// `pretty`, saying why when the value can't be written.
    static func prettyOrThrow(_ value: JSONValue) throws -> String {
        String(decoding: try LookFile.encode(value), as: UTF8.self)
    }
}

/// A screenshot made small enough to hand to Claude: at most 2576 pixels on the long side, at most 4784
/// 28-pixel tiles, and at most 3.75 MB. A screenshot already inside the limits goes as it is.
public struct ScreenshotPreview: Sendable {
    public var data: Data
    public var mimeType: String
    /// What was changed, and where the full picture is; nil when it went as it was.
    public var note: String?

    public static let maxLongEdge = 2576
    public static let maxTokens = 4784
    public static let maxBytes = 3_750_000
    static let tile = 28

    public init(data: Data, mimeType: String, note: String?) {
        self.data = data
        self.mimeType = mimeType
        self.note = note
    }

    /// The scale that fits a picture of this size inside the edge and tile limits; 1 when it fits already.
    public static func fittingScale(width: Int, height: Int) -> Double {
        guard width > 0, height > 0 else { return 1 }
        var scale = Swift.min(1, Double(maxLongEdge) / Double(Swift.max(width, height)))
        if fits(width, height, scale) { return scale }
        let area = Double(scaled(width, scale)) * Double(scaled(height, scale))
        scale *= (Double(maxTokens * tile * tile) / area).squareRoot()
        while !fits(width, height, scale) && scale > 1e-4 { scale *= 0.995 }
        return scale
    }

    private static func fits(_ width: Int, _ height: Int, _ scale: Double) -> Bool {
        let w = scaled(width, scale), h = scaled(height, scale)
        return Swift.max(w, h) <= maxLongEdge && tiles(w, h) <= maxTokens
    }

    static func scaled(_ length: Int, _ scale: Double) -> Int {
        Swift.max(1, Int((Double(length) * scale).rounded(.down)))
    }

    static func tiles(_ width: Int, _ height: Int) -> Int {
        ((width + tile - 1) / tile) * ((height + tile - 1) / tile)
    }

    /// The preview of the image file at `path`.
    public static func make(path: String) throws -> ScreenshotPreview {
        guard let data = FileManager.default.contents(atPath: path) else {
            throw CommandError("There's no readable file at \(path).")
        }
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else {
            throw CommandError("\(path) isn't an image this Mac can read.")
        }
        let width = image.width, height = image.height
        var isPNG = false
        if let type = CGImageSourceGetType(source) { isPNG = (type as String) == UTType.png.identifier }
        var scale = fittingScale(width: width, height: height)
        if scale >= 1 && isPNG && data.count <= maxBytes {
            return ScreenshotPreview(data: data, mimeType: "image/png", note: nil)
        }

        while true {
            let w = scaled(width, scale), h = scaled(height, scale)
            let shrunk: CGImage? = scale >= 1 ? image : thumbnail(image, width: w, height: h)
            guard let picture = shrunk else { throw CommandError("Couldn't shrink \(path) for a preview.") }
            func note(_ kind: String) -> String {
                let change = scale >= 1 ? "Preview sent as \(kind)" : "Preview scaled from \(width)x\(height) to \(w)x\(h) as \(kind)"
                return "\(change) to fit Claude's image limits; the full-size picture is at \(path)."
            }
            if let png = encode(picture, type: .png, quality: nil), png.count <= maxBytes {
                return ScreenshotPreview(data: png, mimeType: "image/png", note: note("a PNG"))
            }
            for quality in [0.85, 0.7, 0.55, 0.4] {
                if let jpeg = encode(picture, type: .jpeg, quality: quality), jpeg.count <= maxBytes {
                    return ScreenshotPreview(data: jpeg, mimeType: "image/jpeg", note: note("a JPEG"))
                }
            }
            guard w > 16 || h > 16 else { throw CommandError("Couldn't make a preview of \(path) small enough to send.") }
            scale *= 0.8
        }
    }

    /// The image redrawn at a smaller size, in sRGB with no alpha.
    static func thumbnail(_ image: CGImage, width: Int, height: Int) -> CGImage? {
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                                      bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return nil }
        context.interpolationQuality = .high
        context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        return context.makeImage()
    }

    /// The image as PNG or JPEG bytes.
    static func encode(_ image: CGImage, type: UTType, quality: Double?) -> Data? {
        let output = NSMutableData()
        guard let destination = CGImageDestinationCreateWithData(output as CFMutableData, type.identifier as CFString, 1, nil) else {
            return nil
        }
        var options: [CFString: Any] = [:]
        if let quality { options[kCGImageDestinationLossyCompressionQuality] = quality }
        CGImageDestinationAddImage(destination, image, options as CFDictionary)
        guard CGImageDestinationFinalize(destination) else { return nil }
        return output as Data
    }
}
