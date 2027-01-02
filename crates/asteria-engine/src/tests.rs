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
        ("ヲ", "を", 2, 200),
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

/// 決めた読みのときだけ panic する採点器。
struct PanicOn(&'static str);

impl Scorer for PanicOn {
    fn score(&mut self, request: &RerankRequest, _cancel: &CancelToken) -> Option<Vec<f32>> {
        assert_ne!(request.reading, self.0, "試験用の panic");
        Some(vec![0.0; request.candidates.len()])
    }
}

fn wait_loaded(h: &EngineHandle) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while h.status() == EngineStatus::Loading && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn panicky() -> EngineHandle {
    let h = EngineHandle::spawn(|| {
        Ok(Engine::new(
            dict(),
            Some(Box::new(PanicOn("テンキ"))),
            ScoreWeights::default(),
            DEFAULT_K,
        ))
    });
    wait_loaded(&h);
    h
}

#[test]
fn one_panic_fails_only_that_request() {
    let h = panicky();
    let timeout = Duration::from_secs(5);
    for _ in 0..4 {
        assert!(matches!(
            h.choose(req("テンキ"), timeout),
            Err(ChooseError::Failed(_))
        ));
        // 次の変換はふつうに動く。間に成功が入れば、何度起きても止めない。
        assert_eq!(h.status(), EngineStatus::Ready);
        assert!(h.choose(req("キョウハテンキ"), timeout).is_ok());
    }
}

#[test]
fn repeated_panics_hand_over_to_the_fallback() {
    let h = panicky();
    for _ in 0..3 {
        let _ = h.choose(req("テンキ"), Duration::from_secs(5));
    }
    // 呼ぶ側(Mozc)は、失敗の状態を見て自分の経路に切り替える。
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while h.status() == EngineStatus::Ready && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(matches!(h.status(), EngineStatus::Failed(_)));
}

#[test]
fn panic_while_loading_is_reported_as_failure() {
    let h = EngineHandle::spawn(|| panic!("試験用の panic"));
    wait_loaded(&h);
    assert!(matches!(h.status(), EngineStatus::Failed(_)));
}

#[test]
fn an_old_timeout_does_not_cancel_the_newer_request() {
    let g = Generation::new();
    let old = g.advance();
    let new = g.advance();
    assert!(!g.cancel(old));
    assert!(!g.token(new).is_cancelled());
    assert!(g.cancel(new));
    assert!(g.token(new).is_cancelled());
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
    let lattice: Vec<_> = ["a", "b", "c", "d", "e", "f"]
        .iter()
        .map(|s| c(s))
        .collect();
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

#[test]
fn typo_hypotheses_include_one_key_fixes() {
    let fixer = crate::TypoFixer::default();
    let typed = "osokuarukamo";
    let typed_reading = fixer.reading_of(typed).expect("typed keys are kana");
    assert_eq!(typed_reading, "オソクアルカモ");
    let hyps = fixer.hypotheses(typed, &typed_reading);
    // 抜けた n を足すと「おそくなるかも」。
    let want = fixer.reading_of("osokunarukamo").unwrap();
    assert!(hyps.iter().any(|(r, ch)| *r == want && ch.is_finite()));
    // 打ったままの読みは入れない。
    assert!(hyps.iter().all(|(r, _)| *r != typed_reading));
    // かなにならない並び(子音が残る)は入れない。
    assert!(hyps
        .iter()
        .all(|(r, _)| !r.chars().any(|c| c.is_ascii_alphabetic())));
}

/// かなの単位の打ち間違い(同じかなを 2 度打つ・隣どうしのかなの入れ替え)は、キーでは 2 か所以上になるが、候補に入れる。
#[test]
fn typo_hypotheses_include_one_kana_slips() {
    let fixer = crate::TypoFixer::default();
    for (typed, want) in [
        ("doryokusitatakoto", "ドリョクシタコト"),
        ("gozamaisen", "ゴザイマセン"),
    ] {
        let reading = fixer.reading_of(typed).unwrap();
        let hyps = fixer.hypotheses(typed, &reading);
        let found = hyps.iter().find(|(r, _)| r == want);
        assert!(found.is_some_and(|(_, ch)| ch.is_finite()), "{typed}");
    }
    // 「ん」の後ろのな行を、いつも n 2 つで打つ人。n 2 つで正しい所(「店員」)が混ざっていてもよい。ふつうの打ち抜けより起こりやすい。
    for (typed, want) in [
        ("minnagaannai", "ミンナガアンナイ"),
        ("konnatenninnnoannai", "コンナテンインノアンナイ"),
    ] {
        let hyps = fixer.hypotheses(typed, &fixer.reading_of(typed).unwrap());
        assert_eq!(hyps[0].1, hyps.iter().find(|(r, _)| r == want).unwrap().1);
    }
    // 短い読みでは試さない(「寝よ」を「米」にしない)。
    let hyps = fixer.hypotheses("neyo", "ネヨ");
    assert!(!hyps.iter().any(|(r, _)| r == "ヨネ"));
    // わざと伸ばした音は縮めない(「長ーい」「いいなああ」)。2 つまでの同じ母音は、余分に打ったかもしれない。
    for (typed, shorter, tried) in [
        ("naga-i", "ナガイ", false),
        ("iinaaa", "イイナア", false),
        ("simaiimasita", "シマイマシタ", true),
        // 書き方の好みを変えない(「なあ」→「なぁ」「なあ…」)。小さい字の打ち忘れは直す。
        ("iinaaa.", "イイナァ。", false),
        ("iinaaa.", "イイナア…", false),
        ("iinaa", "イイナァ", false),
        ("pa-tei-", "パーティー", true),
    ] {
        let hyps = fixer.hypotheses(typed, &fixer.reading_of(typed).unwrap());
        assert_eq!(hyps.iter().any(|(r, _)| r == shorter), tried, "{typed}");
    }
    // 子音が残っているときは、残った子音を消す直し方だけを見る。
    let hyps = fixer.hypotheses("mamas", "ママs");
    assert!(hyps
        .iter()
        .all(|(r, _)| !r.chars().any(|c| c.is_ascii_alphabetic())));
}

/// 1 つの文の、離れた 2〜3 か所の打ち間違いも直す。正しく打った文には、直し方を出さない。
#[test]
fn several_typos_in_one_sentence() {
    let mut b = DictBuilder::new();
    for (reading, surface, cost) in [
        ("シリョウ", "資料", 2000),
        ("ヲ", "を", 500),
        ("オクリ", "送り", 1500),
        ("マス", "ます", 500),
        ("ノデ", "ので", 1000),
        ("カクニン", "確認", 2000),
    ] {
        b.add(reading, surface, 1, 1, cost, 0).unwrap();
    }
    b.set_connection(2, 2, vec![0; 4]).unwrap();
    b.set_pos_classes(vec![PosClass::Content, PosClass::Content]);
    let dict = Dictionary::from_bytes(b.build().unwrap()).unwrap();
    let fixer = crate::TypoFixer::default();
    let right = "siryouwookurimasunodekakuninn";
    let best = |typed: &str| {
        let reading = fixer.raw_reading_of(typed);
        let plan = (fixer.prepare(&dict, typed, &reading, &no_cancel())).expect("読める");
        let leftover = reading.contains(|c: char| c.is_ascii_alphabetic());
        let first = plan.best(leftover, None).into_iter().next().cloned();
        first.map(|g| (g.hypothesis.reading, g.rating, leftover))
    };
    for typed in [
        "siryowookurimasunodekakunn",    // u と i を抜かした
        "siruouwookurimasunidekakuninn", // y を u、o を i と打った
        "siryouwooukrimasnodekkaunin",   // 入れ替え、抜け、入れ替え
    ] {
        let (reading, rating, leftover) = best(typed).expect("直し方がある");
        assert_eq!(reading, fixer.reading_of(right).unwrap(), "{typed}");
        assert!(leftover || rating > 4.5, "{typed}: {rating}");
    }
    assert!(best(right).map_or(true, |(_, rating, _)| rating < 0.0));
}

#[test]
fn typo_reading_rejects_leftover_letters() {
    let fixer = crate::TypoFixer::default();
    assert_eq!(fixer.reading_of("yasumimas"), None);
    assert_eq!(
        fixer.reading_of("yasumimasu").as_deref(),
        Some("ヤスミマス")
    );
}

/// 同じ読みの語が 3 回出る文(#372)の辞書。
fn kaki_dict() -> Arc<Dictionary> {
    let mut b = DictBuilder::new();
    for (r, s, cost) in [
        ("カキ", "柿", 1000),
        ("カキ", "牡蠣", 1200),
        ("カキ", "下記", 1300),
        ("カキ", "夏季", 1400),
        ("カキ", "花器", 2000),
        ("カキ", "書き", 900),
        ("カキ", "書", 1500),
        ("ハシ", "橋", 1000),
    ] {
        b.add(r, s, 1, 1, cost, 0).unwrap();
    }
    b.set_connection(2, 2, vec![0; 4]).unwrap();
    b.set_pos_classes(vec![PosClass::Content, PosClass::Content]);
    Arc::new(Dictionary::from_bytes(b.build().unwrap()).unwrap())
}

/// 表に書いた文だけ点を付ける採点器(ほかの文は 0)。
struct TableScorer(&'static [(&'static str, f32)]);

impl Scorer for TableScorer {
    fn lm_scores(
        &mut self,
        _left_context: &str,
        candidates: &[String],
        _cancel: &CancelToken,
    ) -> Option<Vec<f32>> {
        Some(
            candidates
                .iter()
                .map(|c| {
                    self.0
                        .iter()
                        .find(|(t, _)| *t == c.as_str())
                        .map_or(0.0, |(_, s)| *s)
                })
                .collect(),
        )
    }

    fn score(&mut self, request: &RerankRequest, _cancel: &CancelToken) -> Option<Vec<f32>> {
        Some(
            request
                .candidates
                .iter()
                .map(|c| {
                    self.0
                        .iter()
                        .find(|(t, _)| *t == c.as_str())
                        .map_or(0.0, |(_, s)| *s)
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
            is_generated: vec![false; request.candidates.len()],
            candidates: request.candidates.clone(),
            scores,
            includes_llm: true,
            pure_lm_ranking: true,
        })
    }
}

/// LLM の点と変換用の AI の点を、別々の表で付ける採点器(表にない文は 0)。
struct TwoTables {
    llm: &'static [(&'static str, f32)],
    converter: &'static [(&'static str, f32)],
    /// LLM に比べさせた文。
    seen: Vec<String>,
}

impl TwoTables {
    fn new(llm: &'static [(&'static str, f32)], converter: &'static [(&'static str, f32)]) -> Self {
        Self {
            llm,
            converter,
            seen: Vec::new(),
        }
    }
}

fn from_table(table: &[(&str, f32)], text: &str) -> f32 {
    table
        .iter()
        .find(|(t, _)| *t == text)
        .map_or(0.0, |(_, s)| *s)
}

impl Scorer for TwoTables {
    fn lm_scores(&mut self, _: &str, texts: &[String], _: &CancelToken) -> Option<Vec<f32>> {
        self.seen.extend(texts.iter().cloned());
        Some(texts.iter().map(|t| from_table(self.llm, t)).collect())
    }

    fn converter_scores(&mut self, r: &RerankRequest, _: &CancelToken) -> Option<Vec<f32>> {
        Some(
            r.candidates
                .iter()
                .map(|t| from_table(self.converter, t))
                .collect(),
        )
    }

    fn score(&mut self, r: &RerankRequest, c: &CancelToken) -> Option<Vec<f32>> {
        self.converter_scores(r, c)
    }
}

/// (読み, 表記, 品詞, コスト) から辞書を作る。
pub(crate) fn dict_of(words: &[(&str, &str, u16, i16)]) -> Dictionary {
    let mut b = DictBuilder::new();
    let ids = usize::from(words.iter().map(|w| w.2).max().unwrap_or(0)) + 1;
    for &(reading, surface, lid, cost) in words {
        b.add(reading, surface, lid, lid, cost, 0).unwrap();
    }
    b.set_connection(ids, ids, vec![0; ids * ids]).unwrap();
    b.set_pos_classes(vec![PosClass::Content; ids]);
    Dictionary::from_bytes(b.build().unwrap()).unwrap()
}

fn review_same_reading(
    d: &Dictionary,
    scorer: &mut TwoTables,
    reading: &str,
    surface: &str,
    before: &str,
) -> Option<String> {
    crate::repeat::review(d, scorer, reading, surface, before, before, &no_cancel())
}

#[test]
fn repeated_reading_is_compared_away_from_the_other_places() {
    let d = kaki_dict();
    let (reading, surface) = (
        "アマイカキトウミノカキトハナヲイケタカキヲ",
        "甘い牡蠣と海の牡蠣と花を生けた牡蠣を",
    );
    let words = [
        ("アマイ", "甘い"),
        ("ウミ", "海"),
        ("ハナ", "花"),
        ("イケタ", "生けた"),
    ];
    let mut all: Vec<(&str, &str, u16, i16)> = vec![
        ("カキ", "柿", 1, 1000),
        ("カキ", "牡蠣", 1, 1200),
        ("カキ", "花器", 1, 2000),
        ("カキ", "書き", 1, 900),
        ("カキ", "書", 1, 2500),
    ];
    all.extend(words.iter().map(|&(r, s)| (r, s, 1, 1000)));
    let wide = dict_of(&all);
    // 場所ごとに、ほかの場所の同じ語にかからない所だけで比べる。全体を見せると、AI は同じ語を続ける文を選ぶ(#371)。
    // どちらの AI も選んでいるので、文全体では少し低くても入れ替える。1 回に 1 か所ずつ。
    let mut scorer = TwoTables::new(
        &[
            ("甘い柿と海の", 6.0),
            ("と花を生けた花器を", 6.0),
            ("甘い柿と海の牡蠣と花を生けた牡蠣を", -1.0),
            ("甘い牡蠣と海の牡蠣と花を生けた花器を", -2.0),
            ("甘い柿と海の牡蠣と花を生けた花器を", -2.0),
        ],
        &[("甘い柿と海の", 5.0), ("と花を生けた花器を", 6.0)],
    );
    assert_eq!(
        review_same_reading(&wide, &mut scorer, reading, surface, "").as_deref(),
        Some("甘い柿と海の牡蠣と花を生けた花器を")
    );
    // 「書き」の頭の字「書」と、送りがなの違う「書き」は試さない。
    assert!(scorer.seen.contains(&"と花を生けた花器を".to_owned()));
    assert!(!scorer.seen.iter().any(|t| t.contains('書')));
    // 変換用の AI がはっきり嫌うものは、LLM が好んでも入れ替えない(配線の画像 → 敗戦の画像)。
    let mut scorer = TwoTables::new(
        &[
            ("甘い柿と海の", 12.0),
            ("甘い柿と海の牡蠣と花を生けた牡蠣を", 3.0),
        ],
        &[("甘い柿と海の", -2.5)],
    );
    assert_eq!(
        review_same_reading(&wide, &mut scorer, reading, surface, ""),
        None
    );
    // 文全体で大きく下がるなら入れ替えない(耕作 → 工作、異常です → 以上です)。
    let mut scorer = TwoTables::new(
        &[
            ("甘い柿と海の", 6.0),
            ("甘い柿と海の牡蠣と花を生けた牡蠣を", -5.0),
        ],
        &[("甘い柿と海の", 5.0)],
    );
    assert_eq!(
        review_same_reading(&wide, &mut scorer, reading, surface, ""),
        None
    );
    // 対応する語が辞書になければ、何もしない。
    let mut scorer = TwoTables::new(&[], &[]);
    assert_eq!(
        review_same_reading(&d, &mut scorer, reading, surface, ""),
        None
    );
    assert!(scorer.seen.is_empty());
}

#[test]
fn both_places_preferring_another_word_is_a_way_of_writing() {
    let d = dict_of(&[
        ("ゴハン", "御飯", 1, 4000),
        ("ゴハン", "ご飯", 1, 2200),
        ("クリ", "栗", 1, 1000),
        ("マメ", "豆", 1, 1000),
    ]);
    let review = |llm: &'static [(&'static str, f32)]| {
        let mut scorer = TwoTables::new(llm, &[("栗ご飯、", 4.0)]);
        review_same_reading(
            &d,
            &mut scorer,
            "クリゴハン、マメゴハン",
            "栗御飯、豆御飯",
            "",
        )
    };
    // どちらの場所でも「ご飯」が合うなら、書いた人の書き方なので変えない。
    assert_eq!(review(&[("栗ご飯、", 4.0), ("豆ご飯", 4.0)]), None);
    assert_eq!(review(&[("栗ご飯、", 4.0)]), None);
    // もう片方で元の語がはっきり合うなら、取り違えとみる。
    assert_eq!(
        review(&[("栗ご飯、", 6.0), ("豆ご飯", -6.0)]).as_deref(),
        Some("栗ご飯、豆御飯")
    );
}

#[test]
fn a_more_common_word_needs_a_clearer_difference() {
    let table: &[(&str, f32)] = &[("移動した", 5.5)];
    let review = |cost: i16| {
        let d = dict_of(&[
            ("イドウ", "異動", 1, 4000),
            ("イドウ", "移動", 1, cost),
            ("キボウ", "希望", 1, 1000),
        ]);
        let mut scorer = TwoTables::new(table, table);
        review_same_reading(
            &d,
            &mut scorer,
            "イドウノキボウ、イドウシタ",
            "異動の希望、異動した",
            "",
        )
    };
    // 同じくらいか、あまり使わない語に替えるときは、点をそのまま見る。
    assert_eq!(review(4000).as_deref(), Some("異動の希望、移動した"));
    assert_eq!(review(6000).as_deref(), Some("異動の希望、移動した"));
    // 短い所では、AI はよく使う語に寄る。よく使う分を引くと、線に届かない。
    assert_eq!(review(2000), None);
}

#[test]
fn repeated_verbs_are_compared_within_the_same_okurigana() {
    let d = dict_of(&[
        ("ゼイ", "税", 1, 1000),
        ("クニ", "国", 1, 1000),
        ("オサメ", "納め", 2, 1000),
        ("オサメ", "治め", 2, 1200),
        ("オサメル", "納める", 3, 1000),
        ("オサメル", "治める", 3, 1200),
        ("オサメル", "治", 3, 1200),
    ]);
    // 「納めた」と「納める」は、送りがなが違っても同じ語。
    let table: &[(&str, f32)] = &[("国を治める", 5.0)];
    let mut scorer = TwoTables::new(table, table);
    assert_eq!(
        review_same_reading(
            &d,
            &mut scorer,
            "ゼイヲオサメタ、クニヲオサメル",
            "税を納めた、国を納める",
            ""
        )
        .as_deref(),
        Some("税を納めた、国を治める")
    );
    // 送りがなのない「治」は試さない。
    assert!(!scorer.seen.iter().any(|t| t.ends_with('治')));
    // 「締めて」が 1 語でも、「締め」と同じように比べる。
    let d = dict_of(&[
        ("マド", "窓", 1, 1000),
        ("ベルト", "ベルト", 1, 1000),
        ("シメ", "締め", 2, 1000),
        ("シメ", "閉め", 2, 1200),
        ("シメテ", "締めて", 3, 1000),
    ]);
    let table: &[(&str, f32)] = &[("窓を閉めて、", 5.0)];
    let mut scorer = TwoTables::new(table, table);
    assert_eq!(
        review_same_reading(
            &d,
            &mut scorer,
            "マドヲシメテ、ベルトヲシメタ",
            "窓を締めて、ベルトを締めた",
            ""
        )
        .as_deref(),
        Some("窓を閉めて、ベルトを締めた")
    );
}

#[test]
fn names_are_not_tried_for_repeated_words() {
    const SURNAME: u16 = 1923;
    let d = dict_of(&[
        ("セキ", "席", 1, 1200),
        ("セキ", "咳", 2, 1900),
        ("セキ", "咳き", 3, 2600),
        ("セキ", "関", SURNAME, 1000),
        ("ヒト", "人", 1, 1000),
    ]);
    let mut scorer = TwoTables::new(&[("咳をする人の", 6.0)], &[("咳をする人の", 6.0)]);
    // 品詞の違う「咳」は、「咳き」(咳き込む)があっても比べ、名字の「関」は試さない。
    assert_eq!(
        review_same_reading(
            &d,
            &mut scorer,
            "セキヲスルヒトノセキ",
            "席をする人の席",
            ""
        )
        .as_deref(),
        Some("咳をする人の席")
    );
    assert!(!scorer.seen.iter().any(|t| t.contains('関')));
}

#[test]
fn word_copied_from_earlier_in_sentence_is_reviewed_without_it() {
    let d = dict_of(&[
        ("カキ", "柿", 1, 1000),
        ("カキ", "牡蠣", 1, 1200),
        ("ウミ", "海", 1, 1000),
    ]);
    let table: &[(&str, f32)] = &[("海の牡蠣", 5.0)];
    // 「、」の前で先に変換した「柿」をまねた。
    let mut scorer = TwoTables::new(table, table);
    assert_eq!(
        review_same_reading(
            &d,
            &mut scorer,
            "ウミノカキ",
            "海の柿",
            "甘い柿を食べた後、"
        )
        .as_deref(),
        Some("海の牡蠣")
    );
    // 前の部分に同じ語がなければ、見直さない(普段の選び方に任せる)。
    let mut scorer = TwoTables::new(table, table);
    assert_eq!(
        review_same_reading(
            &d,
            &mut scorer,
            "ウミノカキ",
            "海の柿",
            "干した柿渋を塗った後、"
        ),
        None
    );
    assert!(scorer.seen.is_empty());
}

#[test]
fn word_inside_a_longer_word_counts_as_the_same_word() {
    let d = dict_of(&[
        ("キョウイ", "驚異", 1, 1000),
        ("キョウイ", "脅威", 1, 1200),
        ("キョウイテキ", "驚異的", 1, 1000),
        ("ハヤサ", "速さ", 1, 1000),
        ("ハシ", "橋", 1, 1000),
        ("ハシ", "箸", 1, 1200),
        ("ハシノウエ", "橋の上", 1, 1000),
        ("ウエ", "上", 1, 1000),
        ("セキ", "席", 1, 1000),
        ("セキ", "咳", 1, 1200),
        ("シュッセキ", "出席", 1, 1000),
    ]);
    let review = |llm: &'static [(&'static str, f32)], reading: &str, surface: &str| {
        let mut scorer = TwoTables::new(llm, llm);
        let got = review_same_reading(&d, &mut scorer, reading, surface, "");
        (got, scorer.seen)
    };
    let (reading, surface) = ("キョウイテキナハヤサハキョウイダ", "驚異的な速さは驚異だ");
    let (got, seen) = review(&[("な速さは脅威だ", 6.0)], reading, surface);
    assert_eq!(got.as_deref(), Some("驚異的な速さは脅威だ"));
    // 長い語の中も、同じ案に替えて比べる。どちらの場所でもその案が合うなら、替えない。
    assert!(seen.contains(&"脅威的な速さは".to_owned()));
    let both: &[(&str, f32)] = &[("な速さは脅威だ", 6.0), ("脅威的な速さは", 6.0)];
    assert_eq!(review(both, reading, surface).0, None);
    // 言い回しの中の語も比べる。1 字の語は、熟語の中では数えない(「出席」の「席」は別の語)。
    let hold: &[(&str, f32)] = &[("箸をもち、", 6.0)];
    assert_eq!(
        review(hold, "ハシヲモチ、ハシノウエ", "橋をもち、橋の上")
            .0
            .as_deref(),
        Some("箸をもち、橋の上")
    );
    assert_eq!(
        review(&[], "シュッセキシャノセキ", "出席しゃの席"),
        (None, Vec::new())
    );
}

#[test]
fn repeated_review_leaves_single_or_fixed_words_alone() {
    let d = kaki_dict();
    let quiet = |reading: &str, surface: &str| {
        let mut scorer = TwoTables::new(&[("牡蠣", 9.0)], &[("牡蠣", 9.0)]);
        let got = review_same_reading(&d, &mut scorer, reading, surface, "");
        (got, scorer.seen.len())
    };
    // 1 回しか出ない語、もう別の表記になっている語、別の表記がない語は、比べもしない。
    assert_eq!(quiet("カキハシ", "柿橋"), (None, 0));
    assert_eq!(quiet("カキカキ", "柿牡蠣"), (None, 0));
    assert_eq!(quiet("ハシハシ", "橋橋"), (None, 0));
    // はっきり自然な文がなければ、そのまま。
    let mut scorer = TwoTables::new(&[("牡蠣", 1.5)], &[("牡蠣", 1.5)]);
    assert_eq!(
        review_same_reading(&d, &mut scorer, "カキカキ", "柿柿", ""),
        None
    );
}

/// 書き終えた文の間違いを「書いてある字→正しい字」で返す。
fn miswritten(scorer: &mut dyn Scorer, reading: &str, surface: &str) -> Vec<String> {
    crate::proofread::mistakes(&kaki_dict(), scorer, reading, surface, "", &no_cancel())
        .unwrap()
        .iter()
        .map(|t| format!("{}..{} {}→{}", t.at.start, t.at.end, t.written, t.right))
        .collect()
}

#[test]
fn clearly_wrong_word_in_written_text_is_pointed_out() {
    // 読みは、変換器が返すひらがなのまま渡してよい。場所は文字数で数える。
    let both: &[(&str, f32)] = &[("牡蠣を橋", 9.0), ("下記を橋", 6.5)];
    let mut scorer = TwoTables::new(both, both);
    assert_eq!(
        miswritten(&mut scorer, "かきをはし", "柿を橋"),
        ["0..1 柿→牡蠣"],
        "1 つの語には、いちばんはっきりした形を 1 つだけ"
    );
    assert_eq!(scorer.seen[0], "柿を橋", "書いてある文と比べる");
    let mut scorer = TwoTables::new(&[("橋を牡蠣", 10.0)], &[("橋を牡蠣", 3.5)]);
    assert_eq!(
        miswritten(&mut scorer, "ハシヲカキ", "橋を花器"),
        ["2..4 花器→牡蠣"]
    );
}

#[test]
fn written_text_is_left_alone_without_a_clear_difference() {
    // 少し自然なだけでは、書いた人の字を疑わない。
    let sure: &[(&str, f32)] = &[("牡蠣を橋", 20.0), ("柿を橋", 20.0)];
    let mut scorer = TwoTables::new(&[("牡蠣を橋", 5.5)], sure);
    assert!(miswritten(&mut scorer, "カキヲハシ", "柿を橋").is_empty());
    // 読みから字を選ぶ変換用の AI が、書いてある字でもよいと言うときも。
    for converter in [&[("牡蠣を橋", 2.5)], &[("牡蠣を橋", f32::INFINITY)]] {
        let mut scorer = TwoTables::new(&[("牡蠣を橋", 20.0)], converter);
        assert!(miswritten(&mut scorer, "カキヲハシ", "柿を橋").is_empty());
    }
    // もっとよく使う語へ替えるときは、よく使う分を引く(コスト 1000 の差は、自然対数で 2)。
    let mut scorer = TwoTables::new(&[("柿を橋", 7.5)], sure);
    assert!(miswritten(&mut scorer, "カキヲハシ", "花器を橋").is_empty());
    let mut scorer = TwoTables::new(&[("柿を橋", 8.5)], sure);
    assert_eq!(
        miswritten(&mut scorer, "カキヲハシ", "花器を橋"),
        ["0..2 花器→柿"]
    );
    // 別の表記がない語だけの文と、読みが合わない文は、比べもしない。
    for (reading, surface) in [("ハシヲ", "橋を"), ("ナニカ", "柿を橋")] {
        let mut scorer = TwoTables::new(&[], &[]);
        assert!(miswritten(&mut scorer, reading, surface).is_empty());
        assert!(scorer.seen.is_empty(), "{surface}");
    }
}

/// 文の自然さは比べられるが、変換用の AI には尋ねられない採点器。
struct LlmOnly;

impl Scorer for LlmOnly {
    fn score(&mut self, r: &RerankRequest, _: &CancelToken) -> Option<Vec<f32>> {
        Some(vec![0.0; r.candidates.len()])
    }

    fn lm_scores(&mut self, _: &str, texts: &[String], _: &CancelToken) -> Option<Vec<f32>> {
        let sure = |t: &String| if t.starts_with("牡蠣") { 20.0 } else { 0.0 };
        Some(texts.iter().map(sure).collect())
    }
}

#[test]
fn one_ai_alone_does_not_point_out_a_word() {
    // 片方に尋ねられない文は、指摘せずに済ませる。残りの文を調べるのはやめない。
    assert!(miswritten(&mut LlmOnly, "カキヲハシ", "柿を橋").is_empty());
}

#[test]
fn names_in_written_text_are_not_doubted() {
    const GIVEN_NAME: u16 = 1922;
    const SURNAME: u16 = 1923;
    let d = dict_of(&[
        ("サキ", "早紀", GIVEN_NAME, 4500),
        ("サキ", "早紀", SURNAME, 5400),
        ("サキ", "先", 1, 1000),
        ("サキ", "崎", 1, 5900),
        ("サキ", "崎", SURNAME, 4900),
        ("ト", "と", 2, 500),
    ]);
    let seen = |surface: &str| {
        let mut scorer = TwoTables::new(&[], &[]);
        let ok = no_cancel();
        crate::proofread::mistakes(&d, &mut scorer, "サキト", surface, "", &ok).unwrap();
        scorer.seen
    };
    // 名前にしか使わない字は、書いた人が知っていて書いている。
    assert!(seen("早紀と").is_empty());
    // 名前にも使うふつうの語は比べる。
    assert_eq!(seen("崎と"), ["崎と", "先と"]);
}

#[test]
fn writing_a_word_in_kana_is_not_a_mistake() {
    let d = dict_of(&[
        ("イイヒ", "イイ日", 1, 1000),
        ("イイヒ", "良い日", 1, 1000),
        ("タメイキ", "ため息", 1, 1000),
        ("タメイキ", "溜め息", 1, 1000),
        ("ツク", "着く", 1, 1000),
        ("ツク", "付く", 1, 1000),
    ]);
    let seen = |reading: &str, surface: &str| {
        let mut scorer = TwoTables::new(&[], &[]);
        crate::proofread::mistakes(&d, &mut scorer, reading, surface, "", &no_cancel()).unwrap();
        scorer.seen
    };
    // 書く人の好みなので、比べもしない。
    assert!(seen("イイヒ", "イイ日").is_empty());
    assert!(seen("イイヒ", "良い日").is_empty());
    assert!(seen("タメイキ", "ため息").is_empty());
    assert_eq!(seen("ツク", "着く"), ["着く", "付く"]);
}

/// 文の自然さを比べるのに `delay` かかり、打ち切りの印を見て止まる採点器。
struct SlowLlm(Duration);

impl Scorer for SlowLlm {
    fn score(&mut self, r: &RerankRequest, _: &CancelToken) -> Option<Vec<f32>> {
        Some(vec![0.0; r.candidates.len()])
    }

    fn lm_scores(&mut self, _: &str, texts: &[String], cancel: &CancelToken) -> Option<Vec<f32>> {
        let end = std::time::Instant::now() + self.0;
        while std::time::Instant::now() < end {
            if cancel.is_cancelled() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Some(
            texts
                .iter()
                .map(|t| if t.starts_with("牡蠣") { 20.0 } else { 0.0 })
                .collect(),
        )
    }

    fn converter_scores(&mut self, r: &RerankRequest, c: &CancelToken) -> Option<Vec<f32>> {
        self.lm_scores("", &r.candidates, c)
    }
}

fn handle_with(scorer: Option<fn() -> Box<dyn Scorer>>) -> EngineHandle {
    let h = EngineHandle::spawn(move || {
        Ok(Engine::new(
            kaki_dict(),
            scorer.map(|make| make()),
            ScoreWeights::default(),
            DEFAULT_K,
        ))
    });
    wait_loaded(&h);
    h
}

#[test]
fn long_sentence_on_a_slow_gpu_is_checked_as_far_as_time_allows() {
    let d = kaki_dict();
    let (reading, surface) = ("カキヲハシ、".repeat(20), "柿を橋、".repeat(20));
    let check = |budget: Duration| {
        // 1 回の採点に 20 ミリ秒かかる。
        let mut scorer = SlowLlm(Duration::from_millis(20));
        let cancel = no_cancel();
        crate::proofread::trials_within(budget, &d, &mut scorer, &reading, &surface, "", &cancel)
            .unwrap()
    };
    // 時間があれば、最後の語まで調べる。
    let all = check(Duration::from_secs(60));
    assert_eq!(all.last().map(|t| t.at.clone()), Some(76..77));
    // 間に合わなければ、前から調べた所まで。
    let some = check(Duration::from_millis(50));
    assert!(!some.is_empty() && some.len() < all.len());
    assert_eq!(some[..], all[..some.len()]);
}

#[test]
fn proofreading_gives_way_to_typing() {
    let h = handle_with(Some(|| Box::new(SlowLlm(Duration::from_millis(300)))));
    let find = || h.find_miswritten("カキヲハシ", "柿を橋", "", Duration::from_secs(10));
    let found = find().unwrap();
    assert_eq!((found.len(), found[0].right.as_str()), (1, "牡蠣"));
    // 調べている途中に変換が来たら、すぐに譲る。変換は、調べ終わるのを待たない。
    std::thread::scope(|s| {
        let checking = s.spawn(find);
        std::thread::sleep(Duration::from_millis(60));
        let started = std::time::Instant::now();
        assert!(h.choose(req("ハシ"), Duration::from_secs(5)).is_ok());
        assert!(started.elapsed() < Duration::from_millis(200));
        assert_eq!(checking.join().unwrap(), Err(ChooseError::Timeout));
    });
    // 時間切れでも、次の要求はふつうに動く。
    assert_eq!(
        h.find_miswritten("カキヲハシ", "柿を橋", "", Duration::from_millis(30)),
        Err(ChooseError::Timeout)
    );
    assert!(find().is_ok());
}

#[test]
fn proofreading_needs_an_ai_that_compares_sentences() {
    let find = |h: &EngineHandle| h.find_miswritten("カキ", "柿", "", Duration::from_secs(5));
    assert_eq!(find(&handle_with(None)), Err(ChooseError::NoAi));
    // 変換用の AI だけがある PC。
    let h = handle_with(Some(|| Box::new(Prefer::new("柿"))));
    assert_eq!(find(&h), Err(ChooseError::NoAi));
}

/// 英字が残る文を低く採点する(残った子音の試験)。
struct DislikesLetters;

impl Scorer for DislikesLetters {
    fn score(&mut self, request: &RerankRequest, _cancel: &CancelToken) -> Option<Vec<f32>> {
        Some(vec![0.0; request.candidates.len()])
    }

    fn lm_scores(
        &mut self,
        _left_context: &str,
        candidates: &[String],
        _cancel: &CancelToken,
    ) -> Option<Vec<f32>> {
        Some(
            candidates
                .iter()
                .map(|c| {
                    if c.chars()
                        .any(|ch| ch.is_ascii_alphabetic() || ('ａ'..='ｚ').contains(&ch))
                    {
                        -10.0
                    } else if c == "今日は天気" {
                        10.0
                    } else {
                        0.0
                    }
                })
                .collect(),
        )
    }
}

#[test]
fn typo_fixes_leftover_consonant() {
    let d = dict();
    let fixer = crate::TypoFixer::default();
    let mut scorer = DislikesLetters;
    let cancel = no_cancel();
    // 最後に s が余って「今日は天気s」。Mozc は残った子音を全角で渡す。
    let typed = "kyouhatenkis";
    assert_eq!(fixer.reading_of(typed), None);
    let got = fixer
        .fix(
            &d,
            &mut scorer,
            typed,
            "キョウハテンキｓ",
            "今日は天気ｓ",
            "",
            &cancel,
        )
        .expect("leftover consonant is fixed");
    assert_eq!(got.reading, "キョウハテンキ");
    assert_eq!(got.surface, "今日は天気");
    // 1 番目にもう子音が残っていなければ、ふつうに比べる。この採点では「今日は天気」がいちばん高いので直さない。
    let mut flat = DislikesLetters;
    assert_eq!(
        fixer.fix(
            &d,
            &mut flat,
            typed,
            "キョウハテンキｓ",
            "今日は天気",
            "",
            &cancel
        ),
        None
    );
    // 読みが打ったキーと合わないときは何もしない。
    assert_eq!(
        fixer.fix(
            &d,
            &mut scorer,
            typed,
            "キョウハテンキ",
            "今日は天気",
            "",
            &cancel
        ),
        None
    );
}

/// 打ち間違いでできた珍しい並びでも、Mozc の読みと合えば直しを試す(前は「tss」「zh」で何も見ずに終わっていた)。
#[test]
fn typo_reads_odd_keys_like_mozc() {
    let fixer = crate::TypoFixer::default();
    assert_eq!(fixer.raw_reading_of("nituitssitumon"), "ニツイtsシツモン");
    assert_eq!(fixer.raw_reading_of("koshouzhita"), "コショウ←イタ");
    assert_eq!(fixer.raw_reading_of("swisei"), "スィセイ");
}

/// `words` を混ぜて打つ英単語の一覧に持つ、打ったキーの直し方。
fn fixer_with_words(words: &str) -> TypoFixer {
    let mut fixer = TypoFixer::default();
    fixer.words.add_counts(&format!("#words\n{words}#end\n"));
    fixer
}

#[test]
fn english_word_inside_japanese_is_kept_as_english() {
    let d = dict();
    let fixer = fixer_with_words("github\t2050\tGitHub\n");
    let cancel = no_cancel();
    let fix = |scorer: &mut dyn Scorer, typed: &str, surface: &str| {
        let reading = fixer.raw_reading_of(typed);
        fixer.fix(&d, scorer, typed, &reading, surface, "", &cancel)
    };
    // 打ったままの読みは「技手b」のように崩れている。読みは打ったままにする。
    let got = fix(&mut TableScorer(&[("GitHub", 5.0)]), "github", "ぎてゅb").unwrap();
    assert_eq!(got.surface, "GitHub");
    assert_eq!(got.reading, fixer.raw_reading_of("github"));
    // 差がなければ英単語にし、AI がはっきり打ったままの方を好めば直さない。
    assert!(fix(&mut TableScorer(&[]), "github", "ぎてゅb").is_some());
    let typed = &mut TableScorer(&[("ぎてゅb", 3.0)]);
    assert_eq!(fix(typed, "github", "ぎてゅb"), None);
}

#[test]
fn review_swaps_one_segment_to_same_reading_word() {
    let d = dict();
    let segs = vec![(4, "今日は".to_owned()), (3, "天気".to_owned())];
    let alts = crate::review::segment_alternatives(&d, "キョウハテンキ", &segs);
    let texts: Vec<String> = alts
        .iter()
        .map(|s| s.iter().map(|(_, t)| t.as_str()).collect())
        .collect();
    assert!(texts.contains(&"京は天気".to_owned()), "{texts:?}");
    assert!(texts.contains(&"今日は転機".to_owned()));
    // 入れ替えるのは 1 か所だけ。
    assert!(!texts.contains(&"京は転機".to_owned()));
}

#[test]
fn katakana_word_is_spelled_from_lexicon_parts() {
    let lex = asteria_dict::EnglishLexicon::parse_tsv(
        "クラウド\tcloud\nフレア\tflare\nスラック\tslack\n",
    );
    let c = crate::review::katakana_english_candidates(&lex, "クラウドフレア");
    assert!(c.contains(&"Cloudflare".to_owned()), "{c:?}");
    assert!(c.contains(&"CloudFlare".to_owned()), "{c:?}");
    // 表にそのままある語は、その書き方。
    let c = crate::review::katakana_english_candidates(&lex, "スラック");
    assert_eq!(c, vec!["slack".to_owned()]);
}

#[test]
fn notation_only_detects_okurigana_changes() {
    // 送り仮名だけの違い(カード 99)。
    assert!(notation_only("晴れ風", "晴風"));
    assert!(notation_only("落とし物", "落し物"));
    // かなを漢字にするのは含めない(AI が直すことが多い)。
    assert!(!notation_only("音声がなる", "音声が鳴る"));
    assert!(!notation_only("よろしくお願いします", "宜しくお願いします"));
    // 別の漢字・別の語は違う。
    assert!(!notation_only("氷結", "票決"));
    assert!(!notation_only("豊昇龍", "宝生流"));
    assert!(!notation_only("勤務技", "金麦"));
    assert!(!notation_only("晴れ風", "晴れ風"));
}

fn ranked(items: &[&str]) -> Vec<(String, i64)> {
    items.iter().map(|s| ((*s).to_owned(), 0)).collect()
}

fn margins(word: f32, notation: f32) -> KeepMargins {
    KeepMargins {
        notation,
        swap: word,
        other: word,
    }
}

/// 前の文がないときに、`reading` の 1 番目が AI(`ai`、`gap` だけ高い)と辞書(`dictionary`)のどちらになるか。
fn keep_or_change(reading: &str, ai: &str, dictionary: &str, gap: f32) -> String {
    let mut ranked = ranked(&[ai, dictionary]);
    let mut scores = vec![-10.0, -10.0 - gap];
    let margins = crate::rank::keep_margins(reading.chars().count());
    keep_incumbent(&mut ranked, &mut scores, dictionary, margins);
    ranked.swap_remove(0).0
}

/// 文章でどの漢字の語にするかは、ほぼ同点でも AI の点で決める。「。」を付けると差が縮んで「古い橋で」へ戻っていた(#371)。
#[test]
fn near_ties_between_kanji_words_follow_the_ai_in_sentences() {
    for (reading, ai, dictionary, gap) in [
        (
            "フルイハシデラーメンヲタベタ",
            "古い箸でラーメンを食べた",
            "古い橋でラーメンを食べた",
            0.79,
        ),
        (
            "フルイハシデラーメンヲタベタ。",
            "古い箸でラーメンを食べた。",
            "古い橋でラーメンを食べた。",
            0.17,
        ),
    ] {
        assert_eq!(keep_or_change(reading, ai, dictionary, gap), ai);
    }
    // 語だけの入力と、かなと漢字の書き分けは、ほぼ同点なら辞書のまま。
    assert_eq!(keep_or_change("ヒョウケツ", "票決", "氷結", 0.17), "氷結");
    assert_eq!(
        keep_or_change(
            "ヨロシクオネガイシマス",
            "宜しくお願いします",
            "よろしくお願いします",
            0.12
        ),
        "よろしくお願いします"
    );
}

/// 語だけの入力では辞書の送り仮名を残し、文章では AI の送り仮名を通す。
#[test]
fn okurigana_follows_the_dictionary_in_words_and_the_ai_in_sentences() {
    assert_eq!(keep_or_change("ハレカゼ", "晴風", "晴れ風", 5.2), "晴れ風");
    assert_eq!(
        keep_or_change(
            "ショウサイニツイテオハナシシマス",
            "詳細についてお話しします",
            "詳細についてお話します",
            5.2
        ),
        "詳細についてお話しします"
    );
    // ほぼ同点なら、文章でも辞書のまま。
    assert_eq!(
        keep_or_change(
            "ヒキツギノシリョウヲツクッテオイテ",
            "引継ぎの資料を作っておいて",
            "引き継ぎの資料を作っておいて",
            0.4
        ),
        "引き継ぎの資料を作っておいて"
    );
}

#[test]
fn keep_incumbent_needs_bigger_gap_for_notation_changes() {
    // 書き方だけの違いは差 5.4 でも辞書の 1 番目を残す。
    let mut r = ranked(&["晴風", "晴れ風"]);
    let mut s = vec![-10.0, -15.4];
    assert!(keep_incumbent(&mut r, &mut s, "晴れ風", margins(1.0, 8.0)));
    assert_eq!(r[0].0, "晴れ風");
    assert_eq!(s[0], -15.4);
    // 別の語は小さい差だけ残す。差が大きければ AI の 1 番目のまま(金麦)。
    let mut r = ranked(&["金麦", "勤務技"]);
    let mut s = vec![-10.0, -23.3];
    assert!(!keep_incumbent(&mut r, &mut s, "勤務技", margins(1.0, 8.0)));
    assert_eq!(r[0].0, "金麦");
    let mut r = ranked(&["京は", "今日は"]);
    let mut s = vec![-10.0, -10.5];
    assert!(keep_incumbent(&mut r, &mut s, "今日は", margins(1.0, 8.0)));
    assert_eq!(r[0].0, "今日は");
    // 0 なら歯止めなし(比べるため)。辞書の 1 番目が候補になければ何もしない。
    let mut r = ranked(&["晴風", "晴れ風"]);
    let mut s = vec![-10.0, -10.1];
    assert!(!keep_incumbent(&mut r, &mut s, "晴れ風", margins(0.0, 0.0)));
    assert!(!keep_incumbent(
        &mut r,
        &mut s,
        "はれかぜ",
        margins(1.0, 8.0)
    ));
}

#[test]
fn incumbent_second_moves_dictionary_top_up_to_second() {
    let mut r = ranked(&["票決", "評決", "氷結", "表決"]);
    let mut s = vec![-10.0, -12.0, -16.7, -18.0];
    assert!(incumbent_second(&mut r, &mut s, "氷結"));
    assert_eq!(
        r.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(),
        ["票決", "氷結", "評決", "表決"]
    );
    assert_eq!(s, vec![-10.0, -16.7, -12.0, -18.0]);
    // すでに 1 番目か 2 番目、または候補にないなら動かさない。
    assert!(!incumbent_second(&mut r, &mut s, "票決"));
    assert!(!incumbent_second(&mut r, &mut s, "氷結"));
    assert!(!incumbent_second(&mut r, &mut s, "ひょうけつ"));
}

#[test]
fn homophone_bias_prefers_nao_without_illness_cues() {
    let mk = |v: &[(&str, f32)]| {
        (
            v.iter()
                .map(|(s, _)| (s.to_string(), 0i64))
                .collect::<Vec<_>>(),
            v.iter().map(|(_, x)| *x).collect::<Vec<_>>(),
        )
    };
    // 手がかりがない: 差 3.6 なら「直」が上がる。
    let (mut r, mut s) = mk(&[("まだ治ってない", -14.5), ("まだ直ってない", -18.1)]);
    assert!(apply_homophone_bias(&mut r, &mut s, ""));
    assert_eq!(r[0].0, "まだ直ってない");
    // 前の文脈の別の文に病気の語があっても足す(歯医者に行く　これは…)。
    let (mut r, mut s) = mk(&[("これは治ってないよ", -24.7), ("これは直ってないよ", -27.3)]);
    assert!(apply_homophone_bias(&mut r, &mut s, "今日歯医者に行く　"));
    assert_eq!(r[0].0, "これは直ってないよ");
    // 同じ文に病気の語があれば足さない。
    let (mut r, mut s) = mk(&[("まだ治ってない", -14.5), ("まだ直ってない", -18.1)]);
    assert!(!apply_homophone_bias(&mut r, &mut s, "風邪をひいて、"));
    assert_eq!(r[0].0, "まだ治ってない");
    let (mut r, mut s) = mk(&[("風邪が治った", -13.2), ("風邪が直った", -21.6)]);
    assert!(!apply_homophone_bias(&mut r, &mut s, ""));
    assert_eq!(r[0].0, "風邪が治った");
    // 組になる「治」の文がなければ足さない(直接など)。
    let (mut r, mut s) = mk(&[("直接話す", -10.0), ("直説話す", -12.0)]);
    assert!(!apply_homophone_bias(&mut r, &mut s, ""));
    // かなの「けが」や体の場所も手がかりにする。
    for text in [
        "けがをした足首が治っていない",
        "ひざが治った",
        "肩こりが治った",
    ] {
        let nao = text.replace('治', "直");
        let (mut r, mut s) = mk(&[(text, -20.0), (&nao, -23.0)]);
        assert!(!apply_homophone_bias(&mut r, &mut s, ""), "{text}");
    }
}

#[test]
fn leading_koto_is_written_in_kanji() {
    let mk = |v: &[(&str, f32)]| {
        (
            v.iter()
                .map(|(s, _)| (s.to_string(), 0i64))
                .collect::<Vec<_>>(),
            v.iter().map(|(_, x)| *x).collect::<Vec<_>>(),
        )
    };
    let report = [
        ("ことの次第を報告する", -17.4),
        ("事の次第を報告する", -18.0),
    ];
    let (mut r, mut s) = mk(&report);
    assert!(crate::rank::apply_leading_koto(&mut r, &mut s, ""));
    assert_eq!(r[0].0, "事の次第を報告する");
    // 前の文が終わっていれば、文の頭。文の途中の「、」の後ろも同じ。
    let (mut r, mut s) = mk(&report);
    assert!(crate::rank::apply_leading_koto(
        &mut r,
        &mut s,
        "会議を開きました。"
    ));
    let (mut r, mut s) = mk(&[("だが、ことは重大だ", -15.0), ("だが、事は重大だ", -17.5)]);
    assert!(crate::rank::apply_leading_koto(&mut r, &mut s, ""));
    assert_eq!(r[0].0, "だが、事は重大だ");
    // 前の言葉に続く「こと」は、かなのまま。
    let (mut r, mut s) = mk(&[("ことの是非を問う", -15.0), ("事の是非を問う", -16.0)]);
    assert!(!crate::rank::apply_leading_koto(
        &mut r,
        &mut s,
        "死刑にする"
    ));
    let (mut r, mut s) = mk(&[
        ("死刑にすることの是非を問う", -20.0),
        ("死刑にする事の是非を問う", -21.0),
    ]);
    assert!(!crate::rank::apply_leading_koto(&mut r, &mut s, ""));
    // 言い回しの一覧にないもの、組になるかなの文がないものは変えない。
    let (mut r, mut s) = mk(&[("ことのほか喜んだ", -10.0), ("事のほか喜んだ", -12.0)]);
    assert!(!crate::rank::apply_leading_koto(&mut r, &mut s, ""));
    let (mut r, mut s) = mk(&[("古都の次第", -10.0), ("事の次第", -12.0)]);
    assert!(!crate::rank::apply_leading_koto(&mut r, &mut s, ""));
}

/// 会議の文の辞書。「明日」「多い」は、辞書だけだと別の字(「明巣」「覆い」)が 1 番になる。
fn meeting_dict() -> Arc<Dictionary> {
    let mut b = DictBuilder::new();
    for (r, s, cost) in [
        ("アス", "明日", 3000),
        ("アス", "明巣", 1000),
        ("ノ", "の", 100),
        ("カイギ", "会議", 1000),
        ("カイギ", "懐疑", 1100),
        ("ハ", "は", 100),
        ("ジュウジ", "十時", 1300),
        ("ジュウジ", "十字", 1200),
        ("ウジ", "宇治", 5000),
        ("カラ", "から", 100),
        ("デス", "です", 100),
        ("サンカシャ", "参加者", 1000),
        ("ガ", "が", 100),
        ("オオイ", "多い", 3000),
        ("オオイ", "覆い", 2500),
    ] {
        b.add(r, s, 1, 1, cost, 0).unwrap();
    }
    b.set_connection(2, 2, vec![0; 4]).unwrap();
    Arc::new(Dictionary::from_bytes(b.build().unwrap()).unwrap())
}

/// 打ち間違いを直すとき、AI が選んだほかの所の漢字は残る(前は、文の全体が辞書の 1 位に戻った)。
#[test]
fn rewriting_keeps_the_words_outside_the_fix() {
    use crate::rewrite::Base;
    let d = meeting_dict();
    let typed = "アスノサンカシャガオオイカイギハウジカラデスサンカシャガオオイデス";
    let current = "明日の参加者が多い会議は宇治からです参加者が多いです";
    let base = Base::new(&d, typed, current).expect("the sentence is made of dictionary words");
    let got = base.rewrite(&d, &typed.replacen("ウジ", "ジュウジ", 1), 2);
    let texts: Vec<&str> = got.iter().map(|r| r.surface.as_str()).collect();
    // 直した所だけが変わる。離れた「明日」も、近くの「多い」も、今の文のまま。
    assert_eq!(
        texts,
        [
            "明日の参加者が多い会議は十字からです参加者が多いです",
            "明日の参加者が多い会議は十時からです参加者が多いです",
        ]
    );
    // 比べるときに読ませなくてよい終わりは、今の文と同じ。
    for r in &got {
        let same = &r.surface[r.surface.len() - r.rest..];
        assert_eq!(same, &current[current.len() - r.rest..]);
    }
}

/// 終わりが長く同じ文は、直した所の後ろの少しだけを AI に読ませる。
#[test]
fn rewriting_leaves_out_a_long_common_ending() {
    use crate::rewrite::Base;
    let d = meeting_dict();
    let (typed, current) = (
        "ウジカラデスサンカシャガオオイデスサンカシャガオオイデスサンカシャガオオイデス",
        "宇治からです参加者が多いです参加者が多いです参加者が多いです",
    );
    let base = Base::new(&d, typed, current).unwrap();
    let got = base.rewrite(&d, &typed.replacen("ウジ", "ジュウジ", 1), 3);
    assert!(!got.is_empty());
    for r in &got {
        assert!(r.rest > 0, "{r:?}");
        let shown = &r.surface[..r.surface.len() - r.rest];
        assert!(shown.starts_with("十"), "{shown}");
    }
}

/// 残った子音は、Mozc の読みでは全角、文では半角のことがある。どちらでも語に分けられる。
#[test]
fn rewriting_accepts_leftover_letters_of_either_width() {
    use crate::rewrite::Base;
    let d = meeting_dict();
    for (reading, current) in [
        ("カイギハジュウジカラデｓ", "会議は十時からでs"),
        ("カイギハジュウジカラデs", "会議は十時からでｓ"),
    ] {
        let base = Base::new(&d, reading, current).expect("letters are aligned");
        let got = base.rewrite(&d, "カイギハジュウジカラデス", 1);
        assert_eq!(got[0].surface, "会議は十時からです");
    }
    // 読みの違う文は分けられない。
    assert!(Base::new(&d, "カイギハ", "懐石は").is_none());
}

/// 決まった読みに、決まった文と点数を返す変換(GPU のない PC の試験)。頼まれた読みを `asked` に残す。
struct FixedConverter {
    rows: &'static [(&'static str, &'static str, f32)],
    asked: Arc<std::sync::Mutex<Vec<String>>>,
}

impl crate::mitsume::Converter for FixedConverter {
    fn convert(&mut self, _left_context: &str, reading_hira: &str) -> Vec<(String, f32)> {
        self.asked.lock().unwrap().push(reading_hira.to_owned());
        self.rows
            .iter()
            .filter(|(r, ..)| *r == reading_hira)
            .map(|(_, s, score)| ((*s).to_owned(), *score))
            .collect()
    }
}

/// GPU のない PC の形で、打ったキーと読みを変換する。1 番目と、変換した読みを返す。
fn choose_without_gpu(
    keys: &str,
    reading: &str,
    rows: &'static [(&'static str, &'static str, f32)],
    cancel: &CancelToken,
) -> (Choice, Vec<String>) {
    choose_words_without_gpu("", keys, reading, rows, cancel)
}

/// 同じく、`words` を混ぜて打つ英単語の一覧に持つとき。
fn choose_words_without_gpu(
    words: &str,
    keys: &str,
    reading: &str,
    rows: &'static [(&'static str, &'static str, f32)],
    cancel: &CancelToken,
) -> (Choice, Vec<String>) {
    let (choices, asked) = choices_without_gpu(words, keys, reading, rows, cancel);
    (choices[0].clone(), asked)
}

/// 同じく、候補の全部。
fn choices_without_gpu(
    words: &str,
    keys: &str,
    reading: &str,
    rows: &'static [(&'static str, &'static str, f32)],
    cancel: &CancelToken,
) -> (Vec<Choice>, Vec<String>) {
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut e = Engine::new(dict(), None, ScoreWeights::default(), DEFAULT_K);
    if !words.is_empty() {
        e = e.with_english_counts(&format!("#words\n{words}#end\n"));
    }
    e.mitsume = Some(Box::new(FixedConverter {
        rows,
        asked: Arc::clone(&asked),
    }));
    let mut request = req(reading);
    request.keys = keys
        .chars()
        .map(|c| KeyStroke {
            key: c.to_string(),
            time_ms: 0,
        })
        .collect();
    let result = e.choose(&request, cancel);
    assert_eq!(result.ai, AiOutcome::Ranked);
    let asked = asked.lock().unwrap().clone();
    (result.choices, asked)
}

/// かな入力(JIS 配列)で、Shift が遅れて「ょ」が「よ」になった(#497)。
#[test]
fn late_shift_in_kana_input_is_fixed() {
    let typed = ("g94fwyg", "きようはてんき");
    let (top, _) = choose_without_gpu(
        typed.0,
        typed.1,
        &[
            ("きようはてんき", "起用は天気", -40.0),
            ("きょうはてんき", "今日は天気", -20.0),
        ],
        &no_cancel(),
    );
    assert_eq!(top.surface(), "今日は天気");
    assert_eq!(top.reading, "キョウハテンキ");
    assert_eq!(top.source, Source::Corrected);

    // 直した文がはっきり上回らなければ、打ったまま。直した文は最後に足す(並べる所は lm_rewriter.cc が決める)。
    let (choices, _) = choices_without_gpu(
        "",
        typed.0,
        typed.1,
        &[
            ("きようはてんき", "起用は天気", -21.0),
            ("きょうはてんき", "今日は天気", -20.0),
        ],
        &no_cancel(),
    );
    assert_eq!(choices[0].surface(), "起用は天気");
    let last = choices.last().unwrap();
    assert_eq!(last.surface(), "今日は天気");
    assert_eq!(last.reading, "キョウハテンキ");
    assert_eq!(last.source, Source::Corrected);
}

/// かな入力で、文の終わりの「。」が「る」になった。付けた「。」と重なっても、「。」1 つの文として比べる。
#[test]
fn late_shift_on_the_closing_mark_is_fixed() {
    let mut b = DictBuilder::new();
    for (r, s, cost) in [
        ("テンキ", "天気", 1000),
        ("。", "。", 100),
        ("ル", "る", 4000),
    ] {
        b.add(r, s, 1, 1, cost, 0).unwrap();
    }
    b.set_connection(2, 2, vec![0; 4]).unwrap();
    let dict = Dictionary::from_bytes(b.build().unwrap()).unwrap();
    let (keys, reading) = ("wyg..", "テンキル。");
    let fixer = crate::TypoFixer::default();
    let kana = crate::kana_keys::KanaTyped::of(keys, reading).unwrap();
    let cancel = no_cancel();
    let plan = fixer.prepare_kana(&dict, keys, &kana, reading, &cancel);
    let mut scorer = TableScorer(&[("天気。", 9.0), ("天気。。", -9.0)]);
    let got = fixer
        .decide(&dict, plan.unwrap(), &mut scorer, "天気る。", "", &cancel)
        .unwrap();
    assert_eq!(got.surface, "天気。。");
    assert_eq!(got.reading, "テンキ。。");
}

/// GPU のない PC では、直した読みを変換し直し、点数がはっきり上回るときだけ直す。
#[test]
fn typo_is_checked_by_converting_again_without_gpu() {
    let typed = ("kyouhatenku", "きょうはてんく");
    let (top, asked) = choose_without_gpu(
        typed.0,
        typed.1,
        &[
            ("きょうはてんく", "今日は天区", -40.0),
            ("きょうはてんき", "今日は天気", -20.0),
        ],
        &no_cancel(),
    );
    assert_eq!(top.surface(), "今日は天気");
    assert_eq!(top.reading, "キョウハテンキ");
    assert_eq!(top.source, Source::Corrected);
    assert_eq!(asked[0], "きょうはてんく");
    assert!(asked.len() <= 3, "{asked:?}");

    // 打ち間違いの起こりやすさを足すと上回らないなら、直さない。
    let (top, _) = choose_without_gpu(
        typed.0,
        typed.1,
        &[
            ("きょうはてんく", "今日は天区", -24.0),
            ("きょうはてんき", "今日は天気", -20.0),
        ],
        &no_cancel(),
    );
    assert_eq!(top.surface(), "今日は天区");

    // 正しく打った文では、変換は 1 回だけ。
    let (top, asked) = choose_without_gpu(
        "kyouhatenki",
        "きょうはてんき",
        &[("きょうはてんき", "今日は天気", -20.0)],
        &no_cancel(),
    );
    assert_eq!(top.surface(), "今日は天気");
    assert_eq!(asked.len(), 1);
}

/// 残った子音は、変換し直した文が打ったままより悪くなければ直す。打った綴りのままの英語は直さない。
#[test]
fn leftover_consonant_is_fixed_without_gpu() {
    let rows = &[
        ("きょうはてんきｓ", "今日は天気s", -40.0),
        ("きょうはてんき", "今日は天気", -30.0),
        ("てんきｓｔｓ", "天気sts", -40.0),
        ("てんき", "天気", -5.0),
    ];
    let (top, _) = choose_without_gpu("kyouhatenkis", "きょうはてんきｓ", rows, &no_cancel());
    assert_eq!(top.surface(), "今日は天気");
    assert_eq!(top.source, Source::Corrected);
    let (top, asked) = choose_without_gpu("tenkists", "てんきｓｔｓ", rows, &no_cancel());
    assert_eq!(top.surface(), "天気sts");
    assert_eq!(asked.len(), 1);
    // 大文字で打った英字は、残すつもりで打っている。
    let rows = &[("TVてんき", "TV天気", -40.0), ("てんき", "天気", -5.0)];
    let (top, asked) = choose_without_gpu("TVtenki", "TVてんき", rows, &no_cancel());
    assert_eq!(top.surface(), "TV天気");
    assert_eq!(asked.len(), 1);
}

/// GPU のない PC でも、日本語に混ぜて打った英単語を英語で出す。
#[test]
fn english_word_is_kept_without_gpu() {
    let words = "user\t1821\tuser\tUser\npdf\t52351\tPDF\tpdf\nok\t59548\tOK\ndx\t9000\tDX\n";
    let rows = &[
        ("きょうはうせｒ", "今日は失せr", -40.0),
        ("きょうはuser", "今日はuser", -20.0),
        ("きょうはｐｄｆ", "今日はpdf", -30.0),
        ("おくぉてんき", "お九を天気", -40.0),
        ("okをてんき", "okを天気", -10.0),
        ("ｄｘｗおてんき", "dxwお天気", -40.0),
        ("dxをてんき", "dxを天気", -10.0),
    ];
    let choose = |keys, reading| choose_words_without_gpu(words, keys, reading, rows, &no_cancel());
    let (top, _) = choose("kyouhauser", "きょうはうせｒ");
    // 英単語は、それだけで 1 つの文節にする。読みは画面のまま。
    let segment = |n: usize, text: &str| (n, text.to_owned());
    assert_eq!(top.segments, [segment(4, "今日は"), segment(3, "user")]);
    assert_eq!(top.reading, "キョウハウセｒ");
    // 残った英字がそのまま英単語なら、変換し直さずに、よく使う書き方にそろえる。
    let (top, asked) = choose("kyouhapdf", "きょうはｐｄｆ");
    assert_eq!(top.surface(), "今日はPDF");
    assert_eq!(asked.len(), 1);
    // 英単語のほかにも英字が残るなら、同じ読みではないので、変換し直す。
    let (top, _) = choose("dxwotenki", "ｄｘｗおてんき");
    assert_eq!(top.surface(), "DXを天気");
    // 英単語の終わりが次のかなとくっついた所では、区切らない。
    let (top, _) = choose("okwotenki", "おくぉてんき");
    assert_eq!(top.segments, [segment(3, "OKを"), segment(3, "天気")]);
}

/// 変換し直す時間がなければ始めず、辞書だけで見てはっきりしている直し(残った子音)だけを、辞書の文で直す。
#[test]
fn typo_without_time_is_decided_by_dictionary() {
    let late = no_cancel().until(std::time::Instant::now());
    let rows = &[
        ("きょうはてんきｓ", "今日は天気s", -40.0),
        ("きょうはてんき", "変換し直した文", -1.0),
    ];
    let (top, asked) = choose_without_gpu("kyouhatenkis", "きょうはてんきｓ", rows, &late);
    assert_eq!(top.surface(), "今日は天気");
    assert_eq!(asked.len(), 1);
}

/// 外から文を 2 つ渡す要求。文節は「表記/読みの文字数」を空白でつないで書く。
fn with_sentences(reading: &str, following: &str, sentences: &[&str]) -> ChooseRequest {
    let sentence = |text: &&str| SentenceCandidate {
        segments: text
            .split(' ')
            .map(|part| {
                let (surface, chars) = part.split_once('/').unwrap();
                (chars.parse().unwrap(), surface.to_owned())
            })
            .collect(),
    };
    ChooseRequest {
        reading: reading.into(),
        following: following.into(),
        extra: sentences.iter().map(sentence).collect(),
        ..ChooseRequest::default()
    }
}

/// 文の終わりの形なら、「。」を打っていなくても「。」のある文として選び、答えからは「。」を取る。
#[test]
fn sentence_without_the_closing_mark_is_chosen_as_a_whole_sentence() {
    // AI は「。」のある文のときだけ「転機」を選ぶ。
    let choose = |req: &ChooseRequest| {
        let ai = Prefer::new("今日の転機は良かった。");
        let seen = ai.seen.clone();
        let mut e = Engine::new(
            dict(),
            Some(Box::new(ai)),
            ScoreWeights::default(),
            DEFAULT_K,
        );
        let top = e.choose(req, &no_cancel()).choices;
        assert!(top.iter().all(|c| !c.surface().contains('。')));
        let whole = |c: &Choice| c.segments.iter().map(|(n, _)| n).sum::<usize>();
        let chars = req.reading.chars().count();
        assert!(top.iter().all(|c| whole(c) == chars), "{top:?}");
        assert!(top.iter().all(|c| c.reading.chars().count() == chars));
        let seen = seen.lock().unwrap().clone();
        (top[0].clone(), seen)
    };
    let weather = &[
        "今日の/4 天気は/4 良かった/4",
        "今日の/4 転機は/4 良かった/4",
    ];
    let (top, seen) = choose(&with_sentences("きょうのてんきはよかった", "", weather));
    assert_eq!(top.surface(), "今日の転機は良かった");
    assert_eq!(top.segments.len(), 3);
    assert!(seen.iter().all(|s| s.ends_with('。')), "{seen:?}");
    // 後ろが改行や閉じかっこでも、文はそこで終わっている。
    for after in ["\n次の行", "」と言った", "。"] {
        let (top, _) = choose(&with_sentences("きょうのてんきはよかった", after, weather));
        assert_eq!(top.surface(), "今日の転機は良かった", "{after}");
    }
    // 後ろに文が続くなら、付けない。
    let (top, _) = choose(&with_sentences("きょうのてんきはよかった", "ので", weather));
    assert_eq!(top.surface(), "今日の天気は良かった");
    // 助詞や名詞で終わる途中の入力にも、短い入力にも付けない。
    for (reading, sentences) in [
        ("きょうのよかったてんきは", ["今日の/4 良かった/4 天気は/4"]),
        ("きょうのよかったてんき", ["今日の/4 良かった/4 天気/3"]),
        ("てんきはよかった", ["天気は/4 良かった/4"]),
    ] {
        let (_, seen) = choose(&with_sentences(reading, "", &sentences));
        assert!(seen.iter().all(|s| !s.contains('。')), "{seen:?}");
    }
}

/// GPU のない PC では、「。」を外して変換し、答えに付け直す。
#[test]
fn closing_mark_does_not_change_the_answer_without_gpu() {
    let rows = &[
        ("きょうのてんきはよかった", "今日の天気は良かった", -9.0),
        ("きょうのてんきはよかった。", "「。」を渡した文", -9.0),
    ];
    let choose = |reading| {
        let (top, asked) = choose_without_gpu("", reading, rows, &no_cancel());
        assert_eq!(asked, ["きょうのてんきはよかった"]);
        assert_eq!(top.reading, asteria_common::kana::hira_to_kata(reading));
        top.surface()
    };
    assert_eq!(choose("きょうのてんきはよかった"), "今日の天気は良かった");
    assert_eq!(
        choose("きょうのてんきはよかった。"),
        "今日の天気は良かった。"
    );
}

/// 字数で変わる決まりは、文の終わりの印を数えない。
#[test]
fn closing_marks_do_not_count_as_length() {
    assert_eq!(closing::sentence_len("ハシデタベタ"), 6);
    assert_eq!(closing::sentence_len("ハシデタベタ。"), 6);
    assert_eq!(closing::sentence_len("ハシデタベタ！？"), 6);
}

/// 「きしゃ」と「きそ」の辞書(コストは製品の辞書と同じ順)。
fn kisha_dict() -> Dictionary {
    dict_of(&[
        ("キシャ", "記者", 1851, 4306),
        ("キシャ", "貴社", 1851, 4996),
        ("キシャ", "汽車", 1851, 5609),
        ("キシャ", "帰社", 1841, 6256),
        ("キシャ", "喜捨", 1841, 6913),
        ("キシャ", "期しゃ", 834, 5932),
        ("キソ", "基礎", 1851, 4000),
        ("キソ", "起訴", 1841, 4500),
        ("ノ", "の", 300, 100),
        ("ガ", "が", 300, 100),
        ("デ", "で", 300, 100),
        ("ニ", "に", 300, 100),
        ("ハ", "は", 300, 100),
        ("イイ", "いい", 300, 100),
        ("ノッテ", "乗って", 700, 3000),
        ("シタ", "した", 400, 200),
        ("スル", "する", 400, 200),
        ("シテ", "して", 400, 200),
    ])
}

/// 同じ読みの名詞が続く文では、どの名詞も違う文だけを並べる。
#[test]
fn run_of_same_reading_nouns_is_made_of_different_words() {
    let d = kisha_dict();
    let find = |r: &str, s: &str| crate::same_run::find(&d, r, s, "");
    let run = "キシャノキシャガキシャデキシャシタ";
    for now in [
        "記者の記者が記者で記者した",
        "記者の記者が記者で帰社した",
        "貴社の記者が記者で帰社した",
    ] {
        let fix = find(run, now).expect(now);
        assert!(fix.run);
        assert!(fix.texts.contains(&"貴社の記者が汽車で帰社した".to_owned()));
        // 「する」の付かない名詞には、「した」を付けない。同じ語も 2 回使わない。
        assert!(fix
            .texts
            .iter()
            .all(|t| t.ends_with("帰社した") || t.ends_with("喜捨した")));
        assert!(fix.texts.iter().all(|t| t.matches("記者").count() <= 1));
    }
    // もう違う語になっている文、2 つだけの文、強めるために重ねる言い方は、そのまま。
    assert!(find(run, "貴社の記者が汽車で帰社した").is_none());
    assert!(find("キシャノキシャガ", "記者の記者が").is_none());
    assert!(find("キソノキソノキソ", "基礎の基礎の基礎").is_none());
    // 間に別の語があれば、続いているとは見ない。
    let apart = find("キシャガキシャニノッテキシャガ", "記者が汽車に乗って記者が");
    assert!(apart.is_none());
}

/// 「帰社して帰社した」のように、同じ動詞を 2 度重ねる文は、人がまず書かない。
#[test]
fn same_verb_twice_becomes_two_verbs() {
    let d = kisha_dict();
    let find = |r: &str, s: &str| crate::same_run::find(&d, r, s, "");
    let fix = find("キシャシテキシャシタ", "帰社して帰社した").expect("the same verb twice");
    assert!(fix.run);
    assert_eq!(fix.texts, ["帰社して喜捨した", "喜捨して帰社した"]);
    assert!(find("キシャシテキシャシタ", "帰社して喜捨した").is_none());
    // 「回って回って」のように続ける言い方は、そのまま。
    assert!(find("キシャシテキシャシテ", "帰社して帰社して").is_none());
    assert!(find("キシャシテキシャシテキシャシタ", "喜捨して喜捨して喜捨した").is_none());
}

/// 5 つ以上続くときは、離れた所の 1 組だけは同じ語でもよい。
#[test]
fn long_run_may_use_one_word_twice() {
    let d = kisha_dict();
    let reading = "キシャノキシャガキシャデキシャニキシャシタ";
    let right = "貴社の記者が汽車で貴社に帰社した";
    let fix = crate::same_run::find(&d, reading, "記者の記者が記者で記者に帰社した", "");
    assert!(fix.expect("a run").texts.contains(&right.to_owned()));
    assert!(crate::same_run::find(&d, reading, right, "").is_none());
}

/// 「する」の付かない名詞に「する」が付いていたら、「する」の付く名詞にする。
#[test]
fn noun_before_suru_takes_suru() {
    let d = kisha_dict();
    let find = |r: &str, s: &str, left: &str| crate::same_run::find(&d, r, s, left);
    let fix = find("キシャガキシャシタ", "記者が記者した", "").expect("not a verb");
    assert!(!fix.run);
    assert_eq!(fix.texts, ["記者が帰社した", "記者が喜捨した"]);
    assert!(find("キシャガキシャシタ", "記者が帰社した", "").is_none());
    // 「いい記者してる」のように、前の語が名詞にかかるときは、「を」を省いた言い方なので直さない。
    assert!(find("イイキシャシタ", "いい記者した", "").is_none());
    assert!(find("キシャシタ", "記者した", "いい").is_none());
    assert!(find("キシャシタ", "記者した", "社長が").is_some());
}

/// GPU のない PC では、mitsume の文のうち、形に合うものの中でいちばん良いものを選ぶ。
#[test]
fn same_run_is_fixed_without_gpu() {
    let rows = &[
        (
            "きしゃのきしゃがきしゃできしゃした",
            "記者の記者が記者で記者した",
            -78.9,
        ),
        (
            "きしゃのきしゃがきしゃできしゃした",
            "記者の記者が記者で帰社した",
            -82.3,
        ),
        (
            "きしゃのきしゃがきしゃできしゃした",
            "貴社の記者が汽車で帰社した",
            -91.4,
        ),
        ("きしゃがきしゃした", "記者が記者した", -44.7),
        ("きしゃがきしゃした", "記者が喜捨した", -52.0),
    ];
    let choose = |reading: &str, cancel: &CancelToken| {
        let mut e = Engine::new(
            Arc::new(kisha_dict()),
            None,
            ScoreWeights::default(),
            DEFAULT_K,
        );
        e.mitsume = Some(Box::new(FixedConverter {
            rows,
            asked: Arc::default(),
        }));
        e.choose(&req(reading), cancel).choices[0].surface()
    };
    let run = "きしゃのきしゃがきしゃできしゃした";
    assert_eq!(choose(run, &no_cancel()), "貴社の記者が汽車で帰社した");
    // 「する」だけの直しは、AI がはっきり反対するならしない。
    assert_eq!(choose("きしゃがきしゃした", &no_cancel()), "記者が記者した");
}

/// 辞書だけでは見分けにくい打ち間違いも 1 つだけ変換し直し、点数がとても大きく上回るときだけ直す。
#[test]
fn doubtful_typo_needs_a_large_gain_without_gpu() {
    let choose = |fixed: f32| {
        let dict = dict_of(&[
            ("キョウ", "今日", 1, 1000),
            ("ハ", "は", 2, 200),
            ("テンキ", "天気", 1, 1000),
            ("テンク", "天区", 1, 5000),
        ]);
        let mut e = Engine::new(Arc::new(dict), None, ScoreWeights::default(), DEFAULT_K);
        let rows: &'static [(&str, &str, f32)] = Vec::leak(vec![
            ("きょうはてんく", "今日は天区", -60.0),
            ("きょうはてんき", "今日は天気", fixed),
        ]);
        e.mitsume = Some(Box::new(FixedConverter {
            rows,
            asked: Arc::default(),
        }));
        let mut request = req("きょうはてんく");
        request.keys = ("kyouhatenku".chars())
            .map(|c| KeyStroke {
                key: c.to_string(),
                time_ms: 0,
            })
            .collect();
        e.choose(&request, &no_cancel()).choices[0].surface()
    };
    assert_eq!(choose(-20.0), "今日は天気");
    assert_eq!(choose(-40.0), "今日は天区");
}
