//! 書き終えた文の変換の間違いを見つける線を決めるための道具(docs/adr/0111)。
//!
//! 1 行 1 件の JSON {"id", "text", "reading", "left"} を読み、語を 1 つずつ同じ読みの別の漢字に替えたときの、2 つの AI の点の差を
//! 書き出す([始まり, 終わり, 書いてある字, 替えた字, LLM の差, よく使う分, 変換用の AI の差])。変換用の AI には、LLM の差が
//! `ASTERIA_ENGINE_PROOFREAD_ACCEPT` 以上のものだけを尋ねる。線を決めるときは、小さくして動かす。
//!
//! 使い方: cargo run --release -p asteria-engine --example written_trials -- <入力.jsonl> <出力.jsonl> [<インストール先>]
#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::Arc;

use asteria_dict::Dictionary;
use asteria_engine::{open_scorer, Engine, ScorerOptions, DEFAULT_K};
use asteria_lm::catalog::LmQuality;
use asteria_lm::rerank::Generation;
use serde_json::{json, Value};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = Path::new(
        args.get(3)
            .map_or(r"C:\Program Files (x86)\Asteria", String::as_str),
    );
    let dict = Arc::new(Dictionary::open(&dir.join("asteria_system.dict")).unwrap());
    let (scorer, weights, desc) = open_scorer(ScorerOptions {
        bundle_dir: Some(dir),
        lm_file: None,
        runtime_dir: dir,
        tier: LmQuality::Unreal,
        gpu: true,
        integrated: true,
        dict: Some(Arc::clone(&dict)),
        histories: vec![],
    })
    .unwrap();
    eprintln!("{desc}");
    let mut engine = Engine::new(dict, Some(scorer), weights, DEFAULT_K);
    let generation = Generation::new();
    let cancel = generation.token(generation.current());
    let input = std::io::BufReader::new(std::fs::File::open(&args[1]).unwrap());
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[2]).unwrap());
    let started = std::time::Instant::now();
    let mut count = 0;
    for line in input.lines() {
        let it: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let get = |key: &str| it[key].as_str().unwrap_or("").to_owned();
        let trials = engine
            .written_trials(&get("reading"), &get("text"), &get("left"), &cancel)
            .unwrap();
        let trials: Vec<Value> = trials
            .iter()
            .map(|t| {
                json!([
                    t.at.start,
                    t.at.end,
                    t.written,
                    t.right,
                    (t.gain * 100.0).round() / 100.0,
                    (t.common * 100.0).round() / 100.0,
                    t.converter.map(|c| (c * 100.0).round() / 100.0)
                ])
            })
            .collect();
        writeln!(out, "{}", json!({"id": it["id"], "trials": trials})).unwrap();
        count += 1;
    }
    let ms = started.elapsed().as_millis();
    eprintln!("{count} 文、1 文あたり {} ms", ms / count.max(1));
}
