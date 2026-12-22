//! 正解の文を、辞書の語だけで綴れるかを調べる道具(GPU もモデルも使わない)。
//!
//! 綴れない文は、AI がどれだけ賢くても、辞書からは正解を出せない。漢字 1 字の語が続いてやっと綴れる所は、
//! まとまった語が辞書にない所なので、足す語を探す手がかりになる。
//!
//! 使い方: spell_gap <asteria_system.dict> <問題の JSON…>
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use asteria_dict::Dictionary;
use asteria_engine::hira_to_kata;
use asteria_lattice::{Config, Lattice, Node};

/// 漢字 1 字だけの表記か。
fn single_kanji(node: &Node) -> bool {
    let mut chars = node.surface.chars();
    matches!(
        (chars.next(), chars.next()),
        (Some('\u{4e00}'..='\u{9fff}'), None)
    )
}

/// 漢字 1 字の語が続いている所(2 つ以上)を、「表記/読みの長さ」でつないだもの。
fn pieces(path: &[&Node]) -> Vec<String> {
    path.split(|n| !single_kanji(n))
        .filter(|run| run.len() > 1)
        .map(|run| {
            let words: Vec<&str> = run.iter().map(|n| n.surface.as_str()).collect();
            words.join("|")
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dict = Dictionary::open(std::path::Path::new(&args[0])).unwrap();
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for path in &args[1..] {
        let rows: Vec<serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for r in rows {
            let id = r["index"].as_str().unwrap_or("");
            let expected = r["expected_output"][0].as_str().unwrap();
            let mut lattice = Lattice::new(Config::default());
            lattice.set_reading(&dict, &hira_to_kata(r["input"].as_str().unwrap()));
            let (best, cost) = lattice.best_path(&dict).unwrap();
            let best: String = best.iter().map(|n| n.surface.as_str()).collect();
            *count.entry("1 文").or_default() += 1;
            if best == expected {
                *count.entry("2 辞書だけで 1 番目が正解").or_default() += 1;
            }
            match lattice.spelled(&dict, expected) {
                None => {
                    *count.entry("3 辞書の語で綴れない").or_default() += 1;
                    println!("綴れない\t{id}\t{expected}\t{best}");
                }
                Some((nodes, total)) => {
                    let runs = pieces(&nodes);
                    if !runs.is_empty() {
                        *count.entry("4 漢字 1 字の語が続いて綴れる").or_default() += 1;
                        println!(
                            "1 字ずつ\t{id}\t{}\t{expected}\t+{}",
                            runs.join(" "),
                            total - cost
                        );
                    } else if best != expected {
                        println!("順の違い\t{id}\t+{}\t{expected}\t{best}", total - cost);
                    }
                }
            }
        }
    }
    for (k, v) in &count {
        println!("{k}: {v}");
    }
}
