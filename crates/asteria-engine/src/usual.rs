//! AI の答えのうち、打った読みと合わないものと、今の文ではまず書かないものを直す。
//!
//! GPU のない PC の AI(mitsume)は、読みと表記の対応を文字の並びから覚えているので、よく似た読みの別の語を返すことがある
//! (めのかた → 女の方、ごじつは → 5日は)。また「朝」を古い読みの「あした」として選ぶので、「あしたの3じ」が「朝の3時」になる。
//! 「1じ」は、GPU のある PC でも「1次」になることがあった。
//!
//! 決め方と数字は docs/verification/cpu-accuracy-20270101.md。

use asteria_dict::Dictionary;
use asteria_lattice::{align_reading, matches_reading};

use crate::{alone, sayings};

/// 文全体が数とこの読みだけのとき、(読み, AI が選びがちな字, ふつうの字)。
const AFTER_NUMBER: [(&str, char, char); 2] = [("ジ", '次', '時'), ("ダイ", '第', '台')];

/// mitsume の文 `made`(良い順)の 1 番目が読み `reading`(カタカナ)と合わず、合う文が下にあれば、それを先頭に出す。
/// 点数は場所に付けたまま動かさない(打ち間違いの直しと比べる点を変えない)。
pub(crate) fn heed_reading(dict: &Dictionary, reading: &str, made: &mut [(String, f32)]) {
    let Some((top, rest)) = made.split_first() else {
        return;
    };
    let plain = reading.replace('。', "");
    let fits = |text: &str| matches_reading(dict, &plain, &one_or_two_people(text));
    // 英字の名前(アド → Ado)は、辞書になくて合わないことが多い。
    if top.0.chars().any(|c| c.is_ascii_alphabetic()) || fits(&top.0) {
        return;
    }
    let Some(at) = rest.iter().position(|(text, _)| fits(text)) else {
        return;
    };
    // 辞書にない名前(禰豆子)を、ひらがなに戻さない。
    if hiragana(&rest[at].0) > hiragana(&top.0) + 1 {
        return;
    }
    for i in (0..=at).rev() {
        let (left, right) = made.split_at_mut(i + 1);
        std::mem::swap(&mut left[i].0, &mut right[0].0);
    }
}

/// 読み `reading`(カタカナ)の 1 番目の文 `text` を、今の書き方に直した文。直す所がなければ `None`。`left` は前の文。
pub(crate) fn fix(dict: &Dictionary, reading: &str, text: &str, left: &str) -> Option<String> {
    tomorrow(dict, reading, text)
        .or_else(|| after_number(reading, text, left))
        .or_else(|| sayings::fix(dict, reading, text))
        .or_else(|| alone::fix(reading, text, left))
}

/// 「あした」と読む「朝」を「明日」に。
fn tomorrow(dict: &Dictionary, reading: &str, text: &str) -> Option<String> {
    // 「朝に道を聞かば夕べに死すとも可なり」は、「朝」が正しい。
    if !reading.contains("アシタ") || !text.contains('朝') || text.contains("夕べ") {
        return None;
    }
    let (read, chars): (Vec<char>, Vec<char>) = (reading.chars().collect(), text.chars().collect());
    let mut out = String::with_capacity(text.len() + 6);
    let mut changed = false;
    for word in align_reading(dict, reading, text)? {
        if chars[word.text.clone()] == ['朝'] && read[word.reading.clone()] == ['ア', 'シ', 'タ']
        {
            out.push_str("明日");
            changed = true;
        } else {
            out.extend(&chars[word.text]);
        }
    }
    changed.then_some(out)
}

/// 数だけを付けた「1次」「2第」を「1時」「2台」に。
fn after_number(reading: &str, text: &str, left: &str) -> Option<String> {
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| matches!(c, '0'..='9' | '０'..='９'));
    AFTER_NUMBER.iter().find_map(|&(read, from, to)| {
        let number = text.strip_suffix(from).filter(|n| digits(n))?;
        let typed = reading.strip_suffix(read).filter(|n| digits(n));
        (typed.is_some() && !left.ends_with('第')).then(|| format!("{number}{to}"))
    })
}

/// 「1人」「2人」は「ひとり」「ふたり」と読むが、数と助数詞の読みにはない。辞書にある「一人」「二人」にする。
fn one_or_two_people(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().filter(|c| *c != '。').peekable();
    let mut number = false;
    while let Some(c) = chars.next() {
        let kanji = match c {
            '1' | '１' => '一',
            '2' | '２' => '二',
            _ => c,
        };
        let alone = kanji != c && !number && chars.peek() == Some(&'人');
        out.push(if alone { kanji } else { c });
        number = matches!(c, '0'..='9' | '０'..='９');
    }
    out
}

fn hiragana(text: &str) -> usize {
    text.chars().filter(|c| matches!(c, 'ぁ'..='ん')).count()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn dict() -> Dictionary {
        crate::tests::dict_of(&[
            ("アシタ", "明日", 1, 3087),
            ("アシタ", "朝", 1, 5409),
            ("アサ", "朝", 1, 2764),
            ("ノ", "の", 2, 100),
            ("ヨテイ", "予定", 1, 3000),
            ("メ", "目", 1, 3000),
            ("オンナ", "女", 1, 3000),
            ("カタ", "方", 1, 3000),
            ("ヒトリ", "一人", 1, 3000),
            ("ネズコ", "ねずこ", 1, 9000),
        ])
    }

    fn heeded(reading: &str, rows: &[(&str, f32)]) -> Vec<(String, f32)> {
        let mut made: Vec<_> = rows.iter().map(|(s, v)| ((*s).to_owned(), *v)).collect();
        heed_reading(&dict(), reading, &mut made);
        made
    }

    fn tops(reading: &str, rows: &[&str]) -> String {
        let rows: Vec<_> = rows
            .iter()
            .zip([-1.0, -2.0, -3.0])
            .map(|(s, v)| (*s, v))
            .collect();
        heeded(reading, &rows).swap_remove(0).0
    }

    #[test]
    fn answer_with_another_reading_gives_way() {
        // 点数は場所に残る。ほかの文の順は変わらない。
        assert_eq!(
            heeded(
                "メノカタ",
                &[("女の方", -1.0), ("女のかた", -2.0), ("目の方", -3.0)]
            ),
            [
                ("目の方".to_owned(), -1.0),
                ("女の方".to_owned(), -2.0),
                ("女のかた".to_owned(), -3.0)
            ]
        );
        // 合う文がなければ、そのまま。
        assert_eq!(tops("メノカタ", &["女の方", "女のかた"]), "女の方");
        assert!(heeded("メノカタ", &[]).is_empty());
    }

    #[test]
    fn answers_the_dictionary_cannot_read_stay() {
        assert_eq!(tops("ヒトリ", &["1人", "一人"]), "1人");
        assert_eq!(tops("ヒトリ", &["一人。", "一人"]), "一人。");
        assert_eq!(tops("アサ", &["Asa", "朝"]), "Asa");
        // 辞書にない名前を、ひらがなに戻さない。
        assert_eq!(tops("ネズコ", &["禰豆子", "ねずこ"]), "禰豆子");
    }

    #[test]
    fn asita_is_tomorrow() {
        let fixed = |reading: &str, text: &str| fix(&dict(), reading, text, "");
        assert_eq!(
            fixed("アシタノヨテイ", "朝の予定").as_deref(),
            Some("明日の予定")
        );
        assert_eq!(fixed("アシタノアサ", "朝の朝").as_deref(), Some("明日の朝"));
        assert_eq!(fixed("アシタノアサ", "明日の朝"), None);
        assert_eq!(fixed("アサノヨテイ", "朝の予定"), None);
    }

    #[test]
    fn bare_number_is_a_time_or_a_count() {
        let fixed = |reading: &str, text: &str, left: &str| fix(&dict(), reading, text, left);
        assert_eq!(fixed("1ジ", "1次", "").as_deref(), Some("1時"));
        assert_eq!(fixed("12ジ", "12次", "明日の").as_deref(), Some("12時"));
        assert_eq!(fixed("2ダイ", "2第", "").as_deref(), Some("2台"));
        assert_eq!(fixed("1ジ", "1次", "第"), None);
        // 「いちじ」は、一次のことも多い。
        assert_eq!(fixed("イチジ", "1次", ""), None);
    }
}
