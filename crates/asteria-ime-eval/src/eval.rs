//! 評価セットの一括実行と指標(docs/SPEC.md 14.1、REQ-14-1)。

use std::fmt::Write as _;

use asteria_dict::Dictionary;
use asteria_lattice::{generate_multi_boundary_sentences, Config, Lattice};
use asteria_lm::rerank::{Generation, RerankRequest, Scorer};
use asteria_lm::ScoreWeights;
use serde::{Deserialize, Serialize};

/// 評価の1問。AJIMEE-Bench の `evaluation_items.json` と同じ形。
#[derive(Debug, Clone, Deserialize)]
pub struct Item {
    #[serde(default)]
    pub index: String,
    /// 左文脈。LM によるリランクで使う。
    #[serde(default)]
    pub context_text: String,
    /// 読み(カタカナ)。
    pub input: String,
    /// 許容する変換結果。
    pub expected_output: Vec<String>,
    /// 打ったキー(ローマ字)。あれば `input` の代わりに、これを製品と同じ表(Composer)で読みにして変換する。
    /// `input` は意図した読みのまま残す(打ち間違いのセットでは、打ったキーの読みと違う)。
    #[serde(default)]
    pub romaji: Option<String>,
}

/// 打鍵の間隔(ミリ秒)。キーの並びの時刻を作るのに使う(段 2c まで変換には効かない)。
const KEY_INTERVAL_MS: u64 = 120;

impl Item {
    /// 変換に渡す読み(カタカナ)と打ったキー。`romaji` がなければ `input` をそのまま読みにする。
    pub fn typed(&self) -> (String, Vec<asteria_engine::KeyStroke>) {
        let Some(romaji) = &self.romaji else {
            return (hira_to_kata(&self.input), Vec::new());
        };
        let mut composer = asteria_composer::Composer::default();
        let mut keys = Vec::new();
        for (i, k) in romaji.chars().enumerate() {
            composer.push(k);
            keys.push(asteria_engine::KeyStroke {
                key: k.to_string(),
                time_ms: i as u64 * KEY_INTERVAL_MS,
            });
        }
        composer.flush();
        // 記号は Mozc の既定(全角の句読点)に合わせる。製品では読みを作るのは Mozc(ADR 0093 の段 2)。
        let reading = composer
            .reading()
            .chars()
            .map(|c| match c {
                '?' => '？',
                '!' => '！',
                ',' => '、',
                '.' => '。',
                _ => c,
            })
            .collect::<String>();
        (hira_to_kata(&reading), keys)
    }

    /// 打ったキーの読みが、意図した読み(`input`)と違うか。打ち間違いのない問題でこれが真なら、
    /// ローマ字の作り方か表の誤り。
    pub fn reading_differs(&self) -> bool {
        self.romaji.is_some() && self.typed().0 != hira_to_kata(&self.input)
    }
}

/// 1問の結果。
#[derive(Debug, Clone, Serialize)]
pub struct ItemResult {
    pub index: String,
    pub input: String,
    pub expected: Vec<String>,
    pub top: Vec<String>,
    /// 正解が第何位に出たか(1 始まり)。上位 10 件になければ `None`。
    pub rank: Option<usize>,
    /// 第1候補と最も近い正解との編集距離。
    pub edits: usize,
    /// その正解の文字数。
    pub chars: usize,
}

/// 評価セット全体の指標。
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub name: String,
    pub items: usize,
    pub acc_at_1: f64,
    pub acc_at_10: f64,
    /// 文字誤り率(全問の編集距離の和 / 正解の文字数の和)。
    pub cer: f64,
    /// LM で採点できず、ラティスの順のままにした問題の数。
    pub lm_failures: usize,
    /// 打ったキー(`romaji`)の読みが、意図した読みと違う問題の数。
    pub reading_differs: usize,
    pub results: Vec<ItemResult>,
}

/// 候補の並べ替え。
pub trait Reorder {
    /// `candidates`(表記とラティスのコスト、コストの昇順)の新しい順。採点できなければ `None`。
    fn reorder(&mut self, item: &Item, candidates: &[(String, i64)]) -> Option<Vec<usize>>;

    /// 生成候補の追加も含めて並べ替えられた候補列 `(surfaces, scores_or_order)` を返す。
    fn reorder_surfaces(
        &mut self,
        item: &Item,
        candidates: &[(String, i64)],
    ) -> Option<Vec<(String, i64)>> {
        let order = self.reorder(item, candidates)?;
        Some(order.into_iter().map(|i| candidates[i].clone()).collect())
    }
}

/// LM によるリランク(6.2 モード A)。候補を S(c) の降順に並べ替える。
#[derive(Debug)]
pub struct Rerank<S> {
    pub scorer: S,
    pub weights: ScoreWeights,
}

impl<S: Scorer> Reorder for Rerank<S> {
    fn reorder(&mut self, item: &Item, candidates: &[(String, i64)]) -> Option<Vec<usize>> {
        let request = RerankRequest {
            left_context: item.context_text.clone(),
            reading: item.input.clone(),
            candidates: candidates.iter().map(|(s, _)| s.clone()).collect(),
        };
        let generation = Generation::new();
        let lm = self
            .scorer
            .score(&request, &generation.token(generation.current()))?;
        let costs: Vec<i64> = candidates.iter().map(|&(_, cost)| cost).collect();
        self.weights.order(&lm, &costs)
    }

    fn reorder_surfaces(
        &mut self,
        item: &Item,
        candidates: &[(String, i64)],
    ) -> Option<Vec<(String, i64)>> {
        // 製品の DLL と同じ手順(asteria-engine、docs/adr/0093)。
        let generation = Generation::new();
        asteria_engine::rank_surfaces(
            &mut self.scorer,
            &self.weights,
            &item.context_text,
            &item.input,
            candidates,
            &generation.token(generation.current()),
        )
    }
}

/// 上位何件まで見るか(Acc@10)。
const TOP: usize = 10;

/// 文字単位の編集距離。
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(ca != cb);
            cur[j + 1] = sub.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

fn hira_to_kata(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{3041}'..='\u{3096}' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// 1問を変換して採点する。`rerank` があればラティスの上位 `k` 件を並べ替える。
/// 採点できなかったときはラティスの順のままにし、2つ目の値を true にする。
pub fn evaluate_item<'r>(
    dict: &Dictionary,
    item: &Item,
    rerank: Option<(&mut (dyn Reorder + 'r), usize)>,
) -> (ItemResult, bool) {
    let mut lattice = Lattice::new(Config::default());
    let (reading_kata, _keys) = item.typed();
    lattice.set_reading(dict, &reading_kata);
    let eval_item = Item {
        input: reading_kata,
        ..item.clone()
    };
    let k = rerank.as_ref().map_or(0, |&(_, k)| k);
    let mut cands: Vec<(String, i64)> =
        generate_multi_boundary_sentences(&lattice, dict, TOP.max(k))
            .into_iter()
            .map(|h| (h.surface(), h.cost))
            .collect();
    let mut failed = false;
    if let Some((reorder, k)) = rerank {
        let head = &cands[..k.min(cands.len())];
        match reorder.reorder_surfaces(&eval_item, head) {
            Some(reordered) => {
                cands.splice(..head.len(), reordered);
            }
            None => failed = true,
        }
    }
    let top: Vec<String> = cands.into_iter().take(TOP).map(|(s, _)| s).collect();
    (score_item(item, top), failed)
}

/// 上位の候補を正解と比べる。
fn score_item(item: &Item, top: Vec<String>) -> ItemResult {
    let rank = top
        .iter()
        .position(|t| item.expected_output.contains(t))
        .map(|i| i + 1);
    let first = top.first().map(String::as_str).unwrap_or_default();
    let (edits, chars) = item
        .expected_output
        .iter()
        .map(|e| (edit_distance(first, e), e.chars().count()))
        .min()
        .unwrap_or((0, 0));
    ItemResult {
        index: item.index.clone(),
        input: item.input.clone(),
        expected: item.expected_output.clone(),
        top,
        rank,
        edits,
        chars,
    }
}

/// 評価セットを一括で実行する。`rerank` は並べ替えと、並べ替える上位の件数。
pub fn evaluate<'r>(
    dict: &Dictionary,
    name: &str,
    items: &[Item],
    mut rerank: Option<(&mut (dyn Reorder + 'r), usize)>,
) -> Report {
    let mut lm_failures = 0;
    let mut results = Vec::with_capacity(items.len());
    for item in items {
        let r = rerank.as_mut().map(|(re, k)| (&mut **re, *k));
        let (result, failed) = evaluate_item(dict, item, r);
        lm_failures += usize::from(failed);
        results.push(result);
    }
    make_report(name, items, results, lm_failures)
}

/// 評価セットを製品と同じ手順(asteria-engine の `Engine::choose`)で一括で実行する。
pub fn evaluate_engine(engine: &mut asteria_engine::Engine, name: &str, items: &[Item]) -> Report {
    let mut lm_failures = 0;
    let mut results = Vec::with_capacity(items.len());
    for item in items {
        let (reading, keys) = item.typed();
        let request = asteria_engine::ChooseRequest {
            keys,
            reading,
            left_context: item.context_text.clone(),
            ..asteria_engine::ChooseRequest::default()
        };
        let generation = Generation::new();
        let r = engine.choose(&request, &generation.token(generation.current()));
        lm_failures += usize::from(r.ai == asteria_engine::AiOutcome::Failed);
        let top: Vec<String> = r
            .choices
            .iter()
            .take(TOP)
            .map(asteria_engine::Choice::surface)
            .collect();
        results.push(score_item(item, top));
    }
    make_report(name, items, results, lm_failures)
}

fn make_report(name: &str, items: &[Item], results: Vec<ItemResult>, lm_failures: usize) -> Report {
    let n = results.len().max(1) as f64;
    let hits = |k: usize| {
        results
            .iter()
            .filter(|r| r.rank.is_some_and(|x| x <= k))
            .count()
    };
    let edits: usize = results.iter().map(|r| r.edits).sum();
    let chars: usize = results.iter().map(|r| r.chars).sum();
    Report {
        name: name.to_owned(),
        items: results.len(),
        acc_at_1: hits(1) as f64 / n,
        acc_at_10: hits(TOP) as f64 / n,
        cer: if chars == 0 {
            0.0
        } else {
            edits as f64 / chars as f64
        },
        lm_failures,
        reading_differs: items.iter().filter(|i| i.reading_differs()).count(),
        results,
    }
}

/// Markdown の表にする(REQ-14-1)。
pub fn to_markdown(reports: &[Report]) -> String {
    let mut out = String::from(
        "| 評価セット | 件数 | Acc@1 | Acc@10 | CER |\n| --- | ---: | ---: | ---: | ---: |\n",
    );
    for r in reports {
        let _ = writeln!(
            out,
            "| {} | {} | {:.1}% | {:.1}% | {:.2}% |",
            r.name,
            r.items,
            r.acc_at_1 * 100.0,
            r.acc_at_10 * 100.0,
            r.cer * 100.0
        );
    }
    out
}
