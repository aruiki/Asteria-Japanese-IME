//! 打ち始めの予測(docs/adr/0145)の当たり方と速さを測る。
//!
//! `predict <system.dict> <モデルの置き場> <llama.cpp の DLL の置き場> <問題.tsv> [cpu]`
//! 問題は 1 行に「前の文、打った読み、正解(空白で区切る)」をタブで並べる。4 列目に「読み/表記/回数」を空白で並べると、前に確定した
//! 言葉として渡す。
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use asteria_dict::Dictionary;
use asteria_engine::{open_scorer, Engine, Learned, ScorerOptions, DEFAULT_K};
use asteria_lm::catalog::LmQuality;
use asteria_lm::rerank::Generation;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dict = Arc::new(Dictionary::open(Path::new(&a[1])).unwrap());
    let gpu = a.get(5).map(String::as_str) != Some("cpu");
    let (scorer, weights, about) = open_scorer(ScorerOptions {
        bundle_dir: Some(Path::new(&a[2])),
        lm_file: None,
        runtime_dir: Path::new(&a[3]),
        tier: LmQuality::High,
        gpu,
        integrated: false,
        dict: Some(Arc::clone(&dict)),
        histories: Vec::new(),
    })
    .unwrap();
    println!("{about}");
    let mut engine = Engine::new(dict, Some(scorer), weights, DEFAULT_K);
    let cancel = Generation::new().token(0);
    let (mut top, mut three, mut all, mut times) = (0, 0, 0, Vec::new());
    for line in std::fs::read_to_string(&a[4]).unwrap().lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let learned: Vec<Learned> = f
            .get(3)
            .into_iter()
            .flat_map(|w| w.split_whitespace())
            .map(|w| {
                let p: Vec<&str> = w.split('/').collect();
                Learned {
                    reading: p[0].into(),
                    surface: p[1].into(),
                    uses: p[2].parse().unwrap(),
                }
            })
            .collect();
        let start = Instant::now();
        let words = engine.predict(f[1], f[0], &learned, 3, &cancel).unwrap();
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        let hit = |w: &asteria_engine::Predicted| f[2].split_whitespace().any(|x| x == w.surface);
        all += 1;
        top += usize::from(words.first().is_some_and(hit));
        let found = words.iter().any(hit);
        three += usize::from(found);
        let shown: Vec<&str> = words.iter().map(|w| w.surface.as_str()).collect();
        println!(
            "{} {}|{} → {}",
            if found { '○' } else { '×' },
            f[0],
            f[1],
            shown.join(" ")
        );
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{all} 問: 1 番目 {top}、3 番目まで {three}。時間 中央値 {:.0} ms、95% {:.0} ms、最大 {:.0} ms",
        times[times.len() / 2],
        times[times.len() * 95 / 100],
        times[times.len() - 1]
    );
}
