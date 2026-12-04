import Foundation
import LayerThingEngine

/// Adding canvases, shared by the designer's menus and Claude's `canvas.spawn`.
enum BoardActions {
    /// A plain web page's size when none is given.
    static let webPageSize: [Double] = [1440, 900]
    /// Board units between a new canvas and the one beside it.
    static let gap: Double = 100

    /// A look folder from a path: absolute, `~`, or relative to the board's folder. A path to look.json
    /// means its folder.
    static func lookFolder(_ path: String, board: BoardModel) throws -> URL {
        let trimmed = path.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { throw CommandError("The look path is empty.") }
        var url = board.lookURL(trimmed)
        if url.lastPathComponent == LookFile.lookName { url = url.deletingLastPathComponent() }
        var isFolder: ObjCBool = false
        guard FileManager.default.fileExists(atPath: url.path, isDirectory: &isFolder) else {
            throw CommandError("There's no folder at \(url.path).")
        }
        guard isFolder.boolValue else { throw CommandError("\(url.path) isn't a folder. Give a look folder or its look.json.") }
        guard BoardModel.hasLook(url) else { throw CommandError("No \(LookFile.lookName) in \(url.path).") }
        return url
    }

    /// The error for a page the board doesn't have, listing the ones it does.
    static func noPage(_ wanted: String, on board: BoardModel) -> String {
        "No page \(wanted). Pages: " + board.pages.map { "\($0.id) (\($0.name))" }.joined(separator: ", ")
    }

    /// A canvas size from a preset id or a [width, height] pair (the preset wins); with neither, the look's
    /// preferred preset, else the designer's new canvas size, or for a web page, a desktop window.
    static func size(preset: String?, size: [Double]?, look: Look?) throws -> [Double] {
        if let preset {
            guard let found = SizePreset.named(preset) else {
                throw CommandError("No size preset \(preset). Presets: " + SizePreset.all.map(\.id).joined(separator: ", "))
            }
            return [found.width, found.height]
        }
        if let size {
            guard size.count == 2, size.allSatisfy({ $0.isFinite && $0 >= 1 && $0 <= 16384 }) else {
                throw CommandError("size takes [width, height] in pixels, each from 1 to 16384.")
            }
            return size.map { $0.rounded() }
        }
        if let look {
            if let preferred = look.presets?.lazy.compactMap({ SizePreset.named($0) }).first {
                return [preferred.width, preferred.height]
            }
            let chosen = AppSettings.newCanvasSize()
            return [chosen.width, chosen.height]
        }
        return webPageSize
    }

    /// Where a new canvas goes on a page: right of the canvases already there, level with the top one.
    static func nextPosition(on board: BoardModel, page id: String? = nil) -> [Double] {
        let there = board.canvases(onPage: id ?? board.pageID)
        guard !there.isEmpty else { return [0, 0] }
        let right = there.map { $0.spec.x + $0.spec.width }.max() ?? 0
        let top = there.map(\.spec.y).min() ?? 0
        return [right + gap, top]
    }

    /// Adds a look's canvas (`path`) or a web page's (`url`) to a board as one undo step. Starting dial values
    /// of the wrong type are refused before anything changes. With `select`, the canvas is selected and
    /// brought into view; Claude's canvas that isn't selected is marked as new instead.
    @discardableResult
    static func spawn(on document: BoardDocument, look path: String?, url: String?, output: String?, preset: String?,
                      size: [Double]?, position: [Double]?, dials: [String: JSONValue]?, page: String? = nil,
                      select: Bool = true, origin: EditOrigin = .designer) throws -> CanvasModel {
        let board = document.model
        let pageID: String
        if let page {
            guard let found = board.findPage(page) else { throw CommandError(noPage(page, on: board)) }
            pageID = found.id
        } else {
            pageID = board.pageID
        }
        if let position {
            guard position.count == 2, position.allSatisfy(\.isFinite) else {
                throw CommandError("position takes [x, y] in board units.")
            }
        }

        let spec: CanvasSpec
        switch (path, url) {
        case (let path?, nil):
            let folder = try lookFolder(path, board: board)
            let look: Look
            do {
                look = try LookFile.loadLook(folder: folder)
            } catch {
                throw CommandError(LookProblem.unreadable(folder, error))
            }
            guard let first = look.outputs.first else { throw CommandError("\(look.name) has no outputs.") }
            var kind = first.kind
            if let output {
                let kinds = look.outputs.map(\.kind.rawValue).joined(separator: ", ")
                guard let wanted = OutputKind(rawValue: output), look.output(wanted) != nil else {
                    throw CommandError("\(look.name) has no \(output) output. Outputs: \(kinds)")
                }
                kind = wanted
            }
            var overrides: [String: JSONValue]?
            if let dials, !dials.isEmpty {
                let unknown = dials.keys.filter { look.dial($0) == nil }.sorted()
                if !unknown.isEmpty {
                    throw CommandError("No dial \(unknown.joined(separator: ", ")) in \(look.name). Dials: "
                                       + look.dials.map(\.id).joined(separator: ", "))
                }
                try AppCommands.checkValues(dials, specs: look.dials)
                var clamped: [String: JSONValue] = [:]
                for (id, value) in dials {
                    if let dial = look.dial(id) { clamped[id] = Dials.clamp(dial, value) }
                }
                let differing = Dials.overrides(specs: look.dials, values: clamped)
                overrides = differing.isEmpty ? nil : differing
            }
            spec = CanvasSpec(id: board.nextCanvasID(), page: pageID, look: BoardModel.lookPath(folder, from: board.folder),
                              output: kind, size: try self.size(preset: preset, size: size, look: look),
                              position: position ?? nextPosition(on: board, page: pageID), dials: overrides)
        case (nil, let address?):
            let trimmed = address.trimmingCharacters(in: .whitespacesAndNewlines)
            guard let parsed = URL(string: trimmed), let scheme = parsed.scheme?.lowercased(),
                  ["http", "https", "file"].contains(scheme) else {
                throw CommandError("\(address) isn't a web address. Give an http, https or file URL.")
            }
            if let dials, !dials.isEmpty {
                throw CommandError("A web page canvas has no dials until its page declares them. Set them with dials.set once it has loaded.")
            }
            spec = CanvasSpec(id: board.nextCanvasID(), page: pageID, url: trimmed,
                              size: try self.size(preset: preset, size: size, look: nil),
                              position: position ?? nextPosition(on: board, page: pageID))
        case (nil, nil):
            throw CommandError("Give a look folder or a url.")
        default:
            throw CommandError("Give a look folder or a url, not both.")
        }

        let canvas = board.add(spec, origin: origin)
        if select {
            board.reveal(canvas.id)
        } else if origin == .claude {
            canvas.isNewFromClaude = true
        }
        return canvas
    }
}
