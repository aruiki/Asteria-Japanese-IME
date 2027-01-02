//! 誰でも書き方を知っている言い回しと、前後の言葉で書き方が決まる言葉を、辞書([`SAYINGS`])の書き方にする。
//!
//! 同じ音の言葉が 1 つの文に続くと、AI は前と同じ言葉をもう一度選びやすい(庭には庭鶏がいる、木の橋を渡った後木の橋を折る)。
//! 「はしをおる」の「はし」のように、続く言葉で決まる所は、辞書で直すほうが確かで速い。
//!
//! 決め方は docs/adr/0142、数字は docs/verification/sayings-20270102.md。

use std::cmp::Reverse;
use std::ops::Range;

use asteria_common::kana::kata_to_hira;
use asteria_dict::Dictionary;
use asteria_lattice::{align_reading, AlignedWord};

use crate::knobs;
use crate::repeat::is_kanji;

const SAYINGS: &str = include_str!("sayings.txt");

/// 辞書の 1 行。
struct Saying {
    /// 手がかりの読み(ひらがな)と、その中の直す所(バイト)。
    reading: String,
    target: Range<usize>,
    /// 書き方。1 つめに直す。ほかの書き方(カキ)も正しいので、そのまま残す。
    written: Vec<&'static str>,
}

impl Saying {
    fn parse(line: &'static str) -> Option<Self> {
        let (reading, written) = line.split_once('\t').filter(|_| !line.starts_with('#'))?;
        let (from, to) = (reading.find('[')?, reading.find(']')?);
        Some(Self {
            reading: reading.replace(['[', ']'], ""),
            target: from..to - 1,
            written: written.split(' ').collect(),
        })
    }

    /// 前後に手がかりがあるか。ないものは、言い回しの全体を直す。
    fn has_clue(&self) -> bool {
        self.target.len() < self.reading.len()
    }

    /// `now` のままでよいか。かなのままの言葉は、間違いではない。
    fn allows(&self, now: &str) -> bool {
        self.written.contains(&now) || (self.has_clue() && now.chars().all(is_kana))
    }
}

/// 読み `reading`(カタカナ)の文 `text` の中の、辞書にある所をどれも直した文。直す所がなければ `None`。
/// 語の途中から始まる所(「かみはし」の「はし」)は触らない。`ASTERIA_ENGINE_SAYINGS=0` で使わない(比べるため)。
pub(crate) fn fix(dict: &Dictionary, reading: &str, text: &str) -> Option<String> {
    if knobs::is_off("ASTERIA_ENGINE_SAYINGS") {
        return None;
    }
    let typed = kata_to_hira(reading);
    let sayings: Vec<Saying> = SAYINGS.lines().filter_map(Saying::parse).collect();
    let mut found: Vec<(&Saying, Range<usize>)> = sayings
        .iter()
        .flat_map(|s| {
            let places = typed.match_indices(&s.reading);
            places.map(move |(at, _)| (s, at + s.target.start..at + s.target.end))
        })
        .collect();
    if found.is_empty() {
        return None;
    }
    // 重なるときは、手がかりの長いほう。
    found.sort_by_key(|(s, at)| (Reverse(s.reading.len()), at.start));
    let chars: Vec<char> = text.chars().collect();
    let whole =
        (found.iter()).find(|(_, at)| at.start == 0 && matches!(&typed[at.end..], "" | "。"));
    if let Some((saying, at)) = whole {
        // 文の全体なら、語の切れ目を調べなくてよい(辞書にない語が混ざっても直せる)。
        let fixed = format!("{}{}", saying.written[0], &typed[at.end..]);
        return (fixed != text).then_some(fixed);
    }
    let words = align_reading(dict, reading, text)?;
    let count = |upto: usize| typed[..upto].chars().count();
    let mut places: Vec<(Range<usize>, &str)> = Vec::new();
    for (saying, at) in found {
        let Some(place) = place(&words, &chars, count(at.start)..count(at.end)) else {
            continue;
        };
        // 漢字の続きは、長い言葉の一部(給湯「器」をつけて、大「雨」)。
        let compound = place.start > 0 && is_kanji(chars[place.start - 1]);
        if saying.target.start == 0 && saying.has_clue() && compound {
            continue;
        }
        if places
            .iter()
            .any(|(p, _)| p.start < place.end && place.start < p.end)
        {
            continue;
        }
        let now: String = chars[place.clone()].iter().collect();
        let written = if saying.allows(&now) {
            None
        } else {
            saying.written.first()
        };
        places.push((place, written.copied().unwrap_or_default()));
    }
    places.retain(|(_, written)| !written.is_empty());
    places.sort_by_key(|(place, _)| Reverse(place.start));
    let mut fixed = chars;
    for (place, written) in places {
        fixed.splice(place, written.chars());
    }
    Some(fixed.into_iter().collect::<String>()).filter(|fixed| fixed != text)
}

/// 読みの `read` にあたる、文 `text` の中の場所。語の途中から始まるか、語の途中で終われば `None`。
fn place(words: &[AlignedWord], text: &[char], read: Range<usize>) -> Option<Range<usize>> {
    let start = words.iter().find(|w| w.reading.start == read.start)?;
    let end = words.iter().find_map(|w| {
        // 「がいます」のように、かなのままの所は、語の途中でも切れる。
        let kana =
            w.text.len() == w.reading.len() && text[w.text.clone()].iter().all(|c| is_kana(*c));
        if w.reading.end == read.end {
            Some(w.text.end)
        } else if kana && w.reading.contains(&read.end) {
            Some(w.text.start + read.end - w.reading.start)
        } else {
            None
        }
    })?;
    Some(start.text.start..end)
}

fn is_kana(c: char) -> bool {
    matches!(c, 'ぁ'..='ん' | 'ー')
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn dict() -> Dictionary {
        crate::tests::dict_of(&[
            ("ニワ", "庭", 1, 3000),
            ("ニワトリ", "鶏", 1, 3000),
            ("ニ", "に", 2, 100),
            ("ハ", "は", 2, 100),
            ("ガ", "が", 2, 100),
            ("ヲ", "を", 2, 100),
            ("ウラ", "裏", 1, 3000),
            ("イル", "いる", 1, 1000),
            ("ガイ", "がい", 1, 100),
            ("タ", "た", 2, 100),
            ("アカ", "赤", 1, 3000),
            ("マキ", "巻", 1, 3000),
            ("ガミ", "上", 1, 3000),
            ("ハシ", "橋", 1, 3000),
            ("ハシ", "端", 1, 3000),
            ("ハナシ", "話", 1, 3000),
            ("ワタル", "渡る", 1, 3000),
            ("オル", "折る", 1, 3000),
            ("カキ", "柿", 1, 3000),
            ("カキ", "カキ", 1, 3000),
            ("フライ", "フライ", 1, 3000),
        ])
    }

    fn fixed(reading: &str, text: &str) -> Option<String> {
        fix(&dict(), reading, text)
    }

    #[test]
    fn sayings_are_written_as_everyone_writes_them() {
        let now = Some("庭には二羽鶏がいる。".to_owned());
        assert_eq!(
            fixed("ニワニハニワニワトリガイル。", "庭には庭鶏がいる。"),
            now
        );
        assert_eq!(
            fixed("ニワニハニワニワトリガイル。", "庭には二羽鶏がいる。"),
            None
        );
        // 長い言い回しを先に見る。
        let now = Some("裏庭には二羽庭には二羽鶏がいる".to_owned());
        let typed = "ウラニワニハニワニワニハニワニワトリガイル";
        assert_eq!(fixed(typed, "裏庭には庭庭には庭鶏がいる"), now);
        // 前や後ろの言葉が違っても、1 文に 2 つあっても直す。
        let now = Some("庭には二羽鶏がいた".to_owned());
        assert_eq!(fixed("ニワニハニワニワトリガイタ", "庭には庭鶏がいた"), now);
        let now = Some("二羽鶏がいる赤巻紙".to_owned());
        assert_eq!(
            fixed("ニワニワトリガイルアカマキガミ", "庭鶏がいる赤巻上"),
            now
        );
        // 言い回しの途中までなら触らない。
        assert_eq!(fixed("ニワニハニワニワトリ", "庭には庭鶏"), None);
    }

    #[test]
    fn the_next_word_decides() {
        let now = Some("橋を渡る箸を折る".to_owned());
        assert_eq!(fixed("ハシヲワタルハシヲオル", "橋を渡る橋を折る"), now);
        assert_eq!(
            fixed("ハシヲワタル", "端を渡る").as_deref(),
            Some("橋を渡る")
        );
        // ほかにも正しい書き方があるものと、かなのままのものは、そのまま。
        assert_eq!(fixed("ハシヲオル", "端を折る"), None);
        assert_eq!(fixed("ハシヲオル", "はしを折る"), None);
        assert_eq!(fixed("カキフライ", "カキフライ"), None);
        assert_eq!(
            fixed("カキフライ", "柿フライ").as_deref(),
            Some("牡蠣フライ")
        );
        assert_eq!(fixed("ミシテ", "身して").as_deref(), Some("見して"));
        assert_eq!(fixed("ミシテイタ", "みしていた"), None);
        // 語の途中から始まる所と、漢字の続きは触らない。
        assert_eq!(fixed("ハナシヲオル", "話を折る"), None);
        assert_eq!(fixed("アカハシヲワタル", "赤端を渡る"), None);
    }

    #[test]
    fn every_line_is_readable() {
        for line in SAYINGS
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let saying = Saying::parse(line).unwrap();
            assert!(saying.reading.chars().all(is_kana), "{line}");
            assert!(
                saying.reading.get(saying.target.clone()).is_some(),
                "{line}"
            );
            assert!(saying.written.iter().all(|w| !w.is_empty()), "{line}");
        }
    }
}
