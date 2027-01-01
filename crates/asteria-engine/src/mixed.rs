//! 日本語の文に、入力モードを変えずに打った英単語を見つける(「atarasiiuserdesu」→「新しいuserです」)。
//!
//! 英単語をそのまま打つと、かなは「あたらしいうせrです」のように崩れる。崩れた所を英単語とみなした読みを作り、
//! 打ち間違いの直しと同じ手順([`crate::typo`])で選ぶ。同じ崩れ方が、英単語なのか打ち間違いなのかは、綴りだけでは
//! 決まらないので、辞書のコストで絞ってから、直した文どうしを AI(GPU のない PC では mitsume)が見比べる。

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use asteria_composer::RomajiTable;
use asteria_dict::{Dictionary, EnglishLexicon};
use asteria_lattice::{segment, Config, Lattice, RomajiEnglishLookup};

use crate::typo::{Hypothesis, COST_PER_NAT};

/// 試す英単語の文字数。
const MIN_LETTERS: usize = 2;
const MAX_LETTERS: usize = 24;
/// 崩れていない所(「image」→「いまげ」)で試す英単語の文字数。もっと短い語はふつうの日本語の一部とぶつかるので、
/// 終わりが次のかなとくっついているとき(「okwomorau」→「おくぉもらう」)と、よく使う略語(「AI」)だけ試す。
const MIN_CLEAN_LETTERS: usize = 3;
const COMMON_ACRONYM: i32 = 6100;
/// 1 つの文で試す英単語の数。
const MAX_WORDS: usize = 4;
/// 崩れた所ごとに試す、一覧の英単語の数と、一覧にない英語(打った綴りのまま)とみなす範囲の数(一覧の語があるとき・
/// ないとき)。
const MAX_CHOICES: usize = 3;
const MAX_UNLISTED: (usize, usize) = (2, 6);
/// 辞書のコストを比べる読み方の数。崩れた所をすべて英単語にしたものと、最後に残すもの。
const MAX_COVERS: usize = 24;
const MAX_MIXED: usize = 24;
/// 崩れていない所の英単語(「webseotaisaku」の「seo」)を足してみる、もとの読み方の数と、その 1 つごとに、辞書の
/// コストを全体で比べる数。
const ADD_TO: usize = 3;
const MAX_ADDED: usize = 8;
/// 英単語 1 文字の価値と、崩れたまま残る 1 文字の損(自然対数)。辞書のコストを比べる前の、粗い見積もり。
const PER_LETTER: f64 = 0.7;
const PER_BROKEN: f64 = 4.6;
/// 出た回数をコスト(Mozc と同じ、500 で自然対数の 1)に直すときの、文章全体の語の数。
const TOTAL: f64 = 1e9;
/// 回数の分からない語のコスト。
const UNCOUNTED: i32 = 8000;
/// 一覧にない英語のコスト。長いほど高い。
const UNLISTED: i32 = 6000;
const UNLISTED_PER_LETTER: i32 = 1000;
/// 一覧にない英語のうち、母音がなければ略語とみなして大文字にする文字数。
const MAX_ACRONYM: usize = 5;
/// 英単語を、入力モードを変えずに打つ起こりやすさ(自然対数)。
const CHANNEL: f64 = -1.0;
/// 一覧にない英語は、同じくらいなら一覧の語(GitHub)を選ぶ。
const UNLISTED_CHANNEL: f64 = CHANNEL - 1.0;
/// 看板や題名の書き方(「MENU」「NICE」)が多いだけで、ふつうの英単語。カタカナ英語辞書に小文字の表記がない語を置く。
const ORDINARY: &str = " alone arms arrows begin blast blaze bomb bombs books boys breeze brew bunny citizen coins \
    colors comp death deli demo dive door dreams eve gas gates generations glow grow guilty gun guys \
    hearts heroes keen lips lovers loud mice mom now off omen pan pants pen popup rise shine ships sold stag \
    stores sum ten toy tribe twice who works wow zoo ";
/// カタカナ英語辞書に小文字の表記があっても、日本語の文では略語や名前として書く語。
const ABBREVIATIONS: &str = " asp bios cf dram fax fj it line lzh midi nat ns pf qwerty sjis tnn ";
/// 読みの中で英単語を表す文字(私用領域)。`n` 番目の英単語は、ここから `n` つ後ろの文字。
pub(crate) const MARK: char = '\u{E000}';

/// 読みに混ざった英単語 1 つ。
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    /// 打ったキーの範囲。
    pub keys: Range<usize>,
    /// 表記。
    pub form: String,
    cost: i32,
    listed: bool,
}

/// 英単語の一覧。
#[derive(Debug, Default)]
pub struct EnglishWords {
    /// 製品名など。必ずこの表記にする。
    names: RomajiEnglishLookup,
    /// カタカナ英語辞書の表記。小文字の表記がある語は小文字。
    spellings: HashMap<String, String>,
    counts: Counts,
}

/// 日本語の文章での英単語の出やすさ。mitsume の `english.dat` の語の表をそのまま持ち、綴りの順の目次で引く
/// (11 万語。1 語ずつの表にすると、読むのに時間がかかり、場所も 5 倍ほど使う)。
#[derive(Debug, Default)]
struct Counts {
    /// 1 行に、綴り・出た回数・表記(よく出る順に 3 つまで)。
    text: Box<str>,
    /// 綴りの順に並べた、行の始まり。
    lines: Vec<u32>,
}

impl Counts {
    fn parse(text: &str) -> Self {
        let body = text.split_once("#words\n").map_or("", |(_, body)| body);
        let body = &body[..body.find("\n#").map_or(body.len(), |end| end + 1)];
        let mut out = Self {
            text: body.into(),
            lines: Vec::new(),
        };
        let mut at = 0;
        for line in body.split_inclusive('\n') {
            let key = line.split('\t').next().unwrap_or_default();
            if (MIN_LETTERS..=MAX_LETTERS).contains(&key.len())
                && key.bytes().all(|b| b.is_ascii_lowercase())
            {
                out.lines.extend(u32::try_from(at));
            }
            at += line.len();
        }
        let mut lines = std::mem::take(&mut out.lines);
        lines.sort_unstable_by(|a, b| out.key(*a).cmp(out.key(*b)));
        out.lines = lines;
        out
    }

    fn fields(&self, line: u32) -> std::str::Split<'_, char> {
        let line = &self.text[line as usize..];
        line[..line.find('\n').unwrap_or(line.len())].split('\t')
    }

    fn key(&self, line: u32) -> &str {
        self.fields(line).next().unwrap_or_default()
    }

    /// 小文字の綴り `key` の、コストと、よく出る順の表記。
    fn get(&self, key: &str) -> Option<(i32, std::str::Split<'_, char>)> {
        let at = self
            .lines
            .binary_search_by(|&l| self.key(l).cmp(key))
            .ok()?;
        let mut fields = self.fields(self.lines[at]);
        let count: f64 = fields.nth(1)?.parse().ok()?;
        Some((
            (COST_PER_NAT * (TOTAL / count.max(1.0)).ln()) as i32,
            fields,
        ))
    }
}

/// 読みや文の中の印を、`word(何番目か)` の字に戻す。
fn fill<'a>(text: &str, word: impl Fn(usize) -> Option<&'a str>) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        let at = (c as u32).checked_sub(MARK as u32);
        match at.and_then(|n| word(n as usize)) {
            Some(word) => out.push_str(word),
            None => out.push(c),
        }
    }
    out
}

impl Hypothesis {
    /// 読み(や、それを変換した文)`text` の印を、英単語の表記に戻す。
    pub fn spell(&self, text: &str) -> String {
        fill(text, |n| self.words.get(n).map(|w| w.form.as_str()))
    }

    /// 英単語を、打った綴り(`keys` は打ったキー)のまま残した読み。
    pub fn letters(&self, keys: &str) -> String {
        fill(&self.reading, |n| keys.get(self.words.get(n)?.keys.clone()))
    }

    /// 打った綴りのまま変換した文 `surface` の英単語を、表記に直す。綴りが残っていなければ `None`。
    pub fn respell(&self, keys: &str, surface: &str) -> Option<String> {
        let lower = surface.to_ascii_lowercase();
        let (mut out, mut at) = (String::with_capacity(surface.len()), 0);
        for word in &self.words {
            let typed = keys.get(word.keys.clone())?;
            let start = at + lower[at..].find(typed)?;
            out.push_str(&surface[at..start]);
            out.push_str(&word.form);
            at = start + typed.len();
        }
        Some(out + &surface[at..])
    }

    /// この読み方の文 `surface` を文節に分ける。画面の読みの文字数と、表記。英単語は、それだけで 1 つにする(ほかの所の候補を
    /// 選び直せるように)。分けられなければ、全体で 1 つ。
    pub(crate) fn segments(
        &self,
        table: &Arc<RomajiTable>,
        dict: &Dictionary,
        keys: &str,
        surface: &str,
    ) -> Vec<(usize, String)> {
        // 画面の読みは、英単語の所が崩れている。そこでは区切れない所(「okwo」の「くぉ」)は、後ろとまとめる。
        let shown = reading_ends(table, keys);
        let mut out: Vec<(usize, String)> = Vec::new();
        let (mut done, mut text) = (0, String::new());
        let mut push = |key: usize, piece: &str| {
            text.push_str(piece);
            let end = shown.iter().find(|(end, _)| *end == key);
            if let Some((_, chars)) = end.filter(|(_, chars)| *chars > done && !text.is_empty()) {
                out.push((chars - done, std::mem::take(&mut text)));
                done = *chars;
            }
        };
        let (mut from, mut rest) = (0, surface);
        for word in self.words.iter().map(Some).chain([None]) {
            let (to, form) = word.map_or((keys.len(), ""), |w| (w.keys.start, w.form.as_str()));
            let end = word.map_or(Some(rest.len()), |w| rest.find(&w.form));
            let Some((piece, after)) = end.map(|end| rest.split_at(end)) else {
                break;
            };
            for (key, piece) in phrases(table, dict, &keys[from..to], piece) {
                push(from + key, &piece);
            }
            if let Some(word) = word {
                push(word.keys.end, form);
                from = word.keys.end;
            }
            rest = &after[form.len()..];
        }
        let total = shown.last().map_or(0, |(_, chars)| *chars);
        if done == total && text.is_empty() {
            out
        } else {
            vec![(total, surface.to_owned())]
        }
    }
}

/// キーを打って決まったかなの終わりごとの、キーの位置と、そこまでの読みの文字数。
fn reading_ends(table: &Arc<RomajiTable>, keys: &str) -> Vec<(usize, usize)> {
    let mut chars = 0;
    let units = table.units(keys).into_iter();
    units
        .map(|(end, kana)| {
            chars += kana.chars().count();
            (end, chars)
        })
        .collect()
}

/// 日本語の所 `text`(打ったキーは `keys`)の文節の、終わりのキーの位置と表記。辞書の語に分けられなければ、全体で 1 つ。
fn phrases(
    table: &Arc<RomajiTable>,
    dict: &Dictionary,
    keys: &str,
    text: &str,
) -> Vec<(usize, String)> {
    let split = || {
        let reading: String = table
            .units(keys)
            .into_iter()
            .map(|(_, kana)| kana)
            .collect();
        let ends = reading_ends(table, keys);
        let mut lattice = Lattice::new(Config::default());
        lattice.set_reading(dict, &reading);
        let (path, _) = lattice.spelled(dict, text)?;
        let key_at = |chars: usize| ends.iter().find(|(_, n)| *n == chars).map(|(key, _)| *key);
        (segment(dict, &path).iter())
            .map(|s| Some((key_at(s.end)?, s.surface())))
            .collect::<Option<Vec<_>>>()
    };
    match split() {
        Some(split) => split,
        None => vec![(keys.len(), text.to_owned())],
    }
}

/// 一番多い表記 `usual` が、文の頭(「File」)や看板・題名(「MENU」「JAPAN」)の書き方なら、文の中での表記。
/// `spelling` はカタカナ英語辞書の表記、`forms` はよく出る順の表記。
fn plain<'a>(
    key: &'a str,
    spelling: Option<&'a str>,
    usual: &str,
    mut forms: std::str::Split<'_, char>,
) -> Option<&'a str> {
    let listed = |words: &str| words.split(' ').any(|word| word == key);
    if usual.get(1..) == key.get(1..) {
        return spelling.filter(|spelling| *spelling == key);
    }
    if usual.bytes().any(|b| b.is_ascii_lowercase()) {
        return None;
    }
    if listed(ORDINARY) {
        return Some(key);
    }
    match spelling {
        Some(spelling) if spelling == key => (!listed(ABBREVIATIONS)).then_some(key),
        // 「Japan」のように、頭だけが大文字の語。
        Some(spelling) if spelling.get(1..) == key.get(1..) => {
            forms.any(|form| form == spelling).then_some(spelling)
        }
        _ => None,
    }
}

impl EnglishWords {
    /// カタカナ英語辞書(KotoriEnglish.tsv)の語を足す。
    pub fn add_lexicon(&mut self, lexicon: &EnglishLexicon) {
        for word in lexicon.spellings() {
            if !word.bytes().all(|b| b.is_ascii_alphabetic()) {
                continue;
            }
            let key = word.to_ascii_lowercase();
            // 「Japan」のように大文字の表記しかない語だけ、その表記にする。
            if word == key || !self.spellings.contains_key(&key) {
                self.spellings.insert(key, word.to_owned());
            }
        }
    }

    /// mitsume の `english.dat` の、語の出やすさと表記を足す。
    pub fn add_counts(&mut self, text: &str) {
        self.counts = Counts::parse(text);
    }

    pub fn is_empty(&self) -> bool {
        self.spellings.is_empty() && self.counts.lines.is_empty()
    }

    /// 小文字の綴り `key` の表記とコスト。一覧になければ `None`。
    fn get<'a>(&'a self, key: &'a str) -> Option<(&'a str, i32)> {
        let spelling = self.spellings.get(key).map(String::as_str);
        let name = self.names.name(key);
        let Some((cost, forms)) = self.counts.get(key) else {
            return Some((name.or(spelling)?, UNCOUNTED));
        };
        let form = match (name, forms.clone().next().filter(|form| !form.is_empty())) {
            (Some(name), _) => name,
            (None, Some(usual)) => plain(key, spelling, usual, forms).unwrap_or(usual),
            (None, None) => spelling.unwrap_or(key),
        };
        Some((form, cost))
    }

    /// 打ったキー(小文字)に英単語が混ざっているとみなした読み方。どれも、残りはふつうの日本語として読める。
    ///
    /// かなが崩れた所は、すべて英単語とみなす。崩れていない所の英単語は、その中で良いもの(崩れた所がなければ打ったままの
    /// 読み)に、1 つずつ足してみる。
    ///
    /// `rate(None, 読み方)` は、辞書のコストで見た良さ。`rate(Some(もとの読み方), 読み方)` は、英単語を 1 つ足して良くなった
    /// 分の見積もり。
    pub(crate) fn mix(
        &self,
        table: &Arc<RomajiTable>,
        keys: &str,
        mut rate: impl FnMut(Option<&Hypothesis>, &Hypothesis) -> Option<f64>,
    ) -> Vec<Hypothesis> {
        if self.is_empty() || !keys.is_ascii() {
            return Vec::new();
        }
        let mut search = Search {
            list: self,
            table,
            keys,
            parts: HashMap::new(),
        };
        let mut covers = Vec::new();
        search.cover(0, &mut Vec::new(), 0.0, &mut covers);
        search.phrases(&mut covers);
        covers.sort_by(|a, b| b.0.total_cmp(&a.0));
        covers.truncate(MAX_COVERS);
        let by_rating = |a: &(f64, Hypothesis), b: &(f64, Hypothesis)| b.0.total_cmp(&a.0);
        let mut best: Vec<(f64, Hypothesis)> = Vec::new();
        let mut bases = Vec::new();
        for (_, words) in covers {
            let hypothesis = search.read(words);
            if hypothesis.words.is_empty() {
                bases.push(hypothesis);
            } else {
                best.extend(rate(None, &hypothesis).map(|rating| (rating, hypothesis)));
            }
        }
        for _ in 0..2 {
            best.sort_by(by_rating);
            bases.extend(best.iter().take(ADD_TO).map(|(_, h)| h.clone()));
            for base in std::mem::take(&mut bases) {
                let added = search.add(&base.words).into_iter();
                let mut added: Vec<(f64, Hypothesis)> = added
                    .map(|words| search.read(words))
                    .filter(|h| best.iter().all(|(_, known)| known != h))
                    .filter_map(|h| Some((rate(Some(&base), &h)?, h)))
                    .collect();
                added.sort_by(by_rating);
                added.truncate(MAX_ADDED);
                best.extend((added.into_iter()).filter_map(|(_, h)| Some((rate(None, &h)?, h))));
            }
        }
        best.sort_by(by_rating);
        best.truncate(MAX_MIXED);
        best.into_iter().map(|(_, hypothesis)| hypothesis).collect()
    }
}

/// 日本語として読んだ、キーの範囲。
struct Part {
    /// かなが決まるごとの区切り(キーの位置)と、増えたかな。
    units: Vec<(usize, String)>,
    /// 日本語を打ったのではまずできない所。
    broken: Vec<(usize, usize)>,
}

/// 1 つの文での、英単語の探し方。
struct Search<'a> {
    list: &'a EnglishWords,
    table: &'a Arc<RomajiTable>,
    keys: &'a str,
    /// 読んだ所。同じ範囲を何度も読むので、覚えておく。
    parts: HashMap<(usize, usize), Rc<Part>>,
}

impl<'a> Search<'a> {
    fn part(&mut self, from: usize, to: usize) -> Rc<Part> {
        let (table, keys) = (self.table, self.keys);
        let part = self.parts.entry((from, to)).or_insert_with(|| {
            let mut units = table.units(&keys[from..to]);
            units.iter_mut().for_each(|(end, _)| *end += from);
            let broken = broken_keys(table, keys, from, &units);
            Rc::new(Part { units, broken })
        });
        Rc::clone(part)
    }

    /// `from` から後ろの崩れた所を、すべて英単語とみなす。`words` はそれより前の英単語、`score` はその価値。
    fn cover(
        &mut self,
        from: usize,
        words: &mut Vec<Word>,
        score: f64,
        out: &mut Vec<(f64, Vec<Word>)>,
    ) {
        let keys = self.keys;
        let rest = self.part(from, keys.len());
        let Some(&(first, mut last)) = rest.broken.first() else {
            out.push((score, words.clone()));
            return;
        };
        if words.len() == MAX_WORDS || out.len() >= 4 * MAX_COVERS {
            return;
        }
        // つづけて崩れている所は、まとめて 1 語。
        for (start, end) in &rest.broken {
            if *start == last {
                last = *end;
            }
        }
        // 1 つ目の崩れた所にかかる英単語。
        let (mut listed, mut unlisted) = (Vec::new(), Vec::new());
        for start in rest.starts(from).take_while(|start| *start <= first) {
            for end in (start + MIN_LETTERS).max(first + 1)..=keys.len().min(start + MAX_LETTERS) {
                let typed = &keys[start..end];
                let (choices, word) = if let Some((form, cost)) = self.list.get(typed) {
                    (&mut listed, Word::new(start..end, form, cost, true))
                } else if end >= last && rest.may_end(keys, end) && is_word(typed) {
                    let cost = UNLISTED + UNLISTED_PER_LETTER * typed.len() as i32;
                    (
                        &mut unlisted,
                        Word::new(start..end, &unlisted_form(typed), cost, false),
                    )
                } else {
                    continue;
                };
                let after = self.part(end, keys.len());
                let broken: usize = after.broken.iter().map(|(start, end)| end - start).sum();
                choices.push((word.value() - PER_BROKEN * broken as f64, word));
            }
        }
        for choices in [&mut listed, &mut unlisted] {
            choices.sort_by(|a, b| b.0.total_cmp(&a.0));
        }
        listed.truncate(MAX_CHOICES);
        unlisted.truncate(if listed.is_empty() {
            MAX_UNLISTED.1
        } else {
            MAX_UNLISTED.0
        });
        for (_, word) in listed.into_iter().chain(unlisted) {
            let (end, value) = (word.keys.end, word.value());
            words.push(word);
            self.cover(end, words, score + value, out);
            words.pop();
        }
    }

    /// 日本語として読んでいる所(`words` の間)の 1 つも英単語とみなした、英単語の並び。
    fn add(&mut self, words: &[Word]) -> Vec<Vec<Word>> {
        let mut out = Vec::new();
        if words.len() == MAX_WORDS {
            return out;
        }
        let (keys, mut from) = (self.keys, 0);
        for n in 0..=words.len() {
            let to = words.get(n).map_or(keys.len(), |w| w.keys.start);
            let part = self.part(from, to);
            for start in part.starts(from) {
                for end in start + MIN_LETTERS..=to.min(start + MAX_LETTERS) {
                    let Some((form, cost)) = self.list.get(&keys[start..end]) else {
                        continue;
                    };
                    let common = cost <= COMMON_ACRONYM
                        && form.bytes().all(|b| b.is_ascii_uppercase())
                        && form != "II";
                    let short = end - start < MIN_CLEAN_LETTERS && !common;
                    if short && part.units.iter().any(|(boundary, _)| *boundary == end)
                        || !self.part(end, to).broken.is_empty()
                    {
                        continue;
                    }
                    let mut more = words.to_vec();
                    more.insert(n, Word::new(start..end, form, cost, true));
                    out.push(more);
                }
            }
            from = words.get(n).map_or(to, |w| w.keys.end);
        }
        out
    }

    /// よく使う英単語だけに区切れる所(崩れた所をすべて含む)を、間を空けた英語にする(「iloveyou」→「I love you」)。
    fn phrases(&mut self, out: &mut Vec<(f64, Vec<Word>)>) {
        let keys = self.keys;
        let whole = self.part(0, keys.len());
        let (Some(first), Some(last)) = (whole.broken.first(), whole.broken.last()) else {
            return;
        };
        for start in whole.starts(0).take_while(|start| *start <= first.0) {
            for (end, _) in whole.units.iter().filter(|(end, _)| *end >= last.1) {
                let Some(form) = split_english_words(&keys[start..*end]) else {
                    continue;
                };
                if self.part(*end, keys.len()).broken.is_empty() {
                    let word = Word::new(start..*end, &form, UNCOUNTED, false);
                    out.push((word.value(), vec![word]));
                }
            }
        }
    }

    /// `words` のほかを日本語として読む。
    fn read(&mut self, words: Vec<Word>) -> Hypothesis {
        let mut out = Hypothesis {
            channel: if words.iter().all(|w| w.listed) {
                CHANNEL
            } else {
                UNLISTED_CHANNEL
            },
            ..Hypothesis::default()
        };
        let mut from = 0;
        for (n, word) in words.iter().enumerate() {
            let before = self.part(from, word.keys.start);
            out.reading
                .extend(before.units.iter().map(|(_, kana)| kana.as_str()));
            out.reading.extend(char::from_u32(MARK as u32 + n as u32));
            // 印は辞書にないので、未知語のコストが付く。それを英単語の出やすさに直す。
            let unknown = Config::default().unknown_cost_per_char;
            out.credit += f64::from(unknown - word.cost) / COST_PER_NAT;
            from = word.keys.end;
        }
        let after = self.part(from, self.keys.len());
        out.reading
            .extend(after.units.iter().map(|(_, kana)| kana.as_str()));
        out.words = words;
        out
    }
}

impl Part {
    /// 英単語が始まりうる所(かなの区切り)。
    fn starts(&self, from: usize) -> impl Iterator<Item = usize> + '_ {
        let last = self.units.last().map_or(from, |(end, _)| *end);
        std::iter::once(from)
            .chain(self.units.iter().map(|(end, _)| *end))
            .filter(move |start| *start < last)
    }

    /// 一覧にない英語が終わりうる所。かなの区切りと、「swipestoxapuri」の「xa」の間。
    fn may_end(&self, keys: &str, end: usize) -> bool {
        let boundary = |at: usize| self.units.iter().any(|(boundary, _)| *boundary == at);
        boundary(end) || matches!(keys.as_bytes()[end - 1], b'l' | b'x') && boundary(end - 1)
    }
}

impl Word {
    fn new(keys: Range<usize>, form: &str, cost: i32, listed: bool) -> Self {
        Self {
            keys,
            form: form.to_owned(),
            cost,
            listed,
        }
    }

    /// 辞書のコストを比べる前の、粗い価値(自然対数)。
    fn value(&self) -> f64 {
        PER_LETTER * self.keys.len() as f64 - f64::from(self.cost) / COST_PER_NAT
    }
}

fn is_word(keys: &str) -> bool {
    keys.bytes().all(|b| b.is_ascii_lowercase())
}

/// 一覧にない英語の表記。母音のない短いものは略語(「khg」→「KHG」)。
fn unlisted_form(typed: &str) -> String {
    if typed.len() <= MAX_ACRONYM && !typed.contains(['a', 'i', 'u', 'e', 'o']) {
        typed.to_ascii_uppercase()
    } else {
        typed.to_owned()
    }
}

/// 日本語を打ったのではまずできない所(キーの範囲)。かなにならずに残ったキーと、前のかなに付かない小さいかな。`units` は
/// `keys` の `start` からの区切り。
fn broken_keys(
    table: &RomajiTable,
    keys: &str,
    mut start: usize,
    units: &[(usize, String)],
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut previous = None;
    for (end, kana) in units {
        let alone = matches!(keys.as_bytes().get(start), Some(b'l' | b'x'))
            && kana.chars().all(|c| "ァィゥェォャュョヮヵヶ".contains(c))
            && !(previous.zip(kana.chars().next())).is_some_and(|(p, k)| table.joins(p, k));
        if alone || kana.bytes().any(|b| b.is_ascii_alphabetic()) {
            out.push((start, *end));
        }
        previous = kana.chars().last().or(previous);
        start = *end;
    }
    out
}

/// よく使う短い英単語(単語の間を空けた候補を作るため)。
const COMMON_WORDS: &[&str] = &[
    "a",
    "i",
    "me",
    "my",
    "you",
    "your",
    "we",
    "he",
    "she",
    "it",
    "they",
    "love",
    "like",
    "is",
    "am",
    "are",
    "the",
    "this",
    "that",
    "and",
    "or",
    "of",
    "to",
    "in",
    "on",
    "for",
    "with",
    "from",
    "good",
    "nice",
    "thank",
    "thanks",
    "sorry",
    "please",
    "hello",
    "hi",
    "hey",
    "bye",
    "yes",
    "no",
    "ok",
    "so",
    "do",
    "not",
    "all",
    "go",
    "see",
    "new",
    "big",
    "best",
    "happy",
    "birthday",
    "merry",
    "christmas",
    "morning",
    "night",
    "time",
    "game",
    "over",
    "just",
    "now",
    "here",
    "there",
    "what",
    "why",
    "how",
    "who",
    "can",
    "will",
    "be",
    "have",
    "get",
    "make",
    "want",
    "need",
    "know",
    "think",
    "lol",
    "wow",
    "cool",
    "fun",
    "life",
    "world",
    "day",
    "home",
    "work",
    "team",
    "next",
];

/// 英字を、よく使う英単語だけに区切れるなら単語の間を空けて返す(iloveyou → I love you)。2 語以上のときだけ。
fn split_english_words(word: &str) -> Option<String> {
    // best[p] は、word[..p] を区切った語の数がいちばん少ない区切り方。
    let mut best: Vec<Option<Vec<&str>>> = vec![None; word.len() + 1];
    best[0] = Some(Vec::new());
    for p in 0..word.len() {
        let Some(prefix) = best[p].clone() else {
            continue;
        };
        for w in COMMON_WORDS.iter().filter(|w| word[p..].starts_with(**w)) {
            let slot = &mut best[p + w.len()];
            if slot.as_ref().map_or(true, |b| prefix.len() + 1 < b.len()) {
                *slot = Some(prefix.iter().copied().chain([*w]).collect());
            }
        }
    }
    let words = best.pop().flatten().filter(|words| words.len() >= 2)?;
    let mut text = words.join(" ");
    text[..1].make_ascii_uppercase();
    Some(text.replace(" i ", " I "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> EnglishWords {
        let mut words = EnglishWords::default();
        words.add_counts(
            "mitsume-english 1\n#words\nuser\t1821\tuser\tUser\tUSER\nser\t77\tSer\tSER\ntest\t2735\ttest\tTest\n\
             mail\t2160\tMail\tmail\tMAIL\nclient\t712\tClient\tclient\npdf\t52351\tPDF\tpdf\n\
             tokyo\t11583\tTOKYO\tTokyo\ttokyo\nimage\t1816\timage\tImage\njapan\t19345\tJAPAN\tJapan\tjapan\n\
             push\t914\tpush\tPUSH\ngithub\t2050\tGitHub\tGithub\tgithub\npython\t4997\tPython\tpython\nno\t9\tno\n\
             pc\t75448\tPC\tpc\nok\t59548\tOK\tok\nhp\t30744\tHP\thp\nweb\t99999\tWeb\tweb\tWEB\n\
             menu\t1240\tMENU\tmenu\tMenu\nit\t34689\tIT\tit\tIt\nbooks\t900\tBOOKS\tBooks\tbooks\nikea\t900\tIKEA\n\
             #en grams 1\nxyz\t5\n",
        );
        words.add_lexicon(&EnglishLexicon::parse_tsv(
            "ジャパン\tJapan\nメール\tmail\nクライアント\tclient\nメニュー\tmenu\nイット\tit\nイケア\tIkea\n",
        ));
        words
    }

    /// 辞書の代わりに、英単語の出やすさと数、かなの数で比べる。
    fn mix(keys: &str) -> Vec<String> {
        let whole = |h: &Hypothesis| {
            let (words, chars) = (h.words.len() as f64, h.reading.chars().count() as f64);
            h.credit - 20.0 * words - 3.0 * chars
        };
        let rate =
            |base: Option<&Hypothesis>, h: &Hypothesis| Some(whole(h) - base.map_or(0.0, whole));
        words()
            .mix(&Arc::new(RomajiTable::mozc()), keys, rate)
            .iter()
            .map(|h| h.spell(&h.reading))
            .collect()
    }

    #[test]
    fn spelling_follows_names_dictionary_and_counts() {
        let words = words();
        let form = |key| words.get(key).map(|(form, _)| form.to_owned());
        assert_eq!(form("github").as_deref(), Some("GitHub"));
        assert_eq!(form("mail").as_deref(), Some("mail"));
        assert_eq!(form("pdf").as_deref(), Some("PDF"));
        assert_eq!(form("tokyo").as_deref(), Some("TOKYO"));
        // 看板や題名の「JAPAN」「MENU」「BOOKS」が多くても、文の中での表記にする。
        assert_eq!(form("japan").as_deref(), Some("Japan"));
        assert_eq!(form("menu").as_deref(), Some("menu"));
        assert_eq!(form("books").as_deref(), Some("books"));
        // 略語と、ほかの表記がない名前は大文字のまま。
        assert_eq!(form("it").as_deref(), Some("IT"));
        assert_eq!(form("ikea").as_deref(), Some("IKEA"));
        assert_eq!(form("xyz"), None);
        // よく出る語ほど安い。
        assert!(words.get("test").unwrap().1 < words.get("client").unwrap().1);
    }

    #[test]
    fn broken_kana_is_read_as_english_words() {
        assert_eq!(mix("atarasiiuserdesu")[0], "アタラシイuserデス");
        // 英単語の終わりが、次の日本語とくっついている(t + wo → とぉ、l + wo)。
        assert_eq!(mix("clientwotukau")[0], "clientヲツカウ");
        assert_eq!(mix("mailwookuru")[0], "mailヲオクル");
        assert_eq!(mix("pythonnobenkyou")[0], "Pythonノベンキョウ");
        assert_eq!(mix("pcwotukau")[0], "PCヲツカウ");
        assert!(mix("okwomorau").contains(&"OKヲモラウ".to_owned()));
        // 2 つの英単語。
        assert_eq!(mix("githubnipushsuru")[0], "GitHubニpushスル");
        assert!(mix("hpyoriwebdeyoyaku").contains(&"HPヨリWebデヨヤク".to_owned()));
        // 英単語の後ろが、母音で始まる日本語。
        assert!(mix("pdfapuri").contains(&"PDFアプリ".to_owned()));
        // 崩れた所のない英単語。崩れた所のある文の中でも。
        assert!(mix("imagewomiru").contains(&"imageヲミル".to_owned()));
        assert!(mix("webnoimagewomiru").contains(&"Webノimageヲミル".to_owned()));
    }

    #[test]
    fn unlisted_english_is_kept_as_typed() {
        assert!(mix("stemstudiowotukau").contains(&"stemstudioヲツカウ".to_owned()));
        // 母音のない短いものは略語。
        assert!(mix("kdcwomiru").contains(&"KDCヲミル".to_owned()));
        assert!(mix("iloveyou").contains(&"I love you".to_owned()));
        assert_eq!(split_english_words("love"), None);
    }

    #[test]
    fn japanese_is_left_alone() {
        assert!(mix("kyouhatenkigaii").is_empty());
        assert!(mix("sulaimu").is_empty());
    }
}
