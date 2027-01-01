// スタンドアロン単一プロセス macOS アプリ向けの共通型定義。
// AppKit / InputMethodKit 非依存の純粋 Swift。

import Foundation

/// Asteria macOS フロントエンド共通定数。
public enum AsteriaConstants {
    /// AI 変換結果を待つ既定タイムアウト秒数 (ADR 0067)。
    public static let defaultTimeoutSeconds: TimeInterval = 3.0
    /// `asteria_engine_choose` へ渡す既定タイムアウト (ミリ秒)。
    public static let defaultTimeoutMs: UInt32 = 3000
}

/// 入力モード。
public enum InputMode: Int32, Codable, Equatable, Sendable {
    case direct = 0
    case hiragana = 1
    case fullKatakana = 2
    case halfKatakana = 3
    case fullASCII = 4
}

/// 候補の出どころ (`asteria_engine.h` の `ASTERIA_ENGINE_SOURCE_*` と一致)。
public enum CandidateSource: Int32, Codable, Equatable, Sendable {
    /// Rust ラティス由来。
    case lattice = 0
    /// 呼び出し側が渡した追加候補。
    case extra = 1
    /// AI が生成した文。
    case generated = 2
    /// 打ち間違いを補正した文。
    case corrected = 3

    public var label: String {
        switch self {
        case .lattice: return ""
        case .extra: return ""
        case .generated: return "AI"
        case .corrected: return "補正"
        }
    }
}

/// 変換候補 1 件。
public struct Candidate: Codable, Equatable, Sendable {
    public var surface: String
    public var reading: String
    public var source: CandidateSource
    public var annotation: String

    public init(
        surface: String,
        reading: String = "",
        source: CandidateSource = .lattice,
        annotation: String? = nil
    ) {
        self.surface = surface
        self.reading = reading
        self.source = source
        self.annotation = annotation ?? source.label
    }
}

/// エンジン辞書・モデル・学習履歴のパス解決ヘルパー。
/// `~/Library/Application Support/Asteria/` を優先し、無ければアプリバンドル内 `Contents/Resources/` を使う。
public struct EnginePaths: Equatable, Sendable {
    public let appSupportDir: String
    public let dictPath: String
    public let modelDir: String?
    public let historyPath: String

    public init(
        appSupportDir: String,
        dictPath: String,
        modelDir: String?,
        historyPath: String
    ) {
        self.appSupportDir = appSupportDir
        self.dictPath = dictPath
        self.modelDir = modelDir
        self.historyPath = historyPath
    }

    /// 既定の Application Support ディレクトリ。
    public static func defaultAppSupportDirectory(
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> String {
        if let home = environment["HOME"], !home.isEmpty {
            return (home as NSString).appendingPathComponent("Library/Application Support/Asteria")
        }
        return (NSHomeDirectory() as NSString).appendingPathComponent("Library/Application Support/Asteria")
    }

    /// ファイル存在確認関数を差し替え可能にしてパスを解決する。
    public static func resolve(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        resourceURL: URL? = Bundle.main.resourceURL,
        fileExists: (String) -> Bool = { FileManager.default.fileExists(atPath: $0) }
    ) -> EnginePaths {
        let supportDir = defaultAppSupportDirectory(environment: environment)
        let supportDict = (supportDir as NSString).appendingPathComponent("system.dict")
        let supportModels = (supportDir as NSString).appendingPathComponent("models")
        let historyPath = (supportDir as NSString).appendingPathComponent("context_history.bin")

        let bundledDict = resourceURL?.appendingPathComponent("system.dict").path
        let bundledModels = resourceURL?.appendingPathComponent("models").path

        let dictPath: String
        if fileExists(supportDict) {
            dictPath = supportDict
        } else if let bundledDict, fileExists(bundledDict) {
            dictPath = bundledDict
        } else {
            dictPath = supportDict
        }

        let modelDir: String?
        if fileExists(supportModels) {
            modelDir = supportModels
        } else if let bundledModels, fileExists(bundledModels) {
            modelDir = bundledModels
        } else {
            modelDir = nil
        }

        return EnginePaths(
            appSupportDir: supportDir,
            dictPath: dictPath,
            modelDir: modelDir,
            historyPath: historyPath
        )
    }
}
