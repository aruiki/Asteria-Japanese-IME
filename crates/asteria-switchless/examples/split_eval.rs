//! 見分けを測る(評価の道具。製品には入れない)。
//!
//! `split_eval <asteria_system.dict> <english.dat> <KotoriEnglish.tsv> <組.json>...`
//!
//! 組は、`romaji`(打ったキー)と、あれば `words`(英単語)と `left`(カーソルの前)を持つ項目の並び。`words` のない組では、英語と
//! みなした所がある項目と、打っている途中で英語に見せたキーの割合を数える。
//!
//! `KANA=1` なら、同じ文を、かな入力(JIS 配列)で打ったものとして測る。

use std::sync::Arc;

use asteria_composer::RomajiTable;
use asteria_dict::Dictionary;
use asteria_switchless::{EnglishTable, KanaTyped, Lang, Split, Splitter, Weights};

/// JIS 配列のかな。大文字と記号は、Shift と一緒に打つキー。
const JIS: &str = "ヌ1フ2ア3ァ#ウ4ゥ$エ5ェ%オ6ォ&ヤ7ャ'ユ8ュ(ヨ9ョ)ワ0ヲ0ホ-ヘ^ー\\タqテwイeィEスrカtンyナuニiラoセp゛@゜[\
    チaトsシdハfキgクhマjノkリlレ;ケ:ム]ツzッZサxソcヒvコbミnモmネ,、<ル.。>メ/・?ロ\\";
const MARKS: [(&str, &str, char); 2] = [
    (
        "ガギグゲゴザジズゼゾダヂヅデドバビブベボヴ",
        "カキクケコサシスセソタチツテトハヒフヘホウ",
        '@',
    ),
    ("パピプペポ", "ハヒフヘホ", '['),
];

fn jis(kana: char) -> Option<char> {
    let table: Vec<char> = JIS.chars().filter(|c| !c.is_whitespace()).collect();
    table.chunks(2).find(|p| p[0] == kana).map(|p| p[1])
}

fn mark(kana: char) -> Option<(char, char)> {
    MARKS.iter().find_map(|(from, to, key)| {
        let at = from.chars().position(|f| f == kana)?;
        Some((to.chars().nth(at)?, *key))
    })
}

/// ローマ字で打った日本語を、かな入力で打ったときのキーと、画面のかな。
fn japanese(table: &Arc<RomajiTable>, romaji: &str) -> Option<(String, String)> {
    let (mut typed, mut shown) = (String::new(), String::new());
    for c in table.units(romaji).iter().flat_map(|(_, k)| k.chars()) {
        match mark(c) {
            Some((base, key)) => typed.extend([jis(base)?, key]),
            None => typed.push(jis(c).or(c.is_ascii_graphic().then_some(c))?),
        }
        shown.push(c);
    }
    Some((typed, shown))
}

/// 英単語は、同じ英字のキーを打つ。
fn english(word: &str) -> Option<String> {
    let table: Vec<char> = JIS.chars().filter(|c| !c.is_whitespace()).collect();
    let find = |c: char| table.chunks(2).find(|p| p[1] == c).map(|p| p[0]);
    word.chars()
        .map(|c| find(c).or_else(|| find(c.to_ascii_lowercase())))
        .collect()
}

/// 英単語の混ざる文を、かな入力で打ったもの。
fn as_kana(table: &Arc<RomajiTable>, keys: &str, words: &[String]) -> Option<(String, String)> {
    let lower = keys.to_ascii_lowercase();
    let (mut typed, mut shown) = (String::new(), String::new());
    let mut at = 0;
    for word in words {
        let begin = at + lower[at..].find(word.as_str())?;
        let end = begin + word.len();
        let (before, kana) = japanese(table, &keys[at..begin])?;
        typed += &(before + &keys[begin..end]);
        shown += &(kana + &english(&keys[begin..end])?);
        at = end;
    }
    let (rest, kana) = japanese(table, &keys[at..])?;
    Some((typed + &rest, shown + &kana))
}

/// 打っている途中の、`keys` 個のキーまでの画面のかな。
fn shown_at(reading: &str, keys: usize) -> String {
    let (mut out, mut at) = (String::new(), 0);
    for c in reading.chars() {
        let need = if mark(c).is_some() { 2 } else { 1 };
        match keys - at {
            0 => break,
            1 if need == 2 => out.extend(mark(c).map(|(base, _)| base)),
            _ => out.push(c),
        }
        at = (at + need).min(keys);
    }
    out
}

fn show(keys: &str, split: &Split) -> String {
    let piece = |p: &asteria_switchless::Piece| match p.lang {
        Lang::English => format!("[{}]", &keys[p.keys.clone()]),
        Lang::Japanese => keys[p.keys.clone()].to_owned(),
    };
    split.pieces.iter().map(piece).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dict, counts, katakana, sets @ ..] = args.as_slice() else {
        eprintln!("split_eval <dict> <english.dat> <KotoriEnglish.tsv> <組.json>...");
        std::process::exit(2);
    };
    let read = |path: &String| std::fs::read_to_string(path).unwrap_or_default();
    let dict = Dictionary::open(std::path::Path::new(dict)).unwrap_or_else(|e| panic!("{e}"));
    let table = Arc::new(RomajiTable::mozc());
    let table_of_english = EnglishTable::parse(&read(counts), &read(katakana));
    let by_kana = std::env::var_os("KANA").is_some();
    let mut weights = match by_kana {
        true => Weights::for_kana(),
        false => Weights::default(),
    };
    // 「名前=値」で重みを変えて試す。
    for (name, value) in std::env::var("WEIGHTS")
        .unwrap_or_default()
        .split(',')
        .filter_map(|w| w.split_once('='))
    {
        let value: i32 = value.parse().unwrap_or_default();
        match name {
            "first" => weights.english_first = value,
            "after_ja" => weights.english_after_japanese = value,
            "after_en" => weights.japanese_after_english = value,
            "en_en" => weights.english_after_english = value,
            "unlisted" => weights.unlisted = value,
            "letter" => weights.unlisted_letter = value,
            "unknown" => weights.unknown_kana = value,
            "broken" => weights.broken = value,
            "unfinished" => weights.unfinished = value,
            "margin" => weights.margin = value,
            "margin2" => weights.margin_unfinished = value,
            "k0" => weights.margin_kana[0] = value,
            "k1" => weights.margin_kana[1] = value,
            "k2" => weights.margin_kana[2] = value,
            "symbol" => weights.symbol_by_kana = value,
            "shifted" => weights.shifted = value,
            "ca" => weights.spelled_with_c = value,
            "one" => weights.letter_word = value,
            "capital" => weights.capital_letter = value,
            "common" => weights.common_word = value,
            "w1" => weights.japanese_after_words[0] = value,
            "w2" => weights.japanese_after_words[1] = value,
            "w3" => weights.japanese_after_words[2] = value,
            _ => panic!("{name}"),
        }
    }
    // `keys` の先頭から `end` 個を打ったところの見分け。
    let at = |keys: &str, reading: &Option<String>, end: usize| Splitter {
        dict: &dict,
        table: &table,
        english: &table_of_english,
        weights: weights.clone(),
        kana: (reading.as_ref()).and_then(|r| KanaTyped::new(&keys[..end], &shown_at(r, end))),
    };
    let verbose = std::env::var_os("SHOW").is_some();
    for path in sets {
        let items: serde_json::Value = serde_json::from_str(&read(path)).unwrap_or_default();
        let items = items.as_array().cloned().unwrap_or_default();
        let (mut n, mut good, mut keys_total, mut keys_english) = (0, 0, 0, 0);
        let (mut slowest, mut spent) = (0.0f64, 0.0f64);
        // 英字のまま打ち始めたとき: 打つ途中でかなに見えたキー、かなになるまでのキー、打ち終えても英字のままの数。
        let (mut kana_keys, mut all_keys, mut until, mut letters) = (0, 0, 0, 0);
        let mut bad = Vec::new();
        for item in &items {
            let text = |name: &str| item[name].as_str().unwrap_or_default().to_owned();
            let (mut keys, left) = (text("romaji"), text("left"));
            if keys.is_empty() || !keys.is_ascii() || keys.contains(' ') {
                continue;
            }
            let words: Option<Vec<String>> = item["words"].as_array().map(|words| {
                let words = words.iter().filter_map(|w| w.as_str());
                words.map(str::to_ascii_lowercase).collect()
            });
            let mut reading = None;
            if by_kana {
                let words = words.clone().unwrap_or_default();
                let Some((typed, shown)) = as_kana(&table, &keys, &words) else {
                    continue;
                };
                (keys, reading) = (typed, Some(shown));
            }
            n += 1;
            let split = at(&keys, &reading, keys.len()).split(&keys, &left, true);
            let found: Vec<String> = (split.pieces.iter())
                .filter(|p| p.lang == Lang::English)
                .map(|p| keys[p.keys.clone()].to_ascii_lowercase())
                .collect();
            let right = found == words.clone().unwrap_or_default();
            good += usize::from(right);
            if !right {
                bad.push(format!("{} {}", split.gain, show(&keys, &split)));
            }
            let decided = (1..=keys.len())
                .find(|end| at(&keys, &reading, *end).is_japanese(&keys[..*end], &left));
            until += decided.unwrap_or(keys.len());
            letters += usize::from(decided.is_none());
            all_keys += keys.len();
            let from = decided.unwrap_or(keys.len() + 1);
            kana_keys += (from..=keys.len())
                .filter(|end| {
                    let splitter = at(&keys, &reading, *end);
                    !splitter.split(&keys[..*end], &left, false).has_english()
                })
                .count();
            if verbose && (decided.is_none() || words.is_some()) {
                println!("  英字から {keys} {decided:?}");
            }
            if words.is_none() {
                for end in 1..keys.len() {
                    let splitter = at(&keys, &reading, end);
                    let begin = std::time::Instant::now();
                    let split = splitter.split(&keys[..end], &left, false);
                    let ms = begin.elapsed().as_secs_f64() * 1e3;
                    (slowest, spent) = (slowest.max(ms), spent + ms);
                    keys_total += 1;
                    keys_english += usize::from(split.has_english());
                    if verbose && split.has_english() {
                        println!("  途中 {} {}", split.gain, show(&keys[..end], &split));
                    }
                }
            }
        }
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        println!("{name}: 正しい {good}/{n}  打つ途中で英語 {keys_english}/{keys_total}  1 キー {:.2} ms(最大 {slowest:.1})", spent / f64::from(keys_total.max(1)));
        println!(
            "    英字から: かなに見えたキー {kana_keys}/{all_keys}  かなになるまで平均 {:.1} キー  英字のまま {letters}/{n}",
            until as f64 / f64::from(n.max(1))
        );
        if verbose {
            bad.iter().for_each(|b| println!("  {b}"));
        }
    }
}
