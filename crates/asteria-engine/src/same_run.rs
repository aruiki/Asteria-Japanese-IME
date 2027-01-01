//! 同じ読みの名詞が続く文(「きしゃのきしゃがきしゃできしゃした」)と、「する」の付かない名詞に「する」を付けた文を直す。
//!
//! 文を作る AI も選ぶ AI も、同じ語をもう一度使う文を高く見るので、「記者の記者が記者で記者した」が 1 番目になる。点の差で
//! 線を引くと、人が同じ語を 2 回書いた文が先に壊れる(docs/verification/same-reading-twice-20261226.md)。そこで、人がまず
//! 書かない形だけを直す。
//!
//! - 同じ読みの名詞が、助詞だけをはさんで 3 つ以上続くのに、同じ語が 2 回以上ある。→ どれも違う語にする。5 つ以上なら、
//!   離れた所の 1 組だけは同じでもよい(貴社の記者が汽車で貴社に帰社した)。
//! - 同じ動詞を「〜して〜した」と重ねている(公開して公開した)。→ 違う語にする(公開して後悔した)。人の文では、53 万文に 1 つだけだった。
//! - 「する」の付かない名詞に「する」が付いている(記者した)。→ 「する」の付く名詞にする(帰社した)。
//!
//! どの語を当てるかは AI に任せる。形に合う文だけを並べ、その中で AI がいちばん高く見る文を選ぶ。
//!
//! 決め方と数字は docs/verification/same-reading-run-20261231.md。

use std::collections::HashSet;

use asteria_dict::Dictionary;
use asteria_lattice::align_reading;

use crate::knobs;

/// 直しをするか(ASTERIA_ENGINE_SAME_RUN=1 / 0 で上書き)。
pub fn enabled() -> bool {
    crate::effort::switch("ASTERIA_ENGINE_SAME_RUN", crate::effort::FAST)
}

/// 「する」だけを直すとき、AI の点がこれより下がるなら直さない(自然対数)。
pub fn suru_margin() -> f64 {
    knobs::number("ASTERIA_ENGINE_SAME_RUN_SURU", 4.0)
}

/// 「する」の付く名詞と、ふつうの名詞の品詞(Mozc の id.def)。
const SURU_NOUNS: std::ops::RangeInclusive<u16> = 1841..=1849;
const PLAIN_NOUNS: std::ops::RangeInclusive<u16> = 1851..=1860;
/// 場所ごとに試す語の数(よく使う順)。
const PER_PLACE: usize = 8;
/// いちばんよく使う語より、これ以上まれな語は試さない(辞書のコスト。1151 で 10 倍)。
const RARE: i32 = 2800;
/// 並べる文の数の上限。
const TEXTS: usize = 48;
/// 同じ語が 1 組あってもよい、名詞の数。
const PAIR_FROM: usize = 5;
/// 続いていると見る、間のかなの数の上限(「の」「には」)。
const BETWEEN: usize = 3;

/// 同じ読みの名詞の 1 つ。
#[derive(Debug, Clone)]
struct Noun {
    text: String,
    cost: i32,
    suru: bool,
}

/// 直す文。
pub struct Fix {
    /// 形に合う文(よく使う語の順)。
    pub texts: Vec<String>,
    /// 同じ読みの名詞の並びか。そうでなければ「する」だけの直し。
    pub run: bool,
}

fn is_kanji(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c) || c == '々'
}

fn is_hiragana(c: char) -> bool {
    ('\u{3041}'..='\u{3096}').contains(&c)
}

/// 漢字 2 字以上の語か。1 字の語は、熟語の字や接辞のことが多いので見ない。
fn is_compound(text: &str) -> bool {
    text.chars().count() >= 2 && text.chars().all(is_kanji)
}

/// 読み `reading` の名詞(よく使う順)。
fn nouns(dict: &Dictionary, reading: &str) -> Vec<Noun> {
    let mut found: Vec<Noun> = Vec::new();
    for e in dict.lookup(reading).iter().flat_map(|n| n.entries()) {
        let suru = SURU_NOUNS.contains(&e.lid);
        if !(suru || PLAIN_NOUNS.contains(&e.lid)) || !is_compound(&e.surface) {
            continue;
        }
        let cost = i32::from(e.cost);
        match found.iter_mut().find(|n| n.text == e.surface) {
            Some(n) => {
                n.cost = n.cost.min(cost);
                n.suru |= suru;
            }
            None => found.push(Noun {
                text: e.surface.into_owned(),
                cost,
                suru,
            }),
        }
    }
    found.sort_by_key(|n| n.cost);
    let limit = found.first().map_or(0, |n| n.cost + RARE);
    found.retain(|n| n.cost <= limit);
    found
}

/// 後ろの文字が「する」の活用か。「し」だけでは「資料し…」のような語の頭と区別できないので、次の字まで見る。
fn starts_with_suru(rest: &str) -> bool {
    [
        "した", "して", "しま", "しな", "しよ", "する", "すれ", "され", "させ", "せず",
    ]
    .iter()
    .any(|s| rest.starts_with(s))
}

/// 名詞の前で文の区切りが付くか。「いい身体してた」のように、前の語が名詞にかかるときは、「を」を省いた言い方なので直さない。
fn stands_alone(before: &str) -> bool {
    before
        .chars()
        .next_back()
        .map_or(true, |c| "がはをにでもへと、。，．！？」".contains(c))
}

/// 文の中の名詞。
struct Place {
    /// 文の中の場所(バイト)。
    at: std::ops::Range<usize>,
    reading: String,
    /// 後ろに「する」が付くか。
    suru: bool,
}

/// 読み `reading`(カタカナ)の文 `surface` に直す所があれば、形に合う文を返す。`left` はカーソルの前の文。
pub fn find(dict: &Dictionary, reading: &str, surface: &str, left: &str) -> Option<Fix> {
    // ほとんどの文はここで終わる。漢字 2 字以上の語が 1 つもなければ、分けるまでもない。
    let chars: Vec<char> = surface.chars().collect();
    if !chars.windows(2).any(|w| is_kanji(w[0]) && is_kanji(w[1])) {
        return None;
    }
    let repeated = {
        let mut seen = HashSet::new();
        chars
            .iter()
            .filter(|c| is_kanji(**c))
            .any(|c| !seen.insert(*c))
    };
    let suru = surface
        .char_indices()
        .any(|(i, c)| is_kanji(c) && starts_with_suru(&surface[i + c.len_utf8()..]));
    if !repeated && !suru {
        return None;
    }

    let r: Vec<char> = reading.chars().collect();
    let bytes: Vec<usize> = surface
        .char_indices()
        .map(|(i, _)| i)
        .chain([surface.len()])
        .collect();
    let places: Vec<Place> = align_reading(dict, reading, surface)?
        .iter()
        .filter_map(|w| {
            let at = bytes[w.text.start]..bytes[w.text.end];
            (w.entry.is_some() && is_compound(&surface[at.clone()])).then(|| Place {
                suru: starts_with_suru(&surface[at.end..]),
                reading: r[w.reading.clone()].iter().collect(),
                at,
            })
        })
        .collect();

    if repeated {
        if let Some(run) = longest_run(&places, surface).or_else(|| done_twice(&places, surface)) {
            let texts = all_different(dict, surface, &places[run]);
            if !texts.is_empty() {
                return Some(Fix { texts, run: true });
            }
        }
    }
    let place = places.iter().find(|p| {
        let before = &surface[..p.at.start];
        let before = if before.is_empty() { left } else { before };
        p.suru && stands_alone(before)
    })?;
    let nouns = nouns(dict, &place.reading);
    let now = nouns.iter().find(|n| n.text == surface[place.at.clone()])?;
    if now.suru {
        return None;
    }
    let texts: Vec<String> = nouns
        .iter()
        .filter(|n| n.suru)
        .take(PER_PLACE)
        .map(|n| rewrite(surface, &[(place, n.text.as_str())]))
        .collect();
    (!texts.is_empty()).then_some(Fix { texts, run: false })
}

/// 同じ読みの名詞が、助詞だけをはさんで 3 つ以上続き、その中に同じ語が 2 回以上ある所。
fn longest_run(places: &[Place], surface: &str) -> Option<std::ops::Range<usize>> {
    let between = |i: usize| &surface[places[i].at.end..places[i + 1].at.start];
    let joined = |i: usize| {
        let kana = between(i);
        places[i].reading == places[i + 1].reading
            && !kana.is_empty()
            && kana.chars().count() <= BETWEEN
            && kana.chars().all(is_hiragana)
    };
    let mut from = 0;
    let mut best: Option<std::ops::Range<usize>> = None;
    for to in 1..=places.len() {
        if to < places.len() && joined(to - 1) {
            continue;
        }
        if to - from >= 3 && best.as_ref().map_or(true, |b| to - from > b.len()) {
            best = Some(from..to);
        }
        from = to;
    }
    let run = best?;
    let texts: Vec<&str> = places[run.clone()]
        .iter()
        .map(|p| &surface[p.at.clone()])
        .collect();
    let kinds: HashSet<&&str> = texts.iter().collect();
    // 「基礎の基礎の基礎」は、強めるために同じ語を重ねる言い方。
    let stressed = kinds.len() == 1 && (run.start..run.end - 1).all(|i| between(i) == "の");
    let allowed = usize::from(run.len() >= PAIR_FROM && texts.windows(2).all(|w| w[0] != w[1]));
    (kinds.len() + allowed < texts.len() && !stressed).then_some(run)
}

/// 同じ動詞を「〜して〜した」と重ねた所。「回転して回転して」のように続ける言い方は見ない。
fn done_twice(places: &[Place], surface: &str) -> Option<std::ops::Range<usize>> {
    let same = |a: &Place, b: &Place| surface[a.at.clone()] == surface[b.at.clone()];
    (1..places.len())
        .find(|&i| {
            let (first, second) = (&places[i - 1], &places[i]);
            let between = &surface[first.at.end..second.at.start];
            second.suru
                && same(first, second)
                && first.reading == second.reading
                && matches!(between, "して" | "して、")
                && !surface[second.at.end..].starts_with("して")
                && !(i >= 2 && same(&places[i - 2], first))
        })
        .map(|i| i - 1..i + 1)
}

/// `words` の次に `next` を置いてよいか。`pair` なら、離れた所の 1 組だけは同じ語でもよい。
fn may_follow(words: &[&Noun], next: &Noun, pair: bool) -> bool {
    let same = |a: &Noun, b: &Noun| a.text == b.text;
    if !words.iter().any(|w| same(w, next)) {
        return true;
    }
    let paired = words
        .iter()
        .enumerate()
        .any(|(i, w)| words[..i].iter().any(|v| same(v, w)));
    pair && !paired && !words.last().is_some_and(|w| same(w, next))
}

/// `places` をどれも違う語にした文(よく使う語の順)。「する」の付く所には、「する」の付く名詞だけを当てる。
fn all_different(dict: &Dictionary, surface: &str, places: &[Place]) -> Vec<String> {
    let nouns = nouns(dict, &places[0].reading);
    let pair = places.len() >= PAIR_FROM;
    let mut chosen: Vec<(i32, Vec<&Noun>)> = vec![(0, Vec::new())];
    for place in places {
        let fitting: Vec<&Noun> = nouns
            .iter()
            .filter(|n| n.suru || !place.suru)
            .take(PER_PLACE)
            .collect();
        chosen = chosen
            .iter()
            .flat_map(|(cost, words)| {
                fitting
                    .iter()
                    .filter(|n| may_follow(words, n, pair))
                    .map(move |n| {
                        let mut words = words.clone();
                        words.push(n);
                        (cost + n.cost, words)
                    })
            })
            .collect();
        chosen.sort_by_key(|(cost, _)| *cost);
        chosen.truncate(TEXTS * 8);
    }
    chosen
        .iter()
        .take(TEXTS)
        .map(|(_, words)| {
            let swaps: Vec<(&Place, &str)> = places
                .iter()
                .zip(words)
                .map(|(p, n)| (p, n.text.as_str()))
                .collect();
            rewrite(surface, &swaps)
        })
        .collect()
}

/// `surface` の場所を、それぞれの語に替える。場所は前から並んでいる。
fn rewrite(surface: &str, swaps: &[(&Place, &str)]) -> String {
    let mut out = String::with_capacity(surface.len());
    let mut at = 0;
    for (place, text) in swaps {
        out.push_str(&surface[at..place.at.start]);
        out.push_str(text);
        at = place.at.end;
    }
    out + &surface[at..]
}
