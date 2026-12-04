import Foundation

/// Small POSIX helpers for the control socket, shared by the server, the client and tests.
enum UnixSocket {
    /// The longest line either side accepts, in bytes. Requests and replies are small; this only stops runaways.
    static let maxLine = 16 << 20

    struct Failure: Error, LocalizedError {
        var code: Int32
        var message: String
        var errorDescription: String? { message }
    }

    struct TimedOut: Error {}

    static func failure(_ what: String, _ code: Int32 = errno) -> Failure {
        Failure(code: code, message: "\(what): \(String(cString: strerror(code)))")
    }

    /// Calls `body` with a `sockaddr_un` for `path`. Throws if the path doesn't fit (104 bytes on macOS).
    static func withAddress<T>(_ path: String, _ body: (UnsafePointer<sockaddr>, socklen_t) throws -> T) throws -> T {
        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(path.utf8)
        let capacity = MemoryLayout.size(ofValue: address.sun_path)
        guard bytes.count < capacity else {
            throw Failure(code: ENAMETOOLONG, message: "Socket path is \(bytes.count) bytes; the limit is \(capacity - 1): \(path)")
        }
        withUnsafeMutableBytes(of: &address.sun_path) { $0.copyBytes(from: bytes) }
        address.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
        return try withUnsafePointer(to: &address) { pointer in
            try pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                try body($0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
    }

    /// A stream socket that doesn't leak into child processes and never raises SIGPIPE.
    static func makeSocket() throws -> Int32 {
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { throw failure("socket") }
        configure(fd)
        return fd
    }

    static func configure(_ fd: Int32) {
        _ = fcntl(fd, F_SETFD, FD_CLOEXEC)
        var on: Int32 = 1
        _ = setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, socklen_t(MemoryLayout<Int32>.size))
    }

    static func setNonBlocking(_ fd: Int32) {
        _ = fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK)
    }

    /// A connected, non-blocking socket. The thrown `Failure.code` tells "nobody home"
    /// (`ENOENT`, `ECONNREFUSED`) apart from other trouble.
    static func open(_ path: String) throws -> Int32 {
        let fd = try makeSocket()
        do {
            try withAddress(path) { address, length in
                guard Darwin.connect(fd, address, length) == 0 else { throw failure("connect to \(path)") }
            }
        } catch {
            close(fd)
            throw error
        }
        setNonBlocking(fd)
        return fd
    }

    /// True when something accepts connections at `path`.
    static func isListening(_ path: String) -> Bool {
        guard let fd = try? open(path) else { return false }
        close(fd)
        return true
    }

    /// Waits until `fd` is ready for `events` (`POLLIN`, `POLLOUT`) or the deadline passes.
    static func wait(_ fd: Int32, for events: Int32, until deadline: ContinuousClock.Instant) throws {
        while true {
            let remaining = deadline - .now
            guard remaining > .zero else { throw TimedOut() }
            let (seconds, attoseconds) = remaining.components
            let ms = Int32(clamping: seconds * 1000 + attoseconds / 1_000_000_000_000_000 + 1)
            var entry = pollfd(fd: fd, events: Int16(events), revents: 0)
            let ready = poll(&entry, 1, ms)
            if ready > 0 { return }
            if ready == 0 { throw TimedOut() }
            if errno != EINTR { throw failure("poll") }
        }
    }

    /// Writes all of `data` to a non-blocking socket.
    static func writeAll(_ fd: Int32, _ data: Data, until deadline: ContinuousClock.Instant) throws {
        try data.withUnsafeBytes { (raw: UnsafeRawBufferPointer) in
            guard let base = raw.baseAddress else { return }
            var offset = 0
            while offset < raw.count {
                let n = write(fd, base + offset, raw.count - offset)
                if n > 0 { offset += n; continue }
                let code = errno
                if n < 0 && code == EINTR { continue }
                if n < 0 && code == EAGAIN { try wait(fd, for: POLLOUT, until: deadline); continue }
                throw failure("write", code)
            }
        }
    }

    /// The next newline-terminated line from a non-blocking socket, without the newline.
    /// Bytes after it stay in `buffer` for the next call. Nil at end of stream with nothing left.
    static func readLine(_ fd: Int32, buffer: inout Data, until deadline: ContinuousClock.Instant) throws -> Data? {
        var chunk = [UInt8](repeating: 0, count: 64 << 10)
        var searched = 0
        while true {
            if let newline = newline(in: buffer, from: searched) {
                let line = Data(buffer[buffer.startIndex..<buffer.startIndex + newline])
                buffer.removeSubrange(buffer.startIndex...buffer.startIndex + newline)
                return line
            }
            searched = buffer.count
            guard buffer.count <= maxLine else { throw Failure(code: EMSGSIZE, message: "Line longer than \(maxLine) bytes") }
            let n = read(fd, &chunk, chunk.count)
            if n > 0 { buffer.append(contentsOf: chunk[0..<n]); continue }
            if n == 0 {
                defer { buffer.removeAll() }
                return buffer.isEmpty ? nil : buffer
            }
            let code = errno
            if code == EINTR { continue }
            if code == EAGAIN { try wait(fd, for: POLLIN, until: deadline); continue }
            throw failure("read", code)
        }
    }

    /// Offset of the first newline in `data` at or after `offset`.
    static func newline(in data: Data, from offset: Int) -> Int? {
        guard offset < data.count else { return nil }
        return data.withUnsafeBytes { (raw: UnsafeRawBufferPointer) -> Int? in
            guard let base = raw.baseAddress,
                  let hit = memchr(base + offset, 0x0A, raw.count - offset) else { return nil }
            return base.distance(to: UnsafeRawPointer(hit))
        }
    }
}
