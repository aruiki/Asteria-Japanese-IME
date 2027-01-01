import XCTest
@testable import AsteriaCore

final class SettingsModelTests: XCTestCase {
    func testFivePagesMatchADR0116() {
        XCTAssertEqual(SettingsPage.allCases.map(\.title), [
            "ホーム",
            "入力",
            "変換",
            "辞書",
            "一般",
        ])
    }

    func testPersistenceRoundTripAndClamping() {
        let store = InMemorySettingsStore()
        let model = SettingsModel(store: store)
        model.update { s in
            s.lastPage = .conversion
            s.thinkPreset = 99
            s.switchlessInputEnabled = true
            s.candidatePageSize = 2
        }

        let reloaded = SettingsModel(store: store)
        XCTAssertEqual(reloaded.settings.lastPage, .conversion)
        XCTAssertEqual(reloaded.settings.thinkPreset, AsteriaSettings.maxThinkPreset)
        XCTAssertTrue(reloaded.settings.switchlessInputEnabled)
        XCTAssertEqual(reloaded.settings.candidatePageSize, 5)
    }

    func testResetToDefaults() {
        let store = InMemorySettingsStore()
        let model = SettingsModel(store: store)
        model.update { s in
            s.lastPage = .general
            s.thinkPreset = 8
            s.liveConversionEnabled = true
        }
        model.resetToDefaults()
        XCTAssertEqual(model.settings, AsteriaSettings())
    }
}
