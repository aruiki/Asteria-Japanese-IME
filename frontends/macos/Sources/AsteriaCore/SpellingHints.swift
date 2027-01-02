// よくあるカタカナ書き間違い・誤入力パターンを補正候補へ補うテーブル。
// 失敗ケースをリスト化して回帰テストで守る運用を参考に独自作成 (AGPL-3.0-only)。

import Foundation

public enum SpellingHints {
    private static let corrections: [String: [String]] = [
        // よくあるカタカナ語の書き間違い
        "ぶれすれっど": ["ブレスレット"],
        "しゅみれーしょん": ["シミュレーション"],
        "こみにゅけーしょん": ["コミュニケーション"],
        "こみゅけーしょん": ["コミュニケーション"],
        "きゃんぺん": ["キャンペーン"],
        "えきすぱーど": ["エキスパート"],
        "すけじゅーりんぐ": ["スケジューリング"],
        "でばっく": ["デバッグ"],
        "ばっぐあっぷ": ["バックアップ"],
        "ばっくあぷ": ["バックアップ"],
        "ぷろぐらむぐ": ["プログラミング"],
        "あぷりけーそん": ["アプリケーション"],
        "いんすとーるらー": ["インストーラー"],
        "おーとめーしょん": ["オートメーション"],
        "ぱふぉーまんつ": ["パフォーマンス"],
        "りぽじとりー": ["リポジトリ"],
        // よくある読み違い
        "ふいんき": ["雰囲気"],
        "たいいく": ["体育"],
        "あっとゆうま": ["あっという間"],
        "おねがいいたします": ["お願いいたします"],
    ]

    /// 読みに対して既知の書き間違い補正候補があれば、既存候補と重複しないものを返す。
    public static func corrections(for reading: String) -> [Candidate] {
        guard let list = corrections[reading] else { return [] }
        return list.compactMap { surface in
            surface == reading ? nil : Candidate(surface: surface, reading: reading, source: .corrected, annotation: "補正")
        }
    }

    /// 既存候補の直後 (1 番目が読みそのままなら先頭) に補正候補を差し込む。
    public static func apply(for reading: String, to candidates: [Candidate]) -> [Candidate] {
        let hints = corrections(for: reading)
        guard !hints.isEmpty else { return candidates }
        var seen = Set(candidates.map(\.surface))
        let unique = hints.filter { seen.insert($0.surface).inserted }
        guard !unique.isEmpty else { return candidates }

        if let first = candidates.first, first.surface == reading {
            return unique + candidates
        }
        if candidates.count >= 1 {
            return [candidates[0]] + unique + Array(candidates.dropFirst())
        }
        return unique
    }
}
