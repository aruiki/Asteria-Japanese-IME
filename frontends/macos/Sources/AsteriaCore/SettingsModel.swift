// ADR 0116 に合わせた 5 ページ構成の設定モデル。
// macOS では UserDefaults へ永続化し、非 macOS (Linux テスト等) ではメモリ内保持にフォールバックする。

import Foundation

/// 設定画面の 5 ページ (`docs/adr/0116-settings-with-evidence.md`)。
public enum SettingsPage: String, CaseIterable, Identifiable, Codable, Sendable {
    case home
    case input
    case conversion
    case dictionary
    case general

    public var id: String { rawValue }

    /// 短い 1 語の日本語タイトル。
    public var title: String {
        switch self {
        case .home: return "ホーム"
        case .input: return "入力"
        case .conversion: return "変換"
        case .dictionary: return "辞書"
        case .general: return "一般"
        }
    }

    /// SF Symbols 名。
    public var systemImage: String {
        switch self {
        case .home: return "house"
        case .input: return "keyboard"
        case .conversion: return "sparkles"
        case .dictionary: return "book.closed"
        case .general: return "gearshape"
        }
    }
}

/// 永続化ストレージの抽象化。
public protocol SettingsStore {
    func string(forKey key: String) -> String?
    func bool(forKey key: String) -> Bool?
    func integer(forKey key: String) -> Int?
    func set(_ value: String, forKey key: String)
    func set(_ value: Bool, forKey key: String)
    func set(_ value: Int, forKey key: String)
}

/// テスト・Linux 向けのメモリ内ストア。
public final class InMemorySettingsStore: SettingsStore {
    private var storage: [String: Any] = [:]

    public init() {}

    public func string(forKey key: String) -> String? { storage[key] as? String }
    public func bool(forKey key: String) -> Bool? { storage[key] as? Bool }
    public func integer(forKey key: String) -> Int? { storage[key] as? Int }
    public func set(_ value: String, forKey key: String) { storage[key] = value }
    public func set(_ value: Bool, forKey key: String) { storage[key] = value }
    public func set(_ value: Int, forKey key: String) { storage[key] = value }
}

#if os(macOS)
public final class UserDefaultsSettingsStore: SettingsStore {
    private let defaults: UserDefaults

    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
    }

    public func string(forKey key: String) -> String? { defaults.string(forKey: key) }
    public func bool(forKey key: String) -> Bool? {
        defaults.object(forKey: key) != nil ? defaults.bool(forKey: key) : nil
    }
    public func integer(forKey key: String) -> Int? {
        defaults.object(forKey: key) != nil ? defaults.integer(forKey: key) : nil
    }
    public func set(_ value: String, forKey key: String) { defaults.set(value, forKey: key) }
    public func set(_ value: Bool, forKey key: String) { defaults.set(value, forKey: key) }
    public func set(_ value: Int, forKey key: String) { defaults.set(value, forKey: key) }
}
#endif

/// 設定項目のスナップショット (pure value type)。
public struct AsteriaSettings: Equatable, Sendable {
    public static let minThinkPreset = 1
    public static let maxThinkPreset = 8

    // 最後に開いていたページ (ADR 0116)
    public var lastPage: SettingsPage

    // 入力
    public var switchlessInputEnabled: Bool
    public var liveConversionEnabled: Bool
    public var punctuationStyle: String

    // 変換
    /// 思考時間の目盛り (1〜8、`asteria_engine_set_think_preset` と一致)。
    public var thinkPreset: Int
    public var showSuggestions: Bool
    public var idleUnloadSeconds: Int

    // 辞書
    public var userLearningEnabled: Bool
    public var useContextDefaults: Bool

    // 一般
    public var launchAtLogin: Bool
    public var checkForUpdates: Bool
    public var candidatePageSize: Int

    public init(
        lastPage: SettingsPage = .home,
        switchlessInputEnabled: Bool = false,
        liveConversionEnabled: Bool = false,
        punctuationStyle: String = "、。",
        thinkPreset: Int = 4,
        showSuggestions: Bool = true,
        idleUnloadSeconds: Int = 0,
        userLearningEnabled: Bool = true,
        useContextDefaults: Bool = true,
        launchAtLogin: Bool = true,
        checkForUpdates: Bool = true,
        candidatePageSize: Int = 9
    ) {
        self.lastPage = lastPage
        self.switchlessInputEnabled = switchlessInputEnabled
        self.liveConversionEnabled = liveConversionEnabled
        self.punctuationStyle = punctuationStyle
        self.thinkPreset = Self.clampThinkPreset(thinkPreset)
        self.showSuggestions = showSuggestions
        self.idleUnloadSeconds = max(0, idleUnloadSeconds)
        self.userLearningEnabled = userLearningEnabled
        self.useContextDefaults = useContextDefaults
        self.launchAtLogin = launchAtLogin
        self.checkForUpdates = checkForUpdates
        self.candidatePageSize = max(5, min(15, candidatePageSize))
    }

    public static func clampThinkPreset(_ value: Int) -> Int {
        max(minThinkPreset, min(maxThinkPreset, value))
    }
}

/// 設定の読み書き・永続化を管理するコントローラ。
public final class SettingsModel {
    private enum Keys {
        static let lastPage = "asteria.settings.lastPage"
        static let switchlessInput = "asteria.settings.switchlessInput"
        static let liveConversion = "asteria.settings.liveConversion"
        static let punctuationStyle = "asteria.settings.punctuationStyle"
        static let thinkPreset = "asteria.settings.thinkPreset"
        static let showSuggestions = "asteria.settings.showSuggestions"
        static let idleUnloadSeconds = "asteria.settings.idleUnloadSeconds"
        static let userLearning = "asteria.settings.userLearning"
        static let useContextDefaults = "asteria.settings.useContextDefaults"
        static let launchAtLogin = "asteria.settings.launchAtLogin"
        static let checkForUpdates = "asteria.settings.checkForUpdates"
        static let candidatePageSize = "asteria.settings.candidatePageSize"
    }

    private let store: SettingsStore
    public private(set) var settings: AsteriaSettings

    public init(store: SettingsStore) {
        self.store = store
        self.settings = Self.load(from: store)
    }

    #if os(macOS)
    public convenience init() {
        self.init(store: UserDefaultsSettingsStore())
    }
    #else
    public convenience init() {
        self.init(store: InMemorySettingsStore())
    }
    #endif

    public func update(_ transform: (inout AsteriaSettings) -> Void) {
        var next = settings
        transform(&next)
        next.thinkPreset = AsteriaSettings.clampThinkPreset(next.thinkPreset)
        next.idleUnloadSeconds = max(0, next.idleUnloadSeconds)
        next.candidatePageSize = max(5, min(15, next.candidatePageSize))
        settings = next
        save(next)
    }

    public func resetToDefaults() {
        let defaults = AsteriaSettings()
        settings = defaults
        save(defaults)
    }

    private static func load(from store: SettingsStore) -> AsteriaSettings {
        var s = AsteriaSettings()
        if let rawPage = store.string(forKey: Keys.lastPage),
           let page = SettingsPage(rawValue: rawPage) {
            s.lastPage = page
        }
        if let v = store.bool(forKey: Keys.switchlessInput) { s.switchlessInputEnabled = v }
        if let v = store.bool(forKey: Keys.liveConversion) { s.liveConversionEnabled = v }
        if let v = store.string(forKey: Keys.punctuationStyle) { s.punctuationStyle = v }
        if let v = store.integer(forKey: Keys.thinkPreset) {
            s.thinkPreset = AsteriaSettings.clampThinkPreset(v)
        }
        if let v = store.bool(forKey: Keys.showSuggestions) { s.showSuggestions = v }
        if let v = store.integer(forKey: Keys.idleUnloadSeconds) { s.idleUnloadSeconds = max(0, v) }
        if let v = store.bool(forKey: Keys.userLearning) { s.userLearningEnabled = v }
        if let v = store.bool(forKey: Keys.useContextDefaults) { s.useContextDefaults = v }
        if let v = store.bool(forKey: Keys.launchAtLogin) { s.launchAtLogin = v }
        if let v = store.bool(forKey: Keys.checkForUpdates) { s.checkForUpdates = v }
        if let v = store.integer(forKey: Keys.candidatePageSize) {
            s.candidatePageSize = max(5, min(15, v))
        }
        return s
    }

    private func save(_ s: AsteriaSettings) {
        store.set(s.lastPage.rawValue, forKey: Keys.lastPage)
        store.set(s.switchlessInputEnabled, forKey: Keys.switchlessInput)
        store.set(s.liveConversionEnabled, forKey: Keys.liveConversion)
        store.set(s.punctuationStyle, forKey: Keys.punctuationStyle)
        store.set(s.thinkPreset, forKey: Keys.thinkPreset)
        store.set(s.showSuggestions, forKey: Keys.showSuggestions)
        store.set(s.idleUnloadSeconds, forKey: Keys.idleUnloadSeconds)
        store.set(s.userLearningEnabled, forKey: Keys.userLearning)
        store.set(s.useContextDefaults, forKey: Keys.useContextDefaults)
        store.set(s.launchAtLogin, forKey: Keys.launchAtLogin)
        store.set(s.checkForUpdates, forKey: Keys.checkForUpdates)
        store.set(s.candidatePageSize, forKey: Keys.candidatePageSize)
    }
}
