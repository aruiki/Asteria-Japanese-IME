//! 打ち始めの 1〜数文字から、次に書く言葉を予測する(docs/adr/0145)。
//!
//! 辞書にある「読みで始まる言葉」を集め、前の文に続く自然さを LLM に比べさせる。「この辞書を」の後の「さん」なら参照・参考、
//! 「この神社を」の後なら参拝になる。前に確定した言葉は、確定した回数だけ上げる。
//!
//! 続きの文は作らず、言葉のところで止める。LLM のない PC では、前に確定した言葉だけを、多く確定した順に出す。

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::RangeInclusive;

use asteria_dict::Dictionary;
use asteria_lm::rerank::{CancelToken, Scorer};

use crate::{hira_to_kata, knobs};

/// 比べる言葉の数の上限。1 文字の読みでは何万もあるので、よく使う順に切る。
const MAX_WORDS: usize = 4000;
/// 1 つ目のトークンで見た後に残して、言葉の全部を比べる数。
const KEEP: usize = 24;
/// 辞書のコスト 1 あたりに引く点(自然対数)。
const COST_WEIGHT: f32 = 0.0005;
/// 前に確定した言葉に足す点。
const LEARNED_BONUS: f32 = 4.0;
/// 確定した回数の対数に掛けて、さらに足す点。
const USES_WEIGHT: f32 = 2.0;
/// 数える回数の上限。毎日使う言葉でも、前の文に合わなければ、合う言葉に譲る。
const MAX_USES: u32 = 20;

/// 予測に出す語の左文脈 ID(Mozc の id.def)。自立した名詞・副詞と、動詞・形容詞の終止形。活用の途中の形と、接尾語・数・代名詞は
/// 入れない。
const WORD_IDS: [RangeInclusive<u16>; 30] = [
    12..=28,
    578..=578,
    590..=591,
    609..=610,
    621..=622,
    633..=633,
    642..=642,
    680..=686,
    713..=713,
    719..=719,
    723..=723,
    731..=731,
    739..=739,
    763..=766,
    791..=791,
    799..=799,
    813..=816,
    837..=837,
    845..=845,
    852..=852,
    855..=855,
    1841..=1898,
    1909..=1918,
    1920..=1935,
    2042..=2042,
    2391..=2392,
    2418..=2419,
    2425..=2433,
    2459..=2460,
    2467..=2467,
];

/// 前に確定した言葉。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Learned {
    pub reading: String,
    pub surface: String,
    /// 確定した回数。
    pub uses: u32,
}

/// 予測した言葉。読みはカタカナ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Predicted {
    pub reading: String,
    pub surface: String,
}

/// 打った読み。終わりにローマ字の打ちかけ(さんk)があれば、次に来るかなを絞る。
struct Typed {
    kana: String,
    next: &'static str,
}

impl Typed {
    fn new(reading: &str) -> Option<Self> {
        let kana = reading.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let next = next_kana(&reading[kana.len()..])?;
        let kana = hira_to_kata(kana);
        let plain = |c: char| matches!(c, 'ァ'..='ヴ' | 'ー');
        (!kana.is_empty() && kana.chars().all(plain)).then_some(Self { kana, next })
    }

    /// `reading`(カタカナ)が、打った読みの続きか。同じ長さのものは変換の結果に任せる。
    fn starts(&self, reading: &str) -> bool {
        reading
            .strip_prefix(self.kana.as_str())
            .and_then(|rest| rest.chars().next())
            .is_some_and(|c| self.next.is_empty() || self.next.contains(c))
    }
}

/// 打ちかけのローマ字の次に来うるかな。打ちかけがなければ空(何でもよい)、かなにならなければ `None`。
fn next_kana(letters: &str) -> Option<&'static str> {
    let letters = letters.to_ascii_lowercase();
    Some(match letters.as_str() {
        "" => "",
        "k" => "カキクケコ",
        "g" => "ガギグゲゴ",
        "s" => "サシスセソ",
        "z" => "ザジズゼゾ",
        "t" => "タチツテト",
        "d" => "ダヂヅデド",
        "n" => "ナニヌネノン",
        "h" => "ハヒフヘホ",
        "b" => "バビブベボ",
        "p" => "パピプペポ",
        "m" => "マミムメモ",
        "y" => "ヤユヨ",
        "r" => "ラリルレロ",
        "w" => "ワヲウ",
        "f" => "フ",
        "j" | "zy" | "jy" => "ジ",
        "sh" | "sy" => "シ",
        "ts" => "ツ",
        "ch" | "ty" | "c" | "cy" => "チ",
        "ky" => "キ",
        "gy" => "ギ",
        "ny" => "ニ",
        "hy" => "ヒ",
        "by" => "ビ",
        "py" => "ピ",
        "my" => "ミ",
        "ry" => "リ",
        _ => return None,
    })
}

fn is_word(id: u16) -> bool {
    WORD_IDS.iter().any(|ids| ids.contains(&id))
}

/// 1 文字の表記は、漢字(傘・本)だけを出す。空白の入る表記は、品物の名前の並びなので出さない。
fn is_shown(surface: &str) -> bool {
    let mut chars = surface.chars();
    let single = match (chars.next(), chars.next()) {
        (None, _) => return false,
        (Some(c), None) => Some(c),
        _ => None,
    };
    single.map_or(true, |c| c > '一') && !surface.contains([' ', '　'])
}

/// 読みで始まる辞書の語(読み、表記、コスト)。表記ごとに 1 つ、よく使う順に [`MAX_WORDS`] 件まで。
fn dictionary_words(dict: &Dictionary, typed: &Typed) -> Vec<(String, String, i16)> {
    let mut found: HashMap<String, (usize, i16)> = HashMap::new();
    let mut readings: Vec<String> = Vec::new();
    for group in dict.predict(&typed.kana) {
        let mut entries = group.entries().filter(|e| is_word(e.lid)).peekable();
        if entries.peek().is_none() {
            continue;
        }
        let reading = group.reading();
        if !typed.starts(&reading) {
            continue;
        }
        let at = readings.len();
        for e in entries.filter(|e| is_shown(&e.surface)) {
            let best = found
                .entry(e.surface.into_owned())
                .or_insert((at, i16::MAX));
            if e.cost < best.1 {
                *best = (at, e.cost);
            }
        }
        readings.push(reading);
    }
    let mut words: Vec<(String, (usize, i16))> = found.into_iter().collect();
    let order = |a: &(String, (usize, i16)), b: &(String, (usize, i16))| -> Ordering {
        (a.1 .1, a.1 .0, &a.0).cmp(&(b.1 .1, b.1 .0, &b.0))
    };
    if words.len() > MAX_WORDS {
        words.select_nth_unstable_by(MAX_WORDS, order);
        words.truncate(MAX_WORDS);
    }
    words.sort_unstable_by(order);
    words
        .into_iter()
        .map(|(surface, (at, cost))| (readings[at].clone(), surface, cost))
        .collect()
}

/// `reading`(打った読み)から、前の文 `left` に続く言葉を、良い順に `limit` 件まで返す。打ち切られたら `None`。
pub(crate) fn words(
    dict: &Dictionary,
    scorer: Option<&mut (dyn Scorer + 'static)>,
    reading: &str,
    left: &str,
    learned: &[Learned],
    limit: usize,
    cancel: &CancelToken,
) -> Option<Vec<Predicted>> {
    let Some(typed) = Typed::new(reading) else {
        return Some(Vec::new());
    };
    let mut all: Vec<Predicted> = Vec::new();
    let mut scored: Vec<(String, f32)> = Vec::new();
    let mut add = |reading: String, surface: String, bias: f32| {
        scored.push((surface.clone(), bias));
        all.push(Predicted { reading, surface });
    };
    let mut known: Vec<&Learned> = Vec::new();
    for word in learned {
        let same = |k: &&Learned| k.surface == word.surface;
        if typed.starts(&hira_to_kata(&word.reading)) && !known.iter().any(same) {
            known.push(word);
        }
    }
    known.sort_by_key(|w| std::cmp::Reverse(w.uses));
    let bonus = knobs::number("ASTERIA_ENGINE_PREDICT_LEARNED", LEARNED_BONUS);
    let per_use = knobs::number("ASTERIA_ENGINE_PREDICT_USES", USES_WEIGHT);
    for word in &known {
        let uses = word.uses.clamp(1, MAX_USES) as f32;
        add(
            hira_to_kata(&word.reading),
            word.surface.clone(),
            bonus + per_use * uses.ln(),
        );
    }
    if let Some(scorer) = scorer {
        let weight = knobs::number("ASTERIA_ENGINE_PREDICT_COST", COST_WEIGHT);
        for (reading, surface, cost) in dictionary_words(dict, &typed) {
            if !known.iter().any(|k| k.surface == surface) {
                add(reading, surface, -weight * f32::from(cost));
            }
        }
        if cancel.is_cancelled() {
            return None;
        }
        if scored.is_empty() {
            return Some(Vec::new());
        }
        if let Some(order) = scorer.next_words(left, &scored, KEEP, cancel) {
            return Some(
                order
                    .iter()
                    .take(limit)
                    .filter_map(|&(at, _)| all.get(at).cloned())
                    .collect(),
            );
        }
        if cancel.is_cancelled() {
            return None;
        }
    }
    all.truncate(known.len().min(limit));
    Some(all)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use asteria_dict::DictBuilder;
    use asteria_lm::rerank::{Generation, RerankRequest};

    use super::*;

    const NOUN: u16 = 1851;
    const SUFFIX: u16 = 1940;

    fn dict() -> Dictionary {
        let mut b = DictBuilder::new();
        for (reading, surface, id, cost) in [
            ("サンショウ", "参照", NOUN, 4000),
            ("サンショウ", "山椒", NOUN, 6000),
            ("サンパイ", "参拝", NOUN, 5000),
            ("サンセイ", "酸性", NOUN, 5500),
            ("サン", "三", NOUN, 1000),
            ("サンメ", "三目", SUFFIX, 100),
            ("サンポ", "散 歩", NOUN, 100),
            ("サンカクケイ", "三角形", NOUN, 5000),
        ] {
            b.add(reading, surface, id, id, cost, 0).unwrap();
        }
        b.set_connection(1, 1, vec![0]).unwrap();
        Dictionary::from_bytes(b.build().unwrap()).unwrap()
    }

    /// 前の文に「神社」があれば参拝、「辞書」があれば参照を選ぶ。どの言葉を比べたかを残す。
    #[derive(Default)]
    struct Shrine {
        asked: Vec<String>,
        cancelled: bool,
    }

    impl Scorer for Shrine {
        fn score(&mut self, _: &RerankRequest, _: &CancelToken) -> Option<Vec<f32>> {
            None
        }

        fn next_words(
            &mut self,
            left: &str,
            words: &[(String, f32)],
            keep: usize,
            _: &CancelToken,
        ) -> Option<Vec<(usize, f32)>> {
            self.asked = words.iter().map(|(w, _)| w.clone()).collect();
            if self.cancelled {
                return None;
            }
            let fits = |w: &str| {
                (left.contains("神社") && w == "参拝") || (left.contains("辞書") && w == "参照")
            };
            let mut order: Vec<(usize, f32)> = words
                .iter()
                .enumerate()
                .map(|(i, (w, bias))| (i, bias + if fits(w) { 15.0 } else { 0.0 }))
                .collect();
            order.sort_by(|a, b| b.1.total_cmp(&a.1));
            order.truncate(keep);
            Some(order)
        }
    }

    fn learned(reading: &str, surface: &str, uses: u32) -> Learned {
        Learned {
            reading: reading.to_owned(),
            surface: surface.to_owned(),
            uses,
        }
    }

    fn ask(
        scorer: Option<&mut (dyn Scorer + 'static)>,
        reading: &str,
        left: &str,
        known: &[Learned],
    ) -> Vec<String> {
        let cancel = Generation::new().token(0);
        words(&dict(), scorer, reading, left, known, 3, &cancel)
            .unwrap()
            .into_iter()
            .map(|w| w.surface)
            .collect()
    }

    #[test]
    fn the_sentence_before_decides_the_word() {
        let mut s = Shrine::default();
        assert_eq!(ask(Some(&mut s), "さん", "この辞書を", &[])[0], "参照");
        // 同じ長さの語、接尾語、空白の入る表記は比べない。
        assert_eq!(s.asked, ["参照", "三角形", "参拝", "酸性", "山椒"]);
        assert_eq!(ask(Some(&mut s), "さん", "この神社を", &[])[0], "参拝");
    }

    #[test]
    fn letters_being_typed_narrow_the_next_kana() {
        let mut s = Shrine::default();
        ask(Some(&mut s), "さんp", "", &[]);
        assert_eq!(s.asked, ["参拝"]);
        ask(Some(&mut s), "さんsh", "", &[]);
        assert_eq!(s.asked, ["参照", "山椒"]);
        for reading in ["s", "", "さんq", "さん3", "サンabc"] {
            assert!(ask(Some(&mut s), reading, "", &[]).is_empty(), "{reading}");
        }
    }

    #[test]
    fn words_used_often_come_first_and_work_without_the_ai() {
        let known = [
            learned("さんないまるやまいせき", "三内丸山遺跡", 2),
            learned("さんせい", "賛成", 9),
            learned("さんせい", "賛成", 1),
            learned("さん", "産", 30),
            learned("かいぎ", "会議", 30),
        ];
        assert_eq!(ask(None, "さん", "", &known), ["賛成", "三内丸山遺跡"]);
        let mut s = Shrine::default();
        assert_eq!(
            ask(Some(&mut s), "さん", "", &known)[..2],
            ["賛成", "三内丸山遺跡"]
        );
        // 前の文に合う言葉があれば、そちらが先。
        assert_eq!(
            ask(Some(&mut s), "さん", "この神社を", &known)[..2],
            ["参拝", "賛成"]
        );
    }

    #[test]
    fn a_cancelled_prediction_is_not_an_answer() {
        let generation = Generation::new();
        let token = generation.token(generation.advance());
        generation.advance();
        let mut s = Shrine {
            cancelled: true,
            ..Shrine::default()
        };
        assert_eq!(
            words(&dict(), Some(&mut s), "さん", "", &[], 3, &token),
            None
        );
    }
}
