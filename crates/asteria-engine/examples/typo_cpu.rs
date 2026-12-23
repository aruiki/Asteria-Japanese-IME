//! GPU のない PC の打ち間違いの直し方を決めるための道具。打ったままの読みと、直した読み(もっともらしい順に数件)を
//! mitsume で変換し、文と点数を書き出す。
//!
//! 使い方: typo_cpu <asteria_system.dict> <製品のフォルダ> <件数> <良さの下限> <問題の JSON…> > 出力(1 行 1 問の JSON)
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write as _;
use std::path::Path;

use asteria_dict::Dictionary;
use asteria_engine::mitsume::Mitsume;
use asteria_engine::TypoFixer;
use asteria_lm::rerank::Generation;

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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dict = Dictionary::open(Path::new(&args[0])).expect("辞書を開けない");
    let dir = Path::new(&args[1]);
    let count: usize = args[2].parse().expect("件数");
    let lowest: f64 = args[3].parse().expect("良さの下限");
    let mut mitsume = Mitsume::from_dirs(dir, dir).expect("mitsume を開けない");
    let fixer = TypoFixer::default();
    let cancel = Generation::default().token(0);
    let out = std::io::stdout();
    for path in &args[4..] {
        let set = Path::new(path)
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let items: Vec<serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for item in &items {
            let text = |key: &str| item[key].as_str().unwrap_or_default().to_owned();
            let (typed, left) = (text("romaji"), text("context_text"));
            let reading = wide(&fixer.raw_reading_of(&typed));
            let hira = asteria_common::kana::kata_to_hira(&reading);
            let leftover = reading.chars().any(|c| ('ａ'..='ｚ').contains(&c));
            let start = std::time::Instant::now();
            let plan = fixer.prepare(&dict, &typed, &reading, &cancel);
            let prepare_ms = start.elapsed().as_secs_f64() * 1000.0;
            // 打ったままよりずっと悪いものは比べない(子音が残るときの良さは、打ったままとの比ではない)。
            let mut readings = plan.map_or_else(Vec::new, |p| {
                p.best(leftover, count).into_iter().cloned().collect()
            });
            readings.retain(|g| leftover || g.rating >= lowest);
            // 直し方がなければ、文も要らない。
            let start = std::time::Instant::now();
            let base = if readings.is_empty() {
                Vec::new()
            } else {
                mitsume.convert(&left, &hira)
            };
            let convert_ms = start.elapsed().as_secs_f64() * 1000.0;
            let guesses: Vec<_> = readings
                .into_iter()
                .map(|guess| {
                    let hira = asteria_common::kana::kata_to_hira(&guess.reading);
                    let made = mitsume.convert(&left, &hira);
                    serde_json::json!({"reading": hira, "rating": guess.rating, "channel": guess.channel,
                        "made": made.iter().take(2).collect::<Vec<_>>()})
                })
                .collect();
            let row = serde_json::json!({"set": set, "index": item["index"], "typed": typed, "reading": hira,
                "leftover": leftover, "context": left, "expected": item["expected_output"],
                "made": base.iter().take(2).collect::<Vec<_>>(), "guesses": guesses,
                "convert_ms": convert_ms, "prepare_ms": prepare_ms});
            writeln!(out.lock(), "{row}").unwrap();
        }
    }
}
