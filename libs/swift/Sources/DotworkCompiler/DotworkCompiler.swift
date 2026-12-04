import DotworkPlayer
import Foundation

#if os(macOS)
import CDotworkCompilerFFI
#endif

public enum DotworkCompilerError: Error, LocalizedError, Sendable {
    case unsupportedPlatform
    case compileFailed(String)
    case encodingError(String)

    public var errorDescription: String? {
        switch self {
        case .unsupportedPlatform:
            return "DotworkCompiler is only available on macOS."
        case .compileFailed(let msg):
            return msg
        case .encodingError(let msg):
            return msg
        }
    }
}

public struct DotworkCompileRequest: Encodable, Sendable {
    public var input: String
    public var targets: [String]?
    public var set: [String: JSONAny]?
    public var roles: [String: String]?
    public var scene: String?
    public var seed: String?
    public var spicesDir: String?
    public var outPath: String?
    public var swiftPath: String?
    public var typesPath: String?
    public var kotlinPath: String?
    public var container: String?
    public var includeBundleJson: Bool?

    public init(
        input: String,
        targets: [String]? = ["web", "ios", "android"],
        set: [String: JSONAny]? = nil,
        roles: [String: String]? = nil,
        scene: String? = nil,
        seed: String? = nil,
        spicesDir: String? = nil,
        outPath: String? = nil,
        swiftPath: String? = nil,
        typesPath: String? = nil,
        kotlinPath: String? = nil,
        container: String? = nil,
        includeBundleJson: Bool? = nil
    ) {
        self.input = input
        self.targets = targets
        self.set = set
        self.roles = roles
        self.scene = scene
        self.seed = seed
        self.spicesDir = spicesDir
        self.outPath = outPath
        self.swiftPath = swiftPath
        self.typesPath = typesPath
        self.kotlinPath = kotlinPath
        self.container = container
        self.includeBundleJson = includeBundleJson
    }
}

public enum JSONAny: Codable, Sendable, Equatable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)

    public init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() { self = .null }
        else if let b = try? c.decode(Bool.self) { self = .bool(b) }
        else if let n = try? c.decode(Double.self) { self = .number(n) }
        else if let s = try? c.decode(String.self) { self = .string(s) }
        else { throw DecodingError.dataCorruptedError(in: c, debugDescription: "Unsupported JSONAny value") }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        switch self {
        case .null: try c.encodeNil()
        case .bool(let b): try c.encode(b)
        case .number(let n): try c.encode(n)
        case .string(let s): try c.encode(s)
        }
    }
}

public struct DotworkCompileResult: Codable, Sendable {
    public let ok: Bool
    public let error: String?
    public let outPath: String?
    public let container: String?
    public let bytes: Int?
    public let skinHash: String?
    public let ran: [String]?
    public let kept: [String]?
    public let bundleJson: String?
}

public struct DotworkCheckResult: Codable, Sendable {
    public let ok: Bool
    public let name: String?
    public let problems: [String]?
    public let warnings: [String]?
}

public struct DotworkInspectPass: Codable, Sendable, Identifiable, Equatable {
    public let id: String
    public let kind: String
    public let stage: String
    public let output: String
}

public struct DotworkInspectResult: Codable, Sendable {
    public let ok: Bool
    public let error: String?
    public let name: String?
    public let about: String?
    public let runtimeClass: String?
    public let skinHash: String?
    public let defaultRoles: [String: String]
    public let passes: [DotworkInspectPass]
    public let interface: DotworkInterface?

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.ok = try c.decode(Bool.self, forKey: .ok)
        self.error = try c.decodeIfPresent(String.self, forKey: .error)
        self.name = try c.decodeIfPresent(String.self, forKey: .name)
        self.about = try c.decodeIfPresent(String.self, forKey: .about)
        self.runtimeClass = try c.decodeIfPresent(String.self, forKey: .runtimeClass)
        self.skinHash = try c.decodeIfPresent(String.self, forKey: .skinHash)
        self.defaultRoles = try c.decodeIfPresent([String: String].self, forKey: .defaultRoles) ?? [:]
        self.passes = try c.decodeIfPresent([DotworkInspectPass].self, forKey: .passes) ?? []
        self.interface = try c.decodeIfPresent(DotworkInterface.self, forKey: .interface)
    }
}

/// Stateless macOS-only in-process compiler wrapping `dotwork-export` + `dotwork-shader`.
public enum DotworkCompiler {
    /// Fast, zero-compile metadata inspection for a `skin.json` folder, `module.json` folder,
    /// or compiled `.dotwork` bundle. Never runs shader compilation or writes temp files.
    public static func inspect(path: URL) throws -> DotworkInspectResult {
        #if os(macOS)
        let rawPtr = path.path.withCString { dotwork_compiler_inspect_json($0) }
        guard let rawPtr else {
            throw DotworkCompilerError.compileFailed("Inspect returned null.")
        }
        defer { dotwork_compiler_string_free(rawPtr) }
        let replyStr = String(cString: rawPtr)
        let result = try JSONDecoder().decode(DotworkInspectResult.self, from: Data(replyStr.utf8))
        if !result.ok {
            throw DotworkCompilerError.compileFailed(result.error ?? "Inspect failed.")
        }
        return result
        #else
        throw DotworkCompilerError.unsupportedPlatform
        #endif
    }
    public static func compile(_ request: DotworkCompileRequest) throws -> DotworkCompileResult {
        #if os(macOS)
        let data = try JSONEncoder().encode(request)
        guard let reqStr = String(data: data, encoding: .utf8) else {
            throw DotworkCompilerError.encodingError("Failed to encode compile request.")
        }
        let rawPtr = reqStr.withCString { dotwork_compiler_compile_json($0) }
        guard let rawPtr else {
            throw DotworkCompilerError.compileFailed("Compiler returned null.")
        }
        defer { dotwork_compiler_string_free(rawPtr) }
        let replyStr = String(cString: rawPtr)
        let result = try JSONDecoder().decode(DotworkCompileResult.self, from: Data(replyStr.utf8))
        if !result.ok {
            throw DotworkCompilerError.compileFailed(result.error ?? "Compilation failed.")
        }
        return result
        #else
        throw DotworkCompilerError.unsupportedPlatform
        #endif
    }

    public static func check(path: URL) throws -> DotworkCheckResult {
        #if os(macOS)
        let rawPtr = path.path.withCString { dotwork_compiler_check_json($0) }
        guard let rawPtr else {
            throw DotworkCompilerError.compileFailed("Check returned null.")
        }
        defer { dotwork_compiler_string_free(rawPtr) }
        let replyStr = String(cString: rawPtr)
        return try JSONDecoder().decode(DotworkCheckResult.self, from: Data(replyStr.utf8))
        #else
        throw DotworkCompilerError.unsupportedPlatform
        #endif
    }
}
