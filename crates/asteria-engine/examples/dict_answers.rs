//! 辞書だけの変換(AI なし)の 1 番目と、正解が上位 10 件にあるかを出す道具。
//!
//! 上位の文は AI に渡る選択肢でもある。辞書やラティスを変える前後で比べる(GPU もモデルも使わない)。
//!
//! 使い方: dict_answers <asteria_system.dict> <問題の JSON…>  → 「セット<TAB>番号<TAB>1番目が正解<TAB>10件に正解<TAB>1番目<TAB>正解」
#![allow(clippy::unwrap_used, clippy::expect_used)]

use asteria_dict::Dictionary;
use asteria_engine::hira_to_kata;
use asteria_lattice::{generate_multi_boundary_sentences, Config, Lattice};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dict = Dictionary::open(std::path::Path::new(&args[0])).unwrap();
    for path in &args[1..] {
        let name = std::path::Path::new(path).file_stem().unwrap();
        let name = name.to_string_lossy();
        let rows: Vec<serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for r in rows {
            let (Some(input), Some(expected)) =
                (r["input"].as_str(), r["expected_output"].as_array())
            else {
                continue;
            };
            let expected: Vec<&str> = expected.iter().filter_map(|e| e.as_str()).collect();
            let mut lattice = Lattice::new(Config::default());
            lattice.set_reading(&dict, &hira_to_kata(input));
            let answers: Vec<String> = generate_multi_boundary_sentences(&lattice, &dict, 10)
                .iter()
                .map(|h| h.surface())
                .collect();
            let Some(first) = answers.first() else {
                continue;
            };
            println!(
                "{name}\t{}\t{}\t{}\t{first}\t{}",
                r["index"].as_str().unwrap_or(""),
                u8::from(expected.contains(&first.as_str())),
                u8::from(answers.iter().any(|a| expected.contains(&a.as_str()))),
                expected.first().unwrap_or(&""),
            );
        }
    }
}
