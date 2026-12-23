//! ローマ字かな変換(docs/SPEC.md 5.2)。
//!
//! 変換規則は TSV(`入力 \t 出力 \t 保留`)で与え、実行時に差し替えられる(REQ-5-1)。
//! 既定表は MS-IME 互換(`data/romaji/ms-ime.tsv`、17.1)。読みはカタカナ(NFC)で持ち、
//! 各かなにそれを生んだ生キー列を残す(REQ-5-3)。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use unicode_normalization::UnicodeNormalization;

/// 既定の MS-IME 互換ローマ字表。
pub const MS_IME_TABLE: &str = include_str!("../../../data/romaji/ms-ime.tsv");

/// Mozc の表(`romanji-hiragana.tsv`)にだけある規則(`swi` → `すぃ`、`tch` → `っch`、`zh` → `←` など)。
const MOZC_EXTRA_TABLE: &str = include_str!("../../../data/romaji/mozc-extra.tsv");
/// MS-IME 互換表にだけある規則。Mozc では `yi` は `yい` になる。
const NOT_IN_MOZC: [&str; 3] = ["yi", "fyi", "fye"];

/// 規則表の読み込みエラー。
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum TableError {
    #[error("{line} 行目: 列の数が 2 か 3 でない")]
    Columns { line: usize },
    #[error("{line} 行目: 入力が空")]
    EmptyInput { line: usize },
    #[error("{line} 行目: 保留が入力より短くない(変換が終わらなくなる)")]
    PendingTooLong { line: usize },
    #[error("{line} 行目: 入力 {input:?} が重複している")]
    Duplicate { line: usize, input: String },
}

#[derive(Debug, Clone)]
struct Rule {
    output: String,
    pending: String,
}

/// ローマ字かな変換の規則表。
#[derive(Debug, Clone)]
pub struct RomajiTable {
    rules: HashMap<String, Rule>,
    /// いずれかの規則の入力の、真の接頭辞。
    prefixes: HashSet<String>,
    /// どの規則にも当たらないとき、最後のキーの前までをまとめて英字のまま残すか(Mozc の当て方。`tssi` → `tsし`)。
    /// しないときは、先頭の 1 文字だけを残して読み直す(`tssi` → `tっし`)。
    keeps_run: bool,
}

impl RomajiTable {
    /// TSV を読む。空行は無視する。出力のひらがなはカタカナにし、NFC に正規化する。
    pub fn parse_tsv(source: &str) -> Result<Self, TableError> {
        let mut rules = HashMap::new();
        let mut prefixes = HashSet::new();
        for (i, line) in source.lines().enumerate() {
            let line_no = i + 1;
            if line.is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            let (input, output, pending) = match cols.as_slice() {
                [i, o] => (*i, *o, ""),
                [i, o, p] => (*i, *o, *p),
                _ => return Err(TableError::Columns { line: line_no }),
            };
            if input.is_empty() {
                return Err(TableError::EmptyInput { line: line_no });
            }
            if pending.chars().count() >= input.chars().count() {
                return Err(TableError::PendingTooLong { line: line_no });
            }
            let rule = Rule {
                output: to_katakana(output),
                pending: pending.to_owned(),
            };
            if rules.insert(input.to_owned(), rule).is_some() {
                return Err(TableError::Duplicate {
                    line: line_no,
                    input: input.to_owned(),
                });
            }
            for (end, _) in input.char_indices().skip(1) {
                prefixes.insert(input[..end].to_owned());
            }
        }
        Ok(Self {
            rules,
            prefixes,
            keeps_run: false,
        })
    }

    /// 既定の MS-IME 互換表。
    pub fn ms_ime() -> Self {
        // 同梱の表はテストで検証しているので、ここでは失敗しない。
        Self::parse_tsv(MS_IME_TABLE).unwrap_or_else(|_| Self {
            rules: HashMap::new(),
            prefixes: HashSet::new(),
            keeps_run: false,
        })
    }

    /// Mozc の表と当て方。製品の読みは Mozc が作るので、打ったキーから読みを組み立て直して画面の読みと比べるときは
    /// こちらを使う。MS-IME 互換表のままだと、打ち間違いでできた並び(`swi`・`tss`・`zh`)の所で読みが食い違う。
    pub fn mozc() -> Self {
        // 同梱の表はテストで検証しているので、ここでは失敗しない。
        let mut table = Self::parse_tsv(&format!("{MS_IME_TABLE}\n{MOZC_EXTRA_TABLE}"))
            .unwrap_or_else(|_| Self::ms_ime());
        table
            .rules
            .retain(|input, _| !NOT_IN_MOZC.contains(&input.as_str()));
        table.keeps_run = true;
        table
    }

    fn exact(&self, input: &str) -> Option<&Rule> {
        self.rules.get(input)
    }

    fn is_prefix(&self, input: &str) -> bool {
        self.prefixes.contains(input)
    }

    /// `keys` を全部打ったときの、そこまでに打ったキーの数と、増えたかなの組。
    pub fn units(self: &Arc<Self>, keys: &str) -> Vec<(usize, String)> {
        let mut composer = Composer::new(Arc::clone(self));
        keys.chars().for_each(|key| composer.push(key));
        composer.flush();
        let mut out: Vec<(usize, String)> = Vec::new();
        let mut typed = 0;
        for unit in composer.units() {
            typed += unit.keys.chars().count();
            match out.last_mut() {
                // 規則の保留から生まれたかなは、キーを持たない。
                Some((end, kana)) if *end == typed => kana.push_str(&unit.kana),
                _ => out.push((typed, unit.kana.clone())),
            }
        }
        out
    }

    /// `kana` の後ろに小さいかな `small` を足した 2 文字が、ふつうの日本語の書き方か(「ふぁ」「てぃ」のように規則にある
    /// 組み合わせ、「さぁ」のように伸ばした音)。`linux` を打ってできる「をぃ」は違う。
    pub fn joins(&self, kana: char, small: char) -> bool {
        let vowel = |c: char| {
            let mut keys = self.rules.iter().filter(|(_, r)| r.output.chars().eq([c]));
            keys.find_map(|(k, _)| k.chars().last().filter(|v| "aiueo".contains(*v)))
        };
        kana == 'ー'
            || vowel(kana).is_some() && vowel(kana) == vowel(small)
            || (self.rules.values()).any(|r| {
                r.output
                    .contains([kana, small].iter().collect::<String>().as_str())
            })
    }

    /// 保留中の `len` 文字のうち、ひとまとまりに見る先頭の文字数。これより短い所には規則を当てず、どの規則にも当たらなければ
    /// まとめて英字のまま残す。Mozc は、続きのキーが規則から外れたら、その前までをひとまとまりに見る(`ny` の後ろに `t` が
    /// 来たら、`んy` ではなく `ny`)。
    fn run(&self, len: usize, flush: bool) -> usize {
        match (self.keeps_run, flush) {
            (false, _) => 1,
            (true, false) => (len - 1).max(1),
            (true, true) => len,
        }
    }

    /// 保留中の文字 `pending` から確定できるかなを `out` に足す。[`Composer`] の規則の当て方と同じで、
    /// 生キーを覚えない分だけ軽い。
    fn settle(&self, pending: &mut String, flush: bool, out: &mut String) {
        while !pending.is_empty() {
            if !flush && self.is_prefix(pending) {
                return;
            }
            let len = pending.chars().count();
            let run = self.run(len, flush);
            let hit = pending
                .char_indices()
                .rev()
                .take(len - run + 1)
                .map(|(at, c)| at + c.len_utf8())
                .find_map(|end| self.exact(&pending[..end]).map(|rule| (end, rule)));
            match hit {
                Some((end, rule)) => {
                    out.push_str(&rule.output);
                    pending.replace_range(..end, &rule.pending);
                }
                None => {
                    for _ in 0..run {
                        out.push(pending.remove(0));
                    }
                }
            }
        }
    }
}

/// キーの並び 1 つのかなを、途中の状態ごと覚えたもの。
///
/// 一部だけ違う並びのかなを、頭から読み直さずに作る。規則の当て方は「保留中の文字」だけで決まるので、違う所を
/// 過ぎて保留が元と同じになれば、そこから先のかなは元と同じになる。
#[derive(Debug, Clone)]
pub struct KanaTrace<'t> {
    table: &'t RomajiTable,
    keys: Vec<char>,
    /// i 番目のキーを打つ前の、保留中の文字と、確定したかなの長さ(バイト)。
    states: Vec<(String, usize)>,
    /// 全部打って確定したかな。
    kana: String,
}

impl<'t> KanaTrace<'t> {
    pub fn new(table: &'t RomajiTable, keys: &str) -> Self {
        let keys: Vec<char> = keys.chars().collect();
        let mut states = Vec::with_capacity(keys.len() + 1);
        let (mut pending, mut kana) = (String::new(), String::new());
        for &key in &keys {
            states.push((pending.clone(), kana.len()));
            pending.push(key);
            table.settle(&mut pending, false, &mut kana);
        }
        states.push((pending.clone(), kana.len()));
        table.settle(&mut pending, true, &mut kana);
        Self {
            table,
            keys,
            states,
            kana,
        }
    }

    /// 元のキーの並びのかな(末尾まで確定したもの)。
    pub fn kana(&self) -> &str {
        &self.kana
    }

    /// `from..to` 番目のキーを `with` に替えた並びのかな。`from <= to <= キーの数`。
    pub fn replaced(&self, from: usize, to: usize, with: &[char]) -> String {
        let (start, done) = &self.states[from];
        let mut pending = start.clone();
        let mut out = self.kana[..*done].to_owned();
        for &key in with {
            pending.push(key);
            self.table.settle(&mut pending, false, &mut out);
        }
        for (at, (same, done)) in self.states.iter().enumerate().skip(to) {
            if pending == *same {
                out.push_str(&self.kana[*done..]);
                return out;
            }
            if let Some(&key) = self.keys.get(at) {
                pending.push(key);
                self.table.settle(&mut pending, false, &mut out);
            }
        }
        self.table.settle(&mut pending, true, &mut out);
        out
    }
}

/// ひらがなをカタカナにし、NFC に正規化する。
fn to_katakana(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{3041}'..='\u{3096}' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
            _ => c,
        })
        .collect::<String>()
        .nfc()
        .collect()
}

/// 確定したかな1つ分と、それを生んだ生キー列。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// カタカナの読み。規則に当たらなかったキーはそのままの文字。
    pub kana: String,
    /// このかなを生んだ生キー列。「っ」のように保留を残す規則では、保留分を含まない。
    pub keys: String,
}

/// 変換待ちの1文字。規則の保留から生まれた文字は生キーを持たない。
#[derive(Debug, Clone, PartialEq, Eq)]
struct Slot {
    ch: char,
    keys: String,
}

/// ローマ字入力を読みに組み立てる。
///
/// カーソルは確定したかなの間(`units` の添字)にあり、保留中のキーはカーソルの位置にだけある。
#[derive(Debug, Clone)]
pub struct Composer {
    table: Arc<RomajiTable>,
    units: Vec<Unit>,
    pending: Vec<Slot>,
    cursor: usize,
}

impl Default for Composer {
    fn default() -> Self {
        Self::new(Arc::new(RomajiTable::ms_ime()))
    }
}

impl Composer {
    pub fn new(table: Arc<RomajiTable>) -> Self {
        Self {
            table,
            units: Vec::new(),
            pending: Vec::new(),
            cursor: 0,
        }
    }

    /// 規則表を差し替える。入力途中の内容は保つ(REQ-5-1)。
    pub fn set_table(&mut self, table: Arc<RomajiTable>) {
        self.table = table;
    }

    /// キーを1つカーソルの位置に入れる。
    pub fn push(&mut self, key: char) {
        self.pending.push(Slot {
            ch: key,
            keys: key.to_string(),
        });
        self.resolve(false);
    }

    /// 保留中のキーをすべて確定する(末尾の「n」を「ン」にするなど)。
    pub fn flush(&mut self) {
        self.resolve(true);
    }

    /// カーソルの前の1文字を消す。保留中のキーがあればそれを、なければカーソルの前のかなを消す。
    pub fn backspace(&mut self) {
        if self.pending.pop().is_none() && self.cursor > 0 {
            self.cursor -= 1;
            self.units.remove(self.cursor);
        }
    }

    /// カーソルをかな1つ分左へ動かす。保留中のキーは先に確定する。
    pub fn move_left(&mut self) {
        self.flush();
        self.cursor = self.cursor.saturating_sub(1);
    }

    /// カーソルをかな1つ分右へ動かす。保留中のキーは先に確定する。
    pub fn move_right(&mut self) {
        self.flush();
        self.cursor = (self.cursor + 1).min(self.units.len());
    }

    /// 表示用の読み([`Composer::reading`])の中のカーソルの位置(文字数)。
    /// 保留中の文字の後ろにある。
    pub fn cursor(&self) -> usize {
        let before: usize = self.units[..self.cursor]
            .iter()
            .map(|u| u.kana.chars().count())
            .sum();
        before + self.pending.len()
    }

    pub fn clear(&mut self) {
        self.units.clear();
        self.pending.clear();
        self.cursor = 0;
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty() && self.pending.is_empty()
    }

    /// 確定したかな(カーソルの位置に関係なく、読みの順)。保留中のキーは含まない。
    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// 表示用の読み。確定したかなに、保留中の文字をそのまま続ける。
    pub fn reading(&self) -> String {
        let (before, after) = self.units.split_at(self.cursor);
        let mut s: String = before.iter().map(|u| u.kana.as_str()).collect();
        s.extend(self.pending.iter().map(|p| p.ch));
        s.extend(after.iter().map(|u| u.kana.as_str()));
        s
    }

    /// 入力された生キー列の全体(「ローマ字のまま確定」、F10 変換に使う)。
    pub fn raw_keys(&self) -> String {
        let (before, after) = self.units.split_at(self.cursor);
        let mut s: String = before.iter().map(|u| u.keys.as_str()).collect();
        s.extend(self.pending.iter().map(|p| p.keys.as_str()));
        s.extend(after.iter().map(|u| u.keys.as_str()));
        s
    }

    /// かなをカーソルの位置に入れ、カーソルをその後ろへ動かす。
    fn insert_unit(&mut self, unit: Unit) {
        self.units.insert(self.cursor, unit);
        self.cursor += 1;
    }

    fn pending_str(&self, n: usize) -> String {
        self.pending[..n].iter().map(|p| p.ch).collect()
    }

    /// 保留中の列から、確定できるかなを取り出す。`flush` なら続きを待たない。
    fn resolve(&mut self, flush: bool) {
        while !self.pending.is_empty() {
            let all = self.pending_str(self.pending.len());
            if !flush && self.table.is_prefix(&all) {
                return;
            }
            // 規則に当たる最長の先頭部分を使う。
            let run = self.table.run(self.pending.len(), flush);
            let hit = (run..=self.pending.len()).rev().find_map(|n| {
                let input = self.pending_str(n);
                self.table.exact(&input).cloned().map(|r| (n, input, r))
            });
            match hit {
                Some((n, input, rule)) => self.apply(n, &input, &rule),
                None => {
                    // どの規則にも当たらない先頭の文字は、そのまま確定する。
                    for _ in 0..run {
                        let slot = self.pending.remove(0);
                        self.insert_unit(Unit {
                            kana: slot.ch.to_string(),
                            keys: slot.keys,
                        });
                    }
                }
            }
        }
    }

    /// 先頭 `n` 文字(`input`)に規則を当てる。
    fn apply(&mut self, n: usize, input: &str, rule: &Rule) {
        let consumed: Vec<Slot> = self.pending.drain(..n).collect();
        // 保留が入力の末尾と同じなら、その文字の生キーを保留側に残す(「kk」→「っ」+「k」)。
        let carried = if !rule.pending.is_empty() && input.ends_with(&rule.pending) {
            rule.pending.chars().count()
        } else {
            0
        };
        let split = consumed.len() - carried;
        let keys = consumed[..split].iter().map(|s| s.keys.as_str()).collect();
        let mut rest: Vec<Slot> = if carried > 0 {
            consumed[split..].to_vec()
        } else {
            rule.pending
                .chars()
                .map(|ch| Slot {
                    ch,
                    keys: String::new(),
                })
                .collect()
        };
        self.insert_unit(Unit {
            kana: rule.output.clone(),
            keys,
        });
        rest.append(&mut self.pending);
        self.pending = rest;
    }
}

#[cfg(test)]
mod tests;
