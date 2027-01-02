import XCTest
@testable import AsteriaCore

final class RomajiConverterTests: XCTestCase {
    func testBasicVowelsAndConsonants() {
        var c = RomajiConverter()
        XCTAssertEqual(c.feed("aiueo"), "あいうえお")
        XCTAssertEqual(c.pending, "")
        XCTAssertEqual(c.feed("kakikukeko"), "かきくけこ")
        XCTAssertEqual(c.feed("sashisuseso"), "さしすせそ")
        XCTAssertEqual(c.feed("tachitsuteto"), "たちつてと")
        XCTAssertEqual(c.feed("naninuneno"), "なにぬねの")
        XCTAssertEqual(c.feed("hahihuheho"), "はひふへほ")
        XCTAssertEqual(c.feed("mamimumemo"), "まみむめも")
        XCTAssertEqual(c.feed("yayuyo"), "やゆよ")
        XCTAssertEqual(c.feed("rarirurero"), "らりるれろ")
        XCTAssertEqual(c.feed("wawo"), "わを")
    }

    func testDigraphs() {
        var c = RomajiConverter()
        XCTAssertEqual(c.feed("kya"), "きゃ")
        XCTAssertEqual(c.feed("syu"), "しゅ")
        XCTAssertEqual(c.feed("sho"), "しょ")
        XCTAssertEqual(c.feed("tya"), "ちゃ")
        XCTAssertEqual(c.feed("cho"), "ちょ")
        XCTAssertEqual(c.feed("tsa"), "つぁ")
        XCTAssertEqual(c.feed("nyu"), "にゅ")
        XCTAssertEqual(c.feed("hyo"), "ひょ")
        XCTAssertEqual(c.feed("mya"), "みゃ")
        XCTAssertEqual(c.feed("ryu"), "りゅ")
        XCTAssertEqual(c.feed("gyo"), "ぎょ")
        XCTAssertEqual(c.feed("zya"), "じゃ")
        XCTAssertEqual(c.feed("ja"), "じゃ")
        XCTAssertEqual(c.feed("ju"), "じゅ")
        XCTAssertEqual(c.feed("jo"), "じょ")
        XCTAssertEqual(c.feed("bya"), "びゃ")
        XCTAssertEqual(c.feed("pyu"), "ぴゅ")
        XCTAssertEqual(c.feed("fyo"), "ふょ")
        XCTAssertEqual(c.pending, "")
    }

    func testSokuonDoubleConsonants() {
        var c = RomajiConverter()
        XCTAssertEqual(c.feed("kitte"), "きって")
        XCTAssertEqual(c.feed("kakkou"), "かっこう")
        XCTAssertEqual(c.feed("zasshi"), "ざっし")
        XCTAssertEqual(c.feed("ippon"), "いっぽ")
        XCTAssertEqual(c.pending, "n")
        XCTAssertEqual(c.flush(), "ん")
    }

    func testNHandlingAndFlush() {
        var c = RomajiConverter()
        XCTAssertEqual(c.feed("kanji"), "かんじ")
        XCTAssertEqual(c.feed("nn"), "ん")
        XCTAssertEqual(c.feed("n'a"), "んあ")
        XCTAssertEqual(c.feed("nya"), "にゃ")
        XCTAssertEqual(c.feed("nihon"), "にほ")
        XCTAssertEqual(c.pending, "n")
        XCTAssertEqual(c.flush(), "ん")
        XCTAssertEqual(c.pending, "")
        XCTAssertEqual(c.flush(), "")
    }

    func testBackspaceAndReset() {
        var c = RomajiConverter()
        XCTAssertEqual(c.feed("ky"), "")
        XCTAssertEqual(c.pending, "ky")
        XCTAssertTrue(c.backspace())
        XCTAssertEqual(c.pending, "k")
        XCTAssertTrue(c.backspace())
        XCTAssertEqual(c.pending, "")
        XCTAssertFalse(c.backspace())

        _ = c.feed("sh")
        c.reset()
        XCTAssertEqual(c.pending, "")
    }

    func testPunctuationAndBrackets() {
        var c = RomajiConverter()
        XCTAssertEqual(c.feed("a,i.u-"), "あ、い。うー")
        XCTAssertEqual(c.feed("[nihon]"), "「にほん」")
        var b = RomajiConverter()
        XCTAssertEqual(b.feed("[tesuto]"), "「てすと」")
    }

    func testToKatakana() {
        XCTAssertEqual(RomajiConverter.toKatakana("あいうえお"), "アイウエオ")
        XCTAssertEqual(RomajiConverter.toKatakana("きょうは晴れ"), "キョウハ晴レ")
        XCTAssertEqual(RomajiConverter.toKatakana("がぎぐげごー"), "ガギグゲゴー")
    }

    func testEnginePathsResolvePrefersAppSupportAndFallsBackToBundle() {
        let env = ["HOME": "/Users/tester"]
        let resourceURL = URL(fileURLWithPath: "/Applications/Asteria.app/Contents/Resources")

        let supportPaths = EnginePaths.resolve(
            environment: env,
            resourceURL: resourceURL,
            fileExists: { path in
                path == "/Users/tester/Library/Application Support/Asteria/system.dict"
                    || path == "/Users/tester/Library/Application Support/Asteria/models"
            }
        )
        XCTAssertEqual(supportPaths.dictPath, "/Users/tester/Library/Application Support/Asteria/system.dict")
        XCTAssertEqual(supportPaths.modelDir, "/Users/tester/Library/Application Support/Asteria/models")
        XCTAssertEqual(supportPaths.historyPath, "/Users/tester/Library/Application Support/Asteria/context_history.bin")

        let bundledPaths = EnginePaths.resolve(
            environment: env,
            resourceURL: resourceURL,
            fileExists: { path in
                path == "/Applications/Asteria.app/Contents/Resources/system.dict"
                    || path == "/Applications/Asteria.app/Contents/Resources/models"
            }
        )
        XCTAssertEqual(bundledPaths.dictPath, "/Applications/Asteria.app/Contents/Resources/system.dict")
        XCTAssertEqual(bundledPaths.modelDir, "/Applications/Asteria.app/Contents/Resources/models")
    }

    func testSymbolSuggestions() {
        let base = [Candidate(surface: "左", reading: "ひだり")]
        let withSymbols = SymbolSuggestions.append(for: "ひだり", to: base)
        XCTAssertEqual(withSymbols.first?.surface, "左")
        XCTAssertTrue(withSymbols.contains(where: { $0.surface == "←" }))

        let arrowDedup = SymbolSuggestions.append(
            for: "やじるし",
            to: [Candidate(surface: "→", reading: "やじるし")]
        )
        XCTAssertEqual(arrowDedup.filter { $0.surface == "→" }.count, 1)
        XCTAssertTrue(arrowDedup.contains(where: { $0.surface == "←" }))
    }

    func testUppercaseLettersPassThrough() {
        var c = RomajiConverter()
        XCTAssertEqual(c.feed("A"), "A")
        XCTAssertEqual(c.feed("nihonnoAPI"), "にほんのAPI")

        var n = RomajiConverter()
        XCTAssertEqual(n.feed("nA"), "んA")
        XCTAssertEqual(n.pending, "")
    }
}
