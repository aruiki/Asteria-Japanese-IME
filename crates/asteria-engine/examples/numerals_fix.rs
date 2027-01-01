//! 「読み<TAB>文<TAB>前の文」の一覧について、数の書き方の直し([`asteria_engine::numerals`])の結果を出す道具
//! (GPU もモデルも使わない)。人が書いた文の数を漢数字にしてから渡すと、人の書き方とどれだけ合うかを数えられる。
//!
//! 使い方: numerals_fix <asteria_system.dict> <一覧.tsv>
#![allow(clippy::unwrap_used, clippy::expect_used)]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dict = asteria_dict::Dictionary::open(std::path::Path::new(&args[0])).unwrap();
    let mut out = String::new();
    for line in std::fs::read_to_string(&args[1]).unwrap().lines() {
        let mut cols = line.split('\t');
        let (reading, text) = (cols.next().unwrap(), cols.next().unwrap());
        let left = cols.next().unwrap_or("");
        let reading = asteria_engine::hira_to_kata(reading);
        let segments = [(reading.chars().count(), text.to_owned())];
        let fixed = asteria_engine::numerals::fix(&dict, &reading, &segments, left)
            .map_or_else(|| text.to_owned(), |s| s[0].1.clone());
        out.push_str(&format!("{fixed}\n"));
    }
    print!("{out}");
}
