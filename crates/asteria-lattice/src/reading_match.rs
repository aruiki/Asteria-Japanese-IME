//! 読み整合検証 (`MatchesReading`, ADR 0075) と数詞・助数詞バリエーション生成。

use std::collections::HashMap;

use asteria_dict::Dictionary;

use crate::number_reading::{ascii_digit, digit_run, kanji_digit_ends, kanji_run, number_ends};
use crate::MAX_SPAN;

fn to_katakana_char(c: char) -> char {
    match c {
        '\u{3041}'..='\u{3096}' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
        _ => c,
    }
}

fn to_hiragana_char(c: char) -> char {
    match c {
        '\u{30A1}'..='\u{30F6}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
        _ => c,
    }
}

fn is_kanji(c: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&c) || c == '々'
}

fn unvoice_katakana(c: char) -> Option<char> {
    Some(match c {
        'ガ' => 'カ',
        'ギ' => 'キ',
        'グ' => 'ク',
        'ゲ' => 'ケ',
        'ゴ' => 'コ',
        'ザ' => 'サ',
        'ジ' => 'シ',
        'ズ' => 'ス',
        'ゼ' => 'セ',
        'ゾ' => 'ソ',
        'ダ' => 'タ',
        'ヂ' => 'チ',
        'ヅ' => 'ツ',
        'デ' => 'テ',
        'ド' => 'ト',
        'バ' | 'パ' => 'ハ',
        'ビ' | 'ピ' => 'ヒ',
        'ブ' | 'プ' => 'フ',
        'ベ' | 'ペ' => 'ヘ',
        'ボ' | 'ポ' => 'ホ',
        _ => return None,
    })
}

fn is_alnum_or_unit(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || ('０'..='９').contains(&c)
        || ('Ａ'..='Ｚ').contains(&c)
        || ('ａ'..='ｚ').contains(&c)
        || matches!(
            c,
            '%' | '％'
                | '℃'
                | '°'
                | '㎡'
                | '㎥'
                | '㎠'
                | '㎞'
                | '㎝'
                | '㎜'
                | '㎏'
                | 'ℓ'
                | '-'
                | '/'
                | ','
                | '.'
        )
}

/// `at` の数字のまとまりが、英字か「/」の隣にあるか。
fn beside_letters(chars: &[char], at: usize) -> bool {
    let joined = |c: &char| is_letter(*c) || matches!(c, '/' | '／');
    let inside = |c: &char| ascii_digit(*c).is_some() || matches!(c, '.' | ',');
    let before = chars[..at].iter().rev().find(|c| !inside(c));
    let after = chars[at..].iter().find(|c| !inside(c));
    before.is_some_and(joined) || after.is_some_and(joined)
}

fn is_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || ('Ａ'..='Ｚ').contains(&c) || ('ａ'..='ｚ').contains(&c)
}

fn same_kana_or_punct(a: char, b: char) -> bool {
    let ha = to_hiragana_char(a);
    let hb = to_hiragana_char(b);
    ha == hb || (matches!(a, 'ヶ' | 'ケ') && matches!(b, 'ヶ' | 'ケ' | 'か' | 'カ'))
}

/// 「日」の読み「か」は、日の数え方(二日・10日)にだけ使う。数の後でなければ通さない。通すと、「あるか、」「あるが、」と
/// 打ったときに、AI がよく見る言い方の「ある日、」を選んでいた(2026-12-23)。
fn day_without_number(text: &[char], at: usize, surface: &str, kana: char) -> bool {
    let number = |c: char| ascii_digit(c).is_some() || "二三四五六七八九十廿".contains(c);
    surface == "日"
        && matches!(kana, 'カ' | 'ガ')
        && !(kana == 'カ' && at > 0 && number(text[at - 1]))
}

/// 読みと表記を並べて調べるときの、文字の並びと辞書の引き直しを省く控え。
struct Matcher<'a> {
    dict: &'a Dictionary,
    text: &'a str,
    r_chars: Vec<char>,
    t_chars: Vec<char>,
    r_kata: String,
    r_byte_off: Vec<usize>,
    t_byte_off: Vec<usize>,
    cache: HashMap<usize, Vec<Entry>>,
}

/// 読みのある所から始まる辞書の語。
struct Entry {
    reading_chars: usize,
    surface: String,
    lid: u16,
    cost: i16,
}

/// 1 歩の中身。`Word` は辞書の語、`Other` は仮名・記号・数・英字。
enum Step {
    Word { lid: u16, cost: i16 },
    Other,
}

fn byte_offsets(chars: &[char]) -> Vec<usize> {
    let mut out = Vec::with_capacity(chars.len() + 1);
    let mut at = 0;
    out.push(0);
    for c in chars {
        at += c.len_utf8();
        out.push(at);
    }
    out
}

impl<'a> Matcher<'a> {
    fn new(dict: &'a Dictionary, reading: &str, text: &'a str) -> Self {
        let r_chars: Vec<char> = reading.chars().map(to_katakana_char).collect();
        let t_chars: Vec<char> = text.chars().collect();
        Self {
            dict,
            text,
            r_kata: r_chars.iter().collect(),
            r_byte_off: byte_offsets(&r_chars),
            t_byte_off: byte_offsets(&t_chars),
            r_chars,
            t_chars,
            cache: HashMap::new(),
        }
    }

    /// 読みの `j` 文字目から始まる辞書の語。
    fn entries(&mut self, j: usize) -> &[Entry] {
        let Self {
            dict,
            r_chars,
            r_kata,
            r_byte_off,
            cache,
            ..
        } = self;
        cache.entry(j).or_insert_with(|| {
            let r_end = (j + MAX_SPAN).min(r_chars.len());
            let slice = &r_kata[r_byte_off[j]..r_byte_off[r_end]];
            let mut list = Vec::new();
            let mut add = |key: &str, kanji_only: bool| {
                for m in dict.prefix_search(key) {
                    let reading_chars = m.reading_chars();
                    for e in m.entries() {
                        if !kanji_only || e.surface.chars().next().is_some_and(is_kanji) {
                            list.push(Entry {
                                reading_chars,
                                lid: e.lid,
                                cost: e.cost,
                                surface: e.surface.into_owned(),
                            });
                        }
                    }
                }
            };
            add(slice, false);
            // 複合語中の連濁（夜駆け: ヨガケ←ヨ+カケ、支援試合: シエンジアイ←シエン+シアイ）を許容。
            if j > 0 {
                if let Some(unvoiced) = unvoice_katakana(r_chars[j]) {
                    let tail = &r_kata[r_byte_off[j + 1]..r_byte_off[r_end]];
                    add(&format!("{unvoiced}{tail}"), true);
                }
            }
            list
        })
    }

    /// 表記の `i` 文字目・読みの `j` 文字目から進める先を、全部 `go` に渡す。どの一歩も、表記を 1 文字以上進める。
    fn steps(&mut self, i: usize, j: usize, mut go: impl FnMut(usize, usize, Step)) {
        let (t_len, r_len) = (self.t_chars.len(), self.r_chars.len());
        if i >= t_len {
            return;
        }
        let (r_chars, t_chars) = (&self.r_chars, &self.t_chars);
        if j < r_len && same_kana_or_punct(t_chars[i], r_chars[j]) {
            go(i + 1, j + 1, Step::Other);
        }
        // 数字は、読みのとおりの数のときだけ通す。英字の隣(「PS5」「100m」)と「/」の隣(「1/2」)は、読み方が
        // 決まらないので、ほかの記号と同じにする。
        let digits = ascii_digit(t_chars[i]).is_some();
        let free = !digits || beside_letters(t_chars, i);
        if digits && !free {
            let (number, end) = digit_run(t_chars, i);
            if j < r_len && ascii_digit(r_chars[j]).is_some() {
                let (typed, stop) = digit_run(r_chars, j);
                if typed == number {
                    go(end, stop, Step::Other);
                }
            }
            for stop in number_ends(r_chars, j, &number) {
                go(end, stop, Step::Other);
            }
        }
        if is_alnum_or_unit(t_chars[i]) && free {
            for k in 1..=10 {
                if j + k <= r_len {
                    go(i + 1, j + k, Step::Other);
                }
            }
        }
        // 長音・中黒や全角半角スペースは表記側のみに入る場合がある。
        if matches!(t_chars[i], '・' | ' ') && !matches!(r_chars.get(j), Some('・' | ' ')) {
            go(i + 1, j, Step::Other);
        }
        if j >= r_len {
            return;
        }
        let t_rest = &self.text[self.t_byte_off[i]..];
        let first = r_chars[j];
        let mut words: Vec<(usize, usize, Step)> = Vec::new();
        for e in self.entries(j) {
            if !e.surface.is_empty() && t_rest.starts_with(e.surface.as_str()) {
                words.push((
                    e.surface.chars().count(),
                    e.reading_chars,
                    Step::Word {
                        lid: e.lid,
                        cost: e.cost,
                    },
                ));
            }
        }
        let (r_chars, t_chars) = (&self.r_chars, &self.t_chars);
        for (len, reading_chars, step) in words {
            let day = len == 1 && t_chars[i] == '日';
            if !(day && day_without_number(t_chars, i, "日", first)) {
                go(i + len, j + reading_chars, step);
            }
        }
        // 漢数字は、数としての読み(「二」= ふつ・ふた)も通す。読みが算用数字のときは、同じ数だけを通す。
        for stop in kanji_digit_ends(r_chars, j, t_chars[i]) {
            go(i + 1, stop, Step::Other);
        }
        if let Some((value, end)) = kanji_run(t_chars, i) {
            if ascii_digit(r_chars[j]).is_some() {
                let (typed, stop) = digit_run(r_chars, j);
                if typed.parse() == Ok(value) {
                    go(end, stop, Step::Other);
                }
            }
            // 「一九九一年」のように、位を書かない漢数字。
            for stop in number_ends(r_chars, j, &value.to_string()) {
                go(end, stop, Step::Other);
            }
        }
    }
}

/// 候補文字列 `text` が入力読み `reading` の妥当な変換か辞書で検証する。
///
/// `genmai` 等の生成候補が別読みの類義語へすり替わる (`しょうひん` → `製品`)・
/// 長文を途中で打ち切る・語尾モーラを落とす現象を排除するために使う。
pub fn matches_reading(dict: &Dictionary, reading: &str, text: &str) -> bool {
    let mut m = Matcher::new(dict, reading, text);
    let (t_len, r_len) = (m.t_chars.len(), m.r_chars.len());
    if t_len == 0 || r_len == 0 {
        return t_len == r_len;
    }
    let mut seen = vec![false; (t_len + 1) * (r_len + 1)];
    seen[0] = true;
    let mut stack = vec![(0usize, 0usize)];
    while let Some((i, j)) = stack.pop() {
        if i == t_len && j == r_len {
            return true;
        }
        m.steps(i, j, |i, j, _| {
            if i <= t_len && j <= r_len {
                let slot = i * (r_len + 1) + j;
                if !seen[slot] {
                    seen[slot] = true;
                    stack.push((i, j));
                }
            }
        });
    }
    false
}

/// [`align_reading`] の 1 語。場所は文字で数える。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignedWord {
    /// 表記の中の場所。
    pub text: std::ops::Range<usize>,
    /// 読みの中の場所。
    pub reading: std::ops::Range<usize>,
    /// 辞書の語なら (品詞, コスト)。仮名・記号・数・英字なら `None`。
    pub entry: Option<(u16, i16)>,
}

/// 辞書の語を 1 つ使うごとの重さと、仮名などを 1 歩進むごとの重さ。語の少ない分け方を選ぶ。「故」や「人」は接辞として
/// とても軽いので、語の重さが小さいと「故人」が 2 つに割れる。
const ALIGN_WORD: i64 = 8000;
const ALIGN_OTHER: i64 = 5000;
/// 言い回し([`is_phrase`])を 1 語として使う重さ。ほかに分け方があれば使わない。
const ALIGN_PHRASE: i64 = 60_000;
/// 形容詞の品詞(Mozc の id.def)。
const ADJECTIVES: std::ops::RangeInclusive<u16> = 2196..=2590;

/// 辞書に 1 語で載っている言い回しか(橋の上・異議を唱える・熱い湯)。漢字の間に、助詞か「た」「る」「い」がある。
/// 「取り扱い」「買い物」のように、つながって 1 語になるものは含めない。
fn is_phrase(text: &[char], lid: u16) -> bool {
    let between: Vec<&[char]> = text.split(|c| is_kanji(*c)).collect();
    between.len() > 2
        && between[1..between.len() - 1].iter().any(|kana| {
            kana.iter()
                .any(|c| "のをがにでとはもへやただるな".contains(*c))
                || (ADJECTIVES.contains(&lid) && kana.contains(&'い'))
        })
}

/// 読みと表記を、辞書の語で対応させる。[`matches_reading`] が通る道のうち、語が少なくコストの低いものを返す。
/// 対応しなければ `None`。
pub fn align_reading(dict: &Dictionary, reading: &str, text: &str) -> Option<Vec<AlignedWord>> {
    let mut m = Matcher::new(dict, reading, text);
    let t_chars = m.t_chars.clone();
    let (t_len, r_len) = (t_chars.len(), m.r_chars.len());
    let width = r_len + 1;
    // (ここまでの重さ, 前の場所, 最後の語)。どの一歩も表記を進めるので、表記の順に見れば足りる。
    type Cell = Option<(i64, usize, Option<(u16, i16)>)>;
    let mut best: Vec<Cell> = vec![None; (t_len + 1) * width];
    best[0] = Some((0, 0, None));
    for i in 0..t_len {
        for j in 0..=r_len {
            let Some((here, _, _)) = best[i * width + j] else {
                continue;
            };
            m.steps(i, j, |ni, nj, step| {
                if ni > t_len || nj > r_len {
                    return;
                }
                let (cost, entry) = match step {
                    Step::Word { lid, cost } => {
                        let phrase = is_phrase(&t_chars[i..ni], lid);
                        let word = if phrase { ALIGN_PHRASE } else { ALIGN_WORD };
                        (i64::from(cost.max(0)) + word, Some((lid, cost)))
                    }
                    Step::Other => (ALIGN_OTHER, None),
                };
                let cell = &mut best[ni * width + nj];
                if cell.map_or(true, |(c, _, _)| here + cost < c) {
                    *cell = Some((here + cost, i * width + j, entry));
                }
            });
        }
    }
    let mut out = Vec::new();
    let mut at = t_len * width + r_len;
    while at != 0 {
        let (_, from, entry) = best[at]?;
        out.push(AlignedWord {
            text: from / width..at / width,
            reading: from % width..at % width,
            entry,
        });
        at = from;
    }
    out.reverse();
    Some(out)
}

/// 漢数字＋助数詞 (`三回` 等) や数詞＋`パーセント` を算用数字・記号へそろえた候補を作る。
pub fn counter_arabic_variants(text: &str) -> Vec<String> {
    const DIGITS: &[(char, char)] = &[
        ('一', '1'),
        ('二', '2'),
        ('三', '3'),
        ('四', '4'),
        ('五', '5'),
        ('六', '6'),
        ('七', '7'),
        ('八', '8'),
        ('九', '9'),
    ];
    const COUNTERS: &[char] = &[
        '回', '日', '年', '月', '時', '分', '個', '本', '枚', '件', '人', '番',
    ];
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();

    if chars.len() >= 2 {
        let mut replaced = String::with_capacity(text.len());
        let mut changed = false;
        for idx in 0..chars.len() {
            let c = chars[idx];
            if idx + 1 < chars.len()
                && COUNTERS.contains(&chars[idx + 1])
                && (idx == 0
                    || !matches!(
                        chars[idx - 1],
                        '一' | '二'
                            | '三'
                            | '四'
                            | '五'
                            | '六'
                            | '七'
                            | '八'
                            | '九'
                            | '十'
                            | '百'
                            | '千'
                            | '万'
                    ))
            {
                if let Some((_, d)) = DIGITS.iter().find(|&&(k, _)| k == c) {
                    replaced.push(*d);
                    changed = true;
                    continue;
                }
            }
            replaced.push(c);
        }
        if changed && replaced != text {
            out.push(replaced);
        }
    }

    if text.contains("パーセント") {
        let mut pct = String::with_capacity(text.len());
        let mut rest = text;
        let mut changed = false;
        while let Some(at) = rest.find("パーセント") {
            let before = &rest[..at];
            pct.push_str(before);
            if before
                .chars()
                .last()
                .is_some_and(|c| c.is_ascii_digit() || ('０'..='９').contains(&c))
            {
                pct.push('%');
                changed = true;
            } else {
                pct.push_str("パーセント");
            }
            rest = &rest[at + "パーセント".len()..];
        }
        pct.push_str(rest);
        if changed && pct != text && !out.contains(&pct) {
            out.push(pct);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use asteria_dict::DictBuilder;

    #[test]
    fn day_is_read_ka_only_after_a_number() {
        let mut b = DictBuilder::new();
        for (reading, surface) in [("アル", "ある"), ("カ", "日"), ("カ", "か"), ("ガ", "が")]
        {
            b.add(reading, surface, 1, 1, 1000, 0).unwrap();
        }
        b.set_connection(2, 2, vec![0; 4]).unwrap();
        let dict = Dictionary::from_bytes(b.build().unwrap()).unwrap();
        assert!(!matches_reading(&dict, "アルカ、", "ある日、"));
        assert!(!matches_reading(&dict, "アルガ、", "ある日、"));
        assert!(matches_reading(&dict, "アルカ、", "あるか、"));
        assert!(matches_reading(&dict, "フツカ", "二日"));
        assert!(matches_reading(&dict, "トオカ", "10日"));
        assert!(matches_reading(&dict, "トオカ", "十日"));
    }

    #[test]
    fn matches_reading_accepts_valid_and_rejects_wrong_reading() {
        let mut b = DictBuilder::new();
        b.add("ショウヒン", "商品", 1, 1, 1000, 0).unwrap();
        b.add("セイヒン", "製品", 1, 1, 1000, 0).unwrap();
        b.add("ノ", "の", 2, 2, 500, 0).unwrap();
        b.add("ヒンシツ", "品質", 1, 1, 1200, 0).unwrap();
        b.add("カギ", "鍵", 1, 1, 1000, 0).unwrap();
        b.add("カギリ", "限", 1, 1, 1000, 0).unwrap();
        b.add("ジ", "時", 1, 1, 1000, 0).unwrap();
        b.add("ヨ", "夜", 1, 1, 1000, 0).unwrap();
        b.add("カケ", "駆け", 1, 1, 1000, 0).unwrap();
        b.add("シエン", "支援", 1, 1, 1000, 0).unwrap();
        b.add("シアイ", "試合", 1, 1, 1000, 0).unwrap();
        b.set_connection(3, 3, vec![0; 9]).unwrap();
        let dict = Dictionary::from_bytes(b.build().unwrap()).unwrap();

        assert!(matches_reading(&dict, "ショウヒンノヒンシツ", "商品の品質"));
        assert!(!matches_reading(
            &dict,
            "ショウヒンノヒンシツ",
            "製品の品質"
        ));
        assert!(matches_reading(&dict, "カギ", "鍵"));
        assert!(!matches_reading(&dict, "カギ", "限"));
        assert!(matches_reading(&dict, "ジュウジ", "10時"));
        assert!(!matches_reading(&dict, "ジュウジ", "時"));
        // 読みと違う数は通さない。
        assert!(!matches_reading(&dict, "ジュウジ", "11時"));
        assert!(!matches_reading(&dict, "ジュウゴジ", "16時"));
        assert!(!matches_reading(&dict, "ジュウゴジ", "5時"));
        assert!(matches_reading(&dict, "ジュウゴジ", "15時"));
        assert!(matches_reading(&dict, "ジュウゴジ", "十五時"));
        assert!(!matches_reading(&dict, "ジュウゴジ", "十四時"));
        assert!(matches_reading(&dict, "ジュウゴジ", "一五時"));
        // 桁の多い数(前は 1 桁に 1 文字以上の読みを求めていて、「1000」を落としていた)。
        assert!(matches_reading(&dict, "センジ", "1000時"));
        assert!(matches_reading(&dict, "サンゼンジ", "3,000時"));
        // 数字で打った読みは、同じ数だけ。
        assert!(matches_reading(&dict, "15ジ", "１５時"));
        assert!(matches_reading(&dict, "15ジ", "十五時"));
        assert!(!matches_reading(&dict, "15ジ", "16時"));
        // 英字の隣の数字は、読み方が決まらない。
        assert!(matches_reading(&dict, "ピーエスファイブ", "PS5"));
        assert!(matches_reading(&dict, "ヨガケ", "夜駆け"));
        assert!(matches_reading(&dict, "シエンジアイ", "支援試合"));
        assert!(!matches_reading(&dict, "ガギ", "鍵"));
    }

    #[test]
    fn align_reading_splits_text_into_dictionary_words() {
        let mut b = DictBuilder::new();
        for (r, s, cost) in [
            ("ゼイ", "税", 1000),
            ("ゼイキン", "税金", 1000),
            ("キン", "金", 1000),
            ("オサメ", "納め", 1000),
            ("オサメ", "治め", 1200),
            ("ジ", "時", 1000),
            ("コ", "故", 10),
            ("ジン", "人", 600),
            ("コジン", "故人", 7000),
            ("ハシ", "橋", 4500),
            ("ウエ", "上", 600),
            ("ハシノウエ", "橋の上", 1000),
            ("ノノハ", "野の葉", 1000),
            ("トリ", "取り", 1000),
            ("アツカイ", "扱い", 1000),
            ("トリアツカイ", "取り扱い", 4000),
        ] {
            b.add(r, s, 1, 1, cost, 0).unwrap();
        }
        b.set_connection(2, 2, vec![0; 4]).unwrap();
        let dict = Dictionary::from_bytes(b.build().unwrap()).unwrap();
        let split = |reading: &str, text: &str| -> Option<Vec<(String, String, bool)>> {
            let r: Vec<char> = reading.chars().collect();
            let t: Vec<char> = text.chars().collect();
            Some(
                align_reading(&dict, reading, text)?
                    .into_iter()
                    .map(|w| {
                        (
                            t[w.text].iter().collect(),
                            r[w.reading].iter().collect(),
                            w.entry.is_some(),
                        )
                    })
                    .collect(),
            )
        };
        let word = |t: &str, r: &str| (t.to_owned(), r.to_owned(), true);
        let kana = |t: &str, r: &str| (t.to_owned(), r.to_owned(), false);
        // 「税」+「金」より「税金」。
        assert_eq!(
            split("ゼイキンヲオサメタ。", "税金を納めた。"),
            Some(vec![
                word("税金", "ゼイキン"),
                kana("を", "ヲ"),
                word("納め", "オサメ"),
                kana("た", "タ"),
                kana("。", "。"),
            ])
        );
        // 軽い接辞に割らない。
        assert_eq!(split("コジン", "故人"), Some(vec![word("故人", "コジン")]));
        // 言い回しは中の語に分け、分けられないときだけ 1 語にする。
        assert_eq!(
            split("ハシノウエ", "橋の上"),
            Some(vec![
                word("橋", "ハシ"),
                kana("の", "ノ"),
                word("上", "ウエ")
            ])
        );
        assert_eq!(
            split("ノノハ", "野の葉"),
            Some(vec![word("野の葉", "ノノハ")])
        );
        assert_eq!(
            split("トリアツカイ", "取り扱い"),
            Some(vec![word("取り扱い", "トリアツカイ")])
        );
        // 数は、読みと同じ数のときだけ 1 つのまとまりになる。
        assert_eq!(
            split("ジュウジニ", "10時に"),
            Some(vec![
                kana("10", "ジュウ"),
                word("時", "ジ"),
                kana("に", "ニ"),
            ])
        );
        assert_eq!(split("ジュウジニ", "11時に"), None);
        // 読みに合わない語や、辞書にない漢字があれば対応しない。
        assert_eq!(split("ゼイキン", "納め"), None);
        assert_eq!(split("ゼイキン", "税筋"), None);
    }

    #[test]
    fn counter_variants_normalize_mixed_counters() {
        assert_eq!(
            counter_arabic_variants("1日三回薬を飲む"),
            vec!["1日3回薬を飲む"]
        );
        assert_eq!(counter_arabic_variants("20パーセントオフ"), vec!["20%オフ"]);
    }
}
