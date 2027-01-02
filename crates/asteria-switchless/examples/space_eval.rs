//! 英文を 1 語ずつ打って Space を押したとき、英語のまま続くかを測る(評価の道具。製品には入れない)。
//!
//! `space_eval <asteria_system.dict> <english.dat> <KotoriEnglish.tsv> <英文の組.json>...`
//!
//! 組は英文の並び。1 語目の Space が変換になった文は、そこで止まったとみなす。

use std::collections::BTreeMap;
use std::sync::Arc;

use asteria_composer::RomajiTable;
use asteria_dict::Dictionary;
use asteria_switchless::{EnglishTable, Splitter, Weights};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dict, counts, katakana, sets @ ..] = args.as_slice() else {
        eprintln!("space_eval <dict> <english.dat> <KotoriEnglish.tsv> <英文の組.json>...");
        std::process::exit(2);
    };
    let read = |path: &String| std::fs::read_to_string(path).unwrap_or_default();
    let dict = Dictionary::open(std::path::Path::new(dict)).unwrap_or_else(|e| panic!("{e}"));
    let table = Arc::new(RomajiTable::mozc());
    let english = EnglishTable::parse(&read(counts), &read(katakana));
    let splitter = Splitter {
        dict: &dict,
        table: &table,
        english: &english,
        weights: Weights::default(),
        kana: None,
    };
    for path in sets {
        let sentences: Vec<String> = serde_json::from_str(&read(path)).unwrap_or_default();
        let (mut whole, mut failed) = (0, BTreeMap::<String, usize>::new());
        for sentence in &sentences {
            let words: Vec<&str> = sentence.split(' ').collect();
            let mut left = String::new();
            // 最後の語は Enter で入れるので、Space の判断はしない。
            let stop = words[..words.len() - 1].iter().position(|word| {
                let english = splitter.space_ends_word(word, &left);
                left.push_str(word);
                left.push(' ');
                !english
            });
            match stop {
                None => whole += 1,
                Some(at) => {
                    *failed
                        .entry(format!("{}:{}", at + 1, words[at]))
                        .or_default() += 1
                }
            }
        }
        println!(
            "{path}: 英語のまま {whole}/{}  止まった語 {failed:?}",
            sentences.len()
        );
    }
}
