//! GPU のない PC で、短い読み(単語 1 つや 1 文節)の 1 番目を選ぶ。
//!
//! GPU のない PC では mitsume の 1 番目をそのまま答えにしている(docs/adr/0096)。文ならそれでよいが、手がかりの少ない
//! 短い読みでは、辞書にあってもまず書かない字を選ぶことがある(でんしゃ → 田舎、さんぎょう → 3行)。GPU のある PC は
//! 選ぶ役の AI がここを直している。代わりに、mitsume の点へ辞書のありふれ具合を足して選ぶ。
//!
//! 重みと長さは開発用の問題で選んだ(docs/verification/cpu-short-20261223.md)。長い読みに広げると、直る文より
//! 壊れる文が多い。

/// 使う読みの長さ(文字)。
pub(crate) const MAX_READING: usize = 6;
/// 辞書のコスト([`COST_PER_NAT`] で AI の点と単位をそろえた後)の重み。
const DICTIONARY_WEIGHT: f32 = 0.5;
/// 辞書のコストの、確率の対数 1 あたりの大きさ。
const COST_PER_NAT: f32 = 500.0;
/// mitsume が出さなかった文は、出した中の最低点からこれだけ下とみなす。
const UNSEEN_PENALTY: f32 = 3.0;
/// 辞書のラティスにない文のコストは、1 番安い文からこれだけ高いとみなす。
const UNKNOWN_COST: i64 = 10_000;

/// 先頭に置く文(良い順)。ふつうは mitsume の 1 番目だけ。`costs` があれば(短い読み)選び直し、変わったときは
/// mitsume の 1 番目を 2 番目に残す。mitsume の文がなければ空。
pub(crate) fn lead(
    made: &[(String, f32)],
    dictionary: &[(String, i64)],
    costs: &[(String, i64)],
) -> Vec<String> {
    let Some((top, _)) = made.first().filter(|(s, _)| !s.is_empty()) else {
        return Vec::new();
    };
    let mut out: Vec<String> = pick(made, dictionary, costs).into_iter().collect();
    if out.first() != Some(top) {
        out.push(top.clone());
    }
    out
}

/// mitsume の文と点数(良い順)、候補に出す辞書の文(安い順)から、1 番目にする文を選ぶ。`costs` は、`dictionary` より
/// 多めに集めたコストの表。決められなければ `None`。
fn pick(
    made: &[(String, f32)],
    dictionary: &[(String, i64)],
    costs: &[(String, i64)],
) -> Option<String> {
    let cheapest = costs.iter().map(|c| c.1).min()?;
    let lowest = made.iter().map(|m| m.1).fold(f32::INFINITY, f32::min);
    if !lowest.is_finite() {
        return None;
    }
    let total = |surface: &str, score: f32| {
        let cost = costs
            .iter()
            .find(|(s, _)| s == surface)
            .map_or(UNKNOWN_COST, |c| c.1 - cheapest);
        score - DICTIONARY_WEIGHT * cost as f32 / COST_PER_NAT
    };
    let unseen = dictionary
        .iter()
        .map(|(s, _)| s)
        // 数と英字の混ざる文(じゅうはち → 中8)は、辞書のコストが当てにならない。
        .filter(|s| !s.is_empty() && !s.chars().any(is_ascii_like))
        .filter(|s| made.iter().all(|(m, _)| m != *s))
        .map(|s| (s, lowest - UNSEEN_PENALTY));
    let mut best: Option<(&String, f32)> = None;
    for (surface, score) in made.iter().map(|(s, v)| (s, *v)).chain(unseen) {
        let value = total(surface, score);
        // 同点なら先(mitsume の順)を残す。
        if !surface.is_empty() && best.map_or(true, |b| value > b.1) {
            best = Some((surface, value));
        }
    }
    best.map(|b| b.0.clone())
}

/// `text` が数だけで、読みも 1 つの数か。1 桁か、位の読み(じゅう・ひゃく など)があるものだけを数とみなす。数字を
/// 並べて読んだもの(さんご → 35、じっし → 14)は、ほかの言葉のことが多いので含めない。
pub(crate) fn is_number(text: &str, hiragana: &str) -> bool {
    const UNITS: [&str; 9] = [
        "じゅう",
        "じゅっ",
        "ひゃく",
        "びゃく",
        "ぴゃく",
        "せん",
        "ぜん",
        "まん",
        "おく",
    ];
    let digits = text.chars().count();
    digits > 0
        && text.chars().all(|c| {
            matches!(c, '0'..='9' | '０'..='９') || "〇零一二三四五六七八九十百千万億".contains(c)
        })
        && (digits == 1 || UNITS.iter().any(|u| hiragana.contains(u)))
}

fn is_ascii_like(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '０'..='９' | 'Ａ'..='Ｚ' | 'ａ'..='ｚ')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(rows: &[(&str, f32)]) -> Vec<(String, f32)> {
        rows.iter().map(|(s, v)| ((*s).to_owned(), *v)).collect()
    }

    fn costs(rows: &[(&str, i64)]) -> Vec<(String, i64)> {
        rows.iter().map(|(s, v)| ((*s).to_owned(), *v)).collect()
    }

    fn names(rows: &[&str]) -> Vec<(String, i64)> {
        rows.iter().map(|s| ((*s).to_owned(), 0)).collect()
    }

    #[test]
    fn model_answer_stays_second_when_it_is_replaced() {
        let made = made(&[("田舎", -27.92), ("電車", -34.40)]);
        let costs = costs(&[("電車", 5059), ("田舎", 13145)]);
        assert_eq!(lead(&made, &names(&["電車"]), &costs), ["電車", "田舎"]);
        // 選び直しても同じなら 1 つだけ。
        assert_eq!(lead(&made[1..], &names(&["電車"]), &costs), ["電車"]);
        // 長い読み(コストの表がない)では mitsume の 1 番目のまま。
        assert_eq!(lead(&made, &names(&["電車"]), &[]), ["田舎"]);
        assert!(lead(&[], &names(&["電車"]), &costs).is_empty());
    }

    #[test]
    fn put_first_keeps_the_rest_in_order() {
        let mut ranked = costs(&[("a", 1), ("b", 2), ("c", 3), ("d", 4)]);
        let lead = ["d", "b", "x"].map(str::to_owned);
        crate::rank::put_first(&mut ranked, &lead);
        assert_eq!(ranked, costs(&[("d", 4), ("b", 2), ("a", 1), ("c", 3)]));
    }

    #[test]
    fn rare_spelling_loses_to_common_word() {
        // 「わかりました。」の後の「でんしゃ」。
        let got = pick(
            &made(&[("田舎", -27.92), ("電車", -34.40), ("でんしゃ", -35.40)]),
            &names(&["電車", "殿舎", "でんしゃ"]),
            &costs(&[
                ("電車", 5059),
                ("殿舎", 8505),
                ("でんしゃ", 8591),
                ("田舎", 13145),
            ]),
        );
        assert_eq!(got.as_deref(), Some("電車"));
    }

    #[test]
    fn context_still_wins_between_common_words() {
        // どちらもありふれた言葉なら、前の文を読んだ AI の点で決まる。
        let got = pick(
            &made(&[("飴", -8.0), ("雨", -12.0)]),
            &names(&["雨", "飴"]),
            &costs(&[("雨", 4000), ("飴", 5500)]),
        );
        assert_eq!(got.as_deref(), Some("飴"));
    }

    #[test]
    fn dictionary_word_can_win_even_if_the_model_missed_it() {
        // 「3行」は辞書の文になく、「産業」は mitsume の候補にない。
        let got = pick(
            &made(&[("3行", -20.0), ("三行", -21.0)]),
            &names(&["産業"]),
            &costs(&[("産業", 3500), ("三行", 9000)]),
        );
        assert_eq!(got.as_deref(), Some("産業"));
        // 数の混ざる辞書の文は足さない。
        let got = pick(
            &made(&[("十八", -9.0)]),
            &names(&["中8"]),
            &costs(&[("中8", 3000), ("十八", 8000)]),
        );
        assert_eq!(got.as_deref(), Some("十八"));
    }

    #[test]
    fn numbers_are_told_from_words_read_digit_by_digit() {
        for (text, reading) in [
            ("18", "じゅうはち"),
            ("十八", "じゅうはち"),
            ("一", "いち"),
            ("７", "しち"),
        ] {
            assert!(is_number(text, reading), "{text}");
        }
        for (text, reading) in [
            ("35", "さんご"),
            ("14", "じっし"),
            ("10日", "じゅうじつ"),
            ("", ""),
        ] {
            assert!(!is_number(text, reading), "{text}");
        }
    }

    #[test]
    fn nothing_to_choose_from() {
        assert_eq!(pick(&[], &names(&["雨"]), &costs(&[("雨", 1)])), None);
        assert_eq!(pick(&made(&[("雨", -1.0)]), &[], &[]), None);
    }
}
