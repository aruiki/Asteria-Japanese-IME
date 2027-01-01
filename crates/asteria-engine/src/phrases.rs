//! 決まり文句の、2 か所以上の打ち間違いを直した読み方(docs/adr/0132)。
//!
//! 打ったキーに 2 か所も手を入れると通り数が多すぎるので、[`crate::typo`] は 1 か所だけを試す。よく使う決まり文句に
//! かぎれば、打ったキーの中で少しだけ違う所を探すほうが早い。ここで作るのは「こう打つつもりだったかもしれない」という仮説だけで、
//! 直すかどうかは、1 か所の直しと同じ手順(打ち間違いの起こりやすさと、文としての自然さ)で決める。

use std::sync::OnceLock;

/// 決まり文句の読み(ひらがな)。1 行に 1 つ。
const PHRASES: &str = include_str!("set_phrases.txt");
/// 2 か所・3 か所の違いを許す、決まり文句のキーの数。短い言葉を何か所も変えると、別の言葉になる(「なっています」と「いってきます」)。
const LONG_ENOUGH: [usize; 2] = [12, 17];

/// 綴りの打ち分け。打った人がどちらで打つかは、打ったキーに出てくるほうとみなす。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Style {
    shi: bool,
    sha: bool,
    chi: bool,
    cha: bool,
    tsu: bool,
    fu: bool,
    ji: bool,
    ja: bool,
    /// 「ん」を、いつも n 2 つで打つ。
    nn: bool,
}

impl Style {
    fn of(typed: &str) -> Self {
        let any = |keys: &[&str]| keys.iter().any(|k| typed.contains(k));
        let nn = (typed.as_bytes().windows(3))
            .any(|w| w.starts_with(b"nn") && !b"aiueoyn".contains(&w[2]));
        Self {
            shi: any(&["shi"]),
            sha: any(&["sha", "shu", "sho"]),
            chi: any(&["chi"]),
            cha: any(&["cha", "chu", "cho"]),
            tsu: any(&["tsu"]),
            fu: any(&["fu"]),
            ji: any(&["ji"]),
            ja: any(&["ja", "ju", "jo"]),
            nn,
        }
    }

    /// 読み(ひらがな)を打つキー。一覧にない字があれば `None`。
    fn keys(self, reading: &str) -> Option<String> {
        let chars: Vec<char> = reading.chars().collect();
        let mut out = String::with_capacity(chars.len() * 3);
        let mut double = false;
        let mut i = 0;
        while let Some(&c) = chars.get(i) {
            let next = chars.get(i + 1).copied();
            i += 1;
            if c == 'っ' {
                double = true;
                continue;
            }
            if c == 'ん' {
                let vowel = next.map_or(true, |n| "あいうえおなにぬねのやゆよん".contains(n));
                out.push_str(if self.nn || vowel { "nn" } else { "n" });
                continue;
            }
            let from = out.len();
            match next.and_then(|n| "ゃゅょ".find(n)) {
                Some(small) => {
                    i += 1;
                    out.push_str(self.yoon(c)?);
                    out.push(['a', 'u', 'o'][small / 'ゃ'.len_utf8()]);
                }
                None if c == 'ふ' && next == Some('ぁ') => {
                    i += 1;
                    out.push_str("fa");
                }
                None => out.push_str(self.plain(c)?),
            }
            if std::mem::take(&mut double) {
                let first = out[from..].chars().next()?;
                out.insert(from, first);
            }
        }
        Some(out)
    }

    fn yoon(self, c: char) -> Option<&'static str> {
        Some(match c {
            'き' => "ky",
            'し' if self.sha => "sh",
            'し' => "sy",
            'ち' if self.cha => "ch",
            'ち' => "ty",
            'に' => "ny",
            'ひ' => "hy",
            'み' => "my",
            'り' => "ry",
            'ぎ' => "gy",
            'じ' if self.ja => "j",
            'じ' => "zy",
            'び' => "by",
            'ぴ' => "py",
            _ => return None,
        })
    }

    fn plain(self, c: char) -> Option<&'static str> {
        match c {
            'し' if self.shi => return Some("shi"),
            'ち' if self.chi => return Some("chi"),
            'つ' if self.tsu => return Some("tsu"),
            'ふ' if self.fu => return Some("fu"),
            'じ' if self.ji => return Some("ji"),
            _ => {}
        }
        const KEYS: [(&str, &str); 15] = [
            ("あいうえお", ""),
            ("かきくけこ", "k"),
            ("さしすせそ", "s"),
            ("たちつてと", "t"),
            ("なにぬねの", "n"),
            ("はひふへほ", "h"),
            ("まみむめも", "m"),
            ("らりるれろ", "r"),
            ("がぎぐげご", "g"),
            ("ざじずぜぞ", "z"),
            ("だぢづでど", "d"),
            ("ばびぶべぼ", "b"),
            ("ぱぴぷぺぽ", "p"),
            ("や　ゆ　よ", "y"),
            ("わ　　　を", "w"),
        ];
        static TABLE: OnceLock<std::collections::HashMap<char, String>> = OnceLock::new();
        let table = TABLE.get_or_init(|| {
            (KEYS.iter())
                .flat_map(|(kana, head)| {
                    (kana.chars().zip("aiueo".chars())).map(move |(c, v)| (c, format!("{head}{v}")))
                })
                .chain([('ー', "-".to_owned())])
                .collect()
        });
        table.get(&c).map(String::as_str)
    }
}

/// 打ったキー `typed` の中で、決まり文句と 2〜3 か所だけ違う所を、そのとおりに直したキーの並び。1 か所の違いは、ほかで
/// 試しているので入れない。
///
/// 同じ所が、ほかの決まり文句にもっと近ければ入れない(正しく打った「よろしくおねがいします」から「よろしくおねがいいたします」を
/// 作らない)。
pub fn repaired(typed: &str) -> Vec<String> {
    let style = Style::of(typed);
    let mut near = Vec::new();
    for phrase in PHRASES.lines() {
        let Some(keys) = style.keys(phrase.trim()) else {
            continue;
        };
        let limit = 1 + LONG_ENOUGH.iter().filter(|&&n| keys.len() >= n).count();
        if typed.len() + limit < keys.len() {
            continue;
        }
        if let Some((edits, from, to)) = nearest(typed.as_bytes(), keys.as_bytes(), limit) {
            near.push((edits, from, to, keys));
        }
    }
    let better = |edits: usize, from: usize, to: usize| {
        (near.iter()).any(|&(e, f, t, _)| e < edits && f <= from && to <= t)
    };
    let mut out: Vec<String> = (near.iter())
        .filter(|&&(edits, from, to, _)| edits >= 2 && !better(edits, from, to))
        .map(|(_, from, to, keys)| format!("{}{keys}{}", &typed[..*from], &typed[*to..]))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// `text` のうち `want` にいちばん近い所(違いの数, 始まり, 終わり)。違いが `limit` を超えれば `None`。隣どうしの入れ替えは 1 か所と
/// 数える。同じ数なら、`want` と同じ長さに近いもの。
fn nearest(text: &[u8], want: &[u8], limit: usize) -> Option<(usize, usize, usize)> {
    // `row[j]` は、`want` の先頭 i 個を `text` の j 個目で終わる所に合わせたときの(違いの数, 始まり)。
    let n = text.len();
    let mut before: Vec<(usize, usize)> = Vec::new();
    let mut row: Vec<(usize, usize)> = (0..=n).map(|j| (0, j)).collect();
    for (i, &w) in want.iter().enumerate() {
        let mut next = Vec::with_capacity(n + 1);
        next.push((i + 1, 0));
        for j in 1..=n {
            let same = usize::from(text[j - 1] != w);
            let mut best = (row[j - 1].0 + same, row[j - 1].1);
            for (cost, from) in [row[j], next[j - 1]] {
                if cost + 1 < best.0 {
                    best = (cost + 1, from);
                }
            }
            if i > 0 && j > 1 && text[j - 1] == want[i - 1] && text[j - 2] == w && same == 1 {
                let (cost, from) = before[j - 2];
                if cost + 1 < best.0 {
                    best = (cost + 1, from);
                }
            }
            next.push(best);
        }
        if next.iter().all(|(cost, _)| *cost > limit) {
            return None;
        }
        before = std::mem::replace(&mut row, next);
    }
    (row.into_iter().enumerate())
        .filter(|(_, (cost, _))| *cost <= limit)
        .min_by_key(|(to, (cost, from))| (*cost, (to - from).abs_diff(want.len())))
        .map(|(to, (cost, from))| (cost, from, to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TypoFixer;

    /// 一覧の読みは、どの打ち方でも、打てば元の読みになる。
    #[test]
    fn every_phrase_can_be_typed() {
        let fixer = TypoFixer::default();
        for typed in ["", "shishachichatsufujijannk"] {
            let style = Style::of(typed);
            for phrase in PHRASES.lines() {
                let keys = style
                    .keys(phrase)
                    .unwrap_or_else(|| panic!("打てない: {phrase}"));
                let reading = fixer.reading_of(&keys).unwrap_or_default();
                assert_eq!(
                    asteria_common::kana::kata_to_hira(&reading),
                    phrase,
                    "{keys}"
                );
            }
        }
    }

    #[test]
    fn mistakes_in_set_phrases_are_found() {
        for (typed, want) in [
            // 2 か所と 3 か所。
            ("yorosijuonegaisimsu", "yorosikuonegaisimasu"),
            ("yoroshikuonrgaishimsau", "yoroshikuonegaishimasu"),
            ("osewaninatteprimsu", "osewaninatteorimasu"),
            // 文の途中と、後ろに続きのあるもの。
            (
                "asitahaurkagaimasu.yorisikuonegasimasu.",
                "asitahaurkagaimasu.yorosikuonegaisimasu.",
            ),
        ] {
            assert!(repaired(typed).contains(&want.to_owned()), "{typed}");
        }
    }

    #[test]
    fn other_keys_are_left_alone() {
        for typed in [
            "",
            "kyouhaiitenkidesune",
            "yorosikuonegaisimasu",
            "raishuunokaigihasanzikaradesu",
        ] {
            assert_eq!(repaired(typed), Vec::<String>::new(), "{typed}");
        }
    }
}
