//! 見分けを測る(評価の道具。製品には入れない)。
//!
//! `split_eval <asteria_system.dict> <english.dat> <KotoriEnglish.tsv> <組.json>...`
//!
//! 組は、`romaji`(打ったキー)と、あれば `words`(英単語)と `left`(カーソルの前)を持つ項目の並び。`words` のない組では、英語と
//! みなした所がある項目と、打っている途中で英語に見せたキーの割合を数える。

use std::sync::Arc;

use asteria_composer::RomajiTable;
use asteria_dict::Dictionary;
use asteria_switchless::{EnglishTable, Lang, Split, Splitter, Weights};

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
    let english = EnglishTable::parse(&read(counts), &read(katakana));
    let mut weights = Weights::default();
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
    let splitter = Splitter {
        dict: &dict,
        table: &table,
        english: &english,
        weights,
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
            let (keys, left) = (text("romaji"), text("left"));
            if keys.is_empty() || !keys.is_ascii() || keys.contains(' ') {
                continue;
            }
            let words: Option<Vec<String>> = item["words"].as_array().map(|words| {
                let words = words.iter().filter_map(|w| w.as_str());
                words.map(str::to_ascii_lowercase).collect()
            });
            n += 1;
            let split = splitter.split(&keys, &left, true);
            let found: Vec<String> = (split.pieces.iter())
                .filter(|p| p.lang == Lang::English)
                .map(|p| keys[p.keys.clone()].to_ascii_lowercase())
                .collect();
            let right = found == words.clone().unwrap_or_default();
            good += usize::from(right);
            if !right {
                bad.push(format!("{} {}", split.gain, show(&keys, &split)));
            }
            let decided = (1..=keys.len()).find(|end| splitter.is_japanese(&keys[..*end], &left));
            until += decided.unwrap_or(keys.len());
            letters += usize::from(decided.is_none());
            all_keys += keys.len();
            let from = decided.unwrap_or(keys.len() + 1);
            kana_keys += (from..=keys.len())
                .filter(|end| !splitter.split(&keys[..*end], &left, false).has_english())
                .count();
            if verbose && (decided.is_none() || words.is_some()) {
                println!("  英字から {keys} {decided:?}");
            }
            if words.is_none() {
                for end in 1..keys.len() {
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
