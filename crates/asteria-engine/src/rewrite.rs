//! 今の文を土台に、読みを直した所のまわりだけを変換し直す(打ち間違いの直し)。
//!
//! 前は、直した読みの全体を辞書で変換していた。AI が選んだほかの所の漢字まで辞書の 1 位に戻るので、長い文では、直した所は
//! 合っているのに関係のない漢字で今の文に負けていた(2026-12-23)。

use std::collections::HashSet;

use asteria_dict::Dictionary;
use asteria_lattice::{generate_multi_boundary_sentences, Config, Lattice};

/// 直した所から、変換し直す所の端までの読みの文字数(少なくとも)。打ち間違いのまわりは、今の文でも語の区切りが崩れている。
const MARGIN: usize = 6;
/// 変換し直した所の後ろで、AI に読ませる文字数。そこから先は今の文と同じなので、読ませても差はほとんど変わらない。
const TAIL: usize = 12;
/// 変換し直す所の中で、今の文と同じ語を選びやすくする分(Mozc のコスト。500 で自然対数の 1)。
const KEEP_BONUS: i32 = 750;

/// 直した文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rewrite {
    pub surface: String,
    /// 変換し直した所のコスト(同じ読みの中で比べる)。
    pub cost: i64,
    /// 終わりのうち、今の文と同じで、比べるときに AI に読ませなくてよい所の長さ(バイト)。
    pub rest: usize,
}

/// 今の文の 1 語。読みの位置は文字、表記の位置はバイト。
struct Word {
    start: usize,
    end: usize,
    from: usize,
    to: usize,
}

/// 今の文と、その読みとの対応。
pub(crate) struct Base<'a> {
    reading: Vec<char>,
    surface: &'a str,
    words: Vec<Word>,
}

impl<'a> Base<'a> {
    /// 読みが `reading` の文 `surface` を語に分ける。分けられないとき(辞書にない漢字の語がある・読みが違う)は `None`。
    pub fn new(dict: &Dictionary, reading: &str, surface: &'a str) -> Option<Self> {
        // Mozc は残った子音と、その後ろの「−」を全角で渡し、文の側は半角のことがあるので、半角にそろえて比べる。
        let reading = narrow(reading);
        let mut lattice = Lattice::new(Config::default());
        lattice.set_reading(dict, &reading);
        let spelled = narrow(surface);
        let (path, _) = lattice.spelled(dict, &spelled)?;
        // そろえた文と元の文は、文字の数が同じ。
        let mut at = surface.char_indices().map(|(at, _)| at);
        let mut from = at.next()?;
        let mut words = Vec::with_capacity(path.len());
        for n in path {
            let to = at
                .nth(n.surface.chars().count() - 1)
                .unwrap_or(surface.len());
            words.push(Word {
                start: n.start,
                end: n.end,
                from,
                to,
            });
            from = to;
        }
        Some(Self {
            reading: reading.chars().collect(),
            surface,
            words,
        })
    }

    /// 読みを `fixed` に直した文を、良い順に多くても `n` 件。
    pub fn rewrite(&self, dict: &Dictionary, fixed: &str, n: usize) -> Vec<Rewrite> {
        let fixed: Vec<char> = fixed.chars().collect();
        let len = self.reading.len();
        let (prefix, suffix) = common_ends(&self.reading, &fixed);

        // 直した所から離れた語は残す。
        let left = prefix.saturating_sub(MARGIN);
        let right = len - suffix + MARGIN;
        let head = self.words.partition_point(|w| w.end <= left);
        let tail = self.words.partition_point(|w| w.start < right);
        let (start, from) = match self.words[..head].last() {
            Some(w) => (w.end, w.to),
            None => (0, 0),
        };
        let (end, to) = match self.words.get(tail) {
            Some(w) => (w.start, w.from),
            None => (len, self.surface.len()),
        };

        // 変換し直す所の中でも、直した所にかからない語は、今の文のものを選びやすくする。
        // 直した所より後ろの語は、読みの長さが変わった分だけずれる。
        let moved = |at: usize| at + fixed.len() - len;
        let mut kept: HashSet<(usize, usize, &str)> = HashSet::new();
        for w in &self.words[head..tail] {
            let (s, e) = if w.end <= prefix {
                (w.start, w.end)
            } else if w.start >= len - suffix {
                (moved(w.start), moved(w.end))
            } else {
                continue;
            };
            kept.insert((s - start, e - start, &self.surface[w.from..w.to]));
        }
        let middle: String = fixed[start..moved(end)].iter().collect();
        let mut lattice = Lattice::new(Config::default());
        lattice.set_reading(dict, &middle);
        lattice.favor(dict, |n| {
            if kept.contains(&(n.start, n.end, n.surface.as_str())) {
                KEEP_BONUS
            } else {
                0
            }
        });

        let (before, after) = (&self.surface[..from], &self.surface[to..]);
        let rest = after
            .char_indices()
            .nth(TAIL)
            .map_or(0, |(at, _)| after.len() - at);
        lattice
            .n_best(dict, n)
            .iter()
            .map(|c| Rewrite {
                surface: [before, &c.surface(), after].concat(),
                cost: c.cost,
                rest,
            })
            .collect()
    }
}

/// 読みの全体を辞書で変換した文を、良い順に多くても `n` 件(今の文を語に分けられないとき)。
pub(crate) fn convert(dict: &Dictionary, reading: &str, n: usize) -> Vec<Rewrite> {
    let mut lattice = Lattice::new(Config::default());
    lattice.set_reading(dict, reading);
    generate_multi_boundary_sentences(&lattice, dict, n)
        .iter()
        .map(|s| Rewrite {
            surface: s.surface(),
            cost: s.cost,
            rest: 0,
        })
        .collect()
}

/// 2 つの読みの、共通の頭と終わりの文字数。重ならないように、頭を先に取る。
pub(crate) fn common_ends(a: &[char], b: &[char]) -> (usize, usize) {
    let same = |p: &(&char, &char)| p.0 == p.1;
    let prefix = a.iter().zip(b).take_while(same).count();
    let suffix = (a.iter().rev())
        .zip(b.iter().rev())
        .take(a.len().min(b.len()) - prefix)
        .take_while(same)
        .count();
    (prefix, suffix)
}

/// 全角の英字と「−」を半角にする。文字の数は変わらない。
fn narrow(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'Ａ'..='Ｚ' | 'ａ'..='ｚ' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '−' | '－' => '-',
            _ => c,
        })
        .collect()
}
