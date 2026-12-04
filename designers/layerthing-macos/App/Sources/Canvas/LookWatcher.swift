import Foundation
import CoreServices
import LayerThingEngine

/// Watches look folders with FSEvents and reports changed files, relative to the folder, after a short
/// quiet spell. One stream per folder, however many canvases show it. The stream also watches the
/// folder's own path, so renaming, moving or deleting the folder is reported too.
final class LookWatcher {
    static let shared = LookWatcher()

    final class Token {
        fileprivate let folder: String
        fileprivate let id = UUID()
        fileprivate init(folder: String) { self.folder = folder }
    }

    /// How long a burst of writes may run before handlers hear about it.
    static let quiet: Duration = .milliseconds(60)

    private final class Watch {
        let folder: String
        var stream: FSEventStreamRef?
        var handlers: [UUID: (Set<String>) -> Void] = [:]
        var movedHandlers: [UUID: () -> Void] = [:]
        var pending: Set<String> = []
        var flush: Task<Void, Never>?

        init(folder: String) { self.folder = folder }
    }

    private var watches: [String: Watch] = [:]

    /// `handler` hears about changed files; `moved` hears that the folder itself was renamed, moved
    /// or deleted (or came back at its path).
    func watch(_ folder: URL, moved: (() -> Void)? = nil, handler: @escaping (Set<String>) -> Void) -> Token {
        // FSEvents reports real paths (/private/tmp, not /tmp), so compare against the real folder.
        let path = BoardModel.real(folder).path
        let token = Token(folder: path)
        let watch = watches[path] ?? start(path)
        watch.handlers[token.id] = handler
        if let moved { watch.movedHandlers[token.id] = moved }
        return token
    }

    func cancel(_ token: Token) {
        guard let watch = watches[token.folder] else { return }
        watch.handlers[token.id] = nil
        watch.movedHandlers[token.id] = nil
        guard watch.handlers.isEmpty else { return }
        watch.flush?.cancel()
        if let stream = watch.stream {
            FSEventStreamStop(stream)
            FSEventStreamInvalidate(stream)
            FSEventStreamRelease(stream)
        }
        watches[token.folder] = nil
    }

    private func start(_ path: String) -> Watch {
        let watch = Watch(folder: path)
        watches[path] = watch
        var context = FSEventStreamContext(version: 0, info: Unmanaged.passUnretained(watch).toOpaque(),
                                           retain: nil, release: nil, copyDescription: nil)
        let flags = FSEventStreamCreateFlags(kFSEventStreamCreateFlagFileEvents | kFSEventStreamCreateFlagNoDefer
                                             | kFSEventStreamCreateFlagUseCFTypes | kFSEventStreamCreateFlagWatchRoot)
        let callback: FSEventStreamCallback = { _, info, count, paths, eventFlags, _ in
            guard let info else { return }
            let watch = Unmanaged<LookWatcher.Watch>.fromOpaque(info).takeUnretainedValue()
            let list = unsafeBitCast(paths, to: NSArray.self)
            var changed: [String] = []
            var rootMoved = false
            for i in 0..<count {
                if eventFlags[i] & FSEventStreamEventFlags(kFSEventStreamEventFlagRootChanged) != 0 { rootMoved = true; continue }
                if eventFlags[i] & FSEventStreamEventFlags(kFSEventStreamEventFlagItemIsDir) != 0 { continue }
                if let path = list[i] as? String { changed.append(path) }
            }
            // The stream runs on the main queue.
            MainActor.assumeIsolated {
                LookWatcher.shared.received(changed, in: watch)
                if rootMoved { watch.movedHandlers.values.forEach { $0() } }
            }
        }
        if let stream = FSEventStreamCreate(nil, callback, &context, [path] as CFArray,
                                            FSEventStreamEventId(kFSEventStreamEventIdSinceNow), 0.02, flags) {
            FSEventStreamSetDispatchQueue(stream, .main)
            FSEventStreamStart(stream)
            watch.stream = stream
        }
        return watch
    }

    private func received(_ paths: [String], in watch: Watch) {
        let prefix = watch.folder + "/"
        for path in paths where path.hasPrefix(prefix) {
            let relative = String(path.dropFirst(prefix.count))
            if Self.ignored(relative) { continue }
            watch.pending.insert(relative)
        }
        guard !watch.pending.isEmpty else { return }
        watch.flush?.cancel()
        watch.flush = Task { [weak watch] in
            try? await Task.sleep(for: Self.quiet)
            guard let watch, !Task.isCancelled else { return }
            let batch = watch.pending
            watch.pending.removeAll()
            for handler in watch.handlers.values { handler(batch) }
        }
    }

    /// Hidden files, editor backups and board files never reload a canvas. The board file sits in the
    /// look folder and is rewritten on every autosave.
    static func ignored(_ relative: String) -> Bool {
        let parts = relative.split(separator: "/")
        if parts.contains(where: { $0.hasPrefix(".") }) { return true }
        guard let name = parts.last else { return true }
        return name.hasSuffix("~") || name.hasSuffix(".\(LookFile.boardExtension)") || name.hasSuffix(".swp")
    }
}
