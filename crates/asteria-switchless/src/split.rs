//! 打ったキーの列を、日本語の所と英語の所に分ける。
//!
//! キーの列を「日本語の語」と「英単語」のつながりとみなし、辞書の出やすさ(コスト)がいちばん低いつながりを選ぶ。
//! 日本語の語はかな漢字変換と同じ辞書、英単語は [`EnglishTable`] から引く。どちらの言葉で書いている所かは、カーソルの
//! 前の文字から決めて、始まりのコストに入れる。

use std::ops::Range;
use std::sync::Arc;

use asteria_composer::RomajiTable;
use asteria_dict::Dictionary;

use crate::english::{is_common, opens_sentence, opens_sentence_like_kana, EnglishTable};
use crate::kana::KanaTyped;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    Japanese,
    English,
}

/// 1 つの言葉で打った所。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub keys: Range<usize>,
    pub lang: Lang,
}

/// 分けた結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Split {
    pub pieces: Vec<Piece>,
    /// 全部を日本語と読むより、どれだけ良いか(コストの差。英語の所がなければ 0)。
    pub gain: i32,
}

impl Split {
    fn japanese(len: usize) -> Self {
        Self {
            pieces: (len > 0)
                .then_some(Piece {
                    keys: 0..len,
                    lang: Lang::Japanese,
                })
                .into_iter()
                .collect(),
            gain: 0,
        }
    }

    fn english(len: usize) -> Self {
        Self {
            pieces: vec![Piece {
                keys: 0..len,
                lang: Lang::English,
            }],
            gain: i32::MAX,
        }
    }

    pub fn has_english(&self) -> bool {
        self.pieces.iter().any(|p| p.lang == Lang::English)
    }

    /// 打ったものが全部英語か。
    pub fn all_english(&self) -> bool {
        !self.pieces.is_empty() && self.pieces.iter().all(|p| p.lang == Lang::English)
    }
}

/// カーソルの前の文字から見た、今書いている言葉。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Before {
    /// 何もない(文の始まり)。
    Nothing,
    Japanese,
    /// 英単語と空白。値は、空白で区切って続いている英単語の数(1〜3)。
    English(u8),
}

impl Before {
    pub fn of(left: &str) -> Self {
        let line = left.rsplit(['\n', '\r']).next().unwrap_or_default();
        let trimmed = line.trim_end_matches([' ', '\t']);
        let Some(last) = trimmed.chars().last() else {
            return Self::Nothing;
        };
        // 「Google」のすぐ後ろは、空白がないので日本語の続きとみなす(「Googleで」)。
        if !last.is_ascii() || trimmed.len() == line.len() {
            return Self::Japanese;
        }
        let words = trimmed
            .rsplit([' ', '\t'])
            .take_while(|w| w.is_ascii())
            .filter(|w| w.bytes().any(|b| b.is_ascii_alphabetic()))
            .take(3)
            .count();
        match words {
            // 「今日はGitHub 」のように、日本語のすぐ後ろの英単語と空白。
            0 if last.is_ascii_alphabetic() => Self::English(1),
            0 => Self::Nothing,
            n => Self::English(n as u8),
        }
    }
}

/// コスト(500 で自然対数の 1)。
#[derive(Debug, Clone)]
pub struct Weights {
    /// 文の始まりで、日本語の後ろで、英単語が始まる。
    pub english_first: i32,
    pub english_after_japanese: i32,
    /// 英単語の後ろに、空白なしで日本語・英単語が続く。
    pub japanese_after_english: i32,
    pub english_after_english: i32,
    /// 英単語が 1〜3 つ続いて空白を打った後で、日本語が始まる。
    pub japanese_after_words: [i32; 3],
    /// 一覧にない英語。長いほど高い。
    pub unlisted: i32,
    pub unlisted_letter: i32,
    /// 辞書にない日本語の 1 文字。
    pub unknown_kana: i32,
    /// かなにならない子音や、離れた小さいかなの 1 つ。
    pub broken: i32,
    /// Shift と一緒に打った英字を、日本語として読む。
    pub shifted: i32,
    /// 「か」「く」「こ」を「ca」「cu」「co」と打った 1 つ。ふつうは k で打つ。
    pub spelled_with_c: i32,
    /// 英文の「a」と「I」。
    pub letter_word: i32,
    /// 大文字 1 つ(「Xを見る」「Aさん」「Tシャツ」)。
    pub capital_letter: i32,
    /// 英単語と空白に続く、英文でよく使う語。
    pub common_word: i32,
    /// かな入力で、英単語に続けて打った数字や記号。
    pub symbol_by_kana: i32,
    /// 打ちかけの子音。
    pub pending: i32,
    /// 打ちかけの語。
    pub unfinished: i32,
    /// 英語の所があると決めるのに要る差。打っている途中は、1 文字ごとに見た目が変わらないように大きくする。
    pub margin: i32,
    pub margin_unfinished: i32,
    /// 英字のまま打ち始めたとき(docs/adr/0120)、日本語と決めてかなに替えるのに要る差。文の始まり、日本語の後ろ、
    /// 英単語と空白の後ろ。日本語の後ろは、助詞だけを打って Enter で入れることも多いので、すぐに決める。
    pub margin_kana: [i32; 3],
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            english_first: 2500,
            english_after_japanese: 1000,
            japanese_after_english: 500,
            english_after_english: 5000,
            japanese_after_words: [5000, 9000, 11000],
            unlisted: 7000,
            unlisted_letter: 1300,
            unknown_kana: 4500,
            broken: 7000,
            shifted: 14000,
            spelled_with_c: 1500,
            letter_word: 4500,
            capital_letter: 3000,
            common_word: 3500,
            symbol_by_kana: 5000,
            pending: 800,
            unfinished: 3000,
            margin: 1500,
            margin_unfinished: 3000,
            margin_kana: [9000, 0, 3000],
        }
    }
}

impl Weights {
    /// かな入力。英単語の英字を続けて打っても日本語の言葉になりにくいので、英語とみなしやすくする。
    pub fn for_kana() -> Self {
        Self {
            english_first: 1000,
            english_after_japanese: 0,
            japanese_after_english: 0,
            ..Self::default()
        }
    }
}

/// Mozc の「名詞,一般」。英単語と、辞書にない語の文脈 ID。
const NOUN: u16 = 1851;
/// 1 つの読みで見る語の数と、1 つの位置で残す読み方の数。
const ENTRIES: usize = 6;
const BEAM: usize = 10;
/// 見分ける長さ(キー)。これより長ければ、全部を日本語とみなす。
pub const MAX_KEYS: usize = 160;
/// 打ちかけの語を、辞書のいくつまで見るか。
const PREDICTIONS: usize = 40;

#[derive(Debug, Clone, Copy)]
struct State {
    cost: i32,
    right: u16,
    lang: Option<Lang>,
    from: (usize, usize),
}

/// どちらの言葉として読むか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    Japanese,
    English,
    Both,
}

/// ある位置から、日本語として読んだかな。
struct Reading {
    kana: String,
    /// かなの終わりごとの、キーの位置と、`kana` のバイト数。
    ends: Vec<(usize, usize)>,
    /// `kana` の後ろの、かなにならない所の終わり。
    broken: Option<usize>,
    /// かなにならない所に、Shift と一緒に打った英字がある。
    shifted: bool,
    /// 最後まで読めて、後ろは打ちかけの子音だけ(その始まりの位置)。
    pending: Option<usize>,
}

impl Reading {
    /// キー `to` までに、小さい「ァィゥェォ」がある。
    fn has_small_vowel(&self, to: usize) -> bool {
        let read = self.ends.iter().take_while(|(end, _)| *end <= to).last();
        read.is_some_and(|(_, bytes)| self.kana[..*bytes].contains(['ァ', 'ィ', 'ゥ', 'ェ', 'ォ']))
    }
}

pub struct Splitter<'a> {
    pub dict: &'a Dictionary,
    pub table: &'a Arc<RomajiTable>,
    pub english: &'a EnglishTable,
    pub weights: Weights,
    /// かな入力で打ったときの、キーとかなの対応。ローマ字入力なら `None`。
    pub kana: Option<KanaTyped>,
}

impl Splitter<'_> {
    /// `keys` を分ける。`left` はカーソルの前の文字。`finished` は、打ち終わったとみなすか(Space や Enter を押したとき)。
    pub fn split(&self, keys: &str, left: &str, finished: bool) -> Split {
        if keys.is_empty()
            || keys.len() > MAX_KEYS
            || !keys.bytes().all(|b| b.is_ascii_graphic())
            || self.english.is_empty()
        {
            return Split::japanese(keys.len());
        }
        if is_address(keys) {
            return Split::english(keys.len());
        }
        let before = Before::of(left);
        // 英文の途中の数字。かな入力では「3」も「あ」になる。
        if self.kana.is_some() && matches!(before, Before::English(2..)) && is_number(keys) {
            return Split::english(keys.len());
        }
        let japanese = self
            .best(keys, before, finished, Read::Japanese)
            .map(|(_, cost)| cost);
        let Some((pieces, cost)) = self.best(keys, before, finished, Read::Both) else {
            return Split::japanese(keys.len());
        };
        let gain = japanese.map_or(i32::MAX, |j| j - cost);
        let split = Split { pieces, gain };
        let margin = if finished {
            self.weights.margin
        } else {
            self.weights.margin_unfinished
        };
        if split.has_english() && gain >= margin {
            split
        } else {
            Split::japanese(keys.len())
        }
    }

    /// Space を、変換ではなく英単語の区切りとみなすか。日本語の続きに打った英単語は、ふつうに変換する(「昨日club」)。
    /// 行の始めの 1 語は、英文の始まりと分かるときだけ区切りにする。「github」の後は、日本語が続くことが多い(「githubに」)。
    pub fn space_ends_word(&self, keys: &str, left: &str) -> bool {
        let before = Before::of(left);
        if self.kana.is_none() && before == Before::Nothing && opens_sentence_like_kana(keys) {
            return true;
        }
        let english = match before {
            Before::Japanese => false,
            Before::English(_) => true,
            Before::Nothing => opens_sentence(keys) || ends_in_english(left),
        };
        let number = self.kana.is_none() && is_number(keys);
        english && (number || self.split(keys, left, true).all_english())
    }

    /// 打ちかけの `keys` を、もう日本語と決めてよいか。英字のまま打ち始めたときに、いつかなに替えるかを決める(docs/adr/0120)。
    /// 英語が混ざるかは [`Self::split`] で先に見る。ここでは、全部を英語と読むより日本語と読むほうが十分に良いかだけを見る。
    pub fn is_japanese(&self, keys: &str, left: &str) -> bool {
        if !keys.starts_with(|c: char| c.is_ascii_alphabetic()) || keys.len() > MAX_KEYS {
            return true;
        }
        if self.read(keys, 0, false).ends.is_empty() {
            return false; // まだ 1 文字もかなにならない。
        }
        let before = Before::of(left);
        let Some((_, japanese)) = self.best(keys, before, false, Read::Japanese) else {
            return false;
        };
        // 一覧にない英語として読んだときのコスト。短い語にも、上限として使う。
        let w = &self.weights;
        let (first, margin) = match before {
            Before::Nothing => (w.english_first, w.margin_kana[0]),
            Before::Japanese => (w.english_after_japanese, w.margin_kana[1]),
            Before::English(_) => (0, w.margin_kana[2]),
        };
        let unlisted = first + w.unlisted + w.unlisted_letter * keys.len() as i32;
        let english = self
            .best(keys, before, false, Read::English)
            .map_or(unlisted, |(_, cost)| cost.min(unlisted));
        japanese + margin <= english
    }

    fn best(
        &self,
        keys: &str,
        before: Before,
        finished: bool,
        read: Read,
    ) -> Option<(Vec<Piece>, i32)> {
        let end = keys.len();
        let mut states: Vec<Vec<State>> = vec![Vec::new(); end + 1];
        states[0].push(State {
            cost: 0,
            right: 0,
            lang: None,
            from: (0, 0),
        });
        for at in 0..end {
            if states[at].is_empty() {
                continue;
            }
            prune(&mut states[at]);
            if read != Read::English {
                self.japanese(keys, at, before, finished, &mut states);
            }
            if read != Read::Japanese {
                self.english(keys, at, before, finished, &mut states);
            }
        }
        // 文の終わりへのつながりも足す。
        let (last, cost) = states[end]
            .iter()
            .enumerate()
            .map(|(i, s)| (i, s.cost + i32::from(self.dict.connection_cost(s.right, 0))))
            .min_by_key(|(_, cost)| *cost)?;
        let mut pieces: Vec<Piece> = Vec::new();
        let (mut at, mut state) = (end, states[end][last]);
        while at > 0 {
            let start = state.from.0;
            let lang = state.lang.unwrap_or(Lang::Japanese);
            match pieces.last_mut() {
                Some(next) if next.lang == lang => next.keys.start = start,
                _ => pieces.push(Piece {
                    keys: start..at,
                    lang,
                }),
            }
            (at, state) = (start, states[start][state.from.1]);
        }
        pieces.reverse();
        Some((pieces, cost))
    }

    /// `at` から始まる日本語の語。
    fn japanese(
        &self,
        keys: &str,
        at: usize,
        before: Before,
        finished: bool,
        states: &mut [Vec<State>],
    ) {
        let w = &self.weights;
        let reading = self.read(keys, at, finished);
        let begin = |s: &State| match (s.lang, before) {
            (None, Before::English(n)) => w.japanese_after_words[usize::from(n.clamp(1, 3)) - 1],
            // 英文の途中(かな入力で打った「I work 」の後の「works」の「s」は「と」)。
            (Some(Lang::English), Before::English(2..)) if self.kana.is_some() => {
                w.japanese_after_words[0]
            }
            (Some(Lang::English), _) => w.japanese_after_english,
            _ => 0,
        };
        let spelled_with_c_cost = |to: usize| match self.kana {
            Some(_) => 0,
            None => w.spelled_with_c * spelled_with_c(&keys[at..to]),
        };
        let mut add = |to: usize, left: u16, right: u16, cost: i32| {
            let cost = cost + spelled_with_c_cost(to);
            let best = states[at]
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let link = i32::from(self.dict.connection_cost(s.right, left));
                    (s.cost + begin(s) + link + cost, i)
                })
                .min();
            if let Some((cost, i)) = best {
                states[to].push(State {
                    cost,
                    right,
                    lang: Some(Lang::Japanese),
                    from: (at, i),
                });
            }
        };
        let key_at = |bytes: usize| {
            let found = reading.ends.iter().find(|(_, b)| *b == bytes);
            found.map(|(key, _)| *key)
        };
        for found in self.dict.prefix_search(&reading.kana) {
            let Some(to) = key_at(found.reading().len()) else {
                continue;
            };
            let mut seen: Vec<(u16, u16)> = Vec::with_capacity(ENTRIES);
            for entry in found.entries() {
                if seen.contains(&(entry.lid, entry.rid)) {
                    continue;
                }
                seen.push((entry.lid, entry.rid));
                add(to, entry.lid, entry.rid, i32::from(entry.cost));
                if seen.len() == ENTRIES {
                    break;
                }
            }
        }
        if let Some(&(to, bytes)) = reading.ends.first() {
            let letters = reading.kana[..bytes]
                .chars()
                .filter(|c| is_kana(*c))
                .count() as i32;
            add(to, NOUN, NOUN, (letters * w.unknown_kana).max(500));
        } else if let Some(to) = reading.broken {
            let cost = if reading.pending == Some(at) {
                w.pending
            } else if reading.shifted {
                w.shifted
            } else {
                w.broken * (to - at) as i32
            };
            add(to, NOUN, NOUN, cost);
        }
        // 打ちかけの語(「ぷれぜ」)。
        let shown = reading
            .pending
            .or((reading.broken.is_none()).then_some(keys.len()));
        if let Some(to) = shown.filter(|to| !finished && *to > at) {
            if reading.kana.chars().filter(|c| is_kana(*c)).count() >= 2 {
                let words = self.dict.predict(&reading.kana).take(PREDICTIONS);
                let best = words
                    .flat_map(|m| m.entries().next())
                    .min_by_key(|entry| entry.cost);
                if let Some(entry) = best {
                    let cost = i32::from(entry.cost) + w.unfinished;
                    add(to, entry.lid, entry.rid, cost);
                }
            }
        }
    }

    fn read(&self, keys: &str, at: usize, finished: bool) -> Reading {
        let mut out = Reading {
            kana: String::new(),
            ends: Vec::new(),
            broken: None,
            shifted: false,
            pending: None,
        };
        if let Some(typed) = &self.kana {
            return read_kana(typed, at);
        }
        let rest = &keys[at..];
        let mut start = at;
        let mut previous = None;
        for (end, kana) in self.table.units(rest) {
            let end = at + end;
            let typed = &keys[start..end];
            let small = matches!(typed.as_bytes().first(), Some(b'l' | b'x'))
                && kana.chars().all(|c| "ァィゥェォャュョヮヵヶ".contains(c))
                && !previous
                    .zip(kana.chars().next())
                    .is_some_and(|(p, k)| self.table.joins(p, k));
            let letters = kana.bytes().any(|b| b.is_ascii_alphabetic());
            let shifted = typed.bytes().any(|b| b.is_ascii_uppercase());
            if small || letters || shifted {
                out.broken = Some(end);
                out.shifted = shifted;
                if !finished && letters && end == keys.len() && self.may_continue(typed) {
                    out.pending = Some(start);
                }
                break;
            }
            previous = kana.chars().last().or(previous);
            out.kana.push_str(&kana);
            out.ends.push((end, out.kana.len()));
            start = end;
        }
        out
    }

    /// 打ちかけの子音(「k」「sh」)か。母音を足せばかなになる。
    fn may_continue(&self, typed: &str) -> bool {
        typed.len() <= 3
            && ["a", "i", "u"].iter().any(|vowel| {
                let units = self.table.units(&format!("{typed}{vowel}"));
                let kana = units.iter().all(|(_, k)| k.chars().all(is_kana));
                kana && !units.is_empty()
            })
    }

    /// `at` から始まる英単語。
    fn english(
        &self,
        keys: &str,
        at: usize,
        before: Before,
        finished: bool,
        states: &mut [Vec<State>],
    ) {
        let w = &self.weights;
        let bytes = keys.as_bytes();
        let best = |states: &[Vec<State>], start: &dyn Fn(&State) -> Option<i32>| {
            let from = states[at].iter().enumerate();
            from.filter_map(|(i, s)| Some((s.cost + start(s)?, i)))
                .min()
        };
        let push = |states: &mut [Vec<State>], to: usize, from: (i32, usize), cost: i32| {
            states[to].push(State {
                cost: from.0 + cost,
                right: NOUN,
                lang: Some(Lang::English),
                from: (at, from.1),
            });
        };
        if !bytes[at].is_ascii_alphabetic() {
            // 英単語に続く数字や記号(「iphone15」「e-mail」「node.js」「park.」)。
            // かな入力では、ほとんどが英単語に続くかな(「URLを」の「を」は 0 のキー)。
            let cost = if self.kana.is_some() {
                w.symbol_by_kana
            } else {
                200
            };
            let start = |s: &State| (s.lang == Some(Lang::English)).then_some(cost);
            if let Some(from) = best(states, &start) {
                push(states, at + 1, from, 0);
            }
            return;
        }
        // 前の英字の途中からは始めない。記号や数字の後ろは、同じ英語の続き。
        let joined = at > 0 && !bytes[at - 1].is_ascii_alphabetic();
        let start = |s: &State| {
            let link = |right: u16| i32::from(self.dict.connection_cost(right, NOUN));
            Some(match (s.lang, before) {
                (None, Before::Nothing) => w.english_first,
                (None, Before::Japanese) => w.english_after_japanese,
                (None, Before::English(_)) => 0,
                (Some(Lang::Japanese), _) => w.english_after_japanese + link(s.right),
                (Some(Lang::English), _) if joined => 500,
                (Some(Lang::English), _) => w.english_after_english,
            })
        };
        let Some(from) = best(states, &start) else {
            return;
        };
        let run = bytes[at..]
            .iter()
            .position(|b| !b.is_ascii_alphabetic())
            .map_or(keys.len(), |n| at + n);
        let lower_all = keys.to_ascii_lowercase();
        let lower = &lower_all[at..run];
        let clean = self.read(keys, at, true);
        for to in at + 1..=run {
            let word = &lower[..to - at];
            let one = word.len() == 1;
            let follows = matches!(before, Before::English(_)) && at == 0;
            let capital = bytes[at].is_ascii_uppercase();
            let mut cost = self.english.cost(word);
            if one {
                let known = matches!(word, "a" | "i") && follows;
                cost = match capital {
                    true => Some(w.capital_letter),
                    false => known.then_some(w.letter_word),
                };
            }
            let unreadable = clean.broken.is_some_and(|broken| broken <= to);
            // 「don't」「it's」「we'll」の後ろ。
            if to == run && shortened(&lower_all, at, word) {
                cost = Some(0);
            }
            // 文の始まりの「the」「we」「she」。かなでは「てぇ」「うぇ」「しぇ」で、日本語の文の始まりには少ない。
            // 打ったキーの全部が英文でよく使う 1 語なら、大文字で始まるとき(「Do」)、かなにならないとき(「now」)、
            // 「か」を「ca」と打ったことになるとき(「can」)も英語。
            let whole = to == keys.len() && !one;
            let ca = matches!(word.as_bytes(), [b'c', b'a' | b'u' | b'o', ..]);
            let like_romaji = self.kana.is_none()
                && (clean.has_small_vowel(to) || whole && finished && (unreadable || ca));
            let opens = at == 0 && before == Before::Nothing && (like_romaji || whole && capital);
            if (follows || opens) && is_common(word) {
                let common = w.common_word - if opens { w.english_first } else { 0 };
                cost = Some(cost.map_or(common, |c| c.min(common)));
            }
            if to == keys.len() && !finished && (!one || capital) {
                let going = self.english.cost_of_prefix(word).map(|c| c + w.unfinished);
                cost = cost.into_iter().chain(going).min();
            }
            // 一覧にない英語は、日本語として読めない所だけ。
            if word.len() >= 3 && unreadable {
                let unlisted = w.unlisted + w.unlisted_letter * word.len() as i32;
                cost = Some(cost.map_or(unlisted, |c| c.min(unlisted)));
            }
            if let Some(cost) = cost {
                push(states, to, from, cost);
            }
        }
    }
}

/// かな入力で打った、`at` からのかな。
fn read_kana(typed: &KanaTyped, at: usize) -> Reading {
    let mut out = Reading {
        kana: String::new(),
        ends: Vec::new(),
        broken: None,
        shifted: false,
        pending: None,
    };
    let Some(units) = typed.from(at) else {
        out.broken = Some(at + 1);
        return out;
    };
    for unit in units {
        if unit.shifted {
            (out.broken, out.shifted) = (Some(unit.end), true);
            break;
        }
        out.kana.push(unit.kana);
        out.ends.push((unit.end, out.kana.len()));
    }
    out
}

/// Web のアドレス。
pub(crate) fn is_address(keys: &str) -> bool {
    let lower = keys.to_ascii_lowercase();
    ["http://", "https://", "www."]
        .iter()
        .any(|head| lower.starts_with(head))
}

/// `at` から始まる `word` が、英単語とアポストロフィに続く、縮めた語(「don't」の「t」)か。
pub(crate) fn shortened(keys: &str, at: usize, word: &str) -> bool {
    matches!(word, "t" | "s" | "m" | "d" | "re" | "ve" | "ll")
        && keys[..at]
            .strip_suffix('\'')
            .is_some_and(|before| before.ends_with(|c: char| c.is_ascii_alphabetic()))
}

/// 前の行が英文か。
pub(crate) fn ends_in_english(left: &str) -> bool {
    let line = left.lines().rev().find(|l| !l.trim().is_empty());
    line.is_some_and(|l| l.is_ascii() && l.trim().contains(' '))
}

/// 「3」「10:30」のような、数字と記号だけの語か。英文の途中なら、英単語と同じに区切る(「at 3 pm」)。
pub(crate) fn is_number(keys: &str) -> bool {
    keys.bytes().any(|b| b.is_ascii_digit()) && !keys.bytes().any(|b| b.is_ascii_alphabetic())
}

/// 「ca」「cu」「co」の数。
pub(crate) fn spelled_with_c(keys: &str) -> i32 {
    let pairs = keys.as_bytes().windows(2);
    pairs
        .filter(|p| matches!(p, [b'c', b'a' | b'u' | b'o']))
        .count() as i32
}

fn is_kana(c: char) -> bool {
    matches!(c, 'ぁ'..='ゖ' | 'ァ'..='ヺ' | 'ー')
}

/// 1 つの位置に残す読み方を減らす。後ろのつながりが同じものは、いちばん良い 1 つだけ。
fn prune(states: &mut Vec<State>) {
    states.sort_unstable_by_key(|s| s.cost);
    let mut seen: Vec<(u16, Option<Lang>)> = Vec::with_capacity(BEAM);
    states.retain(|s| {
        let key = (s.right, s.lang);
        let keep = seen.len() < BEAM && !seen.contains(&key);
        if keep {
            seen.push(key);
        }
        keep
    });
}
