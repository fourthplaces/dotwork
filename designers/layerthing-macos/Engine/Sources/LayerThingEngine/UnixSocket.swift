import Darwin
import Foundation

/// The little the control socket needs from BSD sockets: Unix stream sockets that never raise SIGPIPE,
/// newline-delimited reads, and waits bounded by a deadline.
enum UnixSocket {
    /// The longest request or reply line, newline excluded.
    static let maxLine = 16 << 20

    /// A system call that failed, with its errno.
    struct Failure: Error, CustomStringConvertible, LocalizedError {
        let code: Int32
        let message: String

        var description: String { message }
        var errorDescription: String? { message }
    }

    /// The deadline passed before the other end was ready.
    struct TimedOut: Error {}

    /// A failure for the call just made, read from errno.
    static func failure(_ what: String, code: Int32 = errno) -> Failure {
        Failure(code: code, message: "\(what): \(String(cString: strerror(code)))")
    }

    /// Runs `body` with a `sockaddr_un` for `path`.
    static func withAddress<T>(_ path: String, _ body: (UnsafePointer<sockaddr>, socklen_t) throws -> T) throws -> T {
        var address = sockaddr_un()
        let capacity = MemoryLayout.size(ofValue: address.sun_path)
        let bytes = Array(path.utf8)
        guard !bytes.isEmpty, bytes.count < capacity else {
            throw Failure(code: ENAMETOOLONG, message: "The socket path is too long for a Unix socket (\(bytes.count) bytes, at most \(capacity - 1)): \(path)")
        }
        address.sun_family = sa_family_t(AF_UNIX)
        address.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
        withUnsafeMutableBytes(of: &address.sun_path) { raw in
            raw.copyBytes(from: bytes)
            raw[bytes.count] = 0
        }
        let length = socklen_t(MemoryLayout<sockaddr_un>.size)
        return try withUnsafePointer(to: &address) { pointer in
            try pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { try body($0, length) }
        }
    }

    /// A Unix stream socket that closes on exec and returns EPIPE instead of raising SIGPIPE.
    static func makeSocket() throws -> Int32 {
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { throw failure("Couldn't make a socket") }
        do {
            try configure(fd)
        } catch {
            close(fd)
            throw error
        }
        return fd
    }

    /// Close-on-exec and no SIGPIPE, for sockets made here and accepted ones.
    static func configure(_ fd: Int32) throws {
        guard fcntl(fd, F_SETFD, FD_CLOEXEC) == 0 else { throw failure("Couldn't set close-on-exec") }
        var on: Int32 = 1
        guard setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, socklen_t(MemoryLayout<Int32>.size)) == 0 else {
            throw failure("Couldn't turn off SIGPIPE")
        }
    }

    static func setNonBlocking(_ fd: Int32) throws {
        let flags = fcntl(fd, F_GETFL)
        guard flags >= 0, fcntl(fd, F_SETFL, flags | O_NONBLOCK) == 0 else { throw failure("Couldn't make the socket non-blocking") }
    }

    /// A connected, non-blocking socket to the listener at `path`.
    static func open(_ path: String) throws -> Int32 {
        let fd = try makeSocket()
        do {
            let result = try withAddress(path) { connect(fd, $0, $1) }
            guard result == 0 else { throw failure("Couldn't connect to \(path)") }
            try setNonBlocking(fd)
        } catch {
            close(fd)
            throw error
        }
        return fd
    }

    /// Whether something accepts connections at `path`.
    static func isListening(_ path: String) -> Bool {
        guard let fd = try? open(path) else { return false }
        close(fd)
        return true
    }

    /// Waits until `fd` is ready for `events` (POLLIN or POLLOUT), the other end hangs up, or `deadline`
    /// passes. Nil waits as long as it takes.
    static func wait(_ fd: Int32, for events: Int16, until deadline: ContinuousClock.Instant?) throws {
        while true {
            var timeout: Int32 = -1
            if let deadline {
                let left = ContinuousClock.now.duration(to: deadline)
                guard left > .zero else { throw TimedOut() }
                let (seconds, attoseconds) = left.components
                let milliseconds = seconds * 1000 + attoseconds / 1_000_000_000_000_000 + 1
                timeout = Int32(clamping: milliseconds)
            }
            var entry = pollfd(fd: fd, events: events, revents: 0)
            let ready = poll(&entry, 1, timeout)
            if ready > 0 { return }
            if ready == 0 { continue }
            if errno == EINTR { continue }
            throw failure("Couldn't wait on the socket")
        }
    }

    /// Writes every byte of `data`, waiting while the socket is full.
    static func writeAll(_ fd: Int32, _ data: Data, until deadline: ContinuousClock.Instant) throws {
        try send(fd, data, until: deadline)
    }

    /// `writeAll` with an optional deadline.
    static func send(_ fd: Int32, _ data: Data, until deadline: ContinuousClock.Instant?) throws {
        try data.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return }
            var offset = 0
            while offset < raw.count {
                let sent = Darwin.send(fd, base + offset, raw.count - offset, 0)
                if sent > 0 {
                    offset += sent
                } else if sent < 0 && (errno == EAGAIN || errno == EWOULDBLOCK) {
                    try wait(fd, for: Int16(POLLOUT), until: deadline)
                } else if sent < 0 && errno == EINTR {
                    continue
                } else {
                    throw failure("Couldn't write to the socket")
                }
            }
        }
    }

    /// Up to 64 KB more, appended to `buffer`. False at the end of the stream.
    static func receive(_ fd: Int32, into buffer: inout Data, until deadline: ContinuousClock.Instant?) throws -> Bool {
        var chunk = [UInt8](repeating: 0, count: 64 << 10)
        while true {
            let count = recv(fd, &chunk, chunk.count, 0)
            if count > 0 {
                buffer.append(contentsOf: chunk[0..<count])
                return true
            }
            if count == 0 { return false }
            switch errno {
            case EAGAIN, EWOULDBLOCK: try wait(fd, for: Int16(POLLIN), until: deadline)
            case EINTR: continue
            case ECONNRESET: return false
            default: throw failure("Couldn't read from the socket")
            }
        }
    }

    /// The next line from `fd`, without its newline, keeping what follows in `buffer`. At the end of the
    /// stream, a last line with no newline comes back as it is, and then nil.
    static func readLine(_ fd: Int32, buffer: inout Data, until deadline: ContinuousClock.Instant) throws -> Data? {
        try nextLine(fd, buffer: &buffer, until: deadline)
    }

    /// `readLine` with an optional deadline.
    static func nextLine(_ fd: Int32, buffer: inout Data, until deadline: ContinuousClock.Instant?) throws -> Data? {
        var searched = 0
        while true {
            if let end = newline(in: buffer, from: searched) {
                let line = buffer[buffer.startIndex..<end]
                buffer = Data(buffer[(end + 1)...])
                return Data(line)
            }
            searched = buffer.count
            guard try receive(fd, into: &buffer, until: deadline) else {
                guard !buffer.isEmpty else { return nil }
                let last = buffer
                buffer = Data()
                return last
            }
        }
    }

    /// The index of the first newline at or after `offset` bytes in.
    static func newline(in data: Data, from offset: Int) -> Data.Index? {
        let start = data.index(data.startIndex, offsetBy: Swift.min(offset, data.count))
        return data[start...].firstIndex(of: 0x0A)
    }
}
