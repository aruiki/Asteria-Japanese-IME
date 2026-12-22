//! 読みの一番安いコストだけを求める。表記も経路も作らない。
//!
//! 打ち間違いの直しは、1 回の変換で数百〜千の読みの「もっともらしさ」を比べるが、使うのはコストの数だけ。
//! [`Lattice`](crate::Lattice) は表記と経路も作るので、それだけで CPU を多く使っていた(2026-12-22)。
//! 値は [`Lattice::best_path`](crate::Lattice::best_path) のコストと同じ。

use std::collections::HashMap;

use asteria_dict::Dictionary;

use crate::number_node::Numbers;
use crate::{Config, BOS_EOS_ID, MAX_SPAN, MAX_UNKNOWN_SPAN};

/// ある位置から始まる語。表記の違いは見ないので、長さと文脈 ID が同じ語は一番安いものだけを持つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Word {
    lid: u16,
    rid: u16,
    chars: usize,
    cost: i32,
}

/// 続けて何度も求める道具。同じ続きの読みで引いた語を使い回す(1 か所だけ違う読みを並べて比べるので、よく当たる)。
pub struct BestCost<'d> {
    dict: &'d Dictionary,
    config: Config,
    numbers: Option<Numbers>,
    /// ある位置から後ろの読み(最大 [`MAX_SPAN`] 文字)→ そこから始まる語(lid の順)。
    words: HashMap<String, Vec<Word>>,
}

impl<'d> BestCost<'d> {
    pub fn new(dict: &'d Dictionary, config: Config) -> Self {
        Self {
            dict,
            config,
            numbers: Numbers::new(dict),
            words: HashMap::new(),
        }
    }

    /// `reading`(カタカナ)を変換する一番安いコスト(文末への連接を含む)。空なら `None`。
    pub fn of(&mut self, reading: &[char]) -> Option<i64> {
        let n = reading.len();
        // 位置ごとの、そこで終わる語の (rid, そこまでの一番安いコスト)。
        let mut ends: Vec<Vec<(u16, i64)>> = vec![Vec::new(); n + 1];
        ends[0].push((BOS_EOS_ID, 0));
        for start in 0..n {
            let from = cheapest_by_rid(std::mem::take(&mut ends[start]));
            if from.is_empty() {
                continue;
            }
            let rest: String = reading[start..n.min(start + MAX_SPAN)].iter().collect();
            let (dict, config, numbers) = (self.dict, self.config, self.numbers);
            let words = self
                .words
                .entry(rest)
                .or_insert_with_key(|rest| words_at(dict, config, numbers, rest));
            // 前の語とのつながりは、同じ lid の語で使い回す。
            let mut joined: Option<(u16, i64)> = None;
            for w in words.iter() {
                let before = match joined {
                    Some((lid, cost)) if lid == w.lid => cost,
                    _ => {
                        let cost = join(dict, &from, w.lid)?;
                        joined = Some((w.lid, cost));
                        cost
                    }
                };
                ends[start + w.chars].push((w.rid, before + i64::from(w.cost)));
            }
        }
        if n == 0 {
            return None;
        }
        join(self.dict, &cheapest_by_rid(ends.pop()?), BOS_EOS_ID)
    }
}

/// `from` のどれかに、左の文脈 ID が `lid` の語をつなぐ一番安いコスト。
fn join(dict: &Dictionary, from: &[(u16, i64)], lid: u16) -> Option<i64> {
    from.iter()
        .map(|&(rid, cost)| cost + i64::from(dict.connection_cost(rid, lid)))
        .min()
}

/// 同じ rid は一番安いものだけを残す(この先のコストは rid だけで決まる)。
fn cheapest_by_rid(mut ends: Vec<(u16, i64)>) -> Vec<(u16, i64)> {
    ends.sort_unstable();
    ends.dedup_by_key(|e| e.0);
    ends
}

/// `rest` の先頭から始まる辞書の語と未知語。
fn words_at(dict: &Dictionary, config: Config, numbers: Option<Numbers>, rest: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    for m in dict.prefix_search(rest) {
        let chars = m.reading_chars();
        words.extend(m.entries().map(|e| Word {
            lid: e.lid,
            rid: e.rid,
            chars,
            cost: i32::from(e.cost),
        }));
    }
    if let Some(numbers) = numbers.filter(|_| Numbers::may_start(rest.chars())) {
        let rest: Vec<char> = rest.chars().collect();
        words.extend(numbers.words(dict, &rest).into_iter().map(|w| Word {
            lid: w.lid,
            rid: w.rid,
            chars: w.chars,
            cost: w.cost,
        }));
    }
    let limit = MAX_UNKNOWN_SPAN.min(rest.chars().count());
    words.extend((1..=limit).map(|chars| Word {
        lid: config.unknown_id,
        rid: config.unknown_id,
        chars,
        cost: config.unknown_cost_per_char * chars as i32,
    }));
    words.sort_unstable();
    words.dedup_by_key(|w| (w.lid, w.rid, w.chars));
    words
}
