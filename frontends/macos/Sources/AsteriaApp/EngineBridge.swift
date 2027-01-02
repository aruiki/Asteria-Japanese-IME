// libasteria_engine_ffi.dylib への薄い dlopen / dlsym ラッパー。
// シグネチャは crates/asteria-engine-ffi/include/asteria_engine.h (ABI version 1) と一致させる。
#if os(macOS)
import AsteriaCore
import Darwin
import Foundation

public enum AsteriaEngineABI {
    public static let expectedVersion: UInt32 = 1

    // 戻り値
    public static let ok: Int32 = 0
    public static let notReady: Int32 = 1
    public static let failed: Int32 = 2
    public static let timeout: Int32 = 3
    public static let invalid: Int32 = 4
    public static let noAI: Int32 = 5

    // 状態
    public static let statusLoading: Int32 = 0
    public static let statusReady: Int32 = 1
    public static let statusFailed: Int32 = 2

    // 候補の出どころ
    public static let sourceLattice: Int32 = 0
    public static let sourceExtra: Int32 = 1
    public static let sourceGenerated: Int32 = 2
    public static let sourceCorrected: Int32 = 3
}

/// C 構造体 `AsteriaEngineKey` 互換レイアウト。
public struct CAsteriaEngineKey {
    public var key: UnsafePointer<CChar>?
    public var timeMs: UInt64

    public init(key: UnsafePointer<CChar>?, timeMs: UInt64) {
        self.key = key
        self.timeMs = timeMs
    }
}

/// C 構造体 `AsteriaEngineSegment` 互換レイアウト。
public struct CAsteriaEngineSegment {
    public var readingChars: UInt32
    public var surface: UnsafePointer<CChar>?

    public init(readingChars: UInt32, surface: UnsafePointer<CChar>?) {
        self.readingChars = readingChars
        self.surface = surface
    }
}

/// C 構造体 `AsteriaEngineSentence` 互換レイアウト。
public struct CAsteriaEngineSentence {
    public var segments: UnsafePointer<CAsteriaEngineSegment>?
    public var segmentCount: Int

    public init(segments: UnsafePointer<CAsteriaEngineSegment>?, segmentCount: Int) {
        self.segments = segments
        self.segmentCount = segmentCount
    }
}

/// C 構造体 `AsteriaEngineLearnSegment` 互換レイアウト。
public struct CAsteriaEngineLearnSegment {
    public var reading: UnsafePointer<CChar>?
    public var chosen: UnsafePointer<CChar>?
    public var first: UnsafePointer<CChar>?

    public init(reading: UnsafePointer<CChar>?, chosen: UnsafePointer<CChar>?, first: UnsafePointer<CChar>?) {
        self.reading = reading
        self.chosen = chosen
        self.first = first
    }
}

public struct EngineCandidate: Equatable, Sendable {
    public let surface: String
    public let reading: String
    public let source: Int32
}

public struct EngineKeyStroke: Equatable, Sendable {
    public let key: String
    public let timeMs: UInt64

    public init(key: String, timeMs: UInt64) {
        self.key = key
        self.timeMs = timeMs
    }
}

public struct LearnSegment: Equatable, Sendable {
    public let reading: String
    public let chosen: String
    public let first: String

    public init(reading: String, chosen: String, first: String) {
        self.reading = reading
        self.chosen = chosen
        self.first = first
    }
}

public struct MiswrittenSpan: Equatable, Sendable {
    public let begin: UInt32
    public let length: UInt32
    public let right: String
}

public enum EngineBridgeError: Error, CustomStringConvertible {
    case libraryNotFound(String)
    case missingSymbol(String)
    case abiMismatch(expected: UInt32, actual: UInt32)
    case openFailed
    case status(Int32)

    public var description: String {
        switch self {
        case .libraryNotFound(let reason): return "libasteria_engine_ffi.dylib を開けません: \(reason)"
        case .missingSymbol(let name): return "必要なシンボルが見つかりません: \(name)"
        case .abiMismatch(let exp, let act): return "ABI 版不一致 (expected=\(exp), actual=\(act))"
        case .openFailed: return "asteria_engine_open が NULL を返しました"
        case .status(let code): return "エンジン呼び出しが失敗しました (code=\(code))"
        }
    }
}

/// `libasteria_engine_ffi.dylib` を動的に読み込んで直接呼ぶブリッジ。
/// すべての入力クライアントで 1 つのインスタンス (`shared`) を共有する。
public final class EngineBridge: @unchecked Sendable {
    /// 入力文字を含めないメタデータ専用の診断ログ (`~/Library/Logs/Asteria.log`)。
    public static func log(_ message: String) {
        let logDir = (NSHomeDirectory() as NSString).appendingPathComponent("Library/Logs")
        let logPath = (logDir as NSString).appendingPathComponent("Asteria.log")
        let line = "[\(ISO8601DateFormatter().string(from: Date()))] \(message)\n"
        guard let data = line.data(using: .utf8) else { return }
        let fm = FileManager.default
        if !fm.fileExists(atPath: logDir) {
            try? fm.createDirectory(atPath: logDir, withIntermediateDirectories: true)
        }
        if fm.fileExists(atPath: logPath), let handle = FileHandle(forWritingAtPath: logPath) {
            handle.seekToEndOfFile()
            handle.write(data)
            handle.closeFile()
        } else {
            fm.createFile(atPath: logPath, contents: data)
        }
    }

    /// 全入力クライアントで共有する単一エンジンインスタンス。
    /// dylib が見つからない環境では `nil` となり、状態機械が ADR 0067 に従いフォールバックする。
    public static let shared: EngineBridge? = {
        let path = defaultDylibPath()
        do {
            let bridge = try EngineBridge(dylibPath: path)
            log("EngineBridge loaded dylib: \(path)")
            return bridge
        } catch {
            log("EngineBridge FAILED to load dylib (\(path)): \(error)")
            return nil
        }
    }()

    private let lock = NSLock()
    private let handle: UnsafeMutableRawPointer
    private var engine: OpaquePointer?
    private var switchless: OpaquePointer?

    // 必須シンボル
    private let fnAbiVersion: @convention(c) () -> UInt32
    private let fnOpen: @convention(c) (
        UnsafePointer<CChar>?, UnsafePointer<CChar>?, UnsafePointer<CChar>?,
        UnsafePointer<CChar>?, Int32, UnsafePointer<CChar>?, Int32
    ) -> OpaquePointer?
    private let fnStatus: @convention(c) (OpaquePointer?) -> Int32
    private let fnChoose: @convention(c) (
        OpaquePointer?, UnsafeRawPointer?, Int,
        UnsafePointer<CChar>?, UnsafePointer<CChar>?, UnsafePointer<CChar>?,
        UnsafeRawPointer?, Int, UInt32,
        UnsafeMutablePointer<OpaquePointer?>?
    ) -> Int32
    private let fnResultCount: @convention(c) (OpaquePointer?) -> Int
    private let fnResultSource: @convention(c) (OpaquePointer?, Int) -> Int32
    private let fnResultReading: @convention(c) (OpaquePointer?, Int) -> UnsafePointer<CChar>?
    private let fnResultSurface: @convention(c) (OpaquePointer?, Int) -> UnsafePointer<CChar>?
    private let fnResultFree: @convention(c) (OpaquePointer?) -> Void
    private let fnLearn: @convention(c) (
        OpaquePointer?, UnsafePointer<CChar>?, UnsafePointer<CChar>?,
        UnsafeRawPointer?, Int
    ) -> Int32
    private let fnCancel: @convention(c) (OpaquePointer?) -> Void
    private let fnClose: @convention(c) (OpaquePointer?) -> Void

    // 任意シンボル (古い dylib に無くても動作させる)
    private let fnSetEffort: (@convention(c) (OpaquePointer?, Int32) -> Void)?
    private let fnSetThinkPreset: (@convention(c) (OpaquePointer?, Int32) -> Void)?
    private let fnSetIdleUnload: (@convention(c) (OpaquePointer?, Int32) -> Void)?
    private let fnFindMiswritten: (@convention(c) (
        OpaquePointer?, UnsafePointer<CChar>?, UnsafePointer<CChar>?,
        UnsafePointer<CChar>?, UInt32, UnsafeMutablePointer<OpaquePointer?>?
    ) -> Int32)?
    private let fnMiswrittenCount: (@convention(c) (OpaquePointer?) -> Int)?
    private let fnMiswrittenBegin: (@convention(c) (OpaquePointer?, Int) -> UInt32)?
    private let fnMiswrittenLength: (@convention(c) (OpaquePointer?, Int) -> UInt32)?
    private let fnMiswrittenRight: (@convention(c) (OpaquePointer?, Int) -> UnsafePointer<CChar>?)?
    private let fnMiswrittenFree: (@convention(c) (OpaquePointer?) -> Void)?
    private let fnSwitchlessOpen: (@convention(c) (UnsafePointer<CChar>?, UnsafePointer<CChar>?) -> OpaquePointer?)?
    private let fnSwitchlessSplit: (@convention(c) (
        OpaquePointer?, UnsafePointer<CChar>?, UnsafePointer<CChar>?,
        Int32, UnsafeMutablePointer<UInt32>?, UnsafeMutablePointer<UInt8>?, Int
    ) -> Int)?
    private let fnSwitchlessClose: (@convention(c) (OpaquePointer?) -> Void)?

    public init(dylibPath: String? = nil) throws {
        let resolvedPath = dylibPath ?? Self.defaultDylibPath()
        guard let h = dlopen(resolvedPath, RTLD_NOW | RTLD_LOCAL) else {
            let reason = dlerror().map { String(cString: $0) } ?? "unknown error"
            throw EngineBridgeError.libraryNotFound(reason)
        }
        self.handle = h

        func loadRequired<T>(_ symbol: String, as type: T.Type) throws -> T {
            guard let ptr = dlsym(h, symbol) else {
                dlclose(h)
                throw EngineBridgeError.missingSymbol(symbol)
            }
            return unsafeBitCast(ptr, to: T.self)
        }
        func loadOptional<T>(_ symbol: String, as type: T.Type) -> T? {
            guard let ptr = dlsym(h, symbol) else { return nil }
            return unsafeBitCast(ptr, to: T.self)
        }

        fnAbiVersion = try loadRequired("asteria_engine_abi_version", as: (@convention(c) () -> UInt32).self)
        let actualVersion = fnAbiVersion()
        guard actualVersion == AsteriaEngineABI.expectedVersion else {
            dlclose(h)
            throw EngineBridgeError.abiMismatch(expected: AsteriaEngineABI.expectedVersion, actual: actualVersion)
        }

        fnOpen = try loadRequired("asteria_engine_open", as: (@convention(c) (
            UnsafePointer<CChar>?, UnsafePointer<CChar>?, UnsafePointer<CChar>?,
            UnsafePointer<CChar>?, Int32, UnsafePointer<CChar>?, Int32
        ) -> OpaquePointer?).self)
        fnStatus = try loadRequired("asteria_engine_status", as: (@convention(c) (OpaquePointer?) -> Int32).self)
        fnChoose = try loadRequired("asteria_engine_choose", as: (@convention(c) (
            OpaquePointer?, UnsafeRawPointer?, Int,
            UnsafePointer<CChar>?, UnsafePointer<CChar>?, UnsafePointer<CChar>?,
            UnsafeRawPointer?, Int, UInt32,
            UnsafeMutablePointer<OpaquePointer?>?
        ) -> Int32).self)
        fnResultCount = try loadRequired("asteria_engine_result_count", as: (@convention(c) (OpaquePointer?) -> Int).self)
        fnResultSource = try loadRequired("asteria_engine_result_source", as: (@convention(c) (OpaquePointer?, Int) -> Int32).self)
        fnResultReading = try loadRequired("asteria_engine_result_reading", as: (@convention(c) (OpaquePointer?, Int) -> UnsafePointer<CChar>?).self)
        fnResultSurface = try loadRequired("asteria_engine_result_surface", as: (@convention(c) (OpaquePointer?, Int) -> UnsafePointer<CChar>?).self)
        fnResultFree = try loadRequired("asteria_engine_result_free", as: (@convention(c) (OpaquePointer?) -> Void).self)
        fnLearn = try loadRequired("asteria_engine_learn", as: (@convention(c) (
            OpaquePointer?, UnsafePointer<CChar>?, UnsafePointer<CChar>?,
            UnsafeRawPointer?, Int
        ) -> Int32).self)
        fnCancel = try loadRequired("asteria_engine_cancel", as: (@convention(c) (OpaquePointer?) -> Void).self)
        fnClose = try loadRequired("asteria_engine_close", as: (@convention(c) (OpaquePointer?) -> Void).self)

        fnSetEffort = loadOptional("asteria_engine_set_effort", as: (@convention(c) (OpaquePointer?, Int32) -> Void).self)
        fnSetThinkPreset = loadOptional("asteria_engine_set_think_preset", as: (@convention(c) (OpaquePointer?, Int32) -> Void).self)
        fnSetIdleUnload = loadOptional("asteria_engine_set_idle_unload", as: (@convention(c) (OpaquePointer?, Int32) -> Void).self)
        fnFindMiswritten = loadOptional("asteria_engine_find_miswritten", as: (@convention(c) (
            OpaquePointer?, UnsafePointer<CChar>?, UnsafePointer<CChar>?,
            UnsafePointer<CChar>?, UInt32, UnsafeMutablePointer<OpaquePointer?>?
        ) -> Int32).self)
        fnMiswrittenCount = loadOptional("asteria_engine_miswritten_count", as: (@convention(c) (OpaquePointer?) -> Int).self)
        fnMiswrittenBegin = loadOptional("asteria_engine_miswritten_begin", as: (@convention(c) (OpaquePointer?, Int) -> UInt32).self)
        fnMiswrittenLength = loadOptional("asteria_engine_miswritten_length", as: (@convention(c) (OpaquePointer?, Int) -> UInt32).self)
        fnMiswrittenRight = loadOptional("asteria_engine_miswritten_right", as: (@convention(c) (OpaquePointer?, Int) -> UnsafePointer<CChar>?).self)
        fnMiswrittenFree = loadOptional("asteria_engine_miswritten_free", as: (@convention(c) (OpaquePointer?) -> Void).self)
        fnSwitchlessOpen = loadOptional("asteria_switchless_open", as: (@convention(c) (UnsafePointer<CChar>?, UnsafePointer<CChar>?) -> OpaquePointer?).self)
        fnSwitchlessSplit = loadOptional("asteria_switchless_split", as: (@convention(c) (
            OpaquePointer?, UnsafePointer<CChar>?, UnsafePointer<CChar>?,
            Int32, UnsafeMutablePointer<UInt32>?, UnsafeMutablePointer<UInt8>?, Int
        ) -> Int).self)
        fnSwitchlessClose = loadOptional("asteria_switchless_close", as: (@convention(c) (OpaquePointer?) -> Void).self)
    }

    deinit {
        lock.lock()
        if let sw = switchless {
            fnSwitchlessClose?(sw)
            switchless = nil
        }
        if let eng = engine {
            fnClose(eng)
            engine = nil
        }
        lock.unlock()
        dlclose(handle)
    }

    public static func defaultDylibPath() -> String {
        if let frameworks = Bundle.main.privateFrameworksPath {
            let bundled = (frameworks as NSString).appendingPathComponent("libasteria_engine_ffi.dylib")
            if FileManager.default.fileExists(atPath: bundled) {
                return bundled
            }
        }
        return "libasteria_engine_ffi.dylib"
    }

    /// 既定パス (`EnginePaths`) を使ってエンジンが未起動であれば開く。
    @discardableResult
    public func warmUp(settings: AsteriaSettings = SettingsModel().settings) -> Bool {
        lock.lock()
        if engine != nil {
            lock.unlock()
            return true
        }
        lock.unlock()

        let paths = EnginePaths.resolve()
        guard FileManager.default.fileExists(atPath: paths.dictPath) else {
            Self.log("warmUp: dict not found at \(paths.dictPath)")
            return false
        }
        Self.log("warmUp: opening dict=\(paths.dictPath) modelDir=\(paths.modelDir ?? "nil")")
        do {
            try open(
                dictPath: paths.dictPath,
                modelDir: paths.modelDir,
                runtimeDir: Bundle.main.privateFrameworksPath,
                tier: "standard",
                useGPU: true,
                historyPath: settings.userLearningEnabled ? paths.historyPath : nil,
                useContextDefaults: settings.useContextDefaults
            )
            setThinkPreset(Int32(settings.thinkPreset))
            if settings.idleUnloadSeconds > 0 {
                setIdleUnload(seconds: Int32(settings.idleUnloadSeconds))
            }
            Self.log("warmUp: opened engine, status=\(status)")
            return true
        } catch {
            Self.log("warmUp: open failed: \(error)")
            return false
        }
    }

    public func open(
        dictPath: String,
        modelDir: String?,
        runtimeDir: String? = nil,
        tier: String = "standard",
        useGPU: Bool = true,
        historyPath: String? = nil,
        useContextDefaults: Bool = true
    ) throws {
        let opened = dictPath.withCString { cDict in
            tier.withCString { cTier in
                withOptionalCString(modelDir) { cModel in
                    withOptionalCString(runtimeDir) { cRuntime in
                        withOptionalCString(historyPath) { cHistory in
                            fnOpen(cDict, cModel, cRuntime, cTier, useGPU ? 1 : 0, cHistory, useContextDefaults ? 1 : 0)
                        }
                    }
                }
            }
        }
        guard let opened else {
            throw EngineBridgeError.openFailed
        }
        lock.lock()
        let previous = engine
        engine = opened
        lock.unlock()
        if let previous {
            fnClose(previous)
        }
    }

    public var status: Int32 {
        lock.lock()
        let eng = engine
        lock.unlock()
        guard let eng else { return AsteriaEngineABI.statusFailed }
        return fnStatus(eng)
    }

    public func setThinkPreset(_ preset: Int32) {
        lock.lock()
        let eng = engine
        lock.unlock()
        guard let eng else { return }
        fnSetThinkPreset?(eng, preset)
    }

    public func setEffort(_ level: Int32) {
        lock.lock()
        let eng = engine
        lock.unlock()
        guard let eng else { return }
        fnSetEffort?(eng, level)
    }

    public func setIdleUnload(seconds: Int32) {
        lock.lock()
        let eng = engine
        lock.unlock()
        fnSetIdleUnload?(eng, seconds)
    }

    public func cancel() {
        lock.lock()
        let eng = engine
        lock.unlock()
        guard let eng else { return }
        fnCancel(eng)
    }

    public func choose(
        reading: String,
        keys: [EngineKeyStroke] = [],
        leftContext: String? = nil,
        followingContext: String? = nil,
        timeoutMs: UInt32 = AsteriaConstants.defaultTimeoutMs
    ) throws -> [EngineCandidate] {
        lock.lock()
        let eng = engine
        lock.unlock()
        guard let eng else { throw EngineBridgeError.status(AsteriaEngineABI.failed) }

        // 呼び出し中ずっと有効な打鍵キー文字列バッファを保持する (タイポ補正用)。
        let keyCopies = keys.map { strdup($0.key) }
        defer {
            for ptr in keyCopies { if let ptr { free(ptr) } }
        }
        let cKeys: [CAsteriaEngineKey] = keys.indices.map { i in
            CAsteriaEngineKey(
                key: keyCopies[i].map { UnsafePointer($0) },
                timeMs: keys[i].timeMs
            )
        }

        var outPtr: OpaquePointer?
        let rc = reading.withCString { cReading in
            withOptionalCString(leftContext) { cLeft in
                withOptionalCString(followingContext) { cFollowing in
                    cKeys.withUnsafeBufferPointer { keyBuf in
                        fnChoose(
                            eng,
                            keyBuf.baseAddress.map { UnsafeRawPointer($0) },
                            keyBuf.count,
                            cReading,
                            cLeft,
                            cFollowing,
                            nil,
                            0,
                            timeoutMs,
                            &outPtr
                        )
                    }
                }
            }
        }
        guard rc == AsteriaEngineABI.ok, let result = outPtr else {
            throw EngineBridgeError.status(rc)
        }
        defer { fnResultFree(result) }

        let count = fnResultCount(result)
        var candidates: [EngineCandidate] = []
        candidates.reserveCapacity(count)
        for i in 0..<count {
            let surface = fnResultSurface(result, i).map { String(cString: $0) } ?? ""
            let candReading = fnResultReading(result, i).map { String(cString: $0) } ?? reading
            let source = fnResultSource(result, i)
            candidates.append(EngineCandidate(surface: surface, reading: candReading, source: source))
        }
        return candidates
    }

    /// 確定結果をエンジンの学習へ渡す (`asteria_engine_learn`)。
    @discardableResult
    public func learn(
        reading: String,
        leftContext: String? = nil,
        segments: [LearnSegment]
    ) -> Bool {
        lock.lock()
        let eng = engine
        lock.unlock()
        guard let eng, !segments.isEmpty else { return false }

        // 呼び出し中ずっと有効な C 文字列バッファを保持する。
        let readingCopies = segments.map { strdup($0.reading) }
        let chosenCopies = segments.map { strdup($0.chosen) }
        let firstCopies = segments.map { strdup($0.first) }
        defer {
            for ptr in readingCopies { if let ptr { free(ptr) } }
            for ptr in chosenCopies { if let ptr { free(ptr) } }
            for ptr in firstCopies { if let ptr { free(ptr) } }
        }

        let cSegments = segments.indices.map { i in
            CAsteriaEngineLearnSegment(
                reading: readingCopies[i].map { UnsafePointer($0) },
                chosen: chosenCopies[i].map { UnsafePointer($0) },
                first: firstCopies[i].map { UnsafePointer($0) }
            )
        }

        let rc = reading.withCString { cReading in
            withOptionalCString(leftContext) { cLeft in
                cSegments.withUnsafeBufferPointer { buf in
                    fnLearn(eng, cReading, cLeft, buf.baseAddress.map { UnsafeRawPointer($0) }, buf.count)
                }
            }
        }
        return rc == AsteriaEngineABI.ok
    }

    public func findMiswritten(
        leftContext: String?,
        reading: String,
        text: String,
        timeoutMs: UInt32 = 1500
    ) -> [MiswrittenSpan] {
        lock.lock()
        let eng = engine
        lock.unlock()
        guard let eng,
              let fnFind = fnFindMiswritten,
              let fnCount = fnMiswrittenCount,
              let fnBegin = fnMiswrittenBegin,
              let fnLength = fnMiswrittenLength,
              let fnRight = fnMiswrittenRight,
              let fnFree = fnMiswrittenFree else {
            return []
        }
        var outPtr: OpaquePointer?
        let rc = withOptionalCString(leftContext) { cLeft in
            reading.withCString { cReading in
                text.withCString { cText in
                    fnFind(eng, cLeft, cReading, cText, timeoutMs, &outPtr)
                }
            }
        }
        guard rc == AsteriaEngineABI.ok, let found = outPtr else {
            return []
        }
        defer { fnFree(found) }
        let count = fnCount(found)
        var spans: [MiswrittenSpan] = []
        spans.reserveCapacity(count)
        for i in 0..<count {
            let right = fnRight(found, i).map { String(cString: $0) } ?? ""
            spans.append(MiswrittenSpan(begin: fnBegin(found, i), length: fnLength(found, i), right: right))
        }
        return spans
    }

    public func openSwitchless(dictPath: String, dataDir: String) -> Bool {
        guard let fnOpen = fnSwitchlessOpen else { return false }
        let opened = dictPath.withCString { cDict in
            dataDir.withCString { cDir in
                fnOpen(cDict, cDir)
            }
        }
        guard let opened else { return false }
        lock.lock()
        let prev = switchless
        switchless = opened
        lock.unlock()
        if let prev {
            fnSwitchlessClose?(prev)
        }
        return true
    }

    public func splitSwitchless(keys: String, leftContext: String?, finished: Bool) -> [(end: UInt32, isEnglish: Bool)] {
        lock.lock()
        let sw = switchless
        lock.unlock()
        guard let sw, let fnSplit = fnSwitchlessSplit else { return [] }
        let capacity = 64
        var ends = [UInt32](repeating: 0, count: capacity)
        var english = [UInt8](repeating: 0, count: capacity)
        let count = keys.withCString { cKeys in
            withOptionalCString(leftContext) { cLeft in
                ends.withUnsafeMutableBufferPointer { endsBuf in
                    english.withUnsafeMutableBufferPointer { engBuf in
                        fnSplit(sw, cKeys, cLeft, finished ? 1 : 0, endsBuf.baseAddress, engBuf.baseAddress, capacity)
                    }
                }
            }
        }
        guard count > 0 else { return [] }
        return (0..<min(count, capacity)).map { (end: ends[$0], isEnglish: english[$0] != 0) }
    }

    private func withOptionalCString<R>(_ string: String?, _ body: (UnsafePointer<CChar>?) -> R) -> R {
        guard let string else { return body(nil) }
        return string.withCString(body)
    }
}
#endif
