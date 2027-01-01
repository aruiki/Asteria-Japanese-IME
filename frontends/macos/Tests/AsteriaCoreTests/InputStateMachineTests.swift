import XCTest
@testable import AsteriaCore

final class InputStateMachineTests: XCTestCase {
    func testTypingShowsPreeditWithoutCandidates() {
        var sm = InputStateMachine()
        let a1 = sm.handle(.character("き"), now: 0.0)
        XCTAssertEqual(a1, [.updatePreedit(reading: "き", cursor: 1, isWaitingForAI: false)])

        let a2 = sm.handle(.character("ょ"), now: 0.1)
        XCTAssertEqual(a2, [.updatePreedit(reading: "きょ", cursor: 2, isWaitingForAI: false)])
    }

    func testSpaceWaitsForFirstAIResultWithoutFlashingDict() {
        var sm = InputStateMachine()
        _ = sm.handle(.character("きょう"), now: 0.0)
        let actions = sm.handle(.space, now: 1.0)

        XCTAssertEqual(actions, [
            .hideCandidates,
            .updatePreedit(reading: "きょう", cursor: 3, isWaitingForAI: true),
            .requestAIConversion(generation: 1, reading: "きょう", leftContext: ""),
        ])
        XCTAssertFalse(actions.contains {
            if case .showCandidates = $0 { return true }
            return false
        })
    }

    func testRepeatedSpaceWithin04sIsQueuedAndApplied() {
        var sm = InputStateMachine()
        _ = sm.handle(.character("かんじ"), now: 0.0)
        _ = sm.handle(.space, now: 1.0)

        // 0.2s 後 (< 0.4s) の Space はキューされる。
        _ = sm.handle(.space, now: 1.2)
        // 0.5s 後 (> 0.4s) の Space は無視される。
        _ = sm.handle(.space, now: 1.5)

        let candidates = [
            Candidate(surface: "漢字"),
            Candidate(surface: "感じ"),
            Candidate(surface: "幹事"),
        ]
        let actions = sm.receiveAIResult(
            generation: 1,
            reading: "かんじ",
            leftContext: "",
            candidates: candidates
        )
        XCTAssertEqual(actions, [
            .updatePreedit(reading: "感じ", cursor: 2, isWaitingForAI: false),
            .showCandidates(candidates: candidates, focusedIndex: 1),
        ])
    }

    func testTimeout3sCommitsWithoutAI() {
        var sm = InputStateMachine()
        _ = sm.handle(.character("てすと"), now: 0.0)
        _ = sm.handle(.space, now: 10.0)

        XCTAssertEqual(sm.tick(now: 12.9), [])
        let timeoutActions = sm.tick(now: 13.0)
        XCTAssertEqual(timeoutActions, [
            .cancelPendingAI(generation: 1),
            .hideCandidates,
            .commitWithoutAI(reading: "てすと", reason: .timeout3s),
        ])
        XCTAssertEqual(sm.phase, .idle)
    }

    func testStaleGenerationResultIsIgnored() {
        var sm = InputStateMachine()
        _ = sm.handle(.character("あ"), now: 0.0)
        _ = sm.handle(.space, now: 1.0) // gen 1
        _ = sm.handle(.escape, now: 1.1) // cancel gen 1, gen -> 2
        _ = sm.handle(.space, now: 1.2) // gen 3

        let stale = sm.receiveAIResult(
            generation: 1,
            reading: "あ",
            leftContext: "",
            candidates: [Candidate(surface: "亜")]
        )
        XCTAssertEqual(stale, [])
        if case .waitingForAI(let gen, _, _, _) = sm.phase {
            XCTAssertEqual(gen, 3)
        } else {
            XCTFail("Expected waitingForAI with generation 3")
        }
    }

    func testContextChangeInvalidatesPendingRequest() {
        var sm = InputStateMachine()
        _ = sm.handle(.character("ねこ"), now: 0.0)
        _ = sm.handle(.space, now: 1.0)

        let actions = sm.setContext(leftContext: "別の入力欄")
        XCTAssertEqual(actions, [
            .hideCandidates,
            .cancelPendingAI(generation: 1),
            .updatePreedit(reading: "", cursor: 0, isWaitingForAI: false),
        ])
        XCTAssertEqual(sm.phase, .idle)
    }

    func testEscapeWhileWaitingKeepsReading() {
        var sm = InputStateMachine()
        _ = sm.handle(.character("いぬ"), now: 0.0)
        _ = sm.handle(.space, now: 1.0)

        let actions = sm.handle(.escape, now: 1.2)
        XCTAssertEqual(actions, [
            .cancelPendingAI(generation: 1),
            .hideCandidates,
            .updatePreedit(reading: "いぬ", cursor: 2, isWaitingForAI: false),
        ])
        XCTAssertEqual(sm.phase, .composing(reading: "いぬ", cursor: 2))
    }

    func testEisuuAndKanaModeSwitching() {
        var sm = InputStateMachine()
        _ = sm.handle(.character("abc"), now: 0.0)

        let eisuuActions = sm.handle(.eisuu, now: 0.5)
        XCTAssertEqual(eisuuActions, [
            .modeChanged(.direct),
            .hideCandidates,
            .commit(text: "abc"),
        ])
        XCTAssertEqual(sm.handle(.character("x"), now: 0.6), [.passThrough])

        let kanaActions = sm.handle(.kana, now: 0.7)
        XCTAssertEqual(kanaActions, [.modeChanged(.hiragana)])
        XCTAssertEqual(sm.handle(.character("あ"), now: 0.8), [
            .updatePreedit(reading: "あ", cursor: 1, isWaitingForAI: false),
        ])
    }

    func testEnterWhileWaitingCommitsWhenAIResultArrives() {
        var sm = InputStateMachine()
        _ = sm.handle(.character("にほん"), now: 0.0)
        _ = sm.handle(.space, now: 1.0)
        XCTAssertEqual(sm.handle(.enter, now: 1.1), [])

        let actions = sm.receiveAIResult(
            generation: 1,
            reading: "にほん",
            leftContext: "",
            candidates: [Candidate(surface: "日本")]
        )
        XCTAssertEqual(actions, [
            .hideCandidates,
            .commit(text: "日本"),
        ])
        XCTAssertEqual(sm.phase, .idle)
    }
}
