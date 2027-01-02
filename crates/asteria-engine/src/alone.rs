//! 言葉を 1 つだけ(または助詞を 1 つ付けて)打ったとき、めったに書かない同音語を、ふだん書く言葉に直す。
//!
//! 前の文があれば、AI は文に合う言葉を選べる。手がかりがないと、「たいしょう」を「大正」に、「しんぞう」を「新造」にすることが
//! ある。そこで、人が書いた文で 5 倍以上使われている言葉があるときだけ、それを先に出す。元の言葉は候補に残る。
//!
//! 表は training/lexicon/build_usual_words.py が作る。決め方は docs/adr/0147、数字は docs/verification/one-word-20270102.md。

use asteria_common::kana::kata_to_hira;

use crate::knobs;

const WORDS: &str = include_str!("alone.tsv");
const PARTICLES: [&str; 8] = ["は", "が", "を", "に", "の", "も", "で", "と"];

/// 読み `reading`(カタカナ)の文 `text` を、ふだん書く言葉に直した文。直さなくてよいか、前に文 `left` があれば `None`。
/// `ASTERIA_ENGINE_ALONE=0` で使わない(比べるため)。
pub(crate) fn fix(reading: &str, text: &str, left: &str) -> Option<String> {
    if !left.trim().is_empty() || knobs::is_off("ASTERIA_ENGINE_ALONE") {
        return None;
    }
    let typed = kata_to_hira(reading);
    let stop = if typed.ends_with('。') { "。" } else { "" };
    let (typed, text) = (typed.strip_suffix(stop)?, text.strip_suffix(stop)?);
    let as_word = usual(typed, text).map(|word| format!("{word}{stop}"));
    as_word.or_else(|| {
        PARTICLES.iter().find_map(|particle| {
            let word = usual(typed.strip_suffix(particle)?, text.strip_suffix(particle)?)?;
            Some(format!("{word}{particle}{stop}"))
        })
    })
}

/// 読み `typed`(ひらがな)の言葉 `now` が、めったに書かないものなら、ふだん書く言葉。
fn usual(typed: &str, now: &str) -> Option<&'static str> {
    WORDS.lines().find_map(|line| {
        let (word, rare) = line
            .strip_prefix(typed)?
            .strip_prefix('\t')?
            .split_once('\t')?;
        rare.split(' ').any(|r| r == now).then_some(word)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_word_typed_alone_is_the_usual_one() {
        for (reading, text, usual) in [
            ("タイショウ", "大正", "対象"),
            ("シンゾウ", "新造", "心臓"),
            ("タイショウヲ", "大正を", "対象を"),
            ("オンシャノ。", "恩赦の。", "御社の。"),
        ] {
            assert_eq!(fix(reading, text, "").as_deref(), Some(usual));
            assert_eq!(fix(reading, text, "\n").as_deref(), Some(usual));
        }
    }

    #[test]
    fn words_with_something_to_go_by_are_left_alone() {
        // 前に文がある。
        assert_eq!(fix("タイショウ", "大正", "明治の次は"), None);
        // もう、ふだん書く言葉。かなや、ほかの言葉と続くもの。
        assert_eq!(fix("タイショウ", "対象", ""), None);
        assert_eq!(fix("タイショウ", "たいしょう", ""), None);
        assert_eq!(fix("タイショウジダイ", "大正時代", ""), None);
        // どちらもよく書く。
        assert_eq!(fix("ビヒン", "備品", ""), None);
        assert_eq!(fix("", "", ""), None);
    }

    #[test]
    fn every_line_is_sorted_and_has_rare_words() {
        let rows: Vec<Vec<&str>> = (WORDS.lines().skip(1))
            .map(|line| line.split('\t').collect())
            .collect();
        assert!(rows.len() > 1000);
        assert!(rows
            .iter()
            .all(|r| r.len() == 3 && !r[2].split(' ').any(|w| w == r[1])));
        assert!(rows.windows(2).all(|pair| pair[0][0] < pair[1][0]));
    }
}
