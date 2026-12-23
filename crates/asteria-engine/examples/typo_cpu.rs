//! GPU のない PC での、打ったキーからの直し方(打ち間違いと、混ぜて打った英単語)を決めるための道具。打ったままの読みと、
//! 直した読み(もっともらしい順に数件ずつ)を mitsume で変換し、文と点数を書き出す。
//!
//! 使い方: typo_cpu <asteria_system.dict> <製品のフォルダ> <件数> <良さの下限> <問題の JSON…> > 出力(1 行 1 問の JSON)
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write as _;
use std::path::Path;
use std::time::Instant;

use asteria_common::kana::kata_to_hira;
use asteria_dict::{Dictionary, EnglishLexicon};
use asteria_engine::mitsume::Mitsume;
use asteria_engine::{Kind, TypoFixer};
use asteria_lm::rerank::Generation;
use serde_json::json;

/// 残った子音は、Mozc と同じ全角にする。
fn wide(reading: &str) -> String {
    reading
        .chars()
        .map(|c| match c {
            'a'..='z' => char::from_u32(c as u32 + 0xFEE0).unwrap_or(c),
            _ => c,
        })
        .collect()
}

fn ms(from: Instant) -> f64 {
    from.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dict = Dictionary::open(Path::new(&args[0])).expect("辞書を開けない");
    let dir = Path::new(&args[1]);
    let count: usize = args[2].parse().expect("件数");
    let lowest: f64 = args[3].parse().expect("良さの下限");
    let mut mitsume = Mitsume::from_dirs(dir, dir).expect("mitsume を開けない");
    let mut fixer = TypoFixer::default();
    let start = Instant::now();
    let read =
        |name: &str| std::fs::read_to_string(dir.join(name)).expect("英単語の一覧を読めない");
    let lexicon = EnglishLexicon::parse_tsv(&read("KotoriEnglish.tsv"));
    fixer.words.add_lexicon(&lexicon);
    fixer.words.add_counts(&read("mitsume/english.dat"));
    eprintln!("英単語の一覧 {:.0} ms", ms(start));
    let cancel = Generation::default().token(0);
    let out = std::io::stdout();
    for path in &args[4..] {
        let set = Path::new(path).file_stem().unwrap().to_string_lossy();
        let items: Vec<serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for item in &items {
            let text = |key: &str| item[key].as_str().unwrap_or_default().to_owned();
            let (typed, left) = (text("romaji"), text("context_text"));
            let reading = wide(&fixer.raw_reading_of(&typed));
            let hira = kata_to_hira(&reading);
            let leftover = reading.chars().any(|c| ('ａ'..='ｚ').contains(&c));
            let start = Instant::now();
            let plan = fixer.prepare(&dict, &typed, &reading, true, &cancel);
            let prepare_ms = ms(start);
            // 打ったままよりずっと悪いものは比べない(子音が残るときの良さは、打ったままとの比ではない)。
            let best = |kind| {
                let mut best = plan
                    .as_ref()
                    .map_or_else(Vec::new, |p| p.best(leftover, Some(kind)));
                best.truncate(count);
                best.retain(|g| leftover || g.rating >= lowest);
                best
            };
            let (typos, mixed) = (best(Kind::Typo), best(Kind::Mixed));
            let mut convert = |reading: &str| {
                let made = mitsume.convert(&left, reading);
                made.into_iter().take(2).collect::<Vec<_>>()
            };
            // 直し方がなければ、文も要らない。
            let start = Instant::now();
            let made = if typos.is_empty() && mixed.is_empty() {
                Vec::new()
            } else {
                convert(&hira)
            };
            let convert_ms = ms(start);
            let mut dump = |guesses: Vec<&asteria_engine::Guess>| -> Vec<_> {
                (guesses.into_iter())
                    .map(|g| {
                        let h = &g.hypothesis;
                        let reading = kata_to_hira(&h.letters(&typed));
                        let mut made = convert(&reading);
                        for (text, _) in &mut made {
                            *text = h.respell(&typed, text).unwrap_or_default();
                        }
                        let words: Vec<_> = h.words.iter().map(|w| w.form.as_str()).collect();
                        json!({"made": made, "reading": reading, "words": words,
                            "rating": g.rating, "channel": h.channel})
                    })
                    .collect()
            };
            let (guesses, mixed) = (dump(typos), dump(mixed));
            let row = json!({"set": set, "index": item["index"], "typed": typed, "reading": hira,
                "leftover": leftover, "context": left, "expected": item["expected_output"],
                "made": made, "guesses": guesses, "mixed": mixed,
                "convert_ms": convert_ms, "prepare_ms": prepare_ms});
            writeln!(out.lock(), "{row}").unwrap();
        }
    }
}
