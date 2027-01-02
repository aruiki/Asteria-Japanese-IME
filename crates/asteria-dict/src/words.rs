//! 予測(docs/adr/0146)に出せる語の見分けと、珍しい読みの印。

use std::collections::HashMap;
use std::ops::RangeInclusive;

/// 予測に出す語の左文脈 ID(Mozc の id.def)。自立した名詞・副詞と、動詞・形容詞の終止形。活用の途中の形と、接尾語・数・代名詞、
/// 人の名(一人=かずと)は入れない。
const WORD_IDS: [RangeInclusive<u16>; 31] = [
    12..=28,
    578..=578,
    590..=591,
    609..=610,
    621..=622,
    633..=633,
    642..=642,
    680..=686,
    713..=713,
    719..=719,
    723..=723,
    731..=731,
    739..=739,
    763..=766,
    791..=791,
    799..=799,
    813..=816,
    837..=837,
    845..=845,
    852..=852,
    855..=855,
    1841..=1898,
    1909..=1918,
    1920..=1921,
    1923..=1935,
    2042..=2042,
    2391..=2392,
    2418..=2419,
    2425..=2433,
    2459..=2460,
    2467..=2467,
];

/// その左文脈 ID の語を、予測に出せるか。
pub fn is_word(id: u16) -> bool {
    WORD_IDS.iter().any(|ids| ids.contains(&id))
}

/// コストは 500 増えるごとに、現れやすさが約 1/e になる(Mozc の辞書の作り方)。
const COST_SCALE: f64 = 500.0;
/// 表記が現れるうち、その読みで現れる割合がこれより小さければ、珍しい読み。
const RARE_SHARE: f64 = 0.2;

/// 同じ表記の読みごとのコスト(いちばん小さいもの)から、珍しい読みを選ぶ。1 文字の表記は読みが多いので、いちばん多い読みだけを
/// 残す。
pub(crate) fn rare_readings<K: Copy + Eq + std::hash::Hash>(
    surface: &str,
    readings: &HashMap<K, i16>,
) -> Vec<K> {
    let Some(&best) = readings.values().min() else {
        return Vec::new();
    };
    let weight = |cost: i16| (-(f64::from(cost) - f64::from(best)) / COST_SCALE).exp();
    let total: f64 = readings.values().map(|&c| weight(c)).sum();
    let single = surface.chars().nth(1).is_none();
    readings
        .iter()
        .filter(|&(_, &c)| c > best && (single || weight(c) / total < RARE_SHARE))
        .map(|(&k, _)| k)
        .collect()
}
