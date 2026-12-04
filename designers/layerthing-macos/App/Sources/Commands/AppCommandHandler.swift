import AppKit
import ImageIO
import LayerThingEngine
import UniformTypeIdentifiers

/// Claude's commands from the control socket. Each runs on the main actor against the open boards.
nonisolated final class AppCommandHandler: CommandHandling {
    init() {}

    func handle(_ command: CommandName, params: [String: JSONValue]) async throws -> JSONValue {
        try await AppCommands.run(command, AppCommands.Params(params))
    }
}

/// The commands in docs/CONTRACT.md ("Commands"), and the rules they share with the app's own UI.
enum AppCommands {
    static func run(_ command: CommandName, _ p: Params) async throws -> JSONValue {
        switch command {
        case .appStatus:
            return status()
        case .appCommands:
            return ["commands": try json(CommandCatalog.all)]
        case .boardOpen:
            return try await openBoard(p)
        case .boardSave:
            let document = try board(p)
            let url = try document.saveNow()
            return ["board": .string(name(of: document)), "path": .string(url.path)]
        case .boardList:
            let document = try board(p)
            return summary(document)
        case .pageList:
            let document = try board(p)
            let model = document.model
            return ["board": .string(name(of: document)), "showing": .string(model.pageID), "pages": pages(model)]
        case .pageAdd:
            let document = try board(p)
            let model = document.model
            let page = model.addPage(name: p.string("name"), show: p.bool("show") ?? false, origin: .claude)
            return ["board": .string(name(of: document)), "page": .string(page.id), "name": .string(page.name),
                    "showing": .string(model.pageID)]
        case .pageShow:
            let (document, page) = try self.page(p)
            document.model.showPage(page.id)
            return ["board": .string(name(of: document)), "showing": .string(document.model.pageID)]
        case .pageRename:
            let (document, page) = try self.page(p)
            let wanted = try p.required("name").trimmingCharacters(in: .whitespacesAndNewlines)
            guard !wanted.isEmpty else { throw CommandError("A page needs a name that isn't blank.") }
            document.model.renamePage(page.id, to: wanted, origin: .claude)
            return ["board": .string(name(of: document)), "page": .string(page.id),
                    "name": .string(document.model.page(page.id)?.name ?? wanted)]
        case .canvasSpawn:
            return try await spawn(p)
        case .canvasClose:
            let (document, canvas) = try self.canvas(p)
            try canvas.checkNotMoving()
            document.model.remove(canvas.id, origin: .claude)
            return ["board": .string(name(of: document)), "closed": .string(canvas.id)]
        case .canvasMove:
            return try move(p)
        case .canvasResize:
            let (document, canvas) = try self.canvas(p)
            try canvas.checkNotMoving()
            let preset = p.string("preset")
            let size = try p.numbers("size")
            guard preset != nil || size != nil else { throw CommandError("Give preset or size.") }
            canvas.resize(to: try BoardActions.size(preset: preset, size: size, look: canvas.look), origin: .claude)
            return ["board": .string(name(of: document)), "canvas": .string(canvas.id), "size": numbers(canvas.spec.size)]
        case .canvasSelect:
            let (document, canvas) = try self.canvas(p)
            document.model.reveal(canvas.id)
            return ["board": .string(name(of: document)), "selected": .string(canvas.id)]
        case .canvasScreenshot:
            return try await screenshot(p)
        case .canvasReload:
            let (document, canvas) = try self.canvas(p)
            // A Metal canvas stays "ready" while it recompiles, so mark it loading: the reply and the wait
            // then say when the new build is done. Only with a host, which always settles it.
            if canvas.host != nil { canvas.status = .loading }
            canvas.requestReload()
            await settle(canvas, wait: (p.bool("wait") ?? false) && document.model.isShowing(canvas))
            var fields = statusFields(canvas)
            fields["board"] = .string(name(of: document))
            fields["canvas"] = .string(canvas.id)
            return .object(fields)
        case .canvasLogs:
            let (document, canvas) = try self.canvas(p)
            let limit = try p.int("limit") ?? 50
            guard limit >= 1 else { throw CommandError("limit takes a whole number from 1.") }
            var result = logs(canvas, level: p.string("level"), limit: limit).object ?? [:]
            result["board"] = .string(name(of: document))
            result["canvas"] = .string(canvas.id)
            return .object(result)
        case .dialsGet:
            return try dialsGet(p)
        case .dialsSet:
            return try dialsSet(p)
        case .dialsRoll:
            let (document, canvas) = try self.canvas(p)
            let named = try p.requiredStrings("dials", optional: true)
            try checkDialIDs(named ?? [], on: canvas)
            let plan = rollPlan(canvas, named: named)
            canvas.roll(plan.ids, origin: .claude)
            var result: [String: JSONValue] = ["board": .string(name(of: document)), "canvas": .string(canvas.id),
                                               "values": .object(canvas.values)]
            if !plan.skipped.isEmpty { result["skipped"] = .object(plan.skipped.mapValues { .string($0) }) }
            return .object(result)
        case .dialsReset:
            let (document, canvas) = try self.canvas(p)
            let named = try p.requiredStrings("dials", optional: true)
            try checkDialIDs(named ?? [], on: canvas)
            let plan = resetPlan(canvas, named: named)
            canvas.reset(plan.ids, origin: .claude)
            var result: [String: JSONValue] = ["board": .string(name(of: document)), "canvas": .string(canvas.id),
                                               "values": .object(canvas.values)]
            if !plan.skipped.isEmpty { result["skipped"] = .object(plan.skipped.mapValues { .string($0) }) }
            return .object(result)
        case .dialsLock:
            let (document, canvas) = try self.canvas(p)
            let ids = try p.requiredStrings("dials", optional: false) ?? []
            guard let lock = p.bool("locked") else { throw CommandError("locked takes true or false.") }
            try checkDialIDs(ids, on: canvas)
            let name = EditOrigin.claude.undoName(lock ? "Lock Dials" : "Unlock Dials")
            inOneStep(canvas.undoManager, name: ids.count > 1 ? name : nil) {
                for id in canvas.orderedIDs(ids) { canvas.setLock(id, lock, origin: .claude) }
            }
            return ["board": .string(self.name(of: document)), "canvas": .string(canvas.id),
                    "locked": .array(canvas.orderedIDs(Array(canvas.locked)).map { .string($0) })]
        case .graphGet:
            let (document, canvas) = try self.canvas(p)
            var result = try graph(canvas).object ?? [:]
            result["board"] = .string(name(of: document))
            result["canvas"] = .string(canvas.id)
            return .object(result)
        case .statesGet:
            let (document, canvas) = try self.canvas(p)
            canvas.refreshRendered()
            var result = try states(canvas).object ?? [:]
            result["board"] = .string(name(of: document))
            result["canvas"] = .string(canvas.id)
            return .object(result)
        case .inputsSet:
            let (document, canvas) = try self.canvas(p)
            guard let values = p.object("values"), !values.isEmpty else {
                throw CommandError("values takes an object of input values by id, like {\"values\": {\"scroll\": 0.5}}.")
            }
            try canvas.checkInputs(values)
            canvas.setInputs(values)
            return ["board": .string(name(of: document)), "canvas": .string(canvas.id),
                    "inputs": .object(canvas.inputValues), "layers": layers(canvas)]
        case .inputsTrigger:
            let (document, canvas) = try self.canvas(p)
            let input = try p.required("input")
            try canvas.checkTrigger(input)
            let fired = canvas.trigger(input)
            return ["board": .string(name(of: document)), "canvas": .string(canvas.id), "fired": .bool(fired),
                    "layers": layers(canvas)]
        case .activityList:
            let document = try board(p)
            var result = try activity(document.model, since: p.string("since")).object ?? [:]
            result["board"] = .string(name(of: document))
            return .object(result)
        case .lookCheck:
            return LookCheck.run(folder: try p.path("path", relativeTo: nil))
        }
    }

    // MARK: - Rules shared with the UI and the tests

    /// Refuses values of the wrong type for their dial, naming every problem in dial order; nothing changes.
    /// Ids without a spec are left to the caller.
    static func checkValues(_ values: [String: JSONValue], specs: [DialSpec]) throws {
        var problems: [String] = []
        for spec in specs {
            if let value = values[spec.id], let problem = Dials.check(spec, value) { problems.append(problem) }
        }
        if !problems.isEmpty { throw CommandError(problems.joined(separator: "; ") + ". Nothing was changed.") }
    }

    /// What a roll covers and what it leaves out. With no names: live, visible dials that aren't locked, held
    /// or driven (those three are listed as skipped). Named: everything named but locked and held dials.
    static func rollPlan(_ canvas: CanvasModel, named: [String]?) -> (ids: [String], skipped: [String: String]) {
        var ids: [String] = []
        var skipped: [String: String] = [:]
        if let named {
            for id in canvas.orderedIDs(named) where canvas.spec(for: id) != nil {
                if canvas.locked.contains(id) {
                    skipped[id] = "locked"
                } else if canvas.isHeld(id) {
                    skipped[id] = "held"
                } else {
                    ids.append(id)
                }
            }
        } else {
            let driven = canvas.dialDrivers
            for dial in canvas.dialSpecs where dial.hidden != true && dial.isLive {
                if canvas.locked.contains(dial.id) {
                    skipped[dial.id] = "locked"
                } else if canvas.isHeld(dial.id) {
                    skipped[dial.id] = "held"
                } else if driven[dial.id] != nil {
                    skipped[dial.id] = "driven"
                } else {
                    ids.append(dial.id)
                }
            }
        }
        return (ids, skipped)
    }

    /// What a reset covers. With no names: every dial but locked and held ones. Named: everything named but
    /// held dials.
    static func resetPlan(_ canvas: CanvasModel, named: [String]?) -> (ids: [String], skipped: [String: String]) {
        var ids: [String] = []
        var skipped: [String: String] = [:]
        if let named {
            for id in canvas.orderedIDs(named) where canvas.spec(for: id) != nil {
                if canvas.isHeld(id) { skipped[id] = "held" } else { ids.append(id) }
            }
        } else {
            for dial in canvas.dialSpecs {
                if canvas.locked.contains(dial.id) {
                    skipped[dial.id] = "locked"
                } else if canvas.isHeld(dial.id) {
                    skipped[dial.id] = "held"
                } else {
                    ids.append(dial.id)
                }
            }
        }
        return (ids, skipped)
    }

    private static let timeFormat: ISO8601DateFormatter = {
        let format = ISO8601DateFormatter()
        format.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return format
    }()

    /// A moment as the protocol writes it: ISO 8601 with milliseconds, in UTC.
    static func time(_ date: Date) -> String { timeFormat.string(from: date) }

    /// A canvas's log, oldest first: the newest `limit` lines, of one level when `level` is given.
    static func logs(_ canvas: CanvasModel, level: String?, limit: Int) -> JSONValue {
        let wanted = level?.lowercased()
        let lines = canvas.logs.filter { wanted == nil || $0.level.lowercased() == wanted }.suffix(max(0, limit))
        return ["lines": .array(lines.map { line in
            ["time": .string(time(line.date)), "level": .string(line.level), "text": .string(line.text), "from": "page"]
        })]
    }

    /// Activity entries oldest first, only those newer than `since`, and the cursor to pass next time.
    static func activity(_ model: BoardModel, since: String?) throws -> JSONValue {
        var cursor: Int?
        if let since {
            guard let number = Int(since.trimmingCharacters(in: .whitespaces)), number >= 0 else {
                throw CommandError("since takes the cursor an earlier activity.list gave, such as \"12\".")
            }
            cursor = number
        }
        let (entries, next) = model.activityEntries(since: cursor)
        return [
            "entries": .array(entries.map { entry -> JSONValue in
                var fields: [String: JSONValue] = [
                    "id": .string(entry.id.uuidString),
                    "time": .string(time(entry.date)),
                    "canvas": .string(entry.canvasID),
                    "kind": .string(entry.kind.rawValue),
                    "summary": .string(entry.summary),
                ]
                if let origin = entry.origin { fields["who"] = .string(origin.word) }
                return .object(fields)
            }),
            "cursor": .string(String(next)),
        ]
    }

    // MARK: - Screenshots

    /// Where screenshots go when Claude names no path.
    static var screenshotsFolder: URL {
        ControlPaths.supportDirectory.appendingPathComponent("screenshots", isDirectory: true)
    }

    /// Why a screenshot can't be written at a path, or nil. It must end in .png, and may only replace a PNG.
    static func screenshotProblem(_ url: URL) -> String? {
        guard url.pathExtension.lowercased() == "png" else { return "\(url.path) doesn't end in .png." }
        var isFolder: ObjCBool = false
        if FileManager.default.fileExists(atPath: url.path, isDirectory: &isFolder) {
            if isFolder.boolValue { return "\(url.path) is a folder." }
            guard let handle = try? FileHandle(forReadingFrom: url) else { return "\(url.path) can't be read, so it isn't replaced." }
            defer { try? handle.close() }
            let head = (try? handle.read(upToCount: 8)) ?? Data()
            if head != Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
                return "\(url.path) isn't a PNG, so it isn't replaced."
            }
            return nil
        }
        let parent = url.deletingLastPathComponent()
        if !FileManager.default.fileExists(atPath: parent.path, isDirectory: &isFolder) || !isFolder.boolValue {
            return "There's no folder \(parent.path)."
        }
        return nil
    }

    /// Keeps the newest `keep` of the app's own screenshots for one canvas: files named `prefix` then a
    /// `YYYYMMDD-HHMMSS-mmm` stamp and `.png`. Anything else in the folder stays.
    static func pruneScreenshots(in folder: URL, prefix: String, keep: Int) {
        guard let names = try? FileManager.default.contentsOfDirectory(atPath: folder.path) else { return }
        let ours = names.filter { isStamped($0, prefix: prefix) }.sorted()
        guard ours.count > keep else { return }
        for name in ours.dropLast(max(0, keep)) {
            try? FileManager.default.removeItem(at: folder.appendingPathComponent(name))
        }
    }

    private static func isStamped(_ name: String, prefix: String) -> Bool {
        guard name.hasPrefix(prefix), name.hasSuffix(".png") else { return false }
        let stamp = Array(name.dropFirst(prefix.count).dropLast(4))
        guard stamp.count == 19 else { return false }
        for (index, character) in stamp.enumerated() {
            if index == 8 || index == 15 {
                guard character == "-" else { return false }
            } else {
                guard character.isASCII, character.isNumber else { return false }
            }
        }
        return true
    }

    private static let stampFormat: DateFormatter = {
        let format = DateFormatter()
        format.locale = Locale(identifier: "en_US_POSIX")
        format.dateFormat = "yyyyMMdd-HHmmss-SSS"
        return format
    }()

    private static func screenshot(_ p: Params) async throws -> JSONValue {
        let (document, canvas) = try self.canvas(p)
        let destination: URL
        var prune: (folder: URL, prefix: String)?
        if p.string("path") != nil {
            destination = try p.path("path", relativeTo: document.model.folder)
            if let problem = screenshotProblem(destination) { throw CommandError(problem) }
        } else {
            let folder = screenshotsFolder
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let prefix = "\(name(of: document))-\(canvas.id)-"
            destination = folder.appendingPathComponent(prefix + stampFormat.string(from: Date()) + ".png")
            prune = (folder, prefix)
        }
        guard let board = document.boardViewController else {
            throw CommandError("\(name(of: document)) has no window, so its canvases can't be captured.")
        }
        let image = try await board.snapshot(canvas.id)
        // Checked again after waiting for the frame, in case a file appeared there meanwhile.
        if prune == nil, let problem = screenshotProblem(destination) { throw CommandError(problem) }
        try writePNG(image, to: destination)
        if let prune { pruneScreenshots(in: prune.folder, prefix: prune.prefix, keep: 20) }
        var result: [String: JSONValue] = [
            "board": .string(name(of: document)), "canvas": .string(canvas.id), "path": .string(destination.path),
            "width": .number(Double(image.width)), "height": .number(Double(image.height)),
        ]
        if case .failed(let message) = canvas.status {
            result["warning"] = .string("The canvas has an error, so this is its last good frame: \(message)")
        }
        return .object(result)
    }

    private static func writePNG(_ image: CGImage, to url: URL) throws {
        guard let output = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil) else {
            throw CommandError("Can't write \(url.path).")
        }
        CGImageDestinationAddImage(output, image, nil)
        guard CGImageDestinationFinalize(output) else { throw CommandError("Can't write \(url.path).") }
    }

    // MARK: - Waiting and describing

    /// With `wait`, returns once the canvas is ready or failed, or after 10 seconds.
    static func settle(_ canvas: CanvasModel, wait: Bool) async {
        guard wait else { return }
        let deadline = ContinuousClock.now + .seconds(10)
        while canvas.status == .loading && ContinuousClock.now < deadline {
            try? await Task.sleep(for: .milliseconds(50))
        }
    }

    /// `status`, and `error` when it failed.
    static func statusFields(_ canvas: CanvasModel) -> [String: JSONValue] {
        switch canvas.status {
        case .loading: return ["status": "loading"]
        case .ready: return ["status": "ready"]
        case .failed(let message): return ["status": "failed", "error": .string(message)]
        }
    }

    /// Any Codable value as JSON.
    static func json(_ value: some Encodable) throws -> JSONValue {
        try JSONDecoder().decode(JSONValue.self, from: JSONEncoder().encode(value))
    }

    private static func numbers(_ list: [Double]) -> JSONValue { .array(list.map { .number($0) }) }

    /// A dial's spec with its base value, what shows, and whether it's locked, held, waiting or driven.
    static func dial(_ spec: DialSpec, on canvas: CanvasModel, driven: [String: String]) throws -> JSONValue {
        var fields = try json(spec).object ?? [:]
        fields["value"] = canvas.values[spec.id] ?? Dials.clamp(spec, spec.default)
        if let rendered = canvas.renderedValues[spec.id], rendered != fields["value"] { fields["rendered"] = rendered }
        fields["locked"] = .bool(canvas.locked.contains(spec.id))
        if canvas.isHeld(spec.id) { fields["held"] = true }
        if canvas.isWaiting(spec.id) { fields["waiting"] = true }
        if let layer = driven[spec.id] { fields["driven"] = .string(layer) }
        return .object(fields)
    }

    private static func drivenLayers(_ canvas: CanvasModel) -> [String: String] {
        canvas.dialDrivers.mapValues(\.layer)
    }

    /// The canvas's node view: nodes with their dials' specs and values, and the wires.
    static func graph(_ canvas: CanvasModel) throws -> JSONValue {
        let view = canvas.viewGraph
        let driven = drivenLayers(canvas)
        var nodes: [JSONValue] = []
        for node in view.nodes {
            var fields = try json(node).object ?? [:]
            var dials: [JSONValue] = []
            for id in node.dials {
                if let spec = canvas.spec(for: id) { dials.append(try dial(spec, on: canvas, driven: driven)) }
            }
            fields["dials"] = .array(dials)
            nodes.append(.object(fields))
        }
        return ["nodes": .array(nodes), "wires": try json(view.wires), "fromFile": .bool(canvas.graph != nil),
                "source": .string(canvas.graph == nil ? "fallback" : "graph.json")]
    }

    /// Each layer's state and progress ("" is the default layer).
    static func layers(_ canvas: CanvasModel) -> JSONValue {
        let declared = (canvas.look?.layers ?? []).map(\.id)
        let order = declared.filter { canvas.layerStatus[$0] != nil }
            + canvas.layerStatus.keys.filter { !declared.contains($0) }.sorted()
        let blends = canvas.blendPositions
        let owned = canvas.stateOwnedDials
        return .array(order.compactMap { id -> JSONValue? in
            guard let status = canvas.layerStatus[id] else { return nil }
            // The default layer with no states of its own isn't a layer the look declares; leave it out.
            if id.isEmpty && status.state == nil { return nil }
            let label = canvas.look?.layers?.first(where: { $0.id == id })?.displayLabel ?? LabelText.fromID(id)
            var fields: [String: JSONValue] = [
                "id": .string(id),
                "layer": .string(id),
                "name": .string(id.isEmpty ? "Default" : label),
                "state": status.state.map { .string($0) } ?? .null,
                "progress": .number((status.progress * 1000).rounded() / 1000),
                "dials": .array(owned.filter { $0.value == id }.keys.sorted().map { .string($0) }),
            ]
            if let position = blends[id] { fields["blend"] = .number(position) }
            return .object(fields)
        })
    }

    /// Inputs with their values, the states, transitions and layers, and each layer's status now.
    static func states(_ canvas: CanvasModel) throws -> JSONValue {
        let look = canvas.look
        var inputs: [JSONValue] = []
        for input in look?.inputs ?? [] {
            var fields = try json(input).object ?? [:]
            if let value = canvas.inputValues[input.id] { fields["value"] = value }
            inputs.append(.object(fields))
        }
        return [
            "inputs": .array(inputs),
            "states": try json(look?.states ?? []),
            "transitions": try json(look?.transitions ?? []),
            "layerSpecs": try json(look?.layers ?? []),
            "layers": layers(canvas),
            "transitioning": .bool(canvas.isTransitioning),
            "moving": .bool(canvas.isTransitioning),
            "time": .number((canvas.canvasTime() * 1000).rounded() / 1000),
        ]
    }

    // MARK: - Boards, pages and canvases

    static var boards: [BoardDocument] {
        NSDocumentController.shared.documents.compactMap { $0 as? BoardDocument }
    }

    /// A board's name as `app.status` lists it: its file name without the extension, or "Untitled".
    static func name(of document: BoardDocument) -> String {
        if let url = document.fileURL { return url.deletingPathExtension().lastPathComponent }
        return document.displayName ?? "Untitled"
    }

    /// The board a command is about: named by `board` (name, file name or path), else the only one open.
    static func board(_ p: Params, openNewIfNone: Bool = false) throws -> BoardDocument {
        let open = boards
        if let wanted = p.string("board"), !wanted.trimmingCharacters(in: .whitespaces).isEmpty {
            if let found = match(wanted, in: open) { return found }
            if open.isEmpty { throw CommandError("No board \(wanted): no boards are open. Open one with board.open.") }
            throw CommandError("No board \(wanted). Boards: \(listed(open))")
        }
        if open.count == 1 { return open[0] }
        if open.isEmpty {
            if openNewIfNone {
                let made = try NSDocumentController.shared.openUntitledDocumentAndDisplay(true)
                if let document = made as? BoardDocument { return document }
            }
            throw CommandError("No boards are open. Open one with board.open.")
        }
        throw CommandError("\(open.count) boards are open; say which with board. Boards: \(listed(open))")
    }

    private static func listed(_ documents: [BoardDocument]) -> String {
        documents.map { name(of: $0) }.joined(separator: ", ")
    }

    private static func match(_ wanted: String, in documents: [BoardDocument]) -> BoardDocument? {
        let text = wanted.trimmingCharacters(in: .whitespacesAndNewlines)
        let expanded = (text as NSString).expandingTildeInPath
        if expanded.hasPrefix("/") {
            let path = BoardModel.real(URL(fileURLWithPath: expanded)).path
            if let found = documents.first(where: { $0.fileURL.map { BoardModel.real($0).path } == path }) { return found }
        }
        return documents.first { name(of: $0) == text }
            ?? documents.first { $0.fileURL?.lastPathComponent == text }
            ?? documents.first { name(of: $0).compare(text, options: [.caseInsensitive]) == .orderedSame }
            ?? documents.first { $0.fileURL?.lastPathComponent.compare(text, options: [.caseInsensitive]) == .orderedSame }
    }

    /// The canvas a command names, on its board. A canvas that matches nothing is an error listing the ids.
    static func canvas(_ p: Params) throws -> (BoardDocument, CanvasModel) {
        let document = try board(p)
        let id = try p.required("canvas")
        guard let canvas = document.model.canvas(id) else {
            let ids = document.model.canvases.map(\.id)
            if ids.isEmpty { throw CommandError("No canvas \(id). \(name(of: document)) has no canvases.") }
            throw CommandError("No canvas \(id). Canvases: \(ids.joined(separator: ", "))")
        }
        return (document, canvas)
    }

    /// The page a command names, by id or name.
    static func page(_ p: Params) throws -> (BoardDocument, PageSpec) {
        let document = try board(p)
        let wanted = try p.required("page")
        guard let page = document.model.findPage(wanted) else {
            throw CommandError(BoardActions.noPage(wanted, on: document.model))
        }
        return (document, page)
    }

    /// Each page: id, name, how many canvases, whether it's showing.
    static func pages(_ model: BoardModel) -> JSONValue {
        .array(model.pages.map { page in
            ["id": .string(page.id), "name": .string(page.name),
             "canvases": .number(Double(model.canvases(onPage: page.id).count)), "showing": .bool(page.id == model.pageID)]
        })
    }

    /// A board's pages and canvases.
    static func summary(_ document: BoardDocument) -> JSONValue {
        let model = document.model
        return [
            "board": .string(name(of: document)),
            "path": document.fileURL.map { .string($0.path) } ?? .null,
            "selected": model.selectedID.map { .string($0) } ?? .null,
            "showing": .string(model.pageID),
            "pages": pages(model),
            "canvases": .array(model.canvases.map { describe($0, selected: model.selectedID) }),
        ]
    }

    /// One canvas as `board.list` describes it.
    static func describe(_ canvas: CanvasModel, selected: String?) -> JSONValue {
        var fields: [String: JSONValue] = [
            "id": .string(canvas.id),
            "title": .string(canvas.title),
            "size": numbers(canvas.spec.size),
            "position": numbers(canvas.spec.position),
            "selected": .bool(selected == canvas.id),
        ]
        if let name = canvas.spec.name, !name.trimmingCharacters(in: .whitespaces).isEmpty { fields["name"] = .string(name) }
        // The page and look as the board file keeps them, so a listing and the saved file agree.
        if let page = canvas.spec.page { fields["page"] = .string(page) }
        if let url = canvas.spec.url {
            fields["url"] = .string(url)
        } else {
            if let look = canvas.spec.look { fields["look"] = .string(look) }
            if let folder = canvas.lookFolder { fields["folder"] = .string(folder.path) }
            if let kind = canvas.output?.kind ?? canvas.spec.output { fields["output"] = .string(kind.rawValue) }
        }
        if !canvas.warnings.isEmpty { fields["warnings"] = .array(canvas.warnings.map { .string($0) }) }
        if canvas.isNewFromClaude { fields["new"] = true }
        for (key, value) in statusFields(canvas) { fields[key] = value }
        return .object(fields)
    }

    /// What `app.status` lists for a canvas: its failure, and error lines among its last 5 log lines that
    /// came since it last loaded.
    static func errors(_ canvas: CanvasModel, board: String) -> [JSONValue] {
        var lines: [JSONValue] = []
        if case .failed(let message) = canvas.status { lines.append(.string("\(board) \(canvas.id): \(message)")) }
        let fresh = Set(canvas.errorsSinceLoad.map(\.id))
        for line in canvas.logs.suffix(5) where fresh.contains(line.id) {
            lines.append(.string("\(board) \(canvas.id) page log: \(line.text)"))
        }
        return lines
    }

    /// Open boards, their canvases with status, and errors.
    static func status() -> JSONValue {
        var errors: [JSONValue] = []
        var list: [JSONValue] = []
        for document in boards {
            let boardName = name(of: document)
            for canvas in document.model.canvases { errors += Self.errors(canvas, board: boardName) }
            var fields = summary(document).object ?? [:]
            fields["edited"] = .bool(document.isDocumentEdited)
            list.append(.object(fields))
        }
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
        return [
            "app": "LayerThing",
            "version": .string(version),
            "socket": .string((AppDelegate.socketPath ?? ControlPaths.socket).path),
            "boards": .array(list),
            "errors": .array(errors),
        ]
    }

    // MARK: - Commands with more to them

    private static func openBoard(_ p: Params) async throws -> JSONValue {
        let url = try p.path("path", relativeTo: nil)
        guard url.pathExtension.lowercased() == LookFile.boardExtension else {
            throw CommandError("\(url.path) isn't a .\(LookFile.boardExtension) board file.")
        }
        guard FileManager.default.fileExists(atPath: url.path) else { throw CommandError("There's no file at \(url.path).") }
        let path = BoardModel.real(url).path
        if let open = boards.first(where: { $0.fileURL.map { BoardModel.real($0).path } == path }) {
            return summary(open)
        }
        let (opened, _) = try await NSDocumentController.shared.openDocument(withContentsOf: url, display: true)
        guard let document = opened as? BoardDocument else { throw CommandError("\(url.path) didn't open as a board.") }
        return summary(document)
    }

    private static func spawn(_ p: Params) async throws -> JSONValue {
        // With no board open, check the look before making a board for it, so a typo doesn't leave an
        // empty Untitled board behind.
        if boards.isEmpty, p.string("board") == nil, let look = p.string("look") {
            _ = try BoardActions.lookFolder(look, board: BoardModel(board: Board(), fileURL: nil))
        }
        let document = try board(p, openNewIfNone: true)
        let model = document.model
        var pageID = model.pageID
        if let wanted = p.string("page") {
            guard let found = model.findPage(wanted) else { throw CommandError(BoardActions.noPage(wanted, on: model)) }
            pageID = found.id
        }
        // Unless told, Claude's canvas is selected only when the designer has nothing selected and it lands
        // on the page they're looking at.
        let select = p.bool("select") ?? (model.selectedID == nil && pageID == model.pageID)
        let canvas = try BoardActions.spawn(on: document, look: p.string("look"), url: p.string("url"),
                                            output: p.string("output"), preset: p.string("preset"),
                                            size: try p.numbers("size"), position: try p.numbers("position"),
                                            dials: p.object("dials"), page: p.string("page"), select: select,
                                            origin: .claude)
        // A canvas on a page that isn't showing doesn't load until the page shows.
        await settle(canvas, wait: (p.bool("wait") ?? false) && model.isShowing(canvas))
        var fields = statusFields(canvas)
        fields["board"] = .string(name(of: document))
        fields["canvas"] = .string(canvas.id)
        fields["page"] = .string(model.pageOf(canvas))
        fields["selected"] = .bool(select)
        return .object(fields)
    }

    private static func move(_ p: Params) throws -> JSONValue {
        let (document, canvas) = try self.canvas(p)
        try canvas.checkNotMoving()
        let model = document.model
        let position = try p.numbers("position")
        let wantedPage = p.string("page")
        guard position != nil || wantedPage != nil else { throw CommandError("Give position or page.") }
        if let position {
            guard position.count == 2 else { throw CommandError("position takes [x, y] in board units.") }
        }
        var target: PageSpec?
        if let wantedPage {
            guard let found = model.findPage(wantedPage) else { throw CommandError(BoardActions.noPage(wantedPage, on: model)) }
            target = found
        }
        let steps = (position != nil ? 1 : 0) + (target != nil ? 1 : 0)
        inOneStep(canvas.undoManager, name: steps > 1 ? EditOrigin.claude.undoName("Move Canvas") : nil) {
            if let target { model.move(canvas.id, toPage: target.id, origin: .claude) }
            if let position { canvas.move(to: position, origin: .claude) }
        }
        return ["board": .string(name(of: document)), "canvas": .string(canvas.id),
                "position": numbers(canvas.spec.position), "page": .string(model.pageOf(canvas))]
    }

    private static func dialsGet(_ p: Params) throws -> JSONValue {
        let (document, canvas) = try self.canvas(p)
        let driven = drivenLayers(canvas)
        var dials: [JSONValue] = []
        for spec in canvas.dialSpecs { dials.append(try dial(spec, on: canvas, driven: driven)) }
        var rendered: [String: JSONValue] = [:]
        for id in driven.keys { rendered[id] = canvas.renderedValues[id] }
        return [
            "board": .string(name(of: document)),
            "canvas": .string(canvas.id),
            "dials": .array(dials),
            "values": .object(canvas.values),
            "locked": .array(canvas.orderedIDs(Array(canvas.locked)).map { .string($0) }),
            "driven": .object(driven.mapValues { .string($0) }),
            "rendered": .object(rendered),
        ]
    }

    private static func dialsSet(_ p: Params) throws -> JSONValue {
        let (document, canvas) = try self.canvas(p)
        guard let values = p.object("values") else { throw CommandError("values takes an object of dial values by id.") }
        try checkDialIDs(Array(values.keys), on: canvas)
        try checkValues(values, specs: canvas.dialSpecs)
        let landed = canvas.set(values, origin: .claude)
        var deferred: [String: JSONValue] = [:]
        for id in values.keys where landed[id] == nil && canvas.isWaiting(id) {
            if let dial = canvas.spec(for: id), let value = values[id] { deferred[id] = Dials.clamp(dial, value) }
        }
        var driven: [String: JSONValue] = [:]
        for id in landed.keys {
            if let driver = canvas.dialDrivers[id] { driven[id] = .string(driver.layer) }
        }
        // Only what applies: dials held by the designer wait, and dials a state sets show once it lets go.
        var result: [String: JSONValue] = ["board": .string(name(of: document)), "canvas": .string(canvas.id),
                                           "values": .object(landed)]
        if !deferred.isEmpty { result["deferred"] = .object(deferred) }
        if !driven.isEmpty { result["driven"] = .object(driven) }
        return .object(result)
    }

    /// Refuses dial ids the canvas doesn't declare, listing the ones it does.
    private static func checkDialIDs(_ ids: [String], on canvas: CanvasModel) throws {
        let unknown = canvas.orderedIDs(ids).filter { canvas.spec(for: $0) == nil }
        guard !unknown.isEmpty else { return }
        let known = canvas.dialSpecs.map(\.id)
        if known.isEmpty { throw CommandError("\(canvas.id) has no dials yet.") }
        throw CommandError("No dial \(unknown.joined(separator: ", ")) on \(canvas.id). Dials: \(known.joined(separator: ", "))")
    }

    /// Runs several edits as one undo step with `name`; with no name, or inside a group already, as they are.
    private static func inOneStep(_ undo: UndoManager?, name: String?, _ body: () -> Void) {
        guard let undo, let name, undo.groupingLevel == 0 else {
            body()
            return
        }
        let byEvent = undo.groupsByEvent
        undo.groupsByEvent = false
        undo.beginUndoGrouping()
        body()
        undo.setActionName(name)
        undo.endUndoGrouping()
        undo.groupsByEvent = byEvent
    }

    // MARK: - Params

    /// A command's params, read with the types the catalog gives them.
    nonisolated struct Params: Sendable {
        let raw: [String: JSONValue]

        init(_ raw: [String: JSONValue]) { self.raw = raw }

        private func present(_ key: String) -> JSONValue? {
            guard let value = raw[key], value != .null else { return nil }
            return value
        }

        func string(_ key: String) -> String? { present(key)?.string }

        /// A string param that must be there.
        func required(_ key: String) throws -> String {
            guard let text = string(key), !text.trimmingCharacters(in: .whitespaces).isEmpty else {
                throw CommandError("\(key) is required.")
            }
            return text
        }

        func bool(_ key: String) -> Bool? { present(key)?.bool }

        /// A whole number, or nil when missing.
        func int(_ key: String) throws -> Int? {
            guard let value = present(key) else { return nil }
            guard let n = value.number, n.isFinite, n == n.rounded(), abs(n) < 1e15 else {
                throw CommandError("\(key) takes a whole number.")
            }
            return Int(n)
        }

        /// A list of strings (one string counts as a list of one); nil when missing or of another type.
        func strings(_ key: String) -> [String]? {
            guard let value = present(key) else { return nil }
            if let one = value.string { return [one] }
            guard let items = value.array else { return nil }
            let texts = items.compactMap(\.string)
            return texts.count == items.count ? texts : nil
        }

        /// A list of strings, refused when it's of another type; nil when missing and `optional`.
        func requiredStrings(_ key: String, optional: Bool) throws -> [String]? {
            guard present(key) != nil else {
                if optional { return nil }
                throw CommandError("\(key) is required.")
            }
            guard let list = strings(key) else { throw CommandError("\(key) takes a list of ids.") }
            return list
        }

        func object(_ key: String) -> [String: JSONValue]? { present(key)?.object }

        /// A list of finite numbers, or nil when missing.
        func numbers(_ key: String) throws -> [Double]? {
            guard let value = present(key) else { return nil }
            guard let items = value.array else { throw CommandError("\(key) takes a list of numbers.") }
            var list: [Double] = []
            for item in items {
                guard let n = item.number, n.isFinite else { throw CommandError("\(key) takes a list of numbers.") }
                list.append(n)
            }
            return list
        }

        /// A file path: absolute, `~`, or relative to `base` (the board's folder). With no base, a relative
        /// path is refused: the app's current folder means nothing to the caller.
        func path(_ key: String, relativeTo base: URL?) throws -> URL {
            let text = try required(key).trimmingCharacters(in: .whitespacesAndNewlines)
            let expanded = (text as NSString).expandingTildeInPath
            if expanded.hasPrefix("/") { return URL(fileURLWithPath: expanded).standardizedFileURL }
            guard let base else { throw CommandError("\(key) must be an absolute path: \(text)") }
            return base.appendingPathComponent(expanded).standardizedFileURL
        }
    }
}
