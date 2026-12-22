//! 「読み<TAB>文」の一覧について、読みの検査([`asteria_lattice::matches_reading`])を通るかを 1 / 0 で出す道具。
//! 検査を変える前後で比べ、正しい文を落としていないか、違う文を通していないかを見る(GPU もモデルも使わない)。
//!
//! 使い方: reading_flags <asteria_system.dict> <一覧.tsv>
#![allow(clippy::unwrap_used, clippy::expect_used)]

use asteria_dict::Dictionary;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dict = Dictionary::open(std::path::Path::new(&args[0])).unwrap();
    let mut out = String::new();
    for line in std::fs::read_to_string(&args[1]).unwrap().lines() {
        let (reading, text) = line.split_once('\t').unwrap();
        let ok = asteria_lattice::matches_reading(&dict, reading, text);
        out.push_str(&format!("{}\t{line}\n", u8::from(ok)));
    }
    print!("{out}");
}
