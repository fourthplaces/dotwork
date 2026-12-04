import CoreGraphics
import Foundation
import ImageIO
import Testing
@testable import LayerThingEngine

/// Writes a synthetic PNG: flat colour, or deterministic noise that barely compresses.
func writePNG(width: Int, height: Int, noise: Bool = false, to url: URL) throws {
    let context = try #require(CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                                         space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                         bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    if noise, let pixels = context.data {
        var state: UInt64 = 0x9E3779B97F4A7C15
        let words = pixels.bindMemory(to: UInt64.self, capacity: width * height / 2)
        for i in 0..<(width * height / 2) {
            state = state &* 6364136223846793005 &+ 1442695040888963407
            words[i] = state ^ (state >> 29)
        }
    } else {
        context.setFillColor(red: 0.11, green: 0.25, blue: 0.73, alpha: 1)
        context.fill(CGRect(x: 0, y: 0, width: width, height: height))
    }
    let image = try #require(context.makeImage())
    let destination = try #require(CGImageDestinationCreateWithURL(url as CFURL, "public.png" as CFString, 1, nil))
    CGImageDestinationAddImage(destination, image, nil)
    #expect(CGImageDestinationFinalize(destination))
}

func imageSize(_ data: Data) -> (Int, Int)? {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil),
          let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
          let w = properties[kCGImagePropertyPixelWidth] as? Int, let h = properties[kCGImagePropertyPixelHeight] as? Int else { return nil }
    return (w, h)
}

/// Runs `MCPServer` against the fake handler, synchronously.
func fakeMCP(screenshot: URL? = nil, catalog: @escaping MCPServer.Catalog = { nil }) -> MCPServer {
    let handler = FakeHandler()
    return MCPServer(catalog: catalog) { command, params in
        guard let name = CommandName(rawValue: command) else { return ["ran": .string(command)] }
        var params = params
        if name == .canvasScreenshot, let screenshot { params["path"] = .string(screenshot.path) }
        let box = ResultBox()
        let done = DispatchSemaphore(value: 0)
        Task {
            do { box.value = .success(try await handler.handle(name, params: params)) } catch { box.value = .failure(error) }
            done.signal()
        }
        done.wait()
        return try box.value!.get()
    }
}

final class ResultBox: @unchecked Sendable {
    var value: Result<JSONValue, Error>?
}

func rpc(_ server: MCPServer, _ message: JSONValue) throws -> JSONValue? {
    try server.reply(to: MCPServer.encode(message)).map { try JSONDecoder().decode(JSONValue.self, from: Data($0.utf8)) }
}

@Test func mcpInitializeAndPing() throws {
    let server = fakeMCP()
    let reply = try #require(try rpc(server, ["jsonrpc": "2.0", "id": 1, "method": "initialize", "params": [
        "protocolVersion": "2025-06-18", "capabilities": [:], "clientInfo": ["name": "test", "version": "1"],
    ]]))
    #expect(reply["jsonrpc"] == "2.0")
    #expect(reply["id"] == 1)
    #expect(reply["result"]?["protocolVersion"] == "2025-06-18")
    #expect(reply["result"]?["serverInfo"]?["name"] == "layerthing")
    #expect(reply["result"]?["capabilities"]?["tools"] != nil)

    // An older version we can speak is echoed; an unknown one gets ours.
    let older = try #require(try rpc(server, ["jsonrpc": "2.0", "id": "a", "method": "initialize", "params": ["protocolVersion": "2025-03-26"]]))
    #expect(older["id"] == "a")
    #expect(older["result"]?["protocolVersion"] == "2025-03-26")
    let newer = try #require(try rpc(server, ["jsonrpc": "2.0", "id": 2, "method": "initialize", "params": ["protocolVersion": "2099-01-01"]]))
    #expect(newer["result"]?["protocolVersion"] == "2025-06-18")

    #expect(try rpc(server, ["jsonrpc": "2.0", "method": "notifications/initialized"]) == nil)
    #expect(try rpc(server, ["jsonrpc": "2.0", "method": "notifications/cancelled", "params": ["requestId": 1]]) == nil)
    #expect(try rpc(server, ["jsonrpc": "2.0", "id": 9, "result": [:]]) == nil)
    #expect(try rpc(server, ["jsonrpc": "2.0", "id": 3, "method": "ping"])?["result"] == [:])
}

@Test func mcpListsOneToolPerCommand() throws {
    let reply = try #require(try rpc(fakeMCP(), ["jsonrpc": "2.0", "id": 1, "method": "tools/list"]))
    let tools = try #require(reply["result"]?["tools"]?.array)
    #expect(tools.count == CommandName.allCases.count)
    for (tool, spec) in zip(tools, CommandCatalog.all) {
        #expect(tool["name"]?.string == spec.name.replacingOccurrences(of: ".", with: "_"))
        #expect(tool["description"]?.string == spec.summary)
        #expect(tool["inputSchema"] == spec.params)
        #expect(tool["name"]?.string?.contains(".") == false)
        #expect(tool["annotations"]?["openWorldHint"] == false)
    }
    func annotations(_ name: String) -> JSONValue? { tools.first { $0["name"]?.string == name }?["annotations"] }
    #expect(annotations("dials_get") == ["readOnlyHint": true, "openWorldHint": false])
    #expect(annotations("dials_set") == ["readOnlyHint": false, "destructiveHint": false, "openWorldHint": false])
    #expect(annotations("canvas_close") == ["readOnlyHint": false, "destructiveHint": true, "openWorldHint": false])
}

/// tools/list shows the running app's catalog, so a CLI older than the app still offers every command.
@Test func mcpListsTheAppsCatalogWhenItHasOne() throws {
    let extra = CommandSpec(name: "canvas.explode", summary: "Newer than this CLI.", params: ["type": "object"], readOnly: true)
    let server = fakeMCP(catalog: { [extra] })
    let list = try #require(try rpc(server, ["jsonrpc": "2.0", "id": 1, "method": "tools/list"]))
    #expect(list["result"]?["tools"]?.array?.compactMap { $0["name"]?.string } == ["canvas_explode"])
    let call = try #require(try rpc(server, ["jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": ["name": "canvas_explode"]]))
    #expect(call["result"]?["content"]?.array?.first?["text"] == #"{"ran":"canvas.explode"}"#)
    // Commands this CLI knows still run when the app's catalog can't be had.
    let known = try #require(try rpc(fakeMCP(), ["jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": ["name": "app_status"]]))
    #expect(known["result"]?["isError"] == nil)
}

@Test func mcpCallsTools() throws {
    let server = fakeMCP()
    let set = try #require(try rpc(server, ["jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": [
        "name": "dials_set", "arguments": ["canvas": "c1", "values": ["stripes": 30]],
    ]]))
    #expect(set["id"] == 5)
    #expect(set["result"]?["isError"] == nil)
    let content = try #require(set["result"]?["content"]?.array)
    #expect(content == [["type": "text", "text": #"{"values":{"stripes":30}}"#]])

    let failed = try #require(try rpc(server, ["jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": [
        "name": "canvas_close", "arguments": ["canvas": "c9"],
    ]]))
    #expect(failed["result"]?["isError"] == true)
    #expect(failed["result"]?["content"] == [["type": "text", "text": "No canvas c9. Canvases: c1, c2"]])

    // No arguments at all is fine.
    #expect(try rpc(server, ["jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": ["name": "app_status"]])?["result"]?["isError"] == nil)
}

@Test func mcpProtocolErrors() throws {
    let server = fakeMCP()
    func code(_ reply: JSONValue?) -> Double? { reply?["error"]?["code"]?.number }
    #expect(code(try rpc(server, ["jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": ["name": "dials.set"]])) == -32602)
    #expect(code(try rpc(server, ["jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": ["arguments": [:]]])) == -32602)
    #expect(code(try rpc(server, ["jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": ["name": "app_status", "arguments": [1]]])) == -32602)
    #expect(code(try rpc(server, ["jsonrpc": "2.0", "id": 4, "method": "resources/list"])) == -32601)
    let parse = try JSONDecoder().decode(JSONValue.self, from: Data(try #require(server.reply(to: "{not json")).utf8))
    #expect(code(parse) == -32700)
    #expect(parse["id"] == .null)
    #expect(code(try rpc(server, [1, 2])) == -32600)
    #expect(server.reply(to: "   ") == nil)
    // A request with an id and no method gets an answer; a response (result or error) doesn't.
    let noMethod = try rpc(server, ["jsonrpc": "2.0", "id": 8])
    #expect(code(noMethod) == -32600)
    #expect(noMethod?["id"] == 8)
    #expect(try rpc(server, ["jsonrpc": "2.0", "id": 9, "error": ["code": 1, "message": "x"]]) == nil)
}

@Test func mcpScreenshotCarriesTheImage() throws {
    let folder = URL(fileURLWithPath: "/tmp/lt-test-shot-\(UUID().uuidString.prefix(8))")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    let png = folder.appendingPathComponent("c1.png")
    try writePNG(width: 1080, height: 1350, to: png)

    let reply = try #require(try rpc(fakeMCP(screenshot: png), ["jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": [
        "name": "canvas_screenshot", "arguments": ["canvas": "c1"],
    ]]))
    let content = try #require(reply["result"]?["content"]?.array)
    #expect(content.count == 2)
    #expect(content[0]["type"] == "text")
    #expect(content[0]["text"]?.string?.contains(png.path) == true)
    #expect(content[1]["type"] == "image")
    #expect(content[1]["mimeType"] == "image/png")
    // Small enough to pass through untouched: the very same bytes.
    let base64 = try #require(content[1]["data"]?.string)
    let data = try #require(Data(base64Encoded: base64))
    #expect(data == FileManager.default.contents(atPath: png.path))
}

@Test func mcpScreenshotOfMissingFileSaysSo() throws {
    let reply = try #require(try rpc(fakeMCP(screenshot: URL(fileURLWithPath: "/tmp/lt-test-missing.png")), [
        "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": ["name": "canvas_screenshot", "arguments": ["canvas": "c1"]],
    ]))
    let content = try #require(reply["result"]?["content"]?.array)
    #expect(reply["result"]?["isError"] == nil)
    #expect(content.count == 2)
    #expect(content[1]["text"]?.string?.hasPrefix("Couldn't attach the screenshot: there's no readable file at") == true)
}

@Test func screenshotPreviewFitsClaudesLimits() throws {
    let folder = URL(fileURLWithPath: "/tmp/lt-test-shot-\(UUID().uuidString.prefix(8))")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }

    // The screen presets all fit as they are, including the iPhone Pro at 1179x2556. Paper at 300
    // pixels per inch is bigger, so its preview shrinks.
    let paper = ["a4", "a3", "letter", "tabloid"]
    for preset in SizePreset.all {
        let scale = ScreenshotPreview.fittingScale(width: Int(preset.width), height: Int(preset.height))
        if paper.contains(preset.id) { #expect(scale < 1, "\(preset.id)") } else { #expect(scale == 1, "\(preset.id)") }
    }
    #expect(ScreenshotPreview.fittingScale(width: 5152, height: 1000) == 0.5)

    // A big flat canvas shrinks to fit and stays PNG.
    let flat = folder.appendingPathComponent("flat.png")
    try writePNG(width: 4000, height: 3000, to: flat)
    let small = try ScreenshotPreview.make(path: flat.path)
    #expect(small.mimeType == "image/png")
    let (w, h) = try #require(imageSize(small.data))
    #expect(max(w, h) <= ScreenshotPreview.maxLongEdge)
    #expect(((w + 27) / 28) * ((h + 27) / 28) <= ScreenshotPreview.maxTokens)
    #expect(small.note?.contains("scaled from 4000x3000") == true)

    // Grain that won't compress falls back to JPEG under the byte cap.
    let grain = folder.appendingPathComponent("grain.png")
    try writePNG(width: 2000, height: 2000, noise: true, to: grain)
    #expect(try #require(FileManager.default.contents(atPath: grain.path)).count > ScreenshotPreview.maxBytes)
    let preview = try ScreenshotPreview.make(path: grain.path)
    #expect(preview.data.count <= ScreenshotPreview.maxBytes)
    #expect(preview.data.base64EncodedString().count <= 5_000_000)
    #expect(preview.mimeType == "image/jpeg")
    #expect(imageSize(preview.data) != nil)
    #expect(preview.note?.contains(grain.path) == true)

    #expect(throws: CommandError.self) { try ScreenshotPreview.make(path: folder.appendingPathComponent("nope.png").path) }
    try Data("not an image".utf8).write(to: folder.appendingPathComponent("text.png"))
    #expect(throws: CommandError.self) { try ScreenshotPreview.make(path: folder.appendingPathComponent("text.png").path) }
}
