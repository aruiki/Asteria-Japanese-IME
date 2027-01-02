// 生のローマ字打鍵列から、タイポ補正用の代替読み仮説を生成する純粋 Swift モジュール。
// Meltype の「キー列ベースの候補展開 (KeyLattice)」という設計着想を参考に、
// 独自実装した軽量・決定論的ジェネレータ (AGPL-3.0-only)。

import Foundation

public struct TypoHypothesis: Equatable, Sendable {
    public let romaji: String
    public let reading: String
    public let cost: Int

    public init(romaji: String, reading: String, cost: Int) {
        self.romaji = romaji
        self.reading = reading
        self.cost = cost
    }
}

public enum TypoKeyLattice {
    /// QWERTY 配列での隣接キー (頻度が高く誤打しやすい組み合わせを優先)。
    private static let neighbors: [Character: [Character]] = [
        "a": ["s", "q", "z"],
        "b": ["v", "n", "g", "h"],
        "c": ["x", "v", "d", "f"],
        "d": ["s", "f", "e", "r", "c"],
        "e": ["w", "r", "d", "s"],
        "f": ["d", "g", "r", "t", "v"],
        "g": ["f", "h", "t", "y", "b"],
        "h": ["g", "j", "y", "u", "n"],
        "i": ["u", "o", "k", "j"],
        "j": ["h", "k", "u", "i", "m"],
        "k": ["j", "l", "i", "o"],
        "l": ["k", "o", "p"],
        "m": ["n", "j", "k"],
        "n": ["b", "m", "h", "j"],
        "o": ["i", "p", "k", "l"],
        "p": ["o", "l"],
        "q": ["w", "a"],
        "r": ["e", "t", "f", "d"],
        "s": ["a", "d", "w", "e", "x"],
        "t": ["r", "y", "g", "f"],
        "u": ["y", "i", "h", "j"],
        "v": ["c", "b", "f", "g"],
        "w": ["q", "e", "a", "s"],
        "x": ["z", "c", "s", "d"],
        "y": ["t", "u", "g", "h"],
        "z": ["a", "s", "x"],
    ]

    /// 元のローマ字列と確定読みから、最大 `limit` 件の代替読み仮説をコスト順で返す。
    /// 変換後に未確定子音や英字が残る仮説は除外する。
    public static func generate(
        rawKeys: String,
        originalReading: String,
        limit: Int = 4
    ) -> [TypoHypothesis] {
        let lower = rawKeys.lowercased()
        guard lower.count >= 3, lower.count <= 48, limit > 0 else {
            return []
        }

        let chars = Array(lower)
        var candidates: [TypoHypothesis] = []
        var seenReadings = Set<String>([originalReading])

        func record(_ romaji: String, cost: Int) {
            guard let reading = convertCleanly(romaji) else { return }
            guard reading != originalReading, !reading.isEmpty else { return }
            guard seenReadings.insert(reading).inserted else { return }
            candidates.append(TypoHypothesis(romaji: romaji, reading: reading, cost: cost))
        }

        // 1. 連続同一キーの縮約 (例: koniichiha -> konichiha, arigatouu -> arigatou)
        for i in 0..<(chars.count - 1) where chars[i] == chars[i + 1] && chars[i].isLetter {
            var edited = chars
            edited.remove(at: i + 1)
            record(String(edited), cost: 1)
        }

        // 2. 隣接キーの入れ替わり (例: arigtaou -> arigatou)
        for i in 0..<(chars.count - 1) where chars[i] != chars[i + 1] {
            var edited = chars
            edited.swapAt(i, i + 1)
            record(String(edited), cost: 1)
        }

        // 3. `n` の重複 / 欠落補正 (例: konicha -> konnicha)
        for i in 0..<chars.count where chars[i] == "n" {
            let nextIsVowel = (i + 1 < chars.count) && "aiueoy".contains(chars[i + 1])
            if nextIsVowel {
                var inserted = chars
                inserted.insert("n", at: i + 1)
                record(String(inserted), cost: 1)
            }
        }

        // 4. 1 文字の隣接キー置換 (例: arigatoi -> arigatou)
        for i in 0..<chars.count {
            guard let adj = neighbors[chars[i]] else { continue }
            for rep in adj {
                var edited = chars
                edited[i] = rep
                record(String(edited), cost: 2)
            }
        }

        return Array(candidates.sorted { lhs, rhs in
            if lhs.cost != rhs.cost { return lhs.cost < rhs.cost }
            return lhs.reading < rhs.reading
        }.prefix(limit))
    }

    /// すべてのローマ字がひらがな・句読点へ変換できる場合のみ返す。
    public static func convertCleanly(_ romaji: String) -> String? {
        var converter = RomajiConverter()
        var out = converter.feed(romaji)
        out.append(converter.flush())
        guard converter.pending.isEmpty, !out.isEmpty else {
            return nil
        }
        // 未変換の ASCII 英字が残っていれば仮説から除外する。
        let hasASCIIAlpha = out.unicodeScalars.contains { scalar in
            (0x41...0x5A).contains(scalar.value) || (0x61...0x7A).contains(scalar.value)
        }
        return hasASCIIAlpha ? nil : out
    }
}
