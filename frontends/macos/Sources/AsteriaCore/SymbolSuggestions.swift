// 矢印やよく使う記号を変換候補へ補う小さな辞書。
// 読みごとに AI/辞書候補の重複を除いて追加する。

import Foundation

public enum SymbolSuggestions {
    private static let table: [String: [String]] = [
        "やじるし": ["→", "←", "↑", "↓", "↔", "↕", "⇒", "⇐", "⇑", "⇓", "⇔", "↗", "↘", "↙", "↖"],
        "ひだり": ["←", "⇐", "◀", "◁", "≪", "〈", "《"],
        "みぎ": ["→", "⇒", "▶", "▷", "≫", "〉", "》"],
        "うえ": ["↑", "⇑", "▲", "△"],
        "した": ["↓", "⇓", "▼", "▽"],
        "ひだりうえ": ["↖"],
        "みぎうえ": ["↗"],
        "ひだりした": ["↙"],
        "みぎした": ["↘"],
        "さゆう": ["↔", "⇔"],
        "じょうげ": ["↕", "⇕"],
        "さんかく": ["△", "▲", "▽", "▼", "◁", "◀", "▷", "▶"],
        "まる": ["○", "●", "◎", "◯"],
        "ばつ": ["×", "✕", "✖", "✗"],
        "しかく": ["□", "■", "◇", "◆"],
        "ほし": ["☆", "★"],
        "ちぇっく": ["✓", "✔", "☑"],
        "はーと": ["♡", "♥"],
    ]

    /// 指定した読みに対応する記号候補を、既存候補と重複しない範囲で末尾に追加して返す。
    public static func append(for reading: String, to candidates: [Candidate]) -> [Candidate] {
        guard let symbols = table[reading], !symbols.isEmpty else {
            return candidates
        }
        var seen = Set(candidates.map(\.surface))
        var result = candidates
        for sym in symbols where seen.insert(sym).inserted {
            result.append(Candidate(surface: sym, reading: reading, source: .extra, annotation: "記号"))
        }
        return result
    }
}
