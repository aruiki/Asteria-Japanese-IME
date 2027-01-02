// スタンドアロン単一プロセス入力向けの純粋 Swift ローマ字 → ひらがな変換器。
// AppKit / InputMethodKit 非依存で、未確定子音バッファを保持する。

import Foundation

public struct RomajiConverter: Equatable, Sendable {
    /// 未確定のローマ字子音バッファ (例: `"k"`, `"ky"`, `"n"`, `"sh"`).
    public private(set) var pending: String = ""

    public init() {}

    /// 文字列を 1 文字ずつ投入し、確定したひらがな列を返す。
    public mutating func feed(_ input: String) -> String {
        var output = ""
        for ch in input {
            output.append(feedChar(ch))
        }
        return output
    }

    /// 未確定バッファから 1 文字削除する。
    /// バッファから削除できた場合は `true`、空で呼び出し側が確定済み読みを削るべき場合は `false` を返す。
    public mutating func backspace() -> Bool {
        guard !pending.isEmpty else { return false }
        pending.removeLast()
        return true
    }

    /// 末尾に残った `n` を `ん` に確定し、その他の未確定文字もそのまま排出する。
    public mutating func flush() -> String {
        guard !pending.isEmpty else { return "" }
        defer { pending = "" }
        if pending == "n" {
            return "ん"
        }
        return pending
    }

    /// 未確定バッファを破棄する。
    public mutating func reset() {
        pending = ""
    }

    /// ひらがなを全角カタカナへ変換する (U+3041...U+3096 → U+30A1...U+30F6)。
    public static func toKatakana(_ hiragana: String) -> String {
        var scalars = String.UnicodeScalarView()
        scalars.reserveCapacity(hiragana.unicodeScalars.count)
        for scalar in hiragana.unicodeScalars {
            if scalar.value >= 0x3041 && scalar.value <= 0x3096,
               let katakana = UnicodeScalar(scalar.value + 0x60) {
                scalars.append(katakana)
            } else {
                scalars.append(scalar)
            }
        }
        return String(scalars)
    }

    // MARK: - 内部変換

    private mutating func feedChar(_ rawChar: Character) -> String {
        // 既にかな等の非 ASCII 文字なら、残りの n を確定させてからそのまま通す。
        guard rawChar.isASCII else {
            let prefix = flush()
            return prefix + String(rawChar)
        }

        // 句読点・記号
        if let punct = Self.punctuationTable[rawChar] {
            let prefix = flush()
            return prefix + punct
        }

        // Shift 押下時などの英大文字 (A-Z) はそのまま英字として通す。
        if rawChar.isASCII && rawChar.isUppercase {
            let prefix = flush()
            return prefix + String(rawChar)
        }

        let lower = Character(rawChar.lowercased())

        // アポストロフィは `n'` → `ん` の明示区切り。
        if lower == "'" {
            if pending == "n" {
                pending = ""
                return "ん"
            }
            let prefix = flush()
            return prefix + "'"
        }

        // 英字以外はバッファを確定してそのまま返す。
        guard lower.isLetter else {
            let prefix = flush()
            return prefix + String(rawChar)
        }

        var output = ""
        pending.append(lower)

        // バッファを前から確定できる限り処理する。
        while !pending.isEmpty {
            // 1. まず完全一致テーブルを引く。
            if let mapped = Self.romajiTable[pending] {
                output.append(mapped)
                pending = ""
                break
            }

            // 2. `nn` は既にテーブルに一致して上で処理済み。
            //    `n` に母音・`y`・`n` 以外が続いたら `ん` を出して次文字からやり直す。
            if pending.hasPrefix("n"), pending.count >= 2 {
                let second = pending[pending.index(after: pending.startIndex)]
                if !"aiueoyn".contains(second) {
                    output.append("ん")
                    pending.removeFirst()
                    continue
                }
            }

            // 3. 促音: 同じ子音が 2 つ続いた場合 (`kk`, `ss`, `tt`, `pp`, ...) → `っ` + 子音 1 つ残す。
            if pending.count == 2 {
                let first = pending[pending.startIndex]
                let second = pending[pending.index(after: pending.startIndex)]
                if first == second && first != "n" && !Self.isVowel(first) {
                    output.append("っ")
                    pending = String(second)
                    continue
                }
            }

            // 4. 現在のバッファを接頭辞に持つ候補があれば待機。
            if Self.prefixes.contains(pending) {
                break
            }

            // 5. どの規則の前方一致にもならない場合、先頭 1 文字を確定出力して残りを再処理。
            let dropped = pending.removeFirst()
            output.append(dropped)
        }

        return output
    }

    private static func isVowel(_ ch: Character) -> Bool {
        ch == "a" || ch == "i" || ch == "u" || ch == "e" || ch == "o"
    }

    private static let punctuationTable: [Character: String] = [
        ",": "、",
        ".": "。",
        "-": "ー",
        "[": "「",
        "]": "」",
        "/": "・",
    ]

    private static let romajiTable: [String: String] = [
        // 母音
        "a": "あ", "i": "い", "u": "う", "e": "え", "o": "お",
        // か行
        "ka": "か", "ki": "き", "ku": "く", "ke": "け", "ko": "こ",
        "kya": "きゃ", "kyi": "きぃ", "kyu": "きゅ", "kye": "きぇ", "kyo": "きょ",
        // さ行
        "sa": "さ", "si": "し", "shi": "し", "su": "す", "se": "せ", "so": "そ",
        "sya": "しゃ", "syi": "しぃ", "syu": "しゅ", "sye": "しぇ", "syo": "しょ",
        "sha": "しゃ", "shu": "しゅ", "she": "しぇ", "sho": "しょ",
        // た行
        "ta": "た", "ti": "ち", "chi": "ち", "tu": "つ", "tsu": "つ", "te": "て", "to": "と",
        "tya": "ちゃ", "tyi": "ちぃ", "tyu": "ちゅ", "tye": "ちぇ", "tyo": "ちょ",
        "cha": "ちゃ", "chu": "ちゅ", "che": "ちぇ", "cho": "ちょ",
        "tsa": "つぁ", "tsi": "つぃ", "tse": "つぇ", "tso": "つぉ",
        // な行
        "na": "な", "ni": "に", "nu": "ぬ", "ne": "ね", "no": "の",
        "nya": "にゃ", "nyi": "にぃ", "nyu": "にゅ", "nye": "にぇ", "nyo": "にょ",
        "nn": "ん",
        // は行
        "ha": "は", "hi": "ひ", "hu": "ふ", "fu": "ふ", "he": "へ", "ho": "ほ",
        "hya": "ひゃ", "hyi": "ひぃ", "hyu": "ひゅ", "hye": "ひぇ", "hyo": "ひょ",
        "fa": "ふぁ", "fi": "ふぃ", "fe": "ふぇ", "fo": "ふぉ",
        "fya": "ふゃ", "fyu": "ふゅ", "fyo": "ふょ",
        // ま行
        "ma": "ま", "mi": "み", "mu": "む", "me": "め", "mo": "も",
        "mya": "みゃ", "myi": "みぃ", "myu": "みゅ", "mye": "みぇ", "myo": "みょ",
        // や行
        "ya": "や", "yu": "ゆ", "yo": "よ",
        // ら行
        "ra": "ら", "ri": "り", "ru": "る", "re": "れ", "ro": "ろ",
        "rya": "りゃ", "ryi": "りぃ", "ryu": "りゅ", "rye": "りぇ", "ryo": "りょ",
        // わ行
        "wa": "わ", "wi": "うぃ", "we": "うぇ", "wo": "を",
        // が行
        "ga": "が", "gi": "ぎ", "gu": "ぐ", "ge": "げ", "go": "ご",
        "gya": "ぎゃ", "gyi": "ぎぃ", "gyu": "ぎゅ", "gye": "ぎぇ", "gyo": "ぎょ",
        // ざ行
        "za": "ざ", "zi": "じ", "ji": "じ", "zu": "ず", "ze": "ぜ", "zo": "ぞ",
        "zya": "じゃ", "zyi": "じぃ", "zyu": "じゅ", "zye": "じぇ", "zyo": "じょ",
        "ja": "じゃ", "ju": "じゅ", "je": "じぇ", "jo": "じょ",
        "jya": "じゃ", "jyi": "じぃ", "jyu": "じゅ", "jye": "じぇ", "jyo": "じょ",
        // だ行
        "da": "だ", "di": "ぢ", "du": "づ", "de": "で", "do": "ど",
        "dya": "ぢゃ", "dyi": "ぢぃ", "dyu": "ぢゅ", "dye": "ぢぇ", "dyo": "ぢょ",
        // ば行
        "ba": "ば", "bi": "び", "bu": "ぶ", "be": "べ", "bo": "ぼ",
        "bya": "びゃ", "byi": "びぃ", "byu": "びゅ", "bye": "びぇ", "byo": "びょ",
        // ぱ行
        "pa": "ぱ", "pi": "ぴ", "pu": "ぷ", "pe": "ぺ", "po": "ぽ",
        "pya": "ぴゃ", "pyi": "ぴぃ", "pyu": "ぴゅ", "pye": "ぴぇ", "pyo": "ぴょ",
        // ヴ行
        "va": "ゔぁ", "vi": "ゔぃ", "vu": "ゔ", "ve": "ゔぇ", "vo": "ゔぉ",
        // 小書き
        "xa": "ぁ", "xi": "ぃ", "xu": "ぅ", "xe": "ぇ", "xo": "ぉ",
        "la": "ぁ", "li": "ぃ", "lu": "ぅ", "le": "ぇ", "lo": "ぉ",
        "xya": "ゃ", "xyu": "ゅ", "xyo": "ょ",
        "lya": "ゃ", "lyu": "ゅ", "lyo": "ょ",
        "xtu": "っ", "xtsu": "っ", "ltu": "っ", "ltsu": "っ",
        "xwa": "ゎ", "lwa": "ゎ",
        // ca/co/cu など補助
        "ca": "か", "cu": "く", "co": "こ", "ci": "し", "ce": "せ",
    ]

    /// `romajiTable` のすべての真接頭辞集合。
    private static let prefixes: Set<String> = {
        var set = Set<String>()
        for key in romajiTable.keys {
            var idx = key.startIndex
            while idx < key.endIndex {
                let next = key.index(after: idx)
                if next < key.endIndex {
                    set.insert(String(key[..<next]))
                }
                idx = next
            }
        }
        return set
    }()
}
