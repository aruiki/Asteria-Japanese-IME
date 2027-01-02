import XCTest
@testable import AsteriaCore

final class TypoKeyLatticeTests: XCTestCase {
    func testRepeatedKeyCollapse() {
        let hyps = TypoKeyLattice.generate(rawKeys: "koniichiha", originalReading: "こにいちは", limit: 8)
        XCTAssertTrue(hyps.contains(where: { $0.reading == "こにちは" }))
    }

    func testAdjacentTransposition() {
        let hyps = TypoKeyLattice.generate(rawKeys: "arigtaou", originalReading: "ありgたおう", limit: 8)
        XCTAssertTrue(hyps.contains(where: { $0.reading == "ありがとう" }))
    }

    func testNeighborSubstitution() {
        let hyps = TypoKeyLattice.generate(rawKeys: "arigatoi", originalReading: "ありがとい", limit: 64)
        XCTAssertTrue(hyps.contains(where: { $0.reading == "ありがとう" }))
    }

    func testNBeforeVowelBoundary() {
        let hyps = TypoKeyLattice.generate(rawKeys: "konicha", originalReading: "こにちゃ", limit: 8)
        XCTAssertTrue(hyps.contains(where: { $0.reading == "こんにちゃ" }))
    }

    func testLimitAndNoLeftoverASCII() {
        let hyps = TypoKeyLattice.generate(rawKeys: "arigatoi", originalReading: "ありがとい", limit: 3)
        XCTAssertLessThanOrEqual(hyps.count, 3)
        for h in hyps {
            XCTAssertFalse(h.reading.unicodeScalars.contains(where: { (0x41...0x5A).contains($0.value) || (0x61...0x7A).contains($0.value) }))
        }
    }

    func testSpellingHints() {
        let base = [Candidate(surface: "ぶれすれっど", reading: "ぶれすれっど")]
        let out = SpellingHints.apply(for: "ぶれすれっど", to: base)
        XCTAssertEqual(out.first?.surface, "ブレスレット")
        XCTAssertEqual(out.first?.source, .corrected)

        let noDup = SpellingHints.apply(
            for: "しゅみれーしょん",
            to: [Candidate(surface: "シミュレーション", reading: "しゅみれーしょん")]
        )
        XCTAssertEqual(noDup.filter { $0.surface == "シミュレーション" }.count, 1)
    }
}
