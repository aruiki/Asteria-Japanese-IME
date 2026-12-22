//! GPU のない PC の変換(mitsume)が出す文と点数を、辞書のコストと並べて書き出す(選び方を決めるための道具)。
//!
//! 使い方: cpu_candidates <asteria_system.dict> <製品のフォルダ> <問題の JSON…> > 出力(1 行 1 問の JSON)
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write as _;
use std::path::Path;

use asteria_dict::Dictionary;
use asteria_engine::mitsume::Mitsume;
use asteria_lattice::{generate_multi_boundary_sentences, matches_reading, Config, Lattice};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dict = Dictionary::open(Path::new(&args[0])).expect("辞書を開けない");
    let dir = Path::new(&args[1]);
    let mut mitsume = Mitsume::from_dirs(dir, dir).expect("mitsume を開けない");
    let out = std::io::stdout();
    for path in &args[2..] {
        let set = Path::new(path)
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let items: Vec<serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for item in &items {
            let text = |key: &str| item[key].as_str().unwrap_or_default().to_owned();
            let hiragana = asteria_common::kana::kata_to_hira(&text("input"));
            let katakana = asteria_common::kana::hira_to_kata(&hiragana);
            let made = mitsume.convert(&text("context_text"), &hiragana);
            let mut lattice = Lattice::new(Config::default());
            lattice.set_reading(&dict, &katakana);
            let known: Vec<(String, i64)> = generate_multi_boundary_sentences(&lattice, &dict, 100)
                .iter()
                .map(|h| (h.surface(), h.cost))
                .collect();
            let made: Vec<_> = made
                .iter()
                .map(|(s, score)| {
                    let cost = known.iter().find(|(k, _)| k == s).map(|k| k.1);
                    serde_json::json!({"text": s, "score": score, "cost": cost,
                        "reading_ok": matches_reading(&dict, &katakana, s)})
                })
                .collect();
            let row = serde_json::json!({"set": set, "input": hiragana, "context": text("context_text"),
                "expected": item["expected_output"], "made": made,
                "dict": known.iter().take(20).collect::<Vec<_>>()});
            writeln!(out.lock(), "{row}").unwrap();
        }
    }
}
