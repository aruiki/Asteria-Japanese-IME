#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::time::Duration;

use asteria_dict::{DictBuilder, Dictionary, PosClass};
use asteria_lm::rerank::{CancelToken, Generation, GenerationResult, RerankRequest, Scorer};
use asteria_lm::ScoreWeights;

use super::*;

fn dict() -> Arc<Dictionary> {
    let mut b = DictBuilder::new();
    for (r, s, id, cost) in [
        ("キョウ", "今日", 1, 1000),
        ("キョウ", "京", 1, 3000),
        ("ハ", "は", 2, 200),
        ("テンキ", "天気", 1, 1000),
        ("テンキ", "転機", 1, 3000),
    ] {
        b.add(r, s, id, id, cost, 0).unwrap();
    }
    b.set_connection(3, 3, vec![0; 9]).unwrap();
    b.set_pos_classes(vec![
        PosClass::Content,
        PosClass::Content,
        PosClass::Function,
    ]);
    Arc::new(Dictionary::from_bytes(b.build().unwrap()).unwrap())
}

/// 指定した表記を最高点にし、`generated` があれば候補に足す採点器。
struct Prefer {
    best: &'static str,
    generated: Option<&'static str>,
    delay: Duration,
    seen: Arc<std::sync::Mutex<Vec<String>>>,
}

impl Prefer {
    fn new(best: &'static str) -> Self {
        Self {
            best,
            generated: None,
            delay: Duration::ZERO,
            seen: Arc::default(),
        }
    }
}

impl Scorer for Prefer {
    fn score(&mut self, request: &RerankRequest, _cancel: &CancelToken) -> Option<Vec<f32>> {
        Some(
            request
                .candidates
                .iter()
                .map(|c| if c == self.best { 1.0 } else { 0.0 })
                .collect(),
        )
    }

    fn score_and_generate(
        &mut self,
        request: &RerankRequest,
        cancel: &CancelToken,
    ) -> Option<GenerationResult> {
        let start = std::time::Instant::now();
        while start.elapsed() < self.delay {
            if cancel.is_cancelled() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if let Ok(mut s) = self.seen.lock() {
            s.clone_from(&request.candidates);
        }
        let mut candidates = request.candidates.clone();
        if let Some(g) = self.generated {
            candidates.push(g.to_owned());
        }
        let scores = candidates
            .iter()
            .map(|c| if c == self.best { 1.0 } else { 0.0 })
            .collect();
        Some(GenerationResult {
            is_generated: vec![false; candidates.len()],
            candidates,
            scores,
            includes_llm: true,
            pure_lm_ranking: true,
        })
    }
}

fn req(reading: &str) -> ChooseRequest {
    ChooseRequest {
        reading: reading.into(),
        ..ChooseRequest::default()
    }
}

fn no_cancel() -> CancelToken {
    let g = Generation::new();
    g.token(g.current())
}

#[test]
fn without_scorer_keeps_lattice_order() {
    let mut e = Engine::new(dict(), None, ScoreWeights::default(), DEFAULT_K);
    let r = e.choose(&req("きょうはてんき"), &no_cancel());
    assert_eq!(r.ai, AiOutcome::NoScorer);
    assert_eq!(r.choices[0].surface(), "今日は天気");
    assert_eq!(r.choices[0].source, Source::Lattice);
    assert_eq!(r.choices[0].reading, "キョウハテンキ");
    // 文節の読みの文字数の和は読みの文字数。
    let sum: usize = r.choices[0].segments.iter().map(|(n, _)| n).sum();
    assert_eq!(sum, 7);
}

#[test]
fn scorer_reorders_and_keeps_lattice_segments() {
    let mut e = Engine::new(
        dict(),
        Some(Box::new(Prefer::new("今日は転機"))),
        ScoreWeights::default(),
        DEFAULT_K,
    );
    let r = e.choose(&req("キョウハテンキ"), &no_cancel());
    assert_eq!(r.ai, AiOutcome::Ranked);
    assert_eq!(r.choices[0].surface(), "今日は転機");
    assert_eq!(r.choices[0].source, Source::Lattice);
    assert!(r.choices[0].segments.len() >= 2, "{:?}", r.choices[0]);
    // 同じ表記は 1 回だけ。
    let mut s: Vec<String> = r.choices.iter().map(Choice::surface).collect();
    let n = s.len();
    s.sort();
    s.dedup();
    assert_eq!(s.len(), n);
}

#[test]
fn extra_sentences_are_scored_and_keep_their_segments() {
    let scorer = Prefer::new("京は天気");
    let seen = Arc::clone(&scorer.seen);
    let mut e = Engine::new(
        dict(),
        Some(Box::new(scorer)),
        ScoreWeights::default(),
        DEFAULT_K,
    );
    let mut request = req("キョウハテンキ");
    request.extra = vec![
        SentenceCandidate {
            segments: vec![(3, "京は".into()), (3, "天気".into())],
        },
        // ラティスと同じ表記は足さない。
        SentenceCandidate {
            segments: vec![(7, "今日は天気".into())],
        },
        SentenceCandidate {
            segments: vec![(4, "共は".into()), (3, "天気".into())],
        },
    ];
    let r = e.choose(&request, &no_cancel());
    let seen = seen.lock().unwrap().clone();
    assert!(seen.contains(&"共は天気".to_owned()), "{seen:?}");
    assert_eq!(
        seen.iter().filter(|s| s.as_str() == "今日は天気").count(),
        1
    );
    let extra = r
        .choices
        .iter()
        .find(|c| c.surface() == "共は天気")
        .unwrap();
    assert_eq!(extra.source, Source::Extra);
    assert_eq!(extra.segments, vec![(4, "共は".into()), (3, "天気".into())]);
}

#[test]
fn generated_candidate_is_one_segment_over_the_reading() {
    let mut scorer = Prefer::new("強は天気");
    scorer.generated = Some("強は天気");
    let mut e = Engine::new(
        dict(),
        Some(Box::new(scorer)),
        ScoreWeights::default(),
        DEFAULT_K,
    );
    let r = e.choose(&req("キョウハテンキ"), &no_cancel());
    assert_eq!(r.choices[0].source, Source::Generated);
    assert_eq!(r.choices[0].segments, vec![(7, "強は天気".into())]);
}

#[test]
fn handle_chooses_and_times_out() {
    let h = EngineHandle::spawn(|| {
        Ok(Engine::new(
            dict(),
            Some(Box::new(Prefer::new("今日は転機"))),
            ScoreWeights::default(),
            DEFAULT_K,
        ))
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while h.status() == EngineStatus::Loading && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let r = h
        .choose(req("キョウハテンキ"), Duration::from_secs(5))
        .unwrap();
    assert_eq!(r.choices[0].surface(), "今日は転機");

    let slow = EngineHandle::spawn(|| {
        let mut s = Prefer::new("今日は転機");
        s.delay = Duration::from_secs(10);
        Ok(Engine::new(
            dict(),
            Some(Box::new(s)),
            ScoreWeights::default(),
            DEFAULT_K,
        ))
    });
    while slow.status() == EngineStatus::Loading {
        std::thread::sleep(Duration::from_millis(5));
    }
    let t = std::time::Instant::now();
    assert_eq!(
        slow.choose(req("キョウハテンキ"), Duration::from_millis(50)),
        Err(ChooseError::Timeout)
    );
    // 打ち切ったので、終わらせるのに 10 秒待たない。
    drop(slow);
    assert!(t.elapsed() < Duration::from_secs(5));
}

#[test]
fn handle_reports_load_failure() {
    let h = EngineHandle::spawn(|| anyhow::bail!("モデルがない"));
    while h.status() == EngineStatus::Loading {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(matches!(
        h.choose(req("キョウ"), Duration::from_millis(10)),
        Err(ChooseError::Failed(_))
    ));
}

#[test]
fn learn_without_history_is_noop() {
    let e = Engine::new(dict(), None, ScoreWeights::default(), DEFAULT_K);
    e.learn(
        "キョウハテンキ",
        "",
        &[LearnSegment {
            reading: "キョウハ".into(),
            chosen: "京は".into(),
            first: "今日は".into(),
        }],
    );
}

fn c(s: &str) -> (String, i64) {
    (s.to_owned(), 0)
}

#[test]
fn place_extras_fits_extras_in_window() {
    let lattice: Vec<_> = ["a", "b", "c", "d", "e", "f"].iter().map(|s| c(s)).collect();
    // 外の文がなければラティスのまま。
    assert_eq!(place_extras(&lattice, vec![], 4), lattice);
    // 外の文は窓の半分まで譲られ、窓の中に入る。
    let out = place_extras(&lattice, vec![c("x"), c("y"), c("z")], 4);
    let s: Vec<&str> = out.iter().map(|(s, _)| s.as_str()).collect();
    assert_eq!(s, ["a", "b", "x", "y", "z", "c", "d", "e", "f"]);
    // 窓が広ければラティスの全部の後ろ。
    let out = place_extras(&lattice, vec![c("x")], usize::MAX);
    assert_eq!(out.last().unwrap().0, "x");
}

/// 先頭の `window` 件だけを採点し、残りを最下位にする採点器(MultiModelScorer の `lattice_cap` と同じ)。
struct Windowed {
    best: &'static str,
    window: usize,
}

impl Scorer for Windowed {
    fn score(&mut self, request: &RerankRequest, _cancel: &CancelToken) -> Option<Vec<f32>> {
        Some(
            request
                .candidates
                .iter()
                .enumerate()
                .map(|(i, c)| match (i < self.window, c == self.best) {
                    (false, _) => -100.0,
                    (true, true) => 1.0,
                    (true, false) => 0.0,
                })
                .collect(),
        )
    }

    fn score_and_generate(
        &mut self,
        request: &RerankRequest,
        cancel: &CancelToken,
    ) -> Option<GenerationResult> {
        let scores = self.score(request, cancel)?;
        Some(GenerationResult {
            candidates: request.candidates.clone(),
            is_generated: vec![false; scores.len()],
            scores,
            includes_llm: true,
            pure_lm_ranking: true,
        })
    }

    fn scored_window(&self) -> Option<usize> {
        Some(self.window)
    }
}

#[test]
fn extra_sentence_is_scored_even_when_window_is_small() {
    let mut e = Engine::new(
        dict(),
        Some(Box::new(Windowed {
            best: "共は天気",
            window: 2,
        })),
        ScoreWeights::default(),
        DEFAULT_K,
    );
    let mut request = req("キョウハテンキ");
    request.extra = vec![SentenceCandidate {
        segments: vec![(4, "共は".into()), (3, "天気".into())],
    }];
    let r = e.choose(&request, &no_cancel());
    assert_eq!(r.choices[0].surface(), "共は天気");
    assert_eq!(r.choices[0].source, Source::Extra);
}

#[test]
fn symbols_follow_reading_width() {
    assert_eq!(
        symbols_like_reading("神奈川大会(リポーター", "カナガワタイカイ（リポーター"),
        "神奈川大会（リポーター"
    );
    // 読みが半角なら半角のまま。英数字は変えない。
    assert_eq!(symbols_like_reading("(A)", "(A)"), "(A)");
    assert_eq!(symbols_like_reading("200m", "２００メートル"), "200m");
    assert_eq!(symbols_like_reading("今日は", "キョウハ"), "今日は");
}
