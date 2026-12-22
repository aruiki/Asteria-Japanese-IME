//! できあがった文を、読みと語ごとに対応づける。
//!
//! AI が作った文や打ち間違いを直した文には、語の区切りがない(文全体で 1 つ)。どの読みがどの表記になったかを
//! 知りたいときに、ラティスの中から、その文のとおりに綴れる一番安い経路を探す。

use std::collections::BTreeMap;

use asteria_dict::Dictionary;

use crate::{Lattice, Node, BOS_EOS_ID};

/// 経路の途中。同じノードでも、文のどこまで綴ったかが違えば別のもの。
struct Step {
    node: usize,
    /// 文のどこまで綴ったか(バイト)。
    spelled: usize,
    /// ここまでの一番安いコスト。
    best: i64,
    prev: Option<usize>,
}

impl Lattice {
    /// 表記をつなぐと `surface` になる経路のうち、一番安いものと、そのコスト(文末への連接を含む)。
    /// 辞書の語と未知語では綴れないとき(読みが違う・辞書にない漢字の語がある)は `None`。
    pub fn spelled(&self, dict: &Dictionary, surface: &str) -> Option<(Vec<&Node>, i64)> {
        let mut order: Vec<usize> = (0..self.nodes.len())
            .filter(|&i| surface.contains(self.nodes[i].node.surface.as_str()))
            .collect();
        order.sort_by_key(|&i| self.nodes[i].node.start);

        let mut steps: Vec<Step> = Vec::new();
        // 読みの終わりの位置ごとの途中経過。
        let mut ends: Vec<Vec<usize>> = vec![Vec::new(); self.reading.len() + 1];
        for i in order {
            let node = &self.nodes[i].node;
            // 文のどこから綴るかごとに、一番安い前のもの。
            let mut from: BTreeMap<usize, (i64, Option<usize>)> = BTreeMap::new();
            if node.start == 0 {
                let cost = i64::from(dict.connection_cost(BOS_EOS_ID, node.lid));
                from.insert(0, (cost, None));
            }
            for &p in &ends[node.start] {
                let step = &steps[p];
                let rid = self.nodes[step.node].node.rid;
                let cost = step.best + i64::from(dict.connection_cost(rid, node.lid));
                let e = from.entry(step.spelled).or_insert((cost, Some(p)));
                if cost < e.0 {
                    *e = (cost, Some(p));
                }
            }
            for (at, (cost, prev)) in from {
                if surface[at..].starts_with(node.surface.as_str()) {
                    ends[node.end].push(steps.len());
                    steps.push(Step {
                        node: i,
                        spelled: at + node.surface.len(),
                        best: cost + i64::from(node.cost),
                        prev,
                    });
                }
            }
        }

        let (total, last) = ends
            .last()?
            .iter()
            .filter(|&&p| steps[p].spelled == surface.len())
            .map(|&p| {
                let rid = self.nodes[steps[p].node].node.rid;
                let end = i64::from(dict.connection_cost(rid, BOS_EOS_ID));
                (steps[p].best + end, p)
            })
            .min()?;
        let mut path = Vec::new();
        let mut cur = Some(last);
        while let Some(p) = cur {
            path.push(&self.nodes[steps[p].node].node);
            cur = steps[p].prev;
        }
        path.reverse();
        Some((path, total))
    }
}
