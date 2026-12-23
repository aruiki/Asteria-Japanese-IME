#![allow(clippy::unwrap_used)]

use asteria_dict::{DictBuilder, Dictionary};
use proptest::prelude::*;

use super::*;

/// 品詞は 0: BOS/EOS、1: 名詞、2: 助詞、3: 形容詞、4: 助動詞、5: 接頭辞(オ)、
/// 6: サ変名詞、7: サ変動詞「する」。
fn dict() -> Dictionary {
    let mut b = DictBuilder::new();
    for (r, s, id, cost) in [
        ("キョウ", "今日", 1, 1000),
        ("キョウ", "京", 1, 3000),
        ("キョ", "巨", 1, 4000),
        ("ウ", "鵜", 1, 5000),
        ("ハ", "は", 2, 200),
        ("ハ", "葉", 1, 3000),
        ("イイ", "いい", 3, 800),
        ("イ", "胃", 1, 3000),
        ("テンキ", "天気", 1, 1000),
        ("テン", "点", 1, 2000),
        ("キ", "木", 1, 2500),
        ("デス", "です", 4, 300),
        ("オ", "お", 5, 500),
        ("キシャ", "帰社", 6, 1000),
        ("シタ", "した", 7, 500),
        ("チャ", "茶", 1, 1500),
    ] {
        b.add(r, s, id, id, cost, 0).unwrap();
    }
    // 名詞→助詞、助詞→形容詞などを安く、名詞→名詞を高くする。
    let mut conn = vec![500i16; 64];
    for (rid, lid, c) in [
        (1, 2, 0),
        (2, 3, 0),
        (3, 1, 100),
        (1, 4, 100),
        (4, 0, 0),
        (1, 1, 1500),
    ] {
        conn[rid * 8 + lid] = c;
    }
    b.set_connection(8, 8, conn).unwrap();
    use asteria_dict::PosClass::*;
    b.set_pos_classes(vec![
        Content, Content, Function, Content, Function, Prefix, SahenNoun, SuruVerb,
    ]);
    Dictionary::from_bytes(b.build().unwrap()).unwrap()
}

fn config() -> Config {
    Config {
        unknown_id: 1,
        unknown_cost_per_char: 10_000,
    }
}

fn convert(dict: &Dictionary, reading: &str) -> (String, i64) {
    let mut l = Lattice::new(config());
    l.set_reading(dict, reading);
    best(&l, dict)
}

fn best(l: &Lattice, dict: &Dictionary) -> (String, i64) {
    let (path, cost) = l.best_path(dict).unwrap();
    (
        path.iter()
            .map(|n| n.surface.as_str())
            .collect::<Vec<_>>()
            .join("/"),
        cost,
    )
}

#[test]
fn best_path_uses_dictionary_and_connection() {
    let d = dict();
    assert_eq!(
        convert(&d, "キョウハイイテンキデス").0,
        "今日/は/いい/天気/です"
    );
}

#[test]
fn unknown_words_always_complete_the_path() {
    let d = dict();
    let (s, cost) = convert(&d, "キョウハヌ");
    assert_eq!(s, "今日/は/ぬ");
    assert!(cost > 10_000);
    assert_eq!(convert(&d, "ヌヌ").0, "ぬぬ");
}

#[test]
fn empty_reading_has_no_path() {
    let d = dict();
    let mut l = Lattice::new(config());
    l.set_reading(&d, "");
    assert!(l.best_path(&d).is_none());
}

#[test]
fn nodes_are_placed_at_every_start() {
    let d = dict();
    let mut l = Lattice::new(config());
    l.set_reading(&d, "キョウ");
    let dict_nodes: Vec<_> = l
        .nodes()
        .filter(|n| !n.unknown)
        .map(|n| (n.start, n.end, n.surface.as_str()))
        .collect();
    for want in [(0, 3, "今日"), (0, 3, "京"), (0, 2, "巨"), (2, 3, "鵜")] {
        assert!(
            dict_nodes.contains(&want),
            "{want:?} がない: {dict_nodes:?}"
        );
    }
    // 未知語は 1 文字から全長まで、各開始位置にある。
    assert_eq!(l.nodes().filter(|n| n.unknown).count(), 2 * (3 + 2 + 1));
}

#[test]
fn appending_reuses_earlier_nodes() {
    let d = dict();
    let mut l = Lattice::new(config());
    l.set_reading(&d, "キョウハイイテンキ");
    let before = l.nodes().filter(|n| n.end <= 5).count();
    l.set_reading(&d, "キョウハイイテンキデス");
    assert_eq!(l.nodes().filter(|n| n.end <= 5).count(), before);
    assert_eq!(best(&l, &d), convert(&d, "キョウハイイテンキデス"));
}

proptest! {
    /// どう編集しても、差分構築の結果は一から作った結果と同じ(REQ-5-7)。
    #[test]
    fn incremental_equals_fresh(
        steps in proptest::collection::vec("[キョウハイテンデスヌ]{0,10}", 1..6)
    ) {
        let d = dict();
        let mut l = Lattice::new(config());
        for reading in &steps {
            l.set_reading(&d, reading);
            let mut fresh = Lattice::new(config());
            fresh.set_reading(&d, reading);
            let mut a: Vec<_> = l.nodes().cloned().collect();
            let mut b: Vec<_> = fresh.nodes().cloned().collect();
            a.sort_by(|x, y| format!("{x:?}").cmp(&format!("{y:?}")));
            b.sort_by(|x, y| format!("{x:?}").cmp(&format!("{y:?}")));
            prop_assert_eq!(a, b);
            if !reading.is_empty() {
                prop_assert_eq!(best(&l, &d), best(&fresh, &d));
            }
        }
    }
}

/// 実際のシステム辞書での確認。`just dict` のあと `cargo test -- --ignored` で動かす。
#[test]
#[ignore]
fn converts_with_system_dictionary() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/asteria/system.dict");
    let d = Dictionary::from_bytes(std::fs::read(path).unwrap()).unwrap();
    let mut l = Lattice::new(Config::default());
    let mut reading = String::new();
    let started = std::time::Instant::now();
    for c in "キョウハイイテンキデスネ".chars() {
        reading.push(c);
        l.set_reading(&d, &reading);
    }
    let per_key = started.elapsed() / 12;
    let (s, _) = best(&l, &d);
    println!("{s} ({per_key:?}/キー)");
    assert_eq!(s.replace('/', ""), "今日はいい天気ですね");

    let started = std::time::Instant::now();
    let cands = l.n_best(&d, DEFAULT_N_BEST);
    println!("N-best {} 件 ({:?})", cands.len(), started.elapsed());
    for c in cands.iter().take(5) {
        println!("  {} {}", c.cost, c.surface());
    }
    assert_eq!(cands.len(), DEFAULT_N_BEST);
    assert_eq!(cands[0].surface(), "今日はいい天気ですね");

    for reading in [
        "キョウハイイテンキデスネ",
        "ワタシハガッコウニイキマシタ",
        "オチャヲノンデイル",
    ] {
        let mut l = Lattice::new(Config::default());
        l.set_reading(&d, reading);
        let (path, _) = l.best_path(&d).unwrap();
        let segs: Vec<String> = segment(&d, &path).iter().map(|s| s.surface()).collect();
        println!("{}", segs.join(" | "));
    }

    let reading = "キョウハイイテンキデスネ";
    let mut l = Lattice::new(Config::default());
    l.set_reading(&d, reading);
    let nbest = l.n_best(&d, DEFAULT_N_BEST);
    let started = std::time::Instant::now();
    let cands = segment_candidates(&d, Config::default(), reading, &nbest, 0, 3, &[]);
    println!(
        "キョウ の候補 {} 件 ({:?}): {:?}",
        cands.len(),
        started.elapsed(),
        &cands[..10]
    );
    assert_eq!(cands[0], "今日");
}

#[test]
fn n_best_is_sorted_unique_and_starts_with_best_path() {
    let d = dict();
    let mut l = Lattice::new(config());
    l.set_reading(&d, "キョウハイイテンキ");
    let cands = l.n_best(&d, 10);
    assert_eq!(cands.len(), 10);
    let (best_nodes, best_cost) = l.best_path(&d).unwrap();
    assert_eq!(cands[0].cost, best_cost);
    assert_eq!(cands[0].nodes, best_nodes);
    assert!(cands.windows(2).all(|w| w[0].cost <= w[1].cost));
    let mut surfaces: Vec<_> = cands.iter().map(|c| c.surface()).collect();
    surfaces.sort();
    surfaces.dedup();
    assert_eq!(surfaces.len(), 10, "表記の重複を除く");
    assert!(cands.iter().any(|c| c.surface() == "京はいい天気"));
    for c in &cands {
        // 経路は読み全体を隙間なく覆う。
        assert_eq!(c.nodes.first().unwrap().start, 0);
        assert_eq!(c.nodes.last().unwrap().end, 9);
        assert!(c.nodes.windows(2).all(|w| w[0].end == w[1].start));
    }
}

#[test]
fn n_best_of_empty_reading_is_empty() {
    let d = dict();
    let l = Lattice::new(config());
    assert!(l.n_best(&d, 5).is_empty());
}

proptest! {
    /// N-best のコストは、その経路を実際に数え直したコストと一致する。
    #[test]
    fn n_best_costs_are_exact(reading in "[キョウハイテンデス]{1,8}") {
        let d = dict();
        let mut l = Lattice::new(config());
        l.set_reading(&d, &reading);
        for c in l.n_best(&d, 20) {
            let mut cost = 0i64;
            let mut prev_rid = BOS_EOS_ID;
            for n in &c.nodes {
                cost += i64::from(d.connection_cost(prev_rid, n.lid)) + i64::from(n.cost);
                prev_rid = n.rid;
            }
            cost += i64::from(d.connection_cost(prev_rid, BOS_EOS_ID));
            prop_assert_eq!(cost, c.cost);
        }
    }
}

fn segments(d: &Dictionary, reading: &str) -> Vec<String> {
    let mut l = Lattice::new(config());
    l.set_reading(d, reading);
    let (path, _) = l.best_path(d).unwrap();
    let segs = segment(d, &path);
    // 文節は読みを隙間なく覆う。
    assert_eq!(segs.first().unwrap().start, 0);
    assert_eq!(segs.last().unwrap().end, reading.chars().count());
    assert!(segs.windows(2).all(|w| w[0].end == w[1].start));
    segs.iter().map(|s| s.surface()).collect()
}

#[test]
fn segments_are_content_word_plus_function_words() {
    let d = dict();
    assert_eq!(
        segments(&d, "キョウハイイテンキデス"),
        ["今日は", "いい", "天気です"]
    );
}

#[test]
fn prefix_joins_the_next_word() {
    let d = dict();
    assert_eq!(segments(&d, "オチャハ"), ["お茶は"]);
}

#[test]
fn fixed_boundary_is_never_crossed() {
    let d = dict();
    let mut l = Lattice::new(config());
    l.set_reading(&d, "キョウハ");
    // 境界なしなら「今日/は」。2 文字目で切ると「巨」と「ウハ」側に分かれる。
    let (path, _) = l.best_path_with_boundaries(&d, &[]).unwrap();
    assert_eq!(
        path.iter().map(|n| n.surface.as_str()).collect::<String>(),
        "今日は"
    );
    let (path, _) = l.best_path_with_boundaries(&d, &[2]).unwrap();
    assert!(path.iter().all(|n| !(n.start < 2 && 2 < n.end)));
    assert!(path.iter().any(|n| n.end == 2));
    let segs = segment_with_boundaries(&d, &path, &[2]);
    assert_eq!(segs[0].end, 2);
    assert_eq!(segs.last().unwrap().end, 4);
}

#[test]
fn boundary_splits_function_words_too() {
    let d = dict();
    let mut l = Lattice::new(config());
    l.set_reading(&d, "キョウハ");
    let (path, _) = l.best_path_with_boundaries(&d, &[3]).unwrap();
    let segs: Vec<String> = segment_with_boundaries(&d, &path, &[3])
        .iter()
        .map(|s| s.surface())
        .collect();
    assert_eq!(segs, ["今日", "は"]);
}

#[test]
fn segment_candidates_follow_req_5_8_order() {
    let d = dict();
    let mut l = Lattice::new(config());
    let reading = "キョウハイイテンキ";
    l.set_reading(&d, reading);
    let nbest = l.n_best(&d, 50);
    let cands = segment_candidates(&d, config(), reading, &nbest, 0, 3, &["kyou".into()]);
    // 文全体の N-best に出た表記が先。
    assert_eq!(cands[0], "今日");
    assert!(cands.contains(&"京".to_owned()));
    // 文字種変換と extra が後ろに付く。
    let tail: Vec<&str> = cands
        .iter()
        .rev()
        .take(4)
        .rev()
        .map(String::as_str)
        .collect();
    assert_eq!(tail, ["きょう", "キョウ", "ｷｮｳ", "kyou"]);
    let mut dedup = cands.clone();
    dedup.sort();
    dedup.dedup();
    assert_eq!(dedup.len(), cands.len());
    assert!(cands.len() <= MAX_SEGMENT_CANDIDATES);
    assert!(segment_candidates(&d, config(), reading, &nbest, 5, 99, &[]).is_empty());
}

#[test]
fn halfwidth_katakana() {
    assert_eq!(to_halfwidth_katakana("ガッコウ・パーティー"), "ｶﾞｯｺｳ･ﾊﾟｰﾃｨｰ");
    assert_eq!(to_halfwidth_katakana("ヴァ漢a"), "ｳﾞｧ漢a");
}

proptest! {
    /// 固定境界つきの最小経路は、どの境界もまたがず読み全体を覆う。
    #[test]
    fn boundaries_are_respected(
        reading in "[キョウハイテンデス]{1,10}",
        cuts in proptest::collection::vec(1usize..10, 0..3),
    ) {
        let d = dict();
        let mut l = Lattice::new(config());
        l.set_reading(&d, &reading);
        let len = reading.chars().count();
        let cuts: Vec<usize> = cuts.into_iter().filter(|&c| c < len).collect();
        let (path, _) = l.best_path_with_boundaries(&d, &cuts).unwrap();
        prop_assert_eq!(path.first().unwrap().start, 0);
        prop_assert_eq!(path.last().unwrap().end, len);
        for n in &path {
            prop_assert!(cuts.iter().all(|&b| !(n.start < b && b < n.end)));
        }
        let segs = segment_with_boundaries(&d, &path, &cuts);
        for &b in &cuts {
            prop_assert!(segs.iter().any(|s| s.start == b));
        }
    }
}

#[test]
fn digits_form_one_segment() {
    let d = dict();
    assert_eq!(segments(&d, "123キョウ"), ["123", "今日"]);
}

#[test]
fn suru_joins_only_after_sahen_noun() {
    let d = dict();
    assert_eq!(segments(&d, "キシャシタ"), ["帰社した"]);
    assert_eq!(segments(&d, "キョウハシタ"), ["今日は", "した"]);
}

proptest! {
    /// コストだけを求める計算は、ラティスの一番安い経路のコストと同じ(語を使い回しても変わらない)。
    #[test]
    fn best_cost_equals_the_best_path(
        readings in proptest::collection::vec("[キョウハイテンデスオシャタヌ]{0,12}", 1..8)
    ) {
        let d = dict();
        let mut costs = BestCost::new(&d, config());
        for reading in readings {
            let mut lattice = Lattice::new(config());
            lattice.set_reading(&d, &reading);
            let chars: Vec<char> = reading.chars().collect();
            prop_assert_eq!(costs.of(&chars), lattice.best_path(&d).map(|(_, c)| c));
        }
    }
}

/// 前の語の選び方を使い回さない前の計算(2026-12-22 まで製品で使っていたもの)。
fn direct_viterbi(l: &Lattice, dict: &Dictionary, cut: Option<usize>) -> Vec<Option<i64>> {
    let allowed = |n: &Node| !cut.is_some_and(|b| n.start < b && b < n.end);
    let mut order: Vec<usize> = (0..l.nodes.len())
        .filter(|&i| allowed(&l.nodes[i].node))
        .collect();
    order.sort_by_key(|&i| l.nodes[i].node.start);
    let mut best: Vec<Option<(i64, Option<usize>)>> = vec![None; l.nodes.len()];
    for i in order {
        let n = &l.nodes[i].node;
        let pick = if n.start == 0 {
            Some((i64::from(dict.connection_cost(BOS_EOS_ID, n.lid)), None))
        } else {
            l.by_end[n.start]
                .iter()
                .filter_map(|&p| {
                    let c = i64::from(dict.connection_cost(l.nodes[p].node.rid, n.lid));
                    Some((best[p]?.0 + c, p))
                })
                .min_by(|a, b| l.compare(*a, *b))
                .map(|(c, p)| (c, Some(p)))
        };
        best[i] = pick.map(|(c, p)| (c + i64::from(n.cost), p));
    }
    // 一番良い経路のノードの番号を、文末から順に並べる。
    let ends = l.by_end.last().unwrap().iter().filter_map(|&i| {
        let c = i64::from(dict.connection_cost(l.nodes[i].node.rid, BOS_EOS_ID));
        Some((best[i]?.0 + c, i))
    });
    let Some((total, last)) = ends.min_by(|a, b| l.compare(*a, *b)) else {
        return Vec::new();
    };
    let mut path = vec![Some(total)];
    let mut cur = Some(last);
    while let Some(i) = cur {
        path.push(Some(i as i64));
        cur = best[i].and_then(|(_, p)| p);
    }
    path
}

proptest! {
    /// 選び方を使い回しても、コストも経路も、区切りを決めたときの経路も変わらない。
    #[test]
    fn viterbi_equals_the_direct_computation(
        reading in "[キョウハイテンデスオシャタヌ]{1,14}",
        cut in 1usize..14,
    ) {
        let d = dict();
        let mut l = Lattice::new(config());
        l.set_reading(&d, &reading);
        let number = |n: &Node| l.nodes.iter().position(|s| std::ptr::eq(&s.node, n));
        let path = |p: Option<(Vec<&Node>, i64)>| {
            p.map_or(Vec::new(), |(nodes, total)| {
                let nodes = nodes.into_iter().rev().map(|n| number(n).map(|i| i as i64));
                std::iter::once(Some(total)).chain(nodes).collect()
            })
        };
        prop_assert_eq!(path(l.best_path(&d)), direct_viterbi(&l, &d, None));
        let cut = cut.min(reading.chars().count());
        prop_assert_eq!(
            path(l.best_path_with_boundaries(&d, &[cut])),
            direct_viterbi(&l, &d, Some(cut))
        );
    }
}

#[test]
fn spelled_finds_the_words_of_a_sentence() {
    let d = dict();
    let mut l = Lattice::new(config());
    l.set_reading(&d, "キョウハイイテンキデス");
    let words = |surface: &str| {
        l.spelled(&d, surface).map(|(path, _)| {
            path.iter()
                .map(|n| (n.start, n.end, n.surface.clone()))
                .collect::<Vec<_>>()
        })
    };
    let w = |s: usize, e: usize, t: &str| (s, e, t.to_owned());
    assert_eq!(
        words("京はいい天気です"),
        Some(vec![
            w(0, 3, "京"),
            w(3, 4, "は"),
            w(4, 6, "いい"),
            w(6, 9, "天気"),
            w(9, 11, "です"),
        ])
    );
    // 辞書にない書き方(かなのまま)は未知語で綴る。
    assert!(words("今日はいいテンキです").is_some());
    // 読みの違う文・途中までの文は綴れない。
    assert_eq!(words("今日はいい点です"), None);
    assert_eq!(words("今日はいい"), None);
    assert_eq!(words(""), None);
}

proptest! {
    /// N-best のどの文も綴れて、コストはその文の一番安い経路(N-best のコスト)と同じ。
    #[test]
    fn spelled_cost_equals_the_n_best_cost(reading in "[キョウハイテンデスオシャタヌ]{1,10}") {
        let d = dict();
        let mut l = Lattice::new(config());
        l.set_reading(&d, &reading);
        for c in l.n_best(&d, 20) {
            let (path, cost) = l.spelled(&d, &c.surface()).unwrap();
            prop_assert_eq!(cost, c.cost);
            prop_assert_eq!(path.iter().map(|n| n.surface.as_str()).collect::<String>(), c.surface());
            prop_assert_eq!(path.last().unwrap().end, reading.chars().count());
        }
    }
}

/// 選びやすくした語は、辞書の 1 位でなくても選ばれる。ほかの所は変わらない。
#[test]
fn favored_words_win_over_cheaper_ones() {
    let d = dict();
    let mut l = Lattice::new(config());
    l.set_reading(&d, "キョウハイイテンキデス");
    let best = |l: &Lattice| {
        let (path, _) = l.best_path(&d).unwrap();
        path.iter().map(|n| n.surface.as_str()).collect::<String>()
    };
    assert_eq!(best(&l), "今日はいい天気です");
    l.favor(&d, |n| {
        if n.surface == "京" && n.start == 0 {
            2500
        } else {
            0
        }
    });
    assert_eq!(best(&l), "京はいい天気です");
}
