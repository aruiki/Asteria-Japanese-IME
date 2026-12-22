//! 「数 + 助数詞」(15時・300円・48時間)を、ひとまとまりの語としてラティスに置く。
//!
//! 辞書には 1 桁の数と「十」「百」しかないので、2 桁以上の数は語をつないで作ることになり、同じ読みの
//! 「中」「重」「銃」の方が安くなっていた(「じゅうごじ」→「中5時」「重5時」「銃5時」)。上位の文がこれで埋まると、
//! AI に渡る選択肢の枠も減る。
//!
//! 数だけでは置かない。後ろに助数詞が続くときだけにすると、「二重に」「重要」「始終」のような語と競わない。

use std::sync::OnceLock;

use asteria_dict::Dictionary;

use crate::special::kanji_number;

/// 助数詞の文脈 ID(Mozc の id.def の「名詞,接尾,助数詞」)。
const COUNTERS: std::ops::RangeInclusive<u16> = 2011..=2018;
/// 助数詞の一覧にあるが、数の後ろでは別の語の一部になるもの(「二重」「三重」)。
const NOT_COUNTERS: [&str; 1] = ["重"];
/// 2 桁の数の、1 桁の数に足すコスト。桁が増えるごとに足す。
const PER_DIGIT: i32 = 500;
/// 助詞の「に」や敬称の「さん」とも読める数で始まるときに足すコスト(「自動販売機に百円」と「200円」)。
const PARTICLE_LIKE: i32 = 1500;
/// 漢数字で書いたものに足すコスト(辞書の「五」と「5」の差と同じくらい)。
const KANJI: i32 = 2500;
/// 助数詞の最大の長さ(読みの文字数)。
const MAX_COUNTER: usize = 8;

const ONES: [&[&str]; 9] = [
    &["イチ", "イッ"],
    &["ニ"],
    &["サン"],
    &["ヨン", "ヨッ", "ヨ", "シ"],
    &["ゴ"],
    &["ロク", "ロッ"],
    &["ナナ", "シチ"],
    &["ハチ", "ハッ"],
    &["キュウ", "ク"],
];
const TENS: [&str; 9] = [
    "",
    "ニ",
    "サン",
    "ヨン",
    "ゴ",
    "ロク",
    "ナナ",
    "ハチ",
    "キュウ",
];
const HUNDREDS: [&str; 9] = [
    "ヒャク",
    "ニヒャク",
    "サンビャク",
    "ヨンヒャク",
    "ゴヒャク",
    "ロッピャク",
    "ナナヒャク",
    "ハッピャク",
    "キュウヒャク",
];
const THOUSANDS: [&str; 9] = [
    "セン",
    "ニセン",
    "サンゼン",
    "ヨンセン",
    "ゴセン",
    "ロクセン",
    "ナナセン",
    "ハッセン",
    "キュウセン",
];

/// 「数 + 助数詞」の 1 語。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NumberWord {
    /// 読みの文字数。
    pub chars: usize,
    pub value: u64,
    pub counter: String,
    pub lid: u16,
    pub rid: u16,
    /// 算用数字で書いたときのコスト(漢数字は [`NumberWord::surfaces`])。
    pub cost: i32,
}

impl NumberWord {
    /// 表記とコスト。算用数字と漢数字。
    pub fn surfaces(&self) -> [(String, i32); 2] {
        let kanji = kanji_number(self.value, false);
        [
            (format!("{}{}", self.value, self.counter), self.cost),
            (format!("{kanji}{}", self.counter), self.cost + KANJI),
        ]
    }
}

/// 数の語の文脈 ID とコスト。辞書の「5」から取る(辞書にないときは何も作らない)。
#[derive(Debug, Clone, Copy)]
pub(crate) struct Numbers {
    lid: u16,
    rid: u16,
    cost: i32,
}

impl Numbers {
    pub fn new(dict: &Dictionary) -> Option<Self> {
        // 前後を比べるためのスイッチ(`ASTERIA_LATTICE_NUMBERS=0` で置かない)。
        static OFF: OnceLock<bool> = OnceLock::new();
        if *OFF.get_or_init(|| std::env::var("ASTERIA_LATTICE_NUMBERS").is_ok_and(|v| v == "0")) {
            return None;
        }
        dict.prefix_search("ゴ")
            .iter()
            .flat_map(|m| m.entries())
            .filter(|e| e.surface == "5")
            .map(|e| Self {
                lid: e.lid,
                rid: e.rid,
                cost: i32::from(e.cost),
            })
            .min_by_key(|n| n.cost)
    }

    /// `rest` の先頭から 2 桁以上の数が始まり得るか。ほとんどの位置をここで飛ばす。
    /// 「十」「百」「千」は、頭の数の後ろ(4 文字目まで)に必ず来る。
    pub fn may_start(rest: impl Iterator<Item = char>) -> bool {
        let mut rest = rest.take(4).peekable();
        rest.peek()
            .is_some_and(|c| "ジヒセニサヨゴロナハキ".contains(*c))
            && rest.any(|c| "ジヒビピセゼ".contains(c))
    }

    /// `rest`(カタカナ)の先頭から始まる「数 + 助数詞」。
    pub fn words(&self, dict: &Dictionary, rest: &[char]) -> Vec<NumberWord> {
        let mut out: Vec<NumberWord> = Vec::new();
        if !Self::may_start(rest.iter().copied()) {
            return out;
        }
        let particle_like = match rest {
            ['ニ', ..] | ['サ', 'ン', ..] => PARTICLE_LIKE,
            _ => 0,
        };
        for (end, value) in compounds(rest) {
            // 「じゅっ」「はっ」の後ろは、詰まる音だけ(「じゅっぷん」「はっさい」)。
            let doubled = rest[end - 1] == 'ッ';
            let Some(&next) = rest.get(end) else {
                continue;
            };
            if doubled && !"カキクケコサシスセソタチツテトパピプペポ".contains(next)
            {
                continue;
            }
            let after: String = rest[end..rest.len().min(end + MAX_COUNTER)]
                .iter()
                .collect();
            for m in dict.prefix_search(&after) {
                for e in m.entries() {
                    if !COUNTERS.contains(&e.lid) || NOT_COUNTERS.contains(&e.surface.as_ref()) {
                        continue;
                    }
                    // 「よっ」は「四日」だけ、「し」は「四月」だけ。
                    let four = match rest[..end] {
                        [.., 'ヨ', 'ッ'] => e.surface == "日",
                        [.., 'シ'] => e.surface == "月",
                        _ => true,
                    };
                    if !four {
                        continue;
                    }
                    let digits = value.ilog10() as i32;
                    let word = NumberWord {
                        chars: end + m.reading_chars(),
                        value,
                        lid: self.lid,
                        rid: e.rid,
                        cost: self.cost
                            + PER_DIGIT * digits
                            + particle_like
                            + i32::from(dict.connection_cost(self.rid, e.lid))
                            + i32::from(e.cost),
                        counter: e.surface.into_owned(),
                    };
                    let same = |w: &NumberWord| {
                        (w.chars, w.value, &w.counter, w.rid)
                            == (word.chars, word.value, &word.counter, word.rid)
                    };
                    match out.iter_mut().find(|w| same(w)) {
                        Some(w) => w.cost = w.cost.min(word.cost),
                        None => out.push(word),
                    }
                }
            }
        }
        out
    }
}

/// `rest` の先頭から読める 2 つ以上の語でできた数(11〜9999)。(終わりの位置, 値)。
fn compounds(rest: &[char]) -> Vec<(usize, u64)> {
    // 状態: (位置, 値, 語の数)。
    let mut states = vec![(0usize, 0u64, 0u32)];
    let read = |at: usize, word: &str| {
        let len = word.chars().count();
        (at + len <= rest.len() && word.chars().eq(rest[at..at + len].iter().copied()))
            .then_some(at + len)
    };
    for (table, scale) in [(&THOUSANDS, 1000), (&HUNDREDS, 100)] {
        for i in 0..states.len() {
            let (at, value, words) = states[i];
            for (d, word) in table.iter().enumerate() {
                if let Some(end) = read(at, word) {
                    let more = if d == 0 { 1 } else { 2 };
                    states.push((end, value + (d as u64 + 1) * scale, words + more));
                }
            }
        }
    }
    for i in 0..states.len() {
        let (at, value, words) = states[i];
        for (d, head) in TENS.iter().enumerate() {
            let Some(mid) = read(at, head) else { continue };
            for unit in ["ジュウ", "ジュッ", "ジッ"] {
                if let Some(end) = read(mid, unit) {
                    let more = if d == 0 { 1 } else { 2 };
                    states.push((end, value + (d as u64 + 1) * 10, words + more));
                }
            }
        }
    }
    for i in 0..states.len() {
        let (at, value, words) = states[i];
        // 「じゅっ」「じっ」の後ろに一の位は来ない。
        if words == 0 || rest[at - 1] == 'ッ' {
            continue;
        }
        for (d, readings) in ONES.iter().enumerate() {
            for word in *readings {
                if let Some(end) = read(at, word) {
                    states.push((end, value + d as u64 + 1, words + 1));
                }
            }
        }
    }
    let mut out: Vec<(usize, u64)> = states
        .into_iter()
        .filter(|s| s.2 >= 2)
        .map(|(end, value, _)| (end, value))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BestCost, Config, Lattice};
    use asteria_dict::DictBuilder;

    fn dictionary() -> Dictionary {
        let ids = 2056;
        let mut b = DictBuilder::new();
        b.add("ゴ", "5", 2044, 2044, 1400, 0).unwrap();
        b.add("ジュウ", "中", 2003, 2003, 700, 0).unwrap();
        b.add("ジュウ", "重", 2011, 2011, 2900, 0).unwrap();
        b.add("ジ", "時", 2015, 2015, 18, 0).unwrap();
        b.add("ニ", "に", 1, 1, 2000, 0).unwrap();
        b.add("カ", "課", 2011, 2011, 10, 0).unwrap();
        b.add("カ", "日", 2011, 2011, 3000, 0).unwrap();
        b.add("ニジュウ", "二重", 1851, 1851, 2500, 0).unwrap();
        b.set_connection(ids, ids, vec![100; ids * ids]).unwrap();
        Dictionary::from_bytes(b.build().unwrap()).unwrap()
    }

    #[test]
    fn a_number_with_its_counter_is_one_word() {
        let dict = dictionary();
        let best = |reading: &str| {
            let mut l = Lattice::new(Config::default());
            l.set_reading(&dict, reading);
            let (path, cost) = l.best_path(&dict).unwrap();
            // 経路を作らない計算と同じコスト。
            let chars: Vec<char> = reading.chars().collect();
            let mut costs = BestCost::new(&dict, Config::default());
            assert_eq!(costs.of(&chars), Some(cost), "{reading}");
            // 1 文字ずつ打っても、まとめて打っても同じ。
            let mut typed = Lattice::new(Config::default());
            for n in 1..=chars.len() {
                typed.set_reading(&dict, &chars[..n].iter().collect::<String>());
            }
            assert_eq!(typed.best_path(&dict).unwrap().1, cost, "{reading}");
            path.iter().map(|n| n.surface.as_str()).collect::<String>()
        };
        assert_eq!(best("ジュウゴジニ"), "15時に");
        assert_eq!(best("ニジュウゴジ"), "25時");
        assert_eq!(best("ジュウヨッカ"), "14日");
        // 助数詞が続かなければ、数にしない。
        assert_eq!(best("ニジュウニ"), "二重に");
        assert_eq!(best("ニジュウジュウ"), "二重中");
    }

    fn read(reading: &str) -> Vec<(usize, u64)> {
        compounds(&reading.chars().collect::<Vec<_>>())
    }

    #[test]
    fn compound_numbers() {
        assert_eq!(read("ジュウゴ"), [(4, 15)]);
        assert_eq!(read("ヨンジュウハチ"), [(5, 40), (7, 48)]);
        assert_eq!(read("サンビャク"), [(5, 300)]);
        assert_eq!(read("ニセンニジュウロク").last(), Some(&(9, 2026)));
        assert_eq!(read("ヒャクジュウ"), [(6, 110)]);
        assert_eq!(read("ハッピャッ"), []);
        // 作れる数の頭は、先に飛ばす確かめを通る。
        for head in TENS.iter().map(|t| format!("{t}ジュウ")) {
            assert!(Numbers::may_start(head.chars()), "{head}");
        }
        for head in HUNDREDS.iter().chain(&THOUSANDS) {
            assert!(Numbers::may_start(head.chars()), "{head}");
        }
        // 1 つの語の数と、数でない読みは作らない。
        for reading in ["ジュウ", "ヒャク", "ゴ", "ジュッゴ", "ヨウジ", ""] {
            assert_eq!(read(reading), [], "{reading}");
        }
    }
}
