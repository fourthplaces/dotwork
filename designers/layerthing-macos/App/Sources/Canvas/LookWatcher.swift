import CoreServices
import Foundation

/// Watches folders for file changes with FSEvents and tells the main actor which files changed, as paths
/// relative to the folder, a short quiet moment after the last one so a save that writes several files
/// arrives once. Also says when the folder itself was renamed, moved or deleted.
final class LookWatcher {
    static let shared = LookWatcher()
    /// How long the folder must be quiet before the changes are handed over.
    static let quiet: Duration = .milliseconds(60)

    /// One watch; hand it back to `cancel` to stop.
    final class Token {
        fileprivate let id: Int
        fileprivate init(id: Int) { self.id = id }
    }

    private var watches: [Int: Watch] = [:]
    private var nextID = 0

    func watch(_ folder: URL, moved: (() -> Void)? = nil, handler: @escaping (Set<String>) -> Void) -> Token {
        nextID += 1
        let token = Token(id: nextID)
        let watch = Watch(folder: folder, moved: moved, handler: handler)
        watches[token.id] = watch
        watch.start()
        return token
    }

    func cancel(_ token: Token) {
        watches.removeValue(forKey: token.id)?.stop()
    }

    /// Editor droppings and Finder's files: never worth a reload.
    static func ignored(_ relative: String) -> Bool {
        guard let name = relative.split(separator: "/").last.map(String.init), !name.isEmpty else { return true }
        if name == ".DS_Store" || name.hasPrefix("._") || name.hasPrefix(".#") || name.hasPrefix("~$") { return true }
        if name.hasSuffix("~") || name == "4913" { return true }
        for suffix in [".swp", ".swx", ".swo", ".tmp", ".crdownload", ".part"] where name.hasSuffix(suffix) { return true }
        if relative.split(separator: "/").contains(where: { $0 == ".git" }) { return true }
        return false
    }
}

/// One FSEvents stream on one folder.
private final class Watch {
    let folder: URL
    let moved: (() -> Void)?
    let handler: (Set<String>) -> Void
    /// The folder's path as given and as the file system names it (`/var` is `/private/var`).
    private let roots: [String]
    private var stream: FSEventStreamRef?
    private var pending: Set<String> = []
    private var flush: Task<Void, Never>?
    private var stopped = false

    init(folder: URL, moved: (() -> Void)?, handler: @escaping (Set<String>) -> Void) {
        self.folder = folder
        self.moved = moved
        self.handler = handler
        var roots = [folder.standardizedFileURL.path, folder.path]
        if let pointer = realpath(folder.path, nil) {
            roots.append(String(cString: pointer))
            free(pointer)
        }
        roots.append(folder.resolvingSymlinksInPath().path)
        var seen = Set<String>()
        self.roots = roots.map { $0.count > 1 && $0.hasSuffix("/") ? String($0.dropLast()) : $0 }
            .filter { seen.insert($0).inserted }
    }

    func start() {
        var context = FSEventStreamContext(version: 0, info: Unmanaged.passUnretained(self).toOpaque(),
                                           retain: nil, release: nil, copyDescription: nil)
        let flags = FSEventStreamCreateFlags(kFSEventStreamCreateFlagFileEvents | kFSEventStreamCreateFlagWatchRoot
            | kFSEventStreamCreateFlagNoDefer | kFSEventStreamCreateFlagUseCFTypes)
        guard let stream = FSEventStreamCreate(nil, lookWatcherCallback, &context, [roots[0]] as CFArray,
                                               FSEventStreamEventId(kFSEventStreamEventIdSinceNow), 0.03, flags) else { return }
        FSEventStreamSetDispatchQueue(stream, DispatchQueue.main)
        FSEventStreamStart(stream)
        self.stream = stream
    }

    func stop() {
        stopped = true
        flush?.cancel()
        flush = nil
        guard let stream else { return }
        FSEventStreamStop(stream)
        FSEventStreamInvalidate(stream)
        FSEventStreamRelease(stream)
        self.stream = nil
    }

    /// The path relative to the folder, "" for the folder itself, nil for anything outside it.
    private func relative(_ path: String) -> String? {
        for root in roots {
            if path == root { return "" }
            if path.hasPrefix(root + "/") { return String(path.dropFirst(root.count + 1)) }
        }
        return nil
    }

    func receive(_ paths: [String], _ flags: [UInt32]) {
        guard !stopped else { return }
        var folderMoved = false
        for (index, path) in paths.enumerated() {
            let flag = index < flags.count ? flags[index] : 0
            if flag & UInt32(kFSEventStreamEventFlagRootChanged) != 0 {
                folderMoved = true
                continue
            }
            let trimmed = path.count > 1 && path.hasSuffix("/") ? String(path.dropLast()) : path
            guard let rel = relative(trimmed) else { continue }
            if rel.isEmpty {
                let gone = flag & UInt32(kFSEventStreamEventFlagItemRemoved | kFSEventStreamEventFlagItemRenamed) != 0
                if gone && !FileManager.default.fileExists(atPath: folder.path) { folderMoved = true }
                continue
            }
            if flag & UInt32(kFSEventStreamEventFlagItemIsDir) != 0,
               flag & UInt32(kFSEventStreamEventFlagItemRemoved | kFSEventStreamEventFlagItemRenamed | kFSEventStreamEventFlagItemCreated) == 0 {
                continue
            }
            if LookWatcher.ignored(rel) { continue }
            pending.insert(rel)
        }
        if folderMoved { moved?() }
        guard !pending.isEmpty, !stopped else { return }
        flush?.cancel()
        flush = Task { [weak self] in
            try? await Task.sleep(for: LookWatcher.quiet)
            guard let self, !Task.isCancelled, !stopped else { return }
            let changed = pending
            pending = []
            flush = nil
            if !changed.isEmpty { handler(changed) }
        }
    }
}

/// FSEvents calls this on the main queue (the stream's dispatch queue).
private nonisolated func lookWatcherCallback(_ stream: ConstFSEventStreamRef, _ info: UnsafeMutableRawPointer?, _ count: Int,
                                             _ eventPaths: UnsafeMutableRawPointer,
                                             _ eventFlags: UnsafePointer<FSEventStreamEventFlags>,
                                             _ eventIDs: UnsafePointer<FSEventStreamEventId>) {
    guard let info else { return }
    let array = Unmanaged<CFArray>.fromOpaque(eventPaths).takeUnretainedValue() as NSArray
    let paths = array.compactMap { $0 as? String }
    let flags = (0..<count).map { eventFlags[$0] }
    let address = UInt(bitPattern: info)
    MainActor.assumeIsolated {
        guard let pointer = UnsafeRawPointer(bitPattern: address) else { return }
        Unmanaged<Watch>.fromOpaque(pointer).takeUnretainedValue().receive(paths, flags)
    }
}
