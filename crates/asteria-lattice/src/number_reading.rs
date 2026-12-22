//! 数字の表記が、読みのとおりの数かを確かめる。
//!
//! 生成の AI は、ごくまれに読みと違う数を書く(「じゅうごじ」→「16時」)。文字の間違いと違って、数の間違いは
//! 見ても気づきにくいので、読みの検査([`crate::matches_reading`])で落とす。

use std::collections::BTreeSet;

/// 読みの中の位置の集まり(そこまで読めた、という位置)。
type Ends = BTreeSet<usize>;

/// 一の位の読み。「ふつか」「ひとり」「さんぼん」の、数の部分だけ。
const ONES: [&[&str]; 10] = [
    &["ゼロ", "レイ", "マル", "オー"],
    &["イチ", "イッ", "ヒト", "ヒ", "ツイタ", "ツイ", "ワン"],
    &["ニ", "フタ", "フツ", "ツー", "トゥー", "セカンド"],
    &["サン", "ミッ", "ミ", "スリー"],
    &["ヨン", "ヨッ", "ヨ", "シ", "フォー"],
    &["ゴ", "イツ", "ファイブ"],
    &["ロク", "ロッ", "ムッ", "ムイ", "ム", "シックス"],
    &["ナナ", "シチ", "ナノ", "ナン", "セブン"],
    &["ハチ", "ハッ", "ヤッ", "ヨウ", "ヤ", "エイト"],
    &["キュウ", "キュー", "ク", "ココノ", "ナイン"],
];
/// 十・百・千・万の前に付く数の読み。
const TIMES: [&[&str]; 10] = [
    &[],
    &["イチ", "イッ"],
    &["ニ"],
    &["サン"],
    &["ヨン", "ヨ", "シ"],
    &["ゴ"],
    &["ロク", "ロッ"],
    &["ナナ", "シチ"],
    &["ハチ", "ハッ"],
    &["キュウ", "キュー", "ク"],
];
const TEN: &[&str] = &["ジュウ", "ジュッ", "ジッ", "ジュー"];
const HUNDRED: &[&str] = &["ヒャク", "ビャク", "ピャク", "ヒャッ", "ビャッ", "ピャッ"];
const THOUSAND: &[&str] = &["セン", "ゼン"];
/// 4 桁ごとの位。
const MYRIAD: [&[&str]; 5] = [&[], &["マン"], &["オク", "オッ"], &["チョウ"], &["ケイ"]];
/// まとめて読む数(和語と英語)。
const WHOLE: &[(&str, &[&str])] = &[
    ("10", &["トオ", "ト", "テン"]),
    ("20", &["ハツ", "ハタ", "トゥエンティ"]),
    ("30", &["ミソ", "サーティ"]),
    ("11", &["イレブン"]),
    ("12", &["トゥエルブ"]),
    ("13", &["サーティーン"]),
    ("14", &["フォーティーン"]),
    ("15", &["フィフティーン"]),
    ("16", &["シックスティーン"]),
    ("17", &["セブンティーン"]),
    ("18", &["エイティーン"]),
    ("19", &["ナインティーン"]),
    ("100", &["ハンドレッド"]),
];

fn step(reading: &[char], from: &Ends, words: &[&str]) -> Ends {
    let mut out = Ends::new();
    for &at in from {
        for w in words {
            let len = w.chars().count();
            if at + len <= reading.len() && w.chars().eq(reading[at..at + len].iter().copied()) {
                out.insert(at + len);
            }
        }
    }
    out
}

/// 4 桁までの数。`last` は一の位で終わる組(「ふつか」「ひとり」の読みを許す)。
fn group(reading: &[char], from: &Ends, digits: &[usize], last: bool) -> Ends {
    let mut at = from.clone();
    let n = digits.len();
    for (i, &d) in digits.iter().enumerate() {
        if d == 0 {
            continue;
        }
        let place = n - 1 - i;
        if place == 0 {
            at = step(reading, &at, if last { ONES[d] } else { TIMES[d] });
            continue;
        }
        let unit = [TEN, HUNDRED, THOUSAND][place - 1];
        let mut heads = step(reading, &at, TIMES[d]);
        if d == 1 {
            heads.extend(at.iter().copied());
        }
        at = step(reading, &heads, unit);
    }
    at
}

/// `digits`(0〜9 の並び)を、`reading` の `from` から読んだときに終わる位置の全部。
pub(crate) fn number_ends(reading: &[char], from: usize, digits: &str) -> Ends {
    let values: Vec<usize> = digits.bytes().map(|b| usize::from(b - b'0')).collect();
    let start = Ends::from([from]);
    let mut out = Ends::new();

    // 1 桁ずつ(「にーぜろにーろく」)。のばした読み(「にー」「にい」)も通す。
    let mut at = start.clone();
    for &d in &values {
        at = step(reading, &at, ONES[d]);
        let long = step(reading, &at, &["ー", "イ", "ウ"]);
        at.extend(long);
    }
    out.extend(at);

    // ふつうの読み(「にせんにじゅうろく」)。先頭の 0 は読まなくてよい(「9時05分」)。
    let first = values.iter().position(|&d| d != 0).unwrap_or(values.len());
    let natural = &values[first..];
    if !natural.is_empty() && natural.len() <= 4 * MYRIAD.len() {
        let mut at = start.clone();
        let mut rest = natural;
        while !rest.is_empty() {
            let myriad = (rest.len() - 1) / 4;
            let (head, tail) = rest.split_at(rest.len() - 4 * myriad);
            if head.iter().any(|&d| d != 0) {
                at = group(reading, &at, head, myriad == 0);
                if myriad > 0 {
                    at = step(reading, &at, MYRIAD[myriad]);
                }
            }
            rest = tail;
        }
        out.extend(at);
    }
    if let Some((_, words)) = WHOLE.iter().find(|(n, _)| *n == digits) {
        out.extend(step(reading, &start, words));
    }
    out
}

/// 漢数字 1 字を、`reading` の `from` から読んだときに終わる位置の全部。漢数字でなければ空。
/// 「二日酔い」のような語は辞書で通るので、ここでは数としての読みだけを通す。
pub(crate) fn kanji_digit_ends(reading: &[char], from: usize, c: char) -> Ends {
    let start = Ends::from([from]);
    match kanji_digit(c) {
        Some(d) => step(reading, &start, ONES[d]),
        None if c == '十' => {
            let mut out = step(reading, &start, TEN);
            out.extend(step(reading, &start, &["トオ", "ト", "ソ"]));
            out
        }
        None => Ends::new(),
    }
}

fn kanji_digit(c: char) -> Option<usize> {
    "〇一二三四五六七八九".chars().position(|k| k == c)
}

/// 算用数字(半角・全角)を 0〜9 の文字にする。
pub(crate) fn ascii_digit(c: char) -> Option<char> {
    match c {
        '0'..='9' => Some(c),
        '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32),
        _ => None,
    }
}

/// `chars` の `at` から始まる算用数字のまとまり(3 桁ごとの「,」を含む)。(数字だけの並び, 終わりの位置)。
pub(crate) fn digit_run(chars: &[char], at: usize) -> (String, usize) {
    let mut out = String::new();
    let mut end = at;
    while let Some(&c) = chars.get(end) {
        if let Some(d) = ascii_digit(c) {
            out.push(d);
            end += 1;
            continue;
        }
        let thousands = matches!(c, ',' | '，')
            && !out.is_empty()
            && (1..=3).all(|k| {
                chars
                    .get(end + k)
                    .is_some_and(|&c| ascii_digit(c).is_some())
            })
            && !chars
                .get(end + 4)
                .is_some_and(|&c| ascii_digit(c).is_some());
        if !thousands {
            break;
        }
        end += 1;
    }
    (out, end)
}

/// `chars` の `at` から始まる漢数字のまとまりの値。(値, 終わりの位置)。「二〇二六」のような並びも読む。
pub(crate) fn kanji_run(chars: &[char], at: usize) -> Option<(u64, usize)> {
    let len = chars[at..]
        .iter()
        .take_while(|&&c| kanji_digit(c).is_some() || "十百千万億兆".contains(c))
        .count();
    let run = &chars[at..at + len];
    if run.is_empty() || run.len() > 18 {
        return None;
    }
    if run.iter().all(|&c| kanji_digit(c).is_some()) {
        let value = run.iter().try_fold(0u64, |v, &c| {
            v.checked_mul(10)?.checked_add(kanji_digit(c)? as u64)
        })?;
        return Some((value, at + len));
    }
    // 「千五百」: 位の前に数がなければ 1。
    let (mut total, mut part, mut digit) = (0u64, 0u64, None::<u64>);
    for &c in run {
        if let Some(d) = kanji_digit(c) {
            if digit.replace(d as u64).is_some() {
                return None;
            }
            continue;
        }
        let small = match c {
            '十' => 10,
            '百' => 100,
            '千' => 1000,
            _ => 0,
        };
        if small > 0 {
            part += digit.take().unwrap_or(1) * small;
            continue;
        }
        let large = match c {
            '万' => 10_000,
            '億' => 100_000_000,
            _ => 1_000_000_000_000,
        };
        total += (part + digit.take().unwrap_or(0)).max(1) * large;
        part = 0;
    }
    Some((total + part + digit.unwrap_or(0), at + len))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reads(digits: &str, reading: &str) -> bool {
        let r: Vec<char> = reading.chars().collect();
        number_ends(&r, 0, digits).contains(&r.len())
    }

    #[test]
    fn numbers_are_read_as_written() {
        for (digits, readings) in [
            ("15", "ジュウゴ イチゴ イチゴー フィフティーン"),
            ("17", "ジュウナナ ジュウシチ"),
            ("40", "ヨンジュウ ヨンジュッ シジュウ"),
            ("300", "サンビャク"),
            ("800", "ハッピャク ハッピャッ"),
            ("1000", "セン イッセン"),
            ("3000", "サンゼン"),
            ("2026", "ニセンニジュウロク ニーゼロニーロク"),
            ("10000", "イチマン"),
            ("12000", "イチマンニセン"),
            ("150000000", "イチオクゴセンマン"),
            ("0", "ゼロ レイ"),
            ("05", "ゴ ゼロゴ"),
            ("1", "イチ イッ ヒト ツイタ"),
            ("20", "ニジュウ ハツ ハタ"),
            ("24", "ニジュウヨ ニジュウヨン ニジュウヨッ"),
            ("100", "ヒャク ヒャッ"),
        ] {
            for reading in readings.split(' ') {
                assert!(reads(digits, reading), "{digits} = {reading}");
            }
        }
        for (digits, reading) in [
            ("16", "ジュウゴ"),
            ("5", "ジュウゴ"),
            ("15", "ゴ"),
            ("300", "サンゼン"),
            ("1000", "イチマン"),
            ("20", "ニ"),
            ("2025", "ニセンニジュウロク"),
        ] {
            assert!(!reads(digits, reading), "{digits} != {reading}");
        }
    }

    #[test]
    fn runs_of_digits_and_kanji_numbers() {
        let chars = |s: &str| s.chars().collect::<Vec<_>>();
        assert_eq!(digit_run(&chars("1,200円"), 0), ("1200".into(), 5));
        assert_eq!(digit_run(&chars("１５時"), 0), ("15".into(), 2));
        assert_eq!(digit_run(&chars("1,2"), 0), ("1".into(), 1));
        assert_eq!(kanji_run(&chars("千五百円"), 0), Some((1500, 3)));
        assert_eq!(kanji_run(&chars("二〇二六年"), 0), Some((2026, 4)));
        assert_eq!(kanji_run(&chars("三億二千万"), 0), Some((320_000_000, 5)));
        assert_eq!(kanji_run(&chars("円"), 0), None);
    }
}
