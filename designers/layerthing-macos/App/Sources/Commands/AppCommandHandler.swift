import AppKit
import LayerThingEngine

/// Answers the control socket. The server calls `handle` from a background task; every command runs on
/// the main actor, where the boards live. See the command table in docs/CONTRACT.md.
nonisolated final class AppCommandHandler: CommandHandling {
    func handle(_ command: CommandName, params: [String: JSONValue]) async throws -> JSONValue {
        try await AppCommands.run(command, Params(params))
    }
}

enum AppCommands {
    /// Every result names its board, so Claude always knows where a command landed.
    static func run(_ command: CommandName, _ p: Params) async throws -> JSONValue {
        let (document, result) = try await perform(command, p)
        guard let document, case .object(var fields) = result else { return result }
        fields["board"] = .string(name(of: document))
        return .object(fields)
    }

    /// Edits from here are Claude's: they carry `.claude`, so undo names them and the designer's held dials wait.
    private static func perform(_ command: CommandName, _ p: Params) async throws -> (BoardDocument?, JSONValue) {
        switch command {
        case .appStatus:
            return (nil, status())

        case .appCommands:
            return (nil, ["commands": try json(CommandCatalog.all)])

        case .boardOpen:
            let path = try p.path("path", relativeTo: nil)
            let (document, _) = try await NSDocumentController.shared.openDocument(withContentsOf: path, display: true)
            guard let board = document as? BoardDocument else { throw CommandError("\(path.path) isn't a board") }
            return (board, summary(board))

        case .boardSave:
            let document = try board(p)
            guard let url = document.fileURL else {
                throw CommandError("\(name(of: document)) isn't saved yet. Save it once in LayerThing to give it a file.")
            }
            try await document.save(to: url, ofType: document.fileType ?? "cool.wizard.layerthing.board", for: .saveOperation)
            return (document, ["path": .string(url.path)])

        case .boardList:
            let document = try board(p)
            return (document, summary(document))

        case .pageList:
            let document = try board(p)
            return (document, ["showing": .string(document.model.pageID), "pages": pages(document.model)])

        case .pageAdd:
            let document = try board(p)
            let show = p.raw["show"]?.bool == true
            let page = document.model.addPage(name: p.string("name"), show: show, origin: .claude)
            return (document, ["page": .string(page.id), "name": .string(page.name), "showing": .string(document.model.pageID)])

        case .pageShow:
            let (document, page) = try self.page(p)
            document.model.showPage(page.id)
            return (document, ["showing": .string(page.id), "name": .string(page.name)])

        case .pageRename:
            let (document, page) = try self.page(p)
            guard let name = p.string("name") else { throw CommandError("Give a name") }
            document.model.renamePage(page.id, to: name, origin: .claude)
            return (document, ["page": .string(page.id), "name": .string(name)])

        case .canvasSpawn:
            // With no board open, check the look before making a board for it, so a typo doesn't leave an
            // empty Untitled board behind.
            if boards.isEmpty, p.string("board") == nil, let look = p.string("look") {
                _ = try BoardActions.lookFolder(look, board: BoardModel(board: Board(), fileURL: nil))
            }
            let document = try board(p, openNewIfNone: true)
            // Select (and show) the new canvas only when asked, or when the designer has nothing selected;
            // otherwise it waits, marked new, so their fiddling isn't interrupted.
            // A canvas for a page that isn't showing never pulls their view there unless asked.
            let onShowingPage = p.string("page").flatMap { document.model.findPage($0) }.map { $0.id == document.model.pageID } ?? true
            let select = p.raw["select"]?.bool ?? (document.model.selectedID == nil && onShowingPage)
            let canvas = try BoardActions.spawn(on: document, look: p.string("look"), url: p.string("url"), output: p.string("output"),
                                                preset: p.string("preset"), size: try p.numbers("size"),
                                                position: try p.numbers("position"), dials: p.object("dials"),
                                                page: p.string("page"), select: select, origin: .claude)
            // A canvas on a page that isn't showing doesn't load until the page shows.
            await settle(canvas, wait: p.raw["wait"]?.bool == true && document.model.isShowing(canvas))
            let fields: [String: JSONValue] = ["canvas": .string(canvas.id), "selected": .bool(select),
                                               "page": .string(canvas.spec.page ?? document.model.pageID)]
            return (document, .object(fields.merging(statusFields(canvas)) { own, _ in own }))

        case .canvasClose:
            let (document, canvas) = try self.canvas(p)
            try canvas.checkNotMoving()
            document.model.remove(canvas.id, origin: .claude)
            return (document, ["closed": .string(canvas.id)])

        case .canvasMove:
            let (document, canvas) = try self.canvas(p)
            let position = try p.numbers("position")
            guard position != nil || p.string("page") != nil else { throw CommandError("Give a position, a page, or both") }
            if let position, position.count != 2 { throw CommandError("position must be [x, y]") }
            var target: PageSpec?
            if let wanted = p.string("page") {
                guard let found = document.model.findPage(wanted) else { throw CommandError(BoardActions.noPage(wanted, on: document.model)) }
                target = found
            }
            try canvas.checkNotMoving()
            if let target { document.model.move(canvas.id, toPage: target.id, origin: .claude) }
            if let position { canvas.move(to: position, origin: .claude) }
            return (document, ["canvas": .string(canvas.id), "position": .array(canvas.spec.position.map { .number($0) }),
                               "page": .string(canvas.spec.page ?? document.model.pageID)])

        case .canvasResize:
            let (document, canvas) = try self.canvas(p)
            guard p.string("preset") != nil || p.raw["size"] != nil else { throw CommandError("Give a preset or a size") }
            let size = try BoardActions.size(preset: p.string("preset"), size: try p.numbers("size"), look: canvas.look)
            try canvas.checkNotMoving()
            canvas.resize(to: size, origin: .claude)
            return (document, ["canvas": .string(canvas.id), "size": .array(canvas.spec.size.map { .number($0) })])

        case .canvasSelect:
            let (document, canvas) = try self.canvas(p)
            document.model.reveal(canvas.id)
            return (document, ["selected": .string(canvas.id)])

        case .canvasScreenshot:
            let (document, canvas) = try self.canvas(p)
            guard let controller = document.boardViewController else { throw CommandError("\(name(of: document)) has no window") }
            let url: URL
            // Default screenshots are named "<board>-<canvas>-<stamp>.png"; the newest few per canvas are kept.
            let prefix = "\(name(of: document))-\(canvas.id)-"
            if p.raw["path"] != nil {
                url = try p.path("path", relativeTo: document.model.folder)
                if let problem = screenshotProblem(url) { throw CommandError(problem) }
            } else {
                url = screenshotsFolder.appendingPathComponent(prefix + stampFormat.string(from: Date()) + ".png")
            }
            let image = try await controller.snapshot(canvas.id)
            // Checked again after the wait for the frame, in case a file appeared there meanwhile.
            if let problem = screenshotProblem(url) { throw CommandError(problem) }
            try CanvasImage.writePNG(image, to: url)
            if p.raw["path"] == nil { pruneScreenshots(in: screenshotsFolder, prefix: prefix, keep: screenshotsKept) }
            var result: [String: JSONValue] = ["path": .string(url.path), "width": .number(Double(image.width)), "height": .number(Double(image.height))]
            if case .failed(let message) = canvas.status {
                result["warning"] = .string("The canvas has an error, so this is its last good frame: \(message)")
            }
            return (document, .object(result))

        case .canvasReload:
            let (document, canvas) = try self.canvas(p)
            // A Metal canvas keeps showing "ready" while it recompiles, so mark it loading here: the reply
            // and the wait then say when the new build is done. Only with a host, which always settles it.
            if canvas.host != nil { canvas.status = .loading }
            canvas.requestReload()
            await settle(canvas, wait: p.raw["wait"]?.bool == true && document.model.isShowing(canvas))
            return (document, .object(statusFields(canvas).merging(["canvas": .string(canvas.id)]) { _, id in id }))

        case .canvasLogs:
            let (document, canvas) = try self.canvas(p)
            var limit = 50
            if let raw = p.raw["limit"], raw != .null {
                guard let n = raw.number, n >= 1, n == n.rounded() else { throw CommandError("limit must be a whole number, 1 or more") }
                limit = Int(min(n, Double(CanvasModel.logLimit)))
            }
            return (document, logs(canvas, level: p.string("level"), limit: limit))

        case .dialsGet:
            let (document, canvas) = try self.canvas(p)
            let driven = canvas.dialDrivers
            return (document, [
                "canvas": .string(canvas.id),
                "dials": .array(try canvas.dialSpecs.map { try JSONDecoder().decode(JSONValue.self, from: LookFile.encode($0)) }),
                "values": .object(canvas.values),
                "locked": .array(canvas.locked.sorted().map { .string($0) }),
                // Dials a state is setting right now: which layer, and what shows now instead of the base value.
                "driven": .object(driven.mapValues { .string($0.layer) }),
                "rendered": .object(canvas.renderedValues.filter { driven[$0.key] != nil }),
            ])

        case .dialsSet:
            let (document, canvas) = try self.canvas(p)
            guard let values = p.object("values") else { throw CommandError("Give values, like {\"values\": {\"stripes\": 30}}") }
            try checkDials(Array(values.keys), on: canvas)
            try checkValues(values, specs: canvas.dialSpecs)
            // Dials the designer is holding take Claude's values when they let go.
            let deferred = values.keys.filter(canvas.isHeld).sorted()
            var result: [String: JSONValue] = ["canvas": .string(canvas.id), "values": .object(canvas.set(values, origin: .claude))]
            if !deferred.isEmpty { result["deferred"] = .array(deferred.map { .string($0) }) }
            // A state is setting these right now: the new base value shows once it lets go.
            let driven = canvas.dialDrivers.filter { values[$0.key] != nil }
            if !driven.isEmpty { result["driven"] = .object(driven.mapValues { .string($0.layer) }) }
            return (document, .object(result))

        case .dialsRoll:
            let (document, canvas) = try self.canvas(p)
            let named = p.strings("dials")
            if let named { try checkDials(named, on: canvas) }
            let plan = rollPlan(canvas, named: named)
            var result: [String: JSONValue] = ["canvas": .string(canvas.id), "values": .object(canvas.roll(plan.ids, origin: .claude))]
            if !plan.skipped.isEmpty { result["skipped"] = .object(plan.skipped.mapValues { .string($0) }) }
            return (document, .object(result))

        case .dialsReset:
            let (document, canvas) = try self.canvas(p)
            let named = p.strings("dials")
            if let named { try checkDials(named, on: canvas) }
            let plan = resetPlan(canvas, named: named)
            canvas.reset(plan.ids, origin: .claude)
            var result: [String: JSONValue] = ["canvas": .string(canvas.id), "values": .object(canvas.values)]
            if !plan.skipped.isEmpty { result["skipped"] = .object(plan.skipped.mapValues { .string($0) }) }
            return (document, .object(result))

        case .dialsLock:
            let (document, canvas) = try self.canvas(p)
            guard let ids = p.strings("dials"), !ids.isEmpty else { throw CommandError("Give dials to lock, like {\"dials\": [\"ink\"]}") }
            guard let lock = p.raw["locked"]?.bool else { throw CommandError("Give locked: true to lock, false to unlock") }
            try checkDials(ids, on: canvas)
            for id in Set(ids).sorted() { canvas.setLock(id, lock, origin: .claude) }
            return (document, ["canvas": .string(canvas.id), "locked": .array(canvas.locked.sorted().map { .string($0) })])

        case .graphGet:
            let (document, canvas) = try self.canvas(p)
            return (document, try graph(canvas))

        case .statesGet:
            let (document, canvas) = try self.canvas(p)
            canvas.refreshRendered()
            return (document, try states(canvas))

        case .inputsSet:
            let (document, canvas) = try self.canvas(p)
            guard let values = p.object("values"), !values.isEmpty else {
                throw CommandError("Give values, like {\"values\": {\"scroll\": 0.5}}")
            }
            try canvas.checkInputs(values)
            canvas.setInputs(values)
            return (document, ["canvas": .string(canvas.id), "inputs": .object(canvas.inputValues), "layers": layers(canvas)])

        case .inputsTrigger:
            let (document, canvas) = try self.canvas(p)
            guard let input = p.string("input") else {
                let triggers = (canvas.look?.inputs ?? []).filter { $0.kind == .trigger }.map(\.id)
                throw CommandError("Give an input to fire. Triggers: \(triggers.isEmpty ? "none" : triggers.joined(separator: ", "))")
            }
            try canvas.checkTrigger(input)
            let fired = canvas.trigger(input)
            return (document, ["canvas": .string(canvas.id), "fired": .bool(fired), "layers": layers(canvas)])

        case .activityList:
            let document = try board(p)
            return (document, try activity(document.model, since: p.string("since")))

        case .lookCheck:
            return (nil, LookCheck.run(folder: try p.path("path", relativeTo: nil)))
        }
    }

    // MARK: - Dial rules

    /// Refuse the whole set when any value has the wrong type, so nothing changes by half.
    /// Ids without a spec are left to the caller.
    static func checkValues(_ values: [String: JSONValue], specs: [DialSpec]) throws {
        let problems = values.keys.sorted().compactMap { id in specs.first { $0.id == id }.flatMap { Dials.check($0, values[id]!) } }
        guard problems.isEmpty else { throw CommandError(problems.joined(separator: "; ") + ". Nothing was changed.") }
    }

    /// What Claude's roll covers. With no dials named: the live, visible dials that aren't locked, held by
    /// The designer, or set by a state right now. Named dials roll unless locked or held. The rest come back with why.
    static func rollPlan(_ canvas: CanvasModel, named: [String]?) -> (ids: [String], skipped: [String: String]) {
        let drivers = canvas.dialDrivers
        let candidates = named ?? canvas.dialSpecs.filter { $0.hidden != true && $0.isLive }.map(\.id)
        return plan(candidates) { id in
            if canvas.locked.contains(id) { return "locked" }
            if canvas.isHeld(id) { return "held" }
            if named == nil, drivers[id] != nil { return "driven" }
            return nil
        }
    }

    /// What Claude's reset covers. With no dials named: every dial that isn't locked. Held dials always wait.
    static func resetPlan(_ canvas: CanvasModel, named: [String]?) -> (ids: [String], skipped: [String: String]) {
        plan(named ?? canvas.dialSpecs.map(\.id)) { id in
            if named == nil, canvas.locked.contains(id) { return "locked" }
            if canvas.isHeld(id) { return "held" }
            return nil
        }
    }

    private static func plan(_ candidates: [String], skip: (String) -> String?) -> (ids: [String], skipped: [String: String]) {
        var ids: [String] = []
        var skipped: [String: String] = [:]
        for id in candidates {
            if let why = skip(id) { skipped[id] = why } else { ids.append(id) }
        }
        return (ids, skipped)
    }

    // MARK: - Logs and activity

    static func time(_ date: Date) -> String {
        date.formatted(Date.ISO8601FormatStyle(includingFractionalSeconds: true, timeZone: .current))
    }

    /// The canvas's last `limit` page log lines at `level` (any level when nil), oldest first.
    static func logs(_ canvas: CanvasModel, level: String?, limit: Int) -> JSONValue {
        let lines = canvas.logs.filter { level == nil || $0.level == level }.suffix(limit)
        return [
            "canvas": .string(canvas.id),
            // A line is the page's own text, or the host's note on what the page did, so Claude reads it
            // as the page's words, not LayerThing's.
            "lines": .array(lines.map { ["time": .string(time($0.date)), "level": .string($0.level), "text": .string($0.text), "from": "page"] }),
        ]
    }

    /// The board's activity after the cursor `since`, oldest first, and a cursor for next time. An entry
    /// The designer's quick repeats merge into comes back with a later time and the same id.
    static func activity(_ model: BoardModel, since: String?) throws -> JSONValue {
        var after: Date?
        if let since {
            guard let seconds = Double(since), seconds.isFinite else {
                throw CommandError("since must be a cursor from an earlier activity.list, not \(since)")
            }
            after = Date(timeIntervalSinceReferenceDate: seconds)
        }
        let entries = model.activity.reversed().filter { entry in after.map { entry.date > $0 } ?? true }
        let newest = model.activity.map(\.date).max() ?? after
        return [
            "entries": .array(entries.map { entry in
                var out: [String: JSONValue] = [
                    "id": .string(entry.id.uuidString),
                    "time": .string(time(entry.date)),
                    "canvas": .string(entry.canvasID),
                    "kind": .string(String(describing: entry.kind)),
                    "summary": .string(entry.summary),
                ]
                switch entry.origin {
                case .designer?: out["who"] = "designer"
                case .claude?: out["who"] = "claude"
                case nil: break
                }
                return .object(out)
            }),
            "cursor": .string(newest.map { String($0.timeIntervalSinceReferenceDate) } ?? "0"),
        ]
    }

    // MARK: - Screenshots

    static var screenshotsFolder: URL { ControlPaths.supportDirectory.appendingPathComponent("screenshots", isDirectory: true) }
    static let screenshotsKept = 20

    /// Why a screenshot can't be written at `url`, or nil. Only a `.png` path, and never over a file that
    /// isn't a PNG, so a typo can't replace a look.json.
    static func screenshotProblem(_ url: URL) -> String? {
        guard url.pathExtension.lowercased() == "png" else { return "path must end in .png: \(url.path)" }
        var isFolder: ObjCBool = false
        guard FileManager.default.fileExists(atPath: url.path, isDirectory: &isFolder) else { return nil }
        let refusal = "\(url.path) is there already and isn't a PNG, so it wasn't replaced. Pick another path."
        guard !isFolder.boolValue, let file = try? FileHandle(forReadingFrom: url) else { return refusal }
        defer { try? file.close() }
        let head = (try? file.read(upToCount: 8)) ?? Data()
        return head.starts(with: [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) ? nil : refusal
    }

    /// Delete all but the newest `keep` default screenshots that start with `prefix`. Only names the app
    /// writes itself (prefix, then the time stamp, then .png) count, so other files are never touched.
    static func pruneScreenshots(in folder: URL, prefix: String, keep: Int) {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? []
        let ours = names.filter { name in
            guard name.hasPrefix(prefix), name.hasSuffix(".png") else { return false }
            let stamp = name.dropFirst(prefix.count).dropLast(4)
            return stamp.count == 19 && stamp.enumerated().allSatisfy { i, c in [8, 15].contains(i) ? c == "-" : c.isASCII && c.isNumber }
        }.sorted()
        for name in ours.dropLast(keep) {
            try? FileManager.default.removeItem(at: folder.appendingPathComponent(name))
        }
    }

    // MARK: - Waiting for a canvas

    /// With `wait`, return once the canvas has left `loading`, or after 10 s.
    static func settle(_ canvas: CanvasModel, wait: Bool) async {
        guard wait else { return }
        let deadline = ContinuousClock.now + .seconds(10)
        while canvas.status == .loading, ContinuousClock.now < deadline {
            try? await Task.sleep(for: .milliseconds(50))
        }
    }

    /// `status` ("loading", "ready" or "failed") and, when failed, `error`.
    static func statusFields(_ canvas: CanvasModel) -> [String: JSONValue] {
        switch canvas.status {
        case .loading: ["status": "loading"]
        case .ready: ["status": "ready"]
        case .failed(let message): ["status": "failed", "error": .string(message)]
        }
    }

    // MARK: - States and the node view

    /// Any Encodable as JSON.
    static func json(_ value: some Encodable) throws -> JSONValue {
        try JSONDecoder().decode(JSONValue.self, from: LookFile.encode(value))
    }

    /// A dial's spec with its base value, plus what shows and which layer sets it when a state is setting it now.
    static func dial(_ spec: DialSpec, on canvas: CanvasModel, driven: [String: String]) throws -> JSONValue {
        guard case .object(var out) = try json(spec) else { return .null }
        out["value"] = canvas.values[spec.id] ?? .null
        if let layer = driven[spec.id] {
            out["driven"] = .string(layer)
            out["rendered"] = canvas.renderedValues[spec.id] ?? .null
        }
        return .object(out)
    }

    static func graph(_ canvas: CanvasModel) throws -> JSONValue {
        let view = canvas.viewGraph
        let driven = canvas.dialDrivers.mapValues(\.layer)
        let nodes = try view.nodes.map { node -> JSONValue in
            var out: [String: JSONValue] = ["id": .string(node.id), "title": .string(node.title)]
            if let note = node.note { out["note"] = .string(note) }
            if let position = node.position { out["position"] = .array(position.map { .number($0) }) }
            out["dials"] = .array(try node.dials.compactMap { id in try canvas.spec(for: id).map { try dial($0, on: canvas, driven: driven) } })
            let missing = node.dials.filter { canvas.spec(for: $0) == nil }
            if !missing.isEmpty { out["unknownDials"] = .array(missing.map { .string($0) }) }
            return .object(out)
        }
        return [
            "canvas": .string(canvas.id),
            "source": .string(canvas.graph == nil ? "fallback" : "graph.json"),
            "nodes": .array(nodes),
            "wires": try json(view.wires),
        ]
    }

    /// Each layer's state and progress, in look.json order, with the dials it drives.
    static func layers(_ canvas: CanvasModel) -> JSONValue {
        let order = (canvas.look?.layers ?? []).map(\.id)
        let ids = canvas.layerStatus.keys.sorted { (order.firstIndex(of: $0) ?? -1, $0) < (order.firstIndex(of: $1) ?? -1, $1) }
        let owned = canvas.stateOwnedDials
        return .array(ids.map { id in
            let status = canvas.layerStatus[id]!
            return [
                "id": .string(id),
                "state": status.state.map { .string($0) } ?? .null,
                "progress": .number((status.progress * 1000).rounded() / 1000),
                "dials": .array(owned.filter { $0.value == id }.keys.sorted().map { .string($0) }),
            ]
        })
    }

    static func states(_ canvas: CanvasModel) throws -> JSONValue {
        let look = canvas.look
        let inputs = try (look?.inputs ?? []).map { spec -> JSONValue in
            guard case .object(var out) = try json(spec) else { return .null }
            out["value"] = canvas.inputValues[spec.id] ?? .null
            return .object(out)
        }
        return [
            "canvas": .string(canvas.id),
            "time": .number((canvas.canvasTime() * 1000).rounded() / 1000),
            "moving": .bool(canvas.isTransitioning),
            "inputs": .array(inputs),
            "states": try json(look?.states ?? []),
            "transitions": try json(look?.transitions ?? []),
            "layers": layers(canvas),
        ]
    }

    private static let stampFormat: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyyMMdd-HHmmss-SSS"
        return f
    }()

    // MARK: - Finding boards and canvases

    static var boards: [BoardDocument] {
        let open = NSDocumentController.shared.documents.compactMap { $0 as? BoardDocument }
        // Front to back by window order, then any without a window.
        let ordered = NSApp.orderedDocuments.compactMap { $0 as? BoardDocument }
        return ordered + open.filter { doc in !ordered.contains { $0 === doc } }
    }

    /// How commands name a board: the file's name without extension, or the window's name for an
    /// untitled board ("Untitled 2"), so two untitled boards don't share a name.
    static func name(of document: BoardDocument) -> String {
        document.fileURL == nil ? document.displayName : document.model.name
    }

    /// The `board` param by name, file name or path. With no param: the only open board. With several
    /// open and no param, the command fails and lists them, rather than guess which one the designer means.
    static func board(_ p: Params, openNewIfNone: Bool = false) throws -> BoardDocument {
        let all = boards
        let names = all.map(name(of:))
        if let wanted = p.string("board") {
            let path = URL(fileURLWithPath: (wanted as NSString).expandingTildeInPath).standardizedFileURL.path
            if let match = all.first(where: { doc in
                name(of: doc) == wanted || doc.fileURL?.lastPathComponent == wanted || doc.fileURL?.standardizedFileURL.path == path
            }) { return match }
            throw CommandError("No board \(wanted). Boards: \(names.isEmpty ? "none open" : names.joined(separator: ", "))")
        }
        if all.count == 1 { return all[0] }
        if all.count > 1 {
            throw CommandError("\(all.count) boards are open: \(names.joined(separator: ", ")). Say which with board.")
        }
        if openNewIfNone, let doc = try NSDocumentController.shared.openUntitledDocumentAndDisplay(true) as? BoardDocument { return doc }
        throw CommandError("No board is open. Open one with board.open.")
    }

    static func canvas(_ p: Params) throws -> (BoardDocument, CanvasModel) {
        let document = try board(p)
        guard let id = p.string("canvas") else { throw CommandError("Give a canvas id. Canvases: \(ids(document))") }
        guard let canvas = document.model.canvas(id) else { throw CommandError("No canvas \(id). Canvases: \(ids(document))") }
        return (document, canvas)
    }

    static func page(_ p: Params) throws -> (BoardDocument, PageSpec) {
        let document = try board(p)
        guard let wanted = p.string("page") else { throw CommandError("Give a page id or name") }
        guard let page = document.model.findPage(wanted) else { throw CommandError(BoardActions.noPage(wanted, on: document.model)) }
        return (document, page)
    }

    static func pages(_ model: BoardModel) -> JSONValue {
        .array(model.pages.map { page in
            ["id": .string(page.id), "name": .string(page.name), "showing": .bool(page.id == model.pageID),
             "canvases": .number(Double(model.canvases(onPage: page.id).count))]
        })
    }

    private static func ids(_ document: BoardDocument) -> String {
        let ids = document.model.canvases.map(\.id)
        return ids.isEmpty ? "none" : ids.joined(separator: ", ")
    }

    private static func checkDials(_ ids: [String], on canvas: CanvasModel) throws {
        let known = Set(canvas.dialSpecs.map(\.id))
        let unknown = ids.filter { !known.contains($0) }.sorted()
        guard unknown.isEmpty else {
            let list = canvas.dialSpecs.map(\.id).joined(separator: ", ")
            throw CommandError("No dial \(unknown.joined(separator: ", ")) on \(canvas.id). Dials: \(list.isEmpty ? "none" : list)")
        }
    }

    // MARK: - Summaries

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

    static func describe(_ canvas: CanvasModel, selected: String?) -> JSONValue {
        var out: [String: JSONValue] = [
            "id": .string(canvas.id),
            "title": .string(canvas.title),
            "size": .array(canvas.spec.size.map { .number($0) }),
            "position": .array(canvas.spec.position.map { .number($0) }),
            "selected": .bool(canvas.id == selected),
        ]
        if let name = canvas.spec.name { out["name"] = .string(name) }
        if let page = canvas.spec.page { out["page"] = .string(page) }
        if let look = canvas.spec.look { out["look"] = .string(look) }
        if let folder = canvas.lookFolder { out["folder"] = .string(folder.path) }
        if let url = canvas.spec.url { out["url"] = .string(url) }
        if let output = canvas.output?.kind ?? canvas.spec.output { out["output"] = .string(output.rawValue) }
        if !canvas.warnings.isEmpty { out["warnings"] = .array(canvas.warnings.map { .string($0) }) }
        if canvas.isNewFromClaude { out["new"] = true }
        out.merge(statusFields(canvas)) { _, status in status }
        return .object(out)
    }

    /// What `app.status` lists as wrong with a canvas: its failure, then its newest page errors since it last
    /// loaded, so a page that was fixed and reloaded stops reporting. Page text is marked as the page's.
    static func errors(_ canvas: CanvasModel, board: String) -> [JSONValue] {
        var out: [JSONValue] = []
        if case .failed(let message) = canvas.status { out.append(.string("\(board) \(canvas.id): \(message)")) }
        for line in canvas.errorsSinceLoad.suffix(5) {
            out.append(.string("\(board) \(canvas.id) page log: \(line.text)"))
        }
        return out
    }

    static func status() -> JSONValue {
        var errors: [JSONValue] = []
        let boards = boards.map { document -> JSONValue in
            let model = document.model
            for canvas in model.canvases { errors += self.errors(canvas, board: name(of: document)) }
            return summary(document)
        }
        // Display-link ticks spent running states since launch; flat while nothing moves.
        return ["boards": .array(boards), "errors": .array(errors), "stateTicks": .number(Double(CanvasItem.ticks))]
    }
}

/// Command params with plain errors.
struct Params {
    let raw: [String: JSONValue]

    init(_ raw: [String: JSONValue]) { self.raw = raw }

    func string(_ key: String) -> String? {
        guard let s = raw[key]?.string?.trimmingCharacters(in: .whitespaces), !s.isEmpty else { return nil }
        return s
    }

    func strings(_ key: String) -> [String]? {
        if let one = raw[key]?.string { return [one] }
        return raw[key]?.array?.compactMap(\.string)
    }

    func object(_ key: String) -> [String: JSONValue]? { raw[key]?.object }

    func numbers(_ key: String) throws -> [Double]? {
        guard let value = raw[key], value != .null else { return nil }
        guard let array = value.array, case let numbers = array.compactMap(\.number), numbers.count == array.count else {
            throw CommandError("\(key) must be a list of numbers, like [1080, 1350]")
        }
        return numbers
    }

    /// A file path: absolute, `~`, or relative to `base`.
    func path(_ key: String, relativeTo base: URL?) throws -> URL {
        guard let raw = string(key) else { throw CommandError("Give a \(key)") }
        let expanded = (raw as NSString).expandingTildeInPath
        if expanded.hasPrefix("/") { return URL(fileURLWithPath: expanded).standardizedFileURL }
        guard let base else { throw CommandError("\(key) must be an absolute path: \(raw)") }
        return URL(fileURLWithPath: expanded, relativeTo: base).standardizedFileURL
    }
}
