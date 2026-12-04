import Foundation
import ImageIO

/// The protocol side of `layerthing mcp`: JSON-RPC 2.0, one message per line, with one MCP tool per
/// catalog command (`dials.set` becomes `dials_set`). The CLI feeds it lines from stdin, writes its
/// replies to stdout, and supplies `call`, which runs a command against the app, and `catalog`, which
/// asks the running app for its own catalog so a CLI older than the app still lists every tool.
public final class MCPServer: Sendable {
    public typealias Call = @Sendable (String, [String: JSONValue]) throws -> JSONValue
    /// The running app's catalog, or nil when it can't be had; the compiled one stands in.
    public typealias Catalog = @Sendable () -> [CommandSpec]?

    public static let protocolVersion = "2025-06-18"
    /// Older versions whose tool messages look the same, so a client asking for one gets it back.
    static let compatibleVersions: Set<String> = ["2024-11-05", "2025-03-26", "2025-06-18"]

    static let instructions = """
    LayerThing is a Mac app where the designer and Claude develop shader looks on canvases laid out on a board. \
    Each canvas shows a look (a folder with look.json and output code) and has dials. Use app_status or \
    board_list to find canvas ids, dials_get before dials_set, and canvas_screenshot to see the result \
    after a change. graph_get shows the look's node view; states_get, inputs_set and inputs_trigger play its states. \
    activity_list shows what the designer changed since you last looked; look_check checks a look folder before you load it.
    """

    let call: Call
    let catalog: Catalog
    let version: String

    public init(version: String = "0.1", catalog: @escaping Catalog = { nil }, call: @escaping Call) {
        self.version = version
        self.catalog = catalog
        self.call = call
    }

    /// The reply to one incoming line, without a trailing newline, or nil when none is due
    /// (notifications, and responses to requests this server never sends).
    public func reply(to line: String) -> String? {
        guard !line.trimmingCharacters(in: .whitespaces).isEmpty else { return nil }
        let reply: JSONValue?
        if let message = try? JSONDecoder().decode(JSONValue.self, from: Data(line.utf8)) {
            reply = handle(message)
        } else {
            reply = Self.error(.null, -32700, "Parse error: each line must be one JSON-RPC message.")
        }
        return reply.map(Self.encode)
    }

    func handle(_ message: JSONValue) -> JSONValue? {
        guard let fields = message.object else {
            return Self.error(.null, -32600, "Invalid request: expected a JSON-RPC object.")
        }
        guard let method = fields["method"]?.string else {
            // A response to a request this server never sends needs no answer; anything else with an id is a bad request.
            guard let id = fields["id"], fields["result"] == nil, fields["error"] == nil else { return nil }
            return Self.error(id, -32600, "Invalid request: a request needs a method.")
        }
        // No id means a notification: act on it if needed, never answer.
        guard let id = fields["id"] else { return nil }
        let params = fields["params"]?.object ?? [:]
        switch method {
        case "initialize":
            let asked = params["protocolVersion"]?.string ?? ""
            return Self.result(id, [
                "protocolVersion": .string(Self.compatibleVersions.contains(asked) ? asked : Self.protocolVersion),
                "capabilities": ["tools": ["listChanged": false]],
                "serverInfo": ["name": "layerthing", "version": .string(version)],
                "instructions": .string(Self.instructions),
            ])
        case "ping":
            return Self.result(id, [:])
        case "tools/list":
            return Self.result(id, ["tools": .array((catalog() ?? CommandCatalog.all).map(Self.tool))])
        case "tools/call":
            guard let tool = params["name"]?.string else {
                return Self.error(id, -32602, "tools/call needs a tool name.")
            }
            guard let command = CommandCatalog.command(forTool: tool)?.rawValue
                    ?? catalog()?.first(where: { CommandCatalog.toolName($0.name) == tool })?.name else {
                return Self.error(id, -32602, "Unknown tool \"\(tool)\".")
            }
            let arguments: [String: JSONValue]
            switch params["arguments"] {
            case nil, .null?: arguments = [:]
            case .object(let object)?: arguments = object
            default: return Self.error(id, -32602, "Tool arguments must be a JSON object.")
            }
            return Self.result(id, run(command, arguments))
        default:
            return Self.error(id, -32601, "Method not found: \(method)")
        }
    }

    /// One catalog entry as an MCP tool, with hints a client can use to decide what needs a confirmation.
    static func tool(_ spec: CommandSpec) -> JSONValue {
        var annotations: [String: JSONValue] = ["readOnlyHint": .bool(spec.readOnly ?? false), "openWorldHint": false]
        if spec.readOnly != true { annotations["destructiveHint"] = .bool(spec.destructive ?? false) }
        return [
            "name": .string(CommandCatalog.toolName(spec.name)),
            "description": .string(spec.summary),
            "inputSchema": spec.params,
            "annotations": .object(annotations),
        ]
    }

    /// A tool result. Command failures come back as `isError` results, so Claude reads the message.
    func run(_ command: String, _ arguments: [String: JSONValue]) -> JSONValue {
        let result: JSONValue
        do {
            result = try call(command, arguments)
        } catch {
            return ["content": [["type": "text", "text": .string(error.localizedDescription)]], "isError": true]
        }
        var content: [JSONValue] = [["type": "text", "text": .string(Self.compact(result))]]
        if command == CommandName.canvasScreenshot.rawValue, let path = result.string ?? result["path"]?.string {
            do {
                let preview = try ScreenshotPreview.make(path: path)
                if let note = preview.note { content.append(["type": "text", "text": .string(note)]) }
                content.append(["type": "image", "data": .string(preview.data.base64EncodedString()),
                                "mimeType": .string(preview.mimeType)])
            } catch {
                content.append(["type": "text", "text": .string("Couldn't attach the screenshot: \(error.localizedDescription)")])
            }
        }
        return ["content": .array(content)]
    }

    // MARK: JSON-RPC

    static func result(_ id: JSONValue, _ result: JSONValue) -> JSONValue {
        ["jsonrpc": "2.0", "id": id, "result": result]
    }

    static func error(_ id: JSONValue, _ code: Int, _ message: String) -> JSONValue {
        ["jsonrpc": "2.0", "id": id, "error": ["code": .number(Double(code)), "message": .string(message)]]
    }

    /// One line of compact JSON. Never contains a raw newline.
    static func encode(_ value: JSONValue) -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        if let data = try? encoder.encode(value) { return String(decoding: data, as: UTF8.self) }
        let fallback = error(value["id"] ?? .null, -32603, "Internal error: the reply couldn't be written as JSON.")
        return String(decoding: (try? encoder.encode(fallback)) ?? Data(), as: UTF8.self)
    }

    /// One line of JSON for a tool result's text: Claude reads it as well as the pretty form, in fewer tokens.
    public static func compact(_ value: JSONValue) -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        return (try? encoder.encode(value)).map { String(decoding: $0, as: UTF8.self) } ?? "\(value)"
    }

    public static func pretty(_ value: JSONValue) -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        return (try? encoder.encode(value)).map { String(decoding: $0, as: UTF8.self) } ?? "\(value)"
    }
}

/// The image Claude sees for `canvas.screenshot`. The file on disk stays lossless and full size;
/// the preview only shrinks when Claude's vision limits would otherwise shrink or reject it.
enum ScreenshotPreview {
    /// Claude 4.7 and later read images up to 2576 px on the long edge and 4784 visual tokens
    /// (28x28 px each); larger ones are downscaled by the API anyway.
    static let maxLongEdge = 2576
    static let maxTokens = 4784
    /// 5 MB once base64-encoded: the per-image cap on Bedrock and some Google Cloud setups
    /// (the Claude API itself allows 10 MB). Source: platform.claude.com vision docs, 2026-12-01.
    static let maxBytes = 3_750_000

    struct Preview {
        var data: Data
        var mimeType: String
        var note: String?
    }

    static func make(path: String) throws -> Preview {
        guard let data = FileManager.default.contents(atPath: path) else {
            throw CommandError("there's no readable file at \(path).")
        }
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = properties[kCGImagePropertyPixelWidth] as? Int,
              let height = properties[kCGImagePropertyPixelHeight] as? Int, width > 0, height > 0 else {
            throw CommandError("\(path) isn't an image.")
        }
        let isPNG = data.starts(with: [0x89, 0x50, 0x4E, 0x47])
        var scale = fittingScale(width: width, height: height)
        if scale == 1 && isPNG && data.count <= maxBytes {
            return Preview(data: data, mimeType: "image/png")
        }

        // Shrink to fit, as PNG while it's small enough, then as high-quality JPEG.
        var formats: [(type: String, mime: String, quality: Double?)] = [("public.png", "image/png", nil)]
        for _ in 0..<6 {
            formats.append(("public.jpeg", "image/jpeg", 0.9))
            let w = max(1, Int((Double(width) * scale).rounded())), h = max(1, Int((Double(height) * scale).rounded()))
            for format in formats {
                guard let image = thumbnail(source, longEdge: max(w, h)),
                      let encoded = encode(image, type: format.type, quality: format.quality) else { continue }
                if encoded.count <= maxBytes {
                    let kind = format.mime == "image/png" ? "PNG" : "JPEG"
                    return Preview(data: encoded, mimeType: format.mime,
                                   note: "Preview is a \(image.width)x\(image.height) \(kind), scaled from \(width)x\(height) "
                                       + "to fit Claude's image limits. The lossless full-size PNG is at \(path).")
                }
            }
            formats = []
            scale *= 0.75
        }
        throw CommandError("\(path) is too large to attach even when scaled down.")
    }

    /// The largest scale, at most 1, that keeps the image inside the long-edge and visual-token limits.
    static func fittingScale(width: Int, height: Int) -> Double {
        var scale = min(1, Double(maxLongEdge) / Double(max(width, height)))
        func tokens(_ s: Double) -> Int {
            Int((Double(width) * s / 28).rounded(.up)) * Int((Double(height) * s / 28).rounded(.up))
        }
        while tokens(scale) > maxTokens { scale *= 0.99 }
        return scale
    }

    static func thumbnail(_ source: CGImageSource, longEdge: Int) -> CGImage? {
        CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: longEdge,
        ] as CFDictionary)
    }

    static func encode(_ image: CGImage, type: String, quality: Double?) -> Data? {
        let data = NSMutableData()
        guard let destination = CGImageDestinationCreateWithData(data as CFMutableData, type as CFString, 1, nil) else { return nil }
        let options = quality.map { [kCGImageDestinationLossyCompressionQuality: $0] as CFDictionary }
        CGImageDestinationAddImage(destination, image, options)
        return CGImageDestinationFinalize(destination) ? data as Data : nil
    }
}
