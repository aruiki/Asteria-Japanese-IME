//! 数の書き方。助数詞の付く数を、人がふだん書くとおり算用数字にする(三日 → 3日、十九世紀 → 19世紀)。
//!
//! 横書きの文では、助数詞の付く数のほとんどが算用数字で書かれている(3日 96%、3年 96%、3階 92%)。例外は「一人」「一番」
//! 「一度」「一部」のように言葉になったものと、熟語・ことわざ。GPU のある PC の AI は漢数字を好み、選んだ漢数字のうち
//! 3 以上のものは、人の文ではほぼ全部が算用数字だった。数え方と割合は docs/verification/ajimee-v2-20270101.md。
//!
//! 前の文が漢数字で書かれているとき(縦書きの小説など)は、合わせて漢数字のままにする。漢数字の文は 2 番目に残る。

use std::ops::Range;

use asteria_dict::Dictionary;
use asteria_lattice::{align_reading, matches_reading, AlignedWord};

/// 助数詞と、算用数字にする一番小さい数。それより小さい数は、隣の数と続いているとき(一年三組)だけそろえる。
/// 「一日」「一本」「二人」「二つ」は、どちらの書き方も多いので AI の選んだとおりにする。載せていないもの(歩・品・国・条・段・次・
/// 軒・流・拍など)は、漢字で書く方が多いか、地名や言葉の一部になりやすい。
#[rustfmt::skip]
const COUNTERS: &[(u64, &[&str])] = &[
    (1, &[
        "世紀", "時間", "分間", "秒間", "年生", "か月", "ヶ月", "カ月", "ヵ月", "ケ月", "か月間",
        "ヶ月間", "カ月間", "月", "分", "秒", "歳", "名", "位", "階", "級", "号", "号室", "丁目",
        "番地", "年", "年間", "年前", "年後", "年目", "年ぶり", "年度", "年連続", "週間", "週間前",
        "週間後", "週目", "回", "回目", "回戦", "日目", "個", "台", "勝", "セット", "パック",
        "ケース", "箱", "チーム", "ポイント", "ステップ", "インチ", "ドル", "キロ", "メートル",
        "センチ", "ミリ", "グラム", "リットル", "パーセント", "ページ",
    ]),
    (2, &[
        "円", "日", "日間", "日前", "日後", "営業日", "時", "週", "本", "本目", "枚", "件", "冊", "匹",
        "頭", "杯", "泊", "社", "店", "店舗", "話", "章", "巻", "点", "得点", "割", "倍", "種",
        "種類", "色", "選", "か国", "ヶ国", "カ国", "か所", "ヶ所", "カ所", "箇所", "曲", "着",
        "期", "学期", "校", "組", "試合", "連休", "連勝", "連敗", "連覇", "連続", "周", "周目",
        "周年", "票", "桁", "段階", "作品", "畳", "食", "席", "足", "両", "文字", "機", "戦", "敗",
        "節", "列", "行", "版", "問", "項目", "弾", "坪", "口", "隻", "基", "部屋", "世代", "粒",
        "錠", "タイプ", "パターン", "シーズン", "ゴール",
    ]),
    (3, &[
        "番", "番目", "人", "人目", "人組", "つ", "つ目", "つめ",
    ]),
    (4, &[
        "度",
    ]),
    (10, &[
        "代", "部",
    ]),
];

/// 「第」の付く数(第三回 → 第3回)。「第三者」「第一歩」「第二次」「第一部」は漢字で書く方が多い。
#[rustfmt::skip]
const ORDINALS: &[(u64, &[&str])] = &[
    (1, &[
        "回", "回目", "話", "位", "巻", "版", "節", "条", "週", "日曜", "土曜", "月曜", "火曜",
        "水曜", "木曜", "金曜", "四半期", "類", "シーズン", "ステージ",
    ]),
    (2, &[
        "号", "弾", "期", "項", "戦", "番", "作", "楽章", "試合", "世代", "代",
    ]),
    (3, &[
        "章", "部", "師団", "旅団", "連隊", "大隊", "中隊", "小隊", "軍団", "艦隊", "歩兵師団",
        "歩兵旅団", "歩兵連隊", "歩兵大隊", "海兵師団", "海兵連隊", "海兵大隊", "戦車師団",
        "戦車連隊", "戦車大隊", "騎兵連隊", "砲兵連隊", "機甲師団", "装甲師団", "空挺師団",
        "飛行師団", "飛行隊", "航空隊", "航空団",
    ]),
];

/// 決まった言い回し。ここに出てくる数は漢数字のまま。
const SET_PHRASES: &[&str] = &[
    "石の上にも三年",
    "桃栗三年",
    "柿八年",
    "三人寄れば",
    "七人の侍",
    "三本の矢",
    "七つの海",
    "七つの子",
    "百年の計",
    "百年の恋",
    "百年目",
    "百も承知",
];

/// 辞書の語の中で、数の前後に付くもの。長いものから見る。
const AROUND: &[&str] = &[
    "午前", "午後", "高校", "中学", "小学", "大学", "以内", "以上", "以下", "以降", "未満", "ごろ",
    "ころ", "付け", "ぶり", "約", "毎", "翌", "末", "頃", "前", "後", "目", "半", "間", "中", "付",
    "制", "度", "台", "生", "第",
];

const DIGITS: &str = "〇一二三四五六七八九";
const SMALL: [(char, u64); 3] = [('十', 10), ('百', 100), ('千', 1000)];

fn is_kanji_number(c: char) -> bool {
    DIGITS.contains(c) || "十百千万億".contains(c)
}

/// 「4 桁まで」の漢数字の値。「二三」「十十」のような、数でない並びは `None`。
fn small_value(run: &[char]) -> Option<u64> {
    let (mut total, mut digit, mut last) = (0, None, 10_000);
    for &c in run {
        if let Some(d) = DIGITS.chars().position(|k| k == c) {
            if d == 0 || digit.replace(d as u64).is_some() {
                return None;
            }
        } else {
            let unit = SMALL.iter().find(|(k, _)| *k == c)?.1;
            if unit >= last {
                return None;
            }
            total += digit.take().unwrap_or(1) * unit;
            last = unit;
        }
    }
    let value = total + digit.unwrap_or(0);
    (value > 0).then_some(value)
}

/// 漢数字の並びを算用数字にする。(値, 書き方)。万と億は漢字のまま残す(二万五千 → 2万5000)。
fn arabic(run: &[char]) -> Option<(u64, String)> {
    let (mut value, mut text, mut rest) = (0, String::new(), run);
    for (unit, size) in [('億', 100_000_000), ('万', 10_000)] {
        if let Some(at) = rest.iter().position(|c| *c == unit) {
            let head = small_value(&rest[..at])?;
            value += head * size;
            text.push_str(&format!("{head}{unit}"));
            rest = &rest[at + 1..];
        }
    }
    if !rest.is_empty() {
        let tail = small_value(rest)?;
        value += tail;
        text.push_str(&tail.to_string());
    }
    (value > 0).then_some((value, text))
}

/// 「数 + 助数詞」1 つ。
struct Counted {
    counter: &'static str,
    /// 数の場所(文字)。
    number: Range<usize>,
    /// 助数詞の終わり。
    end: usize,
    digits: String,
    /// 算用数字で書くのがふつうか。`false` なら、隣にそういう数があるときだけそろえる。
    usual: bool,
    /// 「一日の」「一日に」。文のどこかに算用数字があれば、そろえる。
    a_day: bool,
}

/// `rest` の先頭に来る助数詞のうち、いちばん長いもの(「年間」を「年」と読まない)。(助数詞, 算用数字にする一番小さい数)。
fn counter_of(table: &[(u64, &[&'static str])], rest: &[char]) -> Option<(&'static str, u64)> {
    table
        .iter()
        .flat_map(|(least, names)| names.iter().map(move |name| (*name, *least)))
        .filter(|(name, _)| starts_with(rest, name))
        .max_by_key(|(name, _)| name.len())
}

fn starts_with(chars: &[char], word: &str) -> bool {
    let mut at = chars.iter();
    word.chars().all(|c| at.next() == Some(&c))
}

fn number_len(chars: &[char]) -> usize {
    chars.iter().take_while(|c| is_kanji_number(**c)).count()
}

/// 辞書の語(高校三年生・午後三時・四月末)の、数のほかの部分が、数を言葉の一部にしないものだけか。
/// 「三日月」「三日坊主」「四日市」の残りは、ここを通らない。
fn only_around_numbers(mut rest: &[char]) -> bool {
    while !rest.is_empty() {
        let number = number_len(rest);
        let skip = if number > 0 {
            counter_of(COUNTERS, &rest[number..]).map(|(name, _)| number + name.chars().count())
        } else {
            AROUND
                .iter()
                .find(|w| starts_with(rest, w))
                .map(|w| w.chars().count())
        };
        let Some(skip) = skip else {
            return false;
        };
        rest = &rest[skip..];
    }
    true
}

/// `at` から始まる「数 + 助数詞」。語の一部でなく、読みが合うものだけ。
fn counted(
    dict: &Dictionary,
    reading: &[char],
    chars: &[char],
    words: &[AlignedWord],
    at: usize,
) -> Option<Counted> {
    let len = number_len(&chars[at..]);
    let (value, digits) = arabic(&chars[at..at + len])?;
    let table = if at > 0 && chars[at - 1] == '第' {
        ORDINALS
    } else {
        COUNTERS
    };
    let (counter, least) = counter_of(table, &chars[at + len..])?;
    let end = at + len + counter.chars().count();
    // 「三番街」「十番館」は場所の名前。
    if counter == "番" && chars.get(end).is_some_and(|c| "街館町".contains(*c)) {
        return None;
    }
    // 「一年中」「一日中」は「ずっと」の意味。
    if value == 1 && chars.get(end) == Some(&'中') {
        return None;
    }
    let first = words.iter().find(|w| w.text.contains(&at))?;
    let last = words.iter().find(|w| w.text.contains(&(end - 1)))?;
    let (before, after) = (
        &chars[first.text.start..at],
        &chars[end.min(last.text.end)..last.text.end],
    );
    if !only_around_numbers(before) || !only_around_numbers(after) {
        return None;
    }
    let read: String = reading[first.reading.start..last.reading.end]
        .iter()
        .collect();
    let counts = match counter {
        // 十分(ジュウブン)・三分の一・五分咲き、一月(ヒトツキ)は、数え方が違う。
        "分" => read.contains("フン") || read.contains("プン"),
        "月" => read.contains("ガツ"),
        "代" => read.contains("ダイ"),
        "色" => read.contains("ショク"),
        _ => true,
    };
    let (before, after): (String, String) = (before.iter().collect(), after.iter().collect());
    let digits_read = || matches_reading(dict, &read, &format!("{before}{digits}{counter}{after}"));
    // 「2人」は「ふたり」と読むが、数と助数詞の読みにはない。
    let pair = counter == "人" && value == 2 && read.contains("フタリ");
    if !counts || !(pair || digits_read()) {
        return None;
    }
    // 「千年」「千人」は、円のほかは漢字で書く方が多い。
    let bare_thousand = value == 1000 && counter != "円";
    // 「一日の勉強時間が10時間」のような文では、87% の人が「1日」と書く。「一日中」「一日ゆっくり」は、ここを通らない。
    let a_day = counter == "日"
        && value == 1
        && read.contains("イチニチ")
        && chars.get(end).is_some_and(|c| "のにで平約".contains(*c));
    Some(Counted {
        counter,
        number: at..at + len,
        end,
        digits,
        usual: (value >= least && !bare_thousand) || read.contains("ツイタチ"),
        a_day,
    })
}

/// 算用数字にする場所と書き方。直す所がなければ空。
fn edits(dict: &Dictionary, reading: &str, text: &str) -> Vec<(Range<usize>, String)> {
    let chars: Vec<char> = text.chars().collect();
    if !chars.iter().any(|c| is_kanji_number(*c)) || SET_PHRASES.iter().any(|p| text.contains(p)) {
        return Vec::new();
    }
    let Some(words) = align_reading(dict, reading, text) else {
        return Vec::new();
    };
    let reading: Vec<char> = reading.chars().collect();
    // 算用数字にできる数の続き(九時三十分、一年三組)と、できない数の助数詞。
    let (mut chains, mut fixed): (Vec<Vec<Counted>>, Vec<&str>) = (Vec::new(), Vec::new());
    let mut at = 0;
    while at < chars.len() {
        if !is_kanji_number(chars[at]) {
            at += 1;
            continue;
        }
        // 「8万5千円」の「千」は、算用数字で始まった数の続き。別の数として直すと値が変わる(8万51000円)ので、そのままにする。
        if at > 0 && matches!(chars[at - 1], '0'..='9' | '０'..='９') {
            at += number_len(&chars[at..]);
            continue;
        }
        let start = at;
        let mut chain: Vec<Counted> = Vec::new();
        while let Some(next) = counted(dict, &reading, &chars, &words, at) {
            at = next.end;
            chain.push(next);
        }
        let rest = &chars[at..];
        let number = number_len(rest);
        // 数の後ろに助数詞でないものが続く(三日三晩、十人十色、三対二)。
        let broken = !chain.is_empty() && number > 0;
        // 数の前が「数」「何」や、別の数と「、」(二、三日)。
        let before = |back: usize| start.checked_sub(back).map(|i| chars[i]);
        let vague = before(1).is_some_and(|c| "数何幾".contains(c))
            || (before(1).is_some_and(|c| "、・〜~".contains(c))
                && before(2).is_some_and(is_kanji_number));
        if !broken && !vague && !chain.is_empty() {
            chains.push(chain);
        } else if let Some((name, _)) = counter_of(COUNTERS, &rest[number..]) {
            // 「一人」は言葉なので、ほかの数とそろえない。「十分」は「分」ではない。
            if name != "分" && !(name == "人" && rest.starts_with(&['一'])) {
                fixed.push(name);
            }
        }
        at += number;
    }
    // 同じ助数詞の数は、同じ書き方にする(一回や二回 → 1回や2回)。
    let usual: Vec<&str> = chains
        .iter()
        .filter(|chain| chain.iter().any(|c| c.usual))
        .flatten()
        .map(|c| c.counter)
        .filter(|name| !fixed.contains(name))
        .collect();
    let has_digits =
        !usual.is_empty() || chars.iter().any(|c| matches!(c, '0'..='9' | '０'..='９'));
    chains
        .into_iter()
        .filter(|chain| {
            (chain.iter()).any(|c| usual.contains(&c.counter) || (c.a_day && has_digits))
                && chain.iter().all(|c| !fixed.contains(&c.counter))
        })
        .flatten()
        .map(|c| (c.number, c.digits))
        .collect()
}

/// 1 桁ずつ読む番号(さんまるにごうしつ)の後ろに来るもの。
const NUMBERED: &[&str] = &["号室", "号車", "号機", "号棟", "号", "番地", "番", "便"];
/// 番号の中の 0 の、誤った書き方も含めた表記。
const ZEROS: &[&str] = &["〇", "○", "丸", "まる", "マル", "零", "ゼロ", "0", "０"];

/// 0 を「まる」「ゼロ」と読んで 1 桁ずつ読み上げた番号(三丸二号室 → 302号室)。場所と算用数字。辞書にも AI にも「まる」が 0 だと
/// わかる手がかりが少なく、「三丸二号室」「三まる二号室」になりやすい。
///
/// 「一丸」「二の丸」と取り違えないように、数で始まり、0 の後ろにも桁が続き、後ろに [`NUMBERED`] があるものだけ。
fn spelled_out(reading: &str, chars: &[char]) -> Vec<(Range<usize>, String)> {
    if !["マル", "ゼロ", "レイ"]
        .iter()
        .any(|zero| reading.contains(zero))
    {
        return Vec::new();
    }
    let digit = |at: usize| -> Option<(char, usize)> {
        let c = *chars.get(at)?;
        let kanji = DIGITS.chars().skip(1).position(|k| k == c);
        let value = kanji.map(|d| d as u32 + 1).or_else(|| match c {
            '1'..='9' => Some(c as u32 - '0' as u32),
            '１'..='９' => Some(c as u32 - '０' as u32),
            _ => None,
        });
        if let Some(value) = value {
            return Some((char::from_digit(value, 10)?, 1));
        }
        let zero = ZEROS.iter().find(|zero| starts_with(&chars[at..], zero))?;
        Some(('0', zero.chars().count()))
    };
    let mut out = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let start = at;
        let mut number = String::new();
        while let Some((d, len)) = digit(at) {
            number.push(d);
            at += len;
        }
        let inner_zero = number
            .find('0')
            .is_some_and(|i| i > 0 && i + 1 < number.len());
        let written = (chars[start..at].iter()).all(|c| matches!(c, '0'..='9' | '０'..='９'));
        if inner_zero && !written && NUMBERED.iter().any(|name| starts_with(&chars[at..], name)) {
            out.push((start..at, number));
        }
        at = at.max(start + 1);
    }
    out
}

/// 前の文が、助数詞の付く数を漢数字で書いているか(算用数字が 1 つもなく、「三年」のような数がある)。
fn writes_in_kanji(left: &str) -> bool {
    if left.chars().any(|c| matches!(c, '0'..='9' | '０'..='９')) {
        return false;
    }
    let chars: Vec<char> = left.chars().collect();
    (0..chars.len()).any(|at| {
        if !is_kanji_number(chars[at]) || (at > 0 && is_kanji_number(chars[at - 1])) {
            return false;
        }
        let end = at + number_len(&chars[at..]);
        let least = counter_of(COUNTERS, &chars[end..]).map(|(_, least)| least);
        arabic(&chars[at..end])
            .zip(least)
            .is_some_and(|((value, _), least)| value >= least.max(3))
    })
}

/// 1 番目の文 `segments`(読みの文字数と表記)の数を、ふだんの書き方にした文節。直す所がなければ `None`。
/// `reading` はカタカナ、`left` は前の文。
pub fn fix(
    dict: &Dictionary,
    reading: &str,
    segments: &[(usize, String)],
    left: &str,
) -> Option<Vec<(usize, String)>> {
    let text: String = segments.iter().map(|(_, s)| s.as_str()).collect();
    let chars: Vec<char> = text.chars().collect();
    let mut all = spelled_out(reading, &chars);
    if writes_in_kanji(left) {
        for (_, digits) in &mut all {
            let kanji = |d: char| DIGITS.chars().nth(d.to_digit(10)? as usize);
            *digits = digits.chars().filter_map(kanji).collect();
        }
        all.retain(|(r, digits)| !digits.chars().eq(chars[r.clone()].iter().copied()));
    } else {
        let others = edits(dict, reading, &text).into_iter();
        let apart = |r: &Range<usize>| {
            all.iter()
                .all(|(o, _)| r.end <= o.start || o.end <= r.start)
        };
        let others: Vec<_> = others.filter(|(r, _)| apart(r)).collect();
        all.extend(others);
    }
    if all.is_empty() {
        return None;
    }
    let mut out: Vec<(usize, String)> = Vec::with_capacity(segments.len());
    let mut at = 0;
    for (len, surface) in segments {
        let mut made = String::with_capacity(surface.len());
        for c in surface.chars() {
            match all.iter().find(|(r, _)| r.contains(&at)) {
                // 数が文節をまたぐことはないが、またいでも文字は失わない(数は始まった文節に入る)。
                Some((r, digits)) if r.start == at => made.push_str(digits),
                Some(_) => {}
                None => made.push(c),
            }
            at += 1;
        }
        out.push((*len, made));
    }
    Some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn dict() -> Dictionary {
        let n = 2011;
        crate::tests::dict_of(&[
            ("ニチ", "日", n, 3000),
            ("ミッカ", "三日", 1, 3000),
            ("ミッカヅキ", "三日月", 1, 3000),
            ("ミッカミバン", "三日三晩", 1, 3000),
            ("ジ", "時", n, 3000),
            ("フン", "分", n, 3000),
            ("プン", "分", n, 3000),
            ("ブン", "分", 1, 3000),
            ("ジュウブン", "十分", 1, 3000),
            ("セイキ", "世紀", n, 3000),
            ("ネン", "年", n, 3000),
            ("ネンセイ", "年生", n, 3000),
            ("クミ", "組", n, 3000),
            ("カイ", "回", n, 3000),
            ("コウコウサンネンセイ", "高校三年生", 1, 3000),
            ("コウコウ", "高校", 1, 3000),
            ("セン", "千", 1, 3000),
            ("ビャク", "百", 1, 3000),
            ("マン", "万", 1, 3000),
            ("バン", "番", n, 3000),
            ("バンガイ", "番街", 1, 3000),
            ("ニン", "人", n, 3000),
            ("ヒトリ", "一人", 1, 3000),
            ("フタリ", "二人", 1, 3000),
            ("ホン", "本", n, 3000),
            ("ポン", "本", n, 3000),
            ("ボン", "本", n, 3000),
            ("イチネンジュウ", "一年中", 1, 3000),
            ("イチバン", "一番", 1, 3000),
            ("エン", "円", n, 3000),
            ("イロ", "色", 1, 3000),
            ("トイロ", "十色", 1, 3000),
            ("スウ", "数", 1, 3000),
            ("ゴゴ", "午後", 1, 3000),
            ("イシ", "石", 1, 3000),
            ("イチニチ", "一日", 1, 3000),
            ("ジカン", "時間", n, 3000),
            ("ダイ", "第", 1, 3000),
            ("カイヘイ", "海兵", 1, 3000),
            ("ダイタイ", "大隊", 1, 3000),
            ("シャ", "者", 1, 3000),
            ("サンシャ", "三者", 1, 3000),
            ("ウエ", "上", 1, 3000),
        ])
    }

    /// 算用数字と漢数字の混ざった数(8万5千円)は、続きだけを直すと値が変わる(8万51000円)。
    #[test]
    fn the_rest_of_a_number_in_digits_stays() {
        for (reading, text) in [
            ("ハチマンゴセンエン", "8万5千円"),
            ("ハチマンゴセンエン", "８万５千円"),
            ("ハチマンゴセンエン", "八万5千円"),
            ("ハチマンゴセンエン", "8万五千円"),
            ("ゴセンエン", "5千円"),
            ("ニセンマンエン", "2千万円"),
            ("サンビャクエン", "3百円"),
        ] {
            assert_eq!(one(reading, text, ""), text);
        }
        // 同じ文のほかの数は、今までどおり直す。
        assert_eq!(
            one("ゴセンエントニマンエン", "5千円と二万円", ""),
            "5千円と2万円"
        );
    }

    fn one(reading: &str, text: &str, left: &str) -> String {
        let segments = [(reading.chars().count(), text.to_owned())];
        fix(&dict(), reading, &segments, left)
            .map_or_else(|| text.to_owned(), |mut s| s.remove(0).1)
    }

    #[test]
    fn numbers_with_a_counter_become_digits() {
        for (reading, text, want) in [
            ("サンニチ", "三日", "3日"),
            ("ゴゴサンジ", "午後三時", "午後3時"),
            ("クジサンジュップン", "九時三十分", "9時30分"),
            ("ジュウキュウセイキ", "十九世紀", "19世紀"),
            ("コウコウサンネンセイ", "高校三年生", "高校3年生"),
            ("ニマンゴセンエン", "二万五千円", "2万5000円"),
            ("イチネンサンクミ", "一年三組", "1年3組"),
            ("ゴニン", "五人", "5人"),
            ("ダイサンカイ", "第三回", "第3回"),
            ("ダイロクカイヘイダイタイ", "第六海兵大隊", "第6海兵大隊"),
        ] {
            assert_eq!(one(reading, text, ""), want, "{reading}");
        }
    }

    #[test]
    fn words_and_set_phrases_stay_in_kanji() {
        for (reading, text) in [
            ("ヒトリ", "一人"),
            ("イチバン", "一番"),
            ("ダイサンシャ", "第三者"),
            ("サンバンガイ", "三番街"),
            ("ミッカヅキ", "三日月"),
            ("ミッカミバン", "三日三晩"),
            ("ジュウブン", "十分"),
            ("サンブンノイチ", "三分の一"),
            ("ジュウニントイロ", "十人十色"),
            ("スウジュウネン", "数十年"),
            ("ニ、サンニチ", "二、三日"),
            ("イシノウエニモサンネン", "石の上にも三年"),
        ] {
            assert_eq!(one(reading, text, ""), text);
        }
    }

    #[test]
    fn same_counters_are_written_alike() {
        for (reading, text, want) in [
            ("ニホンヤサンボン", "二本や三本", "2本や3本"),
            ("イッポン", "一本", "一本"),
            ("イッポンヤニホン", "一本や二本", "1本や2本"),
            ("フタリヤサンニン", "二人や三人", "2人や3人"),
            ("フタリ", "二人", "二人"),
            ("ヒトリデゴニン", "一人で五人", "一人で5人"),
            ("イチネンジュウ", "一年中", "一年中"),
            ("イチニチノゴジカン", "一日の五時間", "1日の5時間"),
            ("イチニチニ", "一日に", "一日に"),
            (
                "イチニチゴロゴロゴジカン",
                "一日ゴロゴロ五時間",
                "一日ゴロゴロ5時間",
            ),
        ] {
            assert_eq!(one(reading, text, ""), want, "{reading}");
        }
    }

    /// 0 を「まる」「ゼロ」と読んだ番号。
    #[test]
    fn numbers_read_out_digit_by_digit() {
        for (reading, text, want) in [
            ("ゴマルイチゴウシツ", "五丸一号室", "501号室"),
            ("ゴマルイチゴウシツ", "五まる一号室", "501号室"),
            ("ゴマルイチゴウシツ", "五〇一号室", "501号室"),
            ("ヨンゼロヨンゴウシツニ", "四ゼロ四号室に", "404号室に"),
            ("イチニマルサンバン", "1二丸3番", "1203番"),
            ("ゴマルイチゴウシツ", "501号室", "501号室"),
            // 番号でないもの。
            ("イチガンゴウ", "一丸号", "一丸号"),
            ("ニノマルイチバン", "二の丸一番", "二の丸一番"),
            ("マルサンバン", "丸三番", "丸三番"),
            ("ゴマルイチノ", "五丸一の", "五丸一の"),
        ] {
            assert_eq!(one(reading, text, ""), want, "{text}");
        }
        let left = "三年前のことだった。";
        assert_eq!(one("ゴマルイチゴウシツ", "五丸一号室", left), "五〇一号室");
        assert_eq!(one("ゴマルイチゴウシツ", "五〇一号室", left), "五〇一号室");
    }

    #[test]
    fn follows_the_text_before() {
        assert_eq!(one("ゴニン", "五人", "三年前のことだった。"), "五人");
        assert_eq!(one("ゴニン", "五人", "三年前、2018年のことだった。"), "5人");
        assert_eq!(one("ゴニン", "五人", "一番前の席に"), "5人");
    }

    #[test]
    fn keeps_the_segments() {
        let segments = [(2, "午後".to_owned()), (3, "三時".to_owned())];
        assert_eq!(
            fix(&dict(), "ゴゴサンジ", &segments, "").unwrap(),
            [(2, "午後".to_owned()), (3, "3時".to_owned())]
        );
    }
}
