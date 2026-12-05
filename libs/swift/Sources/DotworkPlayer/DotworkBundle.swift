import Compression
import Foundation

/// Loads pure-data `.dotwork` bundles in either JSON or deterministic ZIP container format
/// with zero third-party dependencies.
public struct DotworkBundle: Sendable {
    public let bundleJSON: Data
    public let posterData: Data?
    /// Optional portable ES2020 `behavior.js` script embedded in ZIP `.dotwork` bundles.
    public let behaviorJS: String?
    private let entries: [String: Data]

    public var allAssetKeys: [String] {
        entries.keys.sorted()
    }

    public init(data: Data) throws {
        if Self.isZip(data) {
            let files = try Self.readZip(data)
            guard let manifest = files["bundle.json"] else {
                throw DotworkError.invalidBundle("ZIP .dotwork archive is missing bundle.json.")
            }
            self.bundleJSON = manifest
            self.entries = files
            self.posterData = files["poster.webp"] ?? files["poster.png"]
            if let jsData = files["behavior.js"] {
                self.behaviorJS = String(data: jsData, encoding: .utf8)
            } else {
                self.behaviorJS = nil
            }
        } else {
            self.bundleJSON = data
            self.entries = [:]
            self.posterData = Self.extractInlinePoster(from: data)
            self.behaviorJS = nil
        }
    }

    public init(url: URL) throws {
        let data = try Data(contentsOf: url)
        try self.init(data: data)
    }

    public static func named(_ name: String, in bundle: Bundle = .main) throws -> DotworkBundle {
        let base = name.hasSuffix(".dotwork") ? String(name.dropLast(".dotwork".count)) : name
        guard let url = bundle.url(forResource: base, withExtension: "dotwork") else {
            throw DotworkError.invalidBundle("Could not find \(base).dotwork in bundle.")
        }
        return try DotworkBundle(url: url)
    }

    public func assetData(forKey key: String) -> Data? {
        if let direct = entries[key] {
            return direct
        }
        if let prefixed = entries["assets/\(key)"] {
            return prefixed
        }
        return nil
    }

    public static func isZip(_ data: Data) -> Bool {
        guard data.count >= 4 else { return false }
        return data[data.startIndex] == 0x50
            && data[data.startIndex + 1] == 0x4B
            && data[data.startIndex + 2] == 0x03
            && data[data.startIndex + 3] == 0x04
    }

    private static func extractInlinePoster(from json: Data) -> Data? {
        guard
            let root = try? JSONSerialization.jsonObject(with: json) as? [String: Any],
            let baked = root["baked"] as? [String: Any],
            let posterKey = baked["poster"] as? String,
            let assets = baked["assets"] as? [String: Any],
            let asset = assets[posterKey] as? [String: Any],
            let b64 = asset["dataBase64"] as? String
        else {
            return nil
        }
        return Data(base64Encoded: b64)
    }

    private static func isSafePath(_ path: String) -> Bool {
        if path.isEmpty || path.hasPrefix("/") || path.contains("\\") || path.contains(":") {
            return false
        }
        for part in path.split(separator: "/", omittingEmptySubsequences: false) {
            if part.isEmpty || part == "." || part == ".." {
                return false
            }
        }
        return true
    }

    private static func readU16(_ bytes: [UInt8], _ offset: Int) -> UInt16 {
        UInt16(bytes[offset]) | (UInt16(bytes[offset + 1]) << 8)
    }

    private static func readU32(_ bytes: [UInt8], _ offset: Int) -> UInt32 {
        UInt32(bytes[offset])
            | (UInt32(bytes[offset + 1]) << 8)
            | (UInt32(bytes[offset + 2]) << 16)
            | (UInt32(bytes[offset + 3]) << 24)
    }

    private static func readZip(_ data: Data) throws -> [String: Data] {
        let bytes = [UInt8](data)
        let n = bytes.count
        guard n >= 22 else {
            throw DotworkError.invalidBundle("Truncated ZIP archive.")
        }

        // Locate End of Central Directory (EOCD) signature 0x06054b50.
        let minOffset = max(0, n - 65_557)
        var eocd = -1
        var i = n - 22
        while i >= minOffset {
            if bytes[i] == 0x50 && bytes[i + 1] == 0x4B && bytes[i + 2] == 0x05 && bytes[i + 3] == 0x06 {
                eocd = i
                break
            }
            if i == 0 { break }
            i -= 1
        }
        guard eocd >= 0 else {
            throw DotworkError.invalidBundle("ZIP archive missing end-of-central-directory record.")
        }

        let totalEntries = Int(readU16(bytes, eocd + 10))
        let cdSize = Int(readU32(bytes, eocd + 12))
        let cdOffset = Int(readU32(bytes, eocd + 16))
        guard cdOffset >= 0, cdSize >= 0, cdOffset + cdSize <= n else {
            throw DotworkError.invalidBundle("ZIP central directory out of bounds.")
        }

        var result: [String: Data] = [:]
        var pos = cdOffset
        for _ in 0..<totalEntries {
            guard pos + 46 <= cdOffset + cdSize else {
                throw DotworkError.invalidBundle("Truncated ZIP central directory entry.")
            }
            guard bytes[pos] == 0x50 && bytes[pos + 1] == 0x4B && bytes[pos + 2] == 0x01 && bytes[pos + 3] == 0x02 else {
                throw DotworkError.invalidBundle("Invalid ZIP central directory signature.")
            }
            let method = readU16(bytes, pos + 10)
            let compSize = Int(readU32(bytes, pos + 20))
            let uncompSize = Int(readU32(bytes, pos + 24))
            let nameLen = Int(readU16(bytes, pos + 28))
            let extraLen = Int(readU16(bytes, pos + 30))
            let commentLen = Int(readU16(bytes, pos + 32))
            let localOffset = Int(readU32(bytes, pos + 42))

            let nameStart = pos + 46
            let nameEnd = nameStart + nameLen
            guard nameEnd <= n else {
                throw DotworkError.invalidBundle("ZIP entry name out of bounds.")
            }
            let name = String(decoding: bytes[nameStart..<nameEnd], as: UTF8.self)
            pos = nameEnd + extraLen + commentLen

            if name.hasSuffix("/") { continue }
            guard Self.isSafePath(name) else {
                throw DotworkError.invalidBundle("Unsafe ZIP entry path: \(name)")
            }

            guard localOffset + 30 <= n else {
                throw DotworkError.invalidBundle("ZIP local header out of bounds for \(name).")
            }
            guard bytes[localOffset] == 0x50 && bytes[localOffset + 1] == 0x4B
                    && bytes[localOffset + 2] == 0x03 && bytes[localOffset + 3] == 0x04 else {
                throw DotworkError.invalidBundle("Invalid ZIP local header signature for \(name).")
            }
            let localNameLen = Int(readU16(bytes, localOffset + 26))
            let localExtraLen = Int(readU16(bytes, localOffset + 28))
            let dataStart = localOffset + 30 + localNameLen + localExtraLen
            let dataEnd = dataStart + compSize
            guard dataStart >= 0, dataEnd <= n else {
                throw DotworkError.invalidBundle("ZIP entry payload out of bounds for \(name).")
            }

            if method == 0 {
                result[name] = Data(bytes[dataStart..<dataEnd])
            } else if method == 8 {
                let inflated = try Self.inflateRaw(bytes[dataStart..<dataEnd], expectedSize: uncompSize)
                result[name] = inflated
            } else {
                throw DotworkError.invalidBundle("Unsupported ZIP compression method \(method) for \(name).")
            }
        }
        return result
    }

    private static func inflateRaw(_ slice: ArraySlice<UInt8>, expectedSize: Int) throws -> Data {
        if expectedSize == 0 { return Data() }
        let src = Array(slice)
        var dst = [UInt8](repeating: 0, count: max(expectedSize, 64))
        let decodedSize = src.withUnsafeBufferPointer { srcBuf in
            dst.withUnsafeMutableBufferPointer { dstBuf in
                compression_decode_buffer(
                    dstBuf.baseAddress!,
                    dstBuf.count,
                    srcBuf.baseAddress!,
                    srcBuf.count,
                    nil,
                    COMPRESSION_ZLIB
                )
            }
        }
        guard decodedSize > 0 else {
            throw DotworkError.invalidBundle("Failed to inflate DEFLATE ZIP entry.")
        }
        return Data(dst.prefix(decodedSize))
    }
}
