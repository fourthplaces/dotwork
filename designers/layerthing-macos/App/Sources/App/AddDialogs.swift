import AppKit
import Network
import LayerThingEngine

/// Canvas ▸ Add Look…: choose look folders, or their look.json. Each output of each look becomes a canvas,
/// side by side. Looks that can't be added are listed together afterwards; the rest are added anyway.
enum AddLookPanel {
    static func run(for document: BoardDocument, in window: NSWindow) {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = true
        panel.allowsMultipleSelection = true
        panel.prompt = "Add"
        panel.message = "Choose look folders, or their look.json."
        panel.directoryURL = document.model.folder
        let filter = LookFileFilter()
        panel.delegate = filter
        panel.beginSheetModal(for: window) { response in
            withExtendedLifetime(filter) {}
            guard response == .OK else { return }
            let urls = panel.urls
            // After the sheet has gone, so a report can take its place.
            DispatchQueue.main.async {
                guard let report = add(urls, to: document) else { return }
                let alert = NSAlert()
                alert.messageText = report.title
                alert.informativeText = report.text
                alert.beginSheetModal(for: window)
            }
        }
    }

    /// Add each look; nil when all were added, else what to tell the designer about the ones that weren't.
    /// However many canvases that makes, it's one undo step, and the view moves once, to the last one.
    static func add(_ urls: [URL], to document: BoardDocument) -> (title: String, text: String)? {
        var added = 0
        var failed: [(name: String, reason: String)] = []
        var canvases: [CanvasModel] = []
        let undo = document.undoManager
        // A top-level group of its own, with event grouping off, as UndoManager.registerStep makes for one
        // step; each canvas's step joins it.
        let ownGroup = undo?.groupingLevel == 0
        let byEvent = undo?.groupsByEvent ?? false
        if ownGroup {
            undo?.groupsByEvent = false
            undo?.beginUndoGrouping()
        }
        for url in urls {
            var folder = url.standardizedFileURL
            if folder.lastPathComponent == LookFile.lookName { folder.deleteLastPathComponent() }
            let name = folder.lastPathComponent
            guard BoardModel.hasLook(folder) else {
                failed.append((name, "There’s no look.json in it. Choose a folder that has one."))
                continue
            }
            let look: Look
            do {
                look = try LookFile.loadLook(folder: folder)
            } catch {
                failed.append((name, "Its look.json can’t be read: \(BoardModel.describe(error)). Fix look.json, then add the look again."))
                continue
            }
            guard !look.outputs.isEmpty else {
                failed.append((look.name, "It has no outputs. Add one to look.json, then add the look again."))
                continue
            }
            do {
                for output in look.outputs {
                    canvases.append(try BoardActions.spawn(on: document, look: folder.path, url: nil, output: output.kind.rawValue,
                                                           preset: nil, size: nil, position: nil, dials: nil, select: false))
                }
                added += 1
            } catch {
                failed.append((look.name, Self.sentence(error)))
            }
        }
        if canvases.count > 1 { undo?.setActionName("Add Canvases") }
        if ownGroup {
            undo?.endUndoGrouping()
            undo?.groupsByEvent = byEvent
        }
        if let last = canvases.last { document.model.reveal(last.id) }
        guard !failed.isEmpty else { return nil }
        if urls.count == 1, let only = failed.first {
            return ("Couldn’t Add “\(only.name)”", only.reason)
        }
        return (added > 0 ? "Added \(added) of \(urls.count) Looks" : "Couldn’t Add \(urls.count) Looks",
                failed.map { "“\($0.name)”: \($0.reason)" }.joined(separator: "\n\n"))
    }

    /// An error's message as a sentence.
    static func sentence(_ error: any Error) -> String {
        let message = (error as? CommandError)?.message ?? error.localizedDescription
        return message.hasSuffix(".") ? message : message + "."
    }
}

/// Lets the Add Look… panel choose folders and files named look.json, and nothing else.
private final class LookFileFilter: NSObject, NSOpenSavePanelDelegate {
    func panel(_ sender: Any, shouldEnable url: URL) -> Bool {
        if url.lastPathComponent == LookFile.lookName { return true }
        return (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) ?? false
    }
}

/// Canvas ▸ Add Web Page…: a web address, a local dev server or a file. Add stays off until what's typed
/// makes a page, and the line under the field shows the address that will open.
enum AddWebPageSheet {
    static func run(for document: BoardDocument, in window: NSWindow) {
        let alert = NSAlert()
        alert.messageText = "Add Web Page"
        alert.informativeText = "Enter a web address, a dev server such as localhost:5173, or the path to an HTML file."
        let form = WebAddressForm()
        alert.accessoryView = form
        let add = alert.addButton(withTitle: "Add")
        alert.addButton(withTitle: "Cancel")
        add.isEnabled = false
        form.onChange = { add.isEnabled = $0 != nil }
        alert.window.initialFirstResponder = form.field
        alert.beginSheetModal(for: window) { response in
            guard response == .alertFirstButtonReturn, let url = form.url else { return }
            do {
                try BoardActions.spawn(on: document, look: nil, url: url.absoluteString, output: nil,
                                       preset: nil, size: nil, position: nil, dials: nil)
            } catch {
                let failure = NSAlert()
                failure.messageText = "Couldn’t Add “\(url.host() ?? url.lastPathComponent)”"
                failure.informativeText = AddLookPanel.sentence(error)
                DispatchQueue.main.async { failure.beginSheetModal(for: window) }
            }
        }
    }
}

/// The address field and, under it, the address it makes.
private final class WebAddressForm: NSView, NSTextFieldDelegate {
    let field = NSTextField()
    private let resolved = NSTextField(labelWithString: "")
    var onChange: ((URL?) -> Void)?
    private(set) var url: URL?

    init() {
        super.init(frame: NSRect(x: 0, y: 0, width: 320, height: 44))
        field.placeholderString = "localhost:5173"
        field.delegate = self
        field.setAccessibilityLabel("Address")
        resolved.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        resolved.textColor = .secondaryLabelColor
        resolved.lineBreakMode = .byTruncatingMiddle
        for view in [field, resolved] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            field.topAnchor.constraint(equalTo: topAnchor),
            field.leadingAnchor.constraint(equalTo: leadingAnchor),
            field.trailingAnchor.constraint(equalTo: trailingAnchor),
            resolved.topAnchor.constraint(equalTo: field.bottomAnchor, constant: 4),
            resolved.leadingAnchor.constraint(equalTo: leadingAnchor),
            resolved.trailingAnchor.constraint(equalTo: trailingAnchor),
        ])
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    func controlTextDidChange(_ note: Notification) {
        url = WebAddress.url(from: field.stringValue)
        resolved.stringValue = url.map { $0.isFileURL ? $0.path : $0.absoluteString } ?? ""
        onChange?(url)
    }
}

/// What someone typed into Add Web Page, as the URL a web canvas opens.
enum WebAddress {
    /// - `/…` and `~/…` are files (a folder means its index.html); they must exist.
    /// - `http`, `https` and `file` addresses are taken as they are.
    /// - Bare hosts get a scheme: `localhost`, `.local` names and IP addresses get http, others https.
    static func url(from typed: String) -> URL? {
        let text = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return nil }
        if text.hasPrefix("/") || text.hasPrefix("~") {
            return file(at: (text as NSString).expandingTildeInPath)
        }
        guard !text.contains(where: \.isWhitespace) else { return nil }
        if text.contains("://") {
            guard let url = URL(string: text) else { return nil }
            switch url.scheme?.lowercased() {
            case "http", "https": return url.host()?.isEmpty == false ? url : nil
            case "file": return file(at: url.path)
            default: return nil
            }
        }
        guard var parts = URLComponents(string: "http://" + text), let host = parts.host, !host.isEmpty else { return nil }
        let local = isLocal(host)
        guard local || host.contains(".") else { return nil }
        parts.scheme = local ? "http" : "https"
        return parts.url
    }

    static func isLocal(_ host: String) -> Bool {
        let name = host.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "[]"))
        return name == "localhost" || name.hasSuffix(".localhost") || name.hasSuffix(".local")
            || IPv4Address(name) != nil || IPv6Address(name) != nil
    }

    private static func file(at path: String) -> URL? {
        var isFolder: ObjCBool = false
        guard FileManager.default.fileExists(atPath: path, isDirectory: &isFolder) else { return nil }
        var url = URL(fileURLWithPath: path)
        if isFolder.boolValue {
            url.append(component: "index.html")
            guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        }
        return url
    }
}
