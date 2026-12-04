import AppKit
import LayerThingEngine

/// Board edits shared by the menus and the command handler, so both behave the same.
enum BoardActions {
    /// Default size for a `url` canvas: a laptop browser window.
    static let webPageSize: [Double] = [1440, 900]
    /// Gap between a new canvas and the rightmost one.
    static let gap: Double = 100

    /// Resolve a look path: absolute, `~`, or relative to the board's folder. A path to look.json means its folder.
    static func lookFolder(_ path: String, board: BoardModel) throws -> URL {
        let expanded = (path as NSString).expandingTildeInPath
        var url: URL
        if expanded.hasPrefix("/") {
            url = URL(fileURLWithPath: expanded)
        } else {
            guard let folder = board.folder else {
                throw CommandError("\(board.name) isn't saved yet, so look needs an absolute path, not \(path)")
            }
            url = URL(fileURLWithPath: expanded, relativeTo: folder)
        }
        url = url.standardizedFileURL
        if url.lastPathComponent == LookFile.lookName { url.deleteLastPathComponent() }
        guard BoardModel.hasLook(url) else { throw CommandError("No look.json in \(url.path)") }
        return url
    }

    static func noPage(_ wanted: String, on board: BoardModel) -> String {
        "No page \(wanted). Pages: " + board.pages.map { "\($0.id) (\($0.name))" }.joined(separator: ", ")
    }

    static func size(preset: String?, size: [Double]?, look: Look?) throws -> [Double] {
        if let preset {
            guard let p = SizePreset.named(preset) else {
                throw CommandError("No size preset \(preset). Presets: \(SizePreset.all.map(\.id).joined(separator: ", "))")
            }
            return [p.width, p.height]
        }
        if let size {
            guard size.count == 2, size.allSatisfy({ $0 >= 1 && $0 <= 16384 }) else {
                throw CommandError("size must be [width, height] in pixels, each 1 to 16384")
            }
            return size.map { $0.rounded() }
        }
        if let id = look?.presets?.first, let p = SizePreset.named(id) { return [p.width, p.height] }
        if look == nil { return webPageSize }
        let preferred = AppSettings.newCanvasSize()
        return [preferred.width, preferred.height]
    }

    /// Right of the rightmost canvas on a page (the showing one unless named), top-aligned with it, `gap` units apart.
    static func nextPosition(on board: BoardModel, page id: String? = nil) -> [Double] {
        let page = board.canvases(onPage: id ?? board.pageID)
        guard let right = page.max(by: { $0.spec.x + $0.spec.width < $1.spec.x + $1.spec.width }) else { return [0, 0] }
        return [right.spec.x + right.spec.width + gap, right.spec.y]
    }

    /// Add a canvas showing a look's output (or a URL). With `select`, select it and bring it into view;
    /// without, leave the designer's selection and view alone and mark the canvas new (Claude's spawns).
    @discardableResult
    static func spawn(on document: BoardDocument, look path: String?, url: String?, output: String?,
                      preset: String?, size: [Double]?, position: [Double]?, dials: [String: JSONValue]?,
                      page: String? = nil, select: Bool = true, origin: EditOrigin = .designer) throws -> CanvasModel {
        let board = document.model
        var pageID: String?
        if let page {
            guard let found = board.findPage(page) else { throw CommandError(noPage(page, on: board)) }
            pageID = found.id
        }
        var spec: CanvasSpec
        let id = board.nextCanvasID()
        if let path {
            let folder = try lookFolder(path, board: board)
            let look: Look
            do { look = try LookFile.loadLook(folder: folder) } catch {
                throw CommandError("Can't read \(folder.path)/look.json: \(BoardModel.describe(error))")
            }
            // Starting values of the wrong type would be saved into the board; refuse them like dials.set does.
            if let dials { try AppCommands.checkValues(dials, specs: look.dials) }
            var kind: OutputKind?
            if let output {
                guard let k = OutputKind(rawValue: output) else {
                    throw CommandError("No output kind \(output). Kinds: \(OutputKind.allCases.map(\.rawValue).joined(separator: ", "))")
                }
                guard look.output(k) != nil else {
                    throw CommandError("\(look.name) has no \(output) output. Outputs: \(look.outputs.map(\.kind.rawValue).joined(separator: ", "))")
                }
                kind = k
            }
            guard let chosen = look.output(kind) else { throw CommandError("\(look.name) has no outputs") }
            spec = CanvasSpec(id: id, look: BoardModel.lookPath(folder, from: board.folder), output: chosen.kind,
                              size: try self.size(preset: preset, size: size, look: look), position: [0, 0])
        } else if let url {
            guard let parsed = URL(string: url), let scheme = parsed.scheme, ["http", "https", "file"].contains(scheme.lowercased()) else {
                throw CommandError("Not a web URL: \(url)")
            }
            spec = CanvasSpec(id: id, url: parsed.absoluteString, size: try self.size(preset: preset, size: size, look: nil), position: [0, 0])
        } else {
            throw CommandError("Give a look (a folder with look.json) or a url")
        }
        if let position {
            guard position.count == 2 else { throw CommandError("position must be [x, y]") }
            spec.position = position
        } else {
            spec.position = nextPosition(on: board, page: pageID)
        }
        if let dials, !dials.isEmpty { spec.dials = dials }
        spec.page = pageID
        let canvas = board.add(spec, origin: origin)
        if select {
            board.reveal(canvas.id)
        } else {
            canvas.isNewFromClaude = origin == .claude
        }
        return canvas
    }
}
