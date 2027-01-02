#![allow(clippy::unwrap_used)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use asteria_dict::{DictBuilder, Dictionary, PosClass};
use asteria_lm::rerank::{CancelToken, GenerationResult, RerankRequest, Scorer};
use asteria_lm::ScoreWeights;

use super::*;
use crate::{AiOutcome, DEFAULT_K};

fn test_dict() -> Arc<Dictionary> {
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

fn req(reading: &str) -> ChooseRequest {
    ChooseRequest {
        reading: reading.to_owned(),
        ..ChooseRequest::default()
    }
}

fn wait_ready(h: &EngineHandle) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while h.status() == EngineStatus::Loading && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(h.status(), EngineStatus::Ready);
}

fn wait_until(cond: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    cond()
}

struct CountingScorer {
    best: &'static str,
    alive: Arc<AtomicUsize>,
    delay: Duration,
}

impl Drop for CountingScorer {
    fn drop(&mut self) {
        self.alive.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Scorer for CountingScorer {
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
        let start = Instant::now();
        while start.elapsed() < self.delay {
            if cancel.is_cancelled() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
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

#[derive(Default)]
struct LoaderProbe {
    loads: AtomicUsize,
    alive: Arc<AtomicUsize>,
    wait_flags: Mutex<Vec<bool>>,
}

impl LoaderProbe {
    fn make_loader(self: &Arc<Self>, best: &'static str) -> ScorerLoadFn {
        let probe = Arc::clone(self);
        Box::new(move |wait_judge| {
            probe.loads.fetch_add(1, Ordering::SeqCst);
            probe.alive.fetch_add(1, Ordering::SeqCst);
            probe.wait_flags.lock().unwrap().push(wait_judge);
            Ok((
                Box::new(CountingScorer {
                    best,
                    alive: Arc::clone(&probe.alive),
                    delay: Duration::ZERO,
                }),
                ScoreWeights::default(),
            ))
        })
    }
}

#[test]
fn parse_idle_unload_secs_handles_zero_negative_and_positive() {
    assert_eq!(parse_idle_unload_secs(None), None);
    assert_eq!(parse_idle_unload_secs(Some("")), None);
    assert_eq!(parse_idle_unload_secs(Some("0")), None);
    assert_eq!(parse_idle_unload_secs(Some("-10")), None);
    assert_eq!(parse_idle_unload_secs(Some("off")), None);
    assert_eq!(
        parse_idle_unload_secs(Some("45")),
        Some(Duration::from_secs(45))
    );
    assert_eq!(
        parse_idle_unload_secs(Some(" 120 ")),
        Some(Duration::from_secs(120))
    );
}

#[test]
fn resident_default_loads_eagerly_and_stays_loaded() {
    let probe = Arc::new(LoaderProbe::default());
    let loader = probe.make_loader("今日は転機");
    let handle = EngineHandle::spawn_managed(move || {
        let engine = Engine::new(test_dict(), None, ScoreWeights::default(), DEFAULT_K);
        let managed = ManagedScorer {
            loader,
            idle_unload: None,
            retry_cooldown: Duration::from_millis(50),
            prewarm_files: Vec::new(),
        };
        Ok((engine, Some(managed)))
    });
    wait_ready(&handle);

    assert_eq!(probe.loads.load(Ordering::SeqCst), 1);
    assert_eq!(probe.alive.load(Ordering::SeqCst), 1);
    assert_eq!(*probe.wait_flags.lock().unwrap(), vec![true]);

    std::thread::sleep(Duration::from_millis(40));
    assert_eq!(probe.alive.load(Ordering::SeqCst), 1);

    let r = handle
        .choose(req("キョウハテンキ"), Duration::from_secs(2))
        .unwrap();
    assert_eq!(r.ai, AiOutcome::Ranked);
    assert_eq!(r.choices[0].surface(), "今日は転機");
    assert_eq!(probe.loads.load(Ordering::SeqCst), 1);
}

#[test]
fn idle_unload_skips_startup_loads_on_choose_and_unloads_after_idle() {
    let probe = Arc::new(LoaderProbe::default());
    let loader = probe.make_loader("今日は転機");
    let handle = EngineHandle::spawn_managed(move || {
        let engine = Engine::new(test_dict(), None, ScoreWeights::default(), DEFAULT_K);
        let managed = ManagedScorer {
            loader,
            idle_unload: Some(Duration::from_millis(40)),
            retry_cooldown: Duration::from_millis(50),
            prewarm_files: Vec::new(),
        };
        Ok((engine, Some(managed)))
    });
    wait_ready(&handle);

    // 起動直後は GPU モデルを読まない。
    assert_eq!(probe.loads.load(Ordering::SeqCst), 0);
    assert_eq!(probe.alive.load(Ordering::SeqCst), 0);

    // 最初の変換でオンデマンド読み込み(wait_judge = false)を行う。
    let r = handle
        .choose(req("キョウハテンキ"), Duration::from_secs(2))
        .unwrap();
    assert_eq!(r.ai, AiOutcome::Ranked);
    assert_eq!(r.choices[0].surface(), "今日は転機");
    assert_eq!(probe.loads.load(Ordering::SeqCst), 1);
    assert_eq!(probe.alive.load(Ordering::SeqCst), 1);
    assert_eq!(*probe.wait_flags.lock().unwrap(), vec![false]);

    // 入力がないまま時間が経つと採点器を解放する。
    assert!(wait_until(|| probe.alive.load(Ordering::SeqCst) == 0));

    // 次の変換で再び読み込む。
    let r2 = handle
        .choose(req("キョウハテンキ"), Duration::from_secs(2))
        .unwrap();
    assert_eq!(r2.ai, AiOutcome::Ranked);
    assert_eq!(r2.choices[0].surface(), "今日は転機");
    assert_eq!(probe.loads.load(Ordering::SeqCst), 2);
    assert_eq!(probe.alive.load(Ordering::SeqCst), 1);
}

#[test]
fn tight_deadline_answers_with_no_scorer_then_warms_in_background() {
    let probe = Arc::new(LoaderProbe::default());
    let loader = probe.make_loader("今日は転機");
    let handle = EngineHandle::spawn_managed(move || {
        let engine = Engine::new(test_dict(), None, ScoreWeights::default(), DEFAULT_K);
        let managed = ManagedScorer {
            loader,
            idle_unload: Some(Duration::from_secs(10)),
            retry_cooldown: Duration::from_millis(50),
            prewarm_files: Vec::new(),
        };
        Ok((engine, Some(managed)))
    });
    wait_ready(&handle);

    // 350 ms 未満の短い締め切りでは同期ロードで待たせずラティス順(NoScorer)で即答し、裏で温める。
    let first = handle
        .choose(req("キョウハテンキ"), Duration::from_millis(100))
        .unwrap();
    assert_eq!(first.ai, AiOutcome::NoScorer);
    assert_eq!(first.choices[0].surface(), "今日は天気");

    assert!(wait_until(|| probe.alive.load(Ordering::SeqCst) == 1));
    assert_eq!(probe.loads.load(Ordering::SeqCst), 1);

    let second = handle
        .choose(req("キョウハテンキ"), Duration::from_millis(100))
        .unwrap();
    assert_eq!(second.ai, AiOutcome::Ranked);
    assert_eq!(second.choices[0].surface(), "今日は転機");
    assert_eq!(probe.loads.load(Ordering::SeqCst), 1);
}

#[test]
fn dynamic_set_idle_unload_toggles_between_resident_and_on_demand() {
    let probe = Arc::new(LoaderProbe::default());
    let loader = probe.make_loader("今日は転機");
    let handle = EngineHandle::spawn_managed(move || {
        let engine = Engine::new(test_dict(), None, ScoreWeights::default(), DEFAULT_K);
        let managed = ManagedScorer {
            loader,
            idle_unload: Some(Duration::from_millis(40)),
            retry_cooldown: Duration::from_millis(50),
            prewarm_files: Vec::new(),
        };
        Ok((engine, Some(managed)))
    });
    wait_ready(&handle);
    assert_eq!(probe.alive.load(Ordering::SeqCst), 0);

    // 常駐(None)へ切り替えると裏で読み込み(wait_judge = true)が行われ、解放されなくなる。
    assert!(handle.set_idle_unload(None));
    assert!(wait_until(|| probe.alive.load(Ordering::SeqCst) == 1));
    assert_eq!(*probe.wait_flags.lock().unwrap(), vec![true]);
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(probe.alive.load(Ordering::SeqCst), 1);

    // 再びアイドル解放を有効にすると、時間経過後に解放される。
    assert!(handle.set_idle_unload(Some(Duration::from_millis(30))));
    assert!(wait_until(|| probe.alive.load(Ordering::SeqCst) == 0));
}

#[test]
fn transient_load_failure_respects_cooldown_then_recovers() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let alive = Arc::new(AtomicUsize::new(0));
    let attempts_cl = Arc::clone(&attempts);
    let alive_cl = Arc::clone(&alive);
    let handle = EngineHandle::spawn_managed(move || {
        let engine = Engine::new(test_dict(), None, ScoreWeights::default(), DEFAULT_K);
        let managed = ManagedScorer {
            loader: Box::new(move |_| {
                let n = attempts_cl.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    anyhow::bail!("一時的な VRAM 不足");
                }
                alive_cl.fetch_add(1, Ordering::SeqCst);
                Ok((
                    Box::new(CountingScorer {
                        best: "今日は転機",
                        alive: Arc::clone(&alive_cl),
                        delay: Duration::ZERO,
                    }),
                    ScoreWeights::default(),
                ))
            }),
            idle_unload: Some(Duration::from_secs(10)),
            retry_cooldown: Duration::from_millis(60),
            prewarm_files: Vec::new(),
        };
        Ok((engine, Some(managed)))
    });
    wait_ready(&handle);

    // 1 回目の失敗では入力を止めずにラティス順へフォールバックする。
    let r1 = handle
        .choose(req("キョウハテンキ"), Duration::from_secs(2))
        .unwrap();
    assert_eq!(r1.ai, AiOutcome::NoScorer);
    assert_eq!(attempts.load(Ordering::SeqCst), 1);

    // クールダウン中は無駄な再読み込みを繰り返さない。
    let r2 = handle
        .choose(req("キョウハテンキ"), Duration::from_secs(2))
        .unwrap();
    assert_eq!(r2.ai, AiOutcome::NoScorer);
    assert_eq!(attempts.load(Ordering::SeqCst), 1);

    // クールダウン経過後に再試行して復帰する。
    std::thread::sleep(Duration::from_millis(75));
    let r3 = handle
        .choose(req("キョウハテンキ"), Duration::from_secs(2))
        .unwrap();
    assert_eq!(r3.ai, AiOutcome::Ranked);
    assert_eq!(r3.choices[0].surface(), "今日は転機");
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
}

#[test]
fn superseded_queued_request_returns_timeout_without_loading() {
    let loads = Arc::new(AtomicUsize::new(0));
    let alive = Arc::new(AtomicUsize::new(0));
    let loads_cl = Arc::clone(&loads);
    let alive_cl = Arc::clone(&alive);
    let handle = Arc::new(EngineHandle::spawn_managed(move || {
        let engine = Engine::new(test_dict(), None, ScoreWeights::default(), DEFAULT_K);
        let managed = ManagedScorer {
            loader: Box::new(move |_| {
                std::thread::sleep(Duration::from_millis(100));
                loads_cl.fetch_add(1, Ordering::SeqCst);
                alive_cl.fetch_add(1, Ordering::SeqCst);
                Ok((
                    Box::new(CountingScorer {
                        best: "今日は転機",
                        alive: Arc::clone(&alive_cl),
                        delay: Duration::ZERO,
                    }),
                    ScoreWeights::default(),
                ))
            }),
            idle_unload: Some(Duration::from_secs(10)),
            retry_cooldown: Duration::from_millis(50),
            prewarm_files: Vec::new(),
        };
        Ok((engine, Some(managed)))
    }));
    wait_ready(&handle);

    // t1 がオンデマンド読み込みをしている間に t2 と t3 が順に並ぶ。
    let h1 = Arc::clone(&handle);
    let t1 = std::thread::spawn(move || h1.choose(req("キョウハテンキ"), Duration::from_secs(2)));
    assert!(wait_until(|| handle.generation.current() == 1));

    let h2 = Arc::clone(&handle);
    let t2 = std::thread::spawn(move || h2.choose(req("キョウハテンキ"), Duration::from_secs(2)));
    assert!(wait_until(|| handle.generation.current() == 2));

    // 最新の t3 が世代を進めると、t1・待機中の t2 は Disconnected ではなく Timeout で返り、t3 が結果を得る。
    let r3 = handle
        .choose(req("キョウハテンキ"), Duration::from_secs(2))
        .unwrap();
    assert_eq!(r3.ai, AiOutcome::Ranked);
    assert_eq!(r3.choices[0].surface(), "今日は転機");
    assert_eq!(t1.join().unwrap(), Err(ChooseError::Timeout));
    assert_eq!(t2.join().unwrap(), Err(ChooseError::Timeout));
    assert_eq!(loads.load(Ordering::SeqCst), 1);
}

#[test]
fn prewarm_files_stops_cleanly_on_drop() {
    let dir = std::env::temp_dir().join(format!("asteria-prewarm-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dummy = dir.join("dummy.gguf");
    std::fs::write(&dummy, vec![0x42u8; 512 * 1024]).unwrap();

    let probe = Arc::new(LoaderProbe::default());
    let loader = probe.make_loader("今日は転機");
    let prewarm_path = dummy.clone();
    let handle = EngineHandle::spawn_managed(move || {
        let engine = Engine::new(test_dict(), None, ScoreWeights::default(), DEFAULT_K);
        let managed = ManagedScorer {
            loader,
            idle_unload: Some(Duration::from_secs(30)),
            retry_cooldown: Duration::from_millis(50),
            prewarm_files: vec![prewarm_path],
        };
        Ok((engine, Some(managed)))
    });
    wait_ready(&handle);
    drop(handle);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 文の自然さを比べる AI が、変換用の AI より遅れて使えるようになる採点器。
struct LateLlm {
    ready_at: Instant,
    alive: Arc<AtomicUsize>,
}

impl Drop for LateLlm {
    fn drop(&mut self) {
        self.alive.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Scorer for LateLlm {
    fn score(&mut self, request: &RerankRequest, _cancel: &CancelToken) -> Option<Vec<f32>> {
        Some(vec![0.0; request.candidates.len()])
    }

    fn lm_loading(&self) -> bool {
        Instant::now() < self.ready_at
    }

    fn lm_scores(&mut self, _: &str, texts: &[String], _: &CancelToken) -> Option<Vec<f32>> {
        if self.lm_loading() {
            return None;
        }
        let sure = |t: &String| if t.ends_with("天気") { 20.0 } else { 0.0 };
        Some(texts.iter().map(sure).collect())
    }

    fn converter_scores(&mut self, r: &RerankRequest, c: &CancelToken) -> Option<Vec<f32>> {
        self.lm_scores("", &r.candidates, c)
    }
}

/// 外れるのを待つ試験で使う、外すまでの時間。
const SHORT_IDLE: Duration = Duration::from_millis(80);

/// `idle` の間打たなければ採点器を外すエンジン。`load` が採点器を作る(引数は、作った数を数える所)。
fn unloading_engine<F>(alive: &Arc<AtomicUsize>, idle: Duration, mut load: F) -> EngineHandle
where
    F: FnMut(Arc<AtomicUsize>) -> anyhow::Result<Box<dyn Scorer>> + Send + 'static,
{
    let alive = Arc::clone(alive);
    let handle = EngineHandle::spawn_managed(move || {
        let engine = Engine::new(test_dict(), None, ScoreWeights::default(), DEFAULT_K);
        let managed = ManagedScorer {
            loader: Box::new(move |_| {
                let scorer = load(Arc::clone(&alive))?;
                alive.fetch_add(1, Ordering::SeqCst);
                Ok((scorer, ScoreWeights::default()))
            }),
            idle_unload: Some(idle),
            retry_cooldown: Duration::from_millis(50),
            prewarm_files: Vec::new(),
        };
        Ok((engine, Some(managed)))
    });
    wait_ready(&handle);
    handle
}

fn find(handle: &EngineHandle) -> Result<Vec<Trial>, ChooseError> {
    handle.find_miswritten("キョウハテンキ", "今日は転機", "", Duration::from_secs(5))
}

#[test]
fn proofreading_reloads_the_ai_that_was_unloaded_while_idle() {
    let alive = Arc::new(AtomicUsize::new(0));
    let handle = unloading_engine(&alive, SHORT_IDLE, |alive| {
        Ok(Box::new(LateLlm {
            ready_at: Instant::now() + Duration::from_millis(60),
            alive,
        }))
    });
    for _ in 0..2 {
        // 外してある間に頼んでも、「AI がない」とは答えない。比べる AI がそろうまでは「読み込み中」。
        assert_eq!(alive.load(Ordering::SeqCst), 0);
        assert_eq!(find(&handle), Err(ChooseError::NotReady));
        assert_eq!(alive.load(Ordering::SeqCst), 1);
        // 待っている間も、変換はすぐに通る。
        assert!(handle.choose(req("キョウ"), Duration::from_secs(2)).is_ok());
        assert!(wait_until(|| find(&handle) != Err(ChooseError::NotReady)));
        let found = find(&handle).unwrap();
        assert_eq!((found.len(), found[0].right.as_str()), (1, "天気"));
        // 調べ終わって時間がたてば、また外す。
        assert!(wait_until(|| alive.load(Ordering::SeqCst) == 0));
    }
}

#[test]
fn proofreading_keeps_the_ai_loaded_while_it_works() {
    // 混んだ CI の実行機では、20 ms 眠るつもりが 80 ms を超えて止まり、外れてしまった(macOS の実行機、2027-01-01)。
    let idle = Duration::from_millis(900);
    let alive = Arc::new(AtomicUsize::new(0));
    let handle = unloading_engine(&alive, idle, |alive| {
        Ok(Box::new(LateLlm {
            ready_at: Instant::now(),
            alive,
        }))
    });
    // 外すまでの時間より短い間を空けて、長く調べ続ける。
    for _ in 0..8 {
        assert!(find(&handle).is_ok());
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(alive.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn proofreading_tries_again_later_when_the_ai_cannot_be_loaded() {
    let alive = Arc::new(AtomicUsize::new(0));
    let loads = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&loads);
    let handle = unloading_engine(&alive, SHORT_IDLE, move |alive| {
        if counted.fetch_add(1, Ordering::SeqCst) == 0 {
            anyhow::bail!("ゲームが GPU のメモリを使い切っている");
        }
        Ok(Box::new(LateLlm {
            ready_at: Instant::now(),
            alive,
        }))
    });
    // この文は調べられない。「AI がない PC」とは答えないので、呼ぶ側はこの後も頼む。続けて何度も読み込まない。
    for _ in 0..3 {
        assert!(matches!(find(&handle), Err(ChooseError::Failed(_))));
    }
    assert_eq!(loads.load(Ordering::SeqCst), 1);
    std::thread::sleep(Duration::from_millis(70));
    assert_eq!(find(&handle).map(|found| found.len()), Ok(1));
}

#[test]
fn a_conversion_goes_before_a_prediction() {
    struct Slow;
    impl Scorer for Slow {
        fn score(&mut self, r: &RerankRequest, _: &CancelToken) -> Option<Vec<f32>> {
            Some(vec![0.0; r.candidates.len()])
        }

        fn next_words(
            &mut self,
            left: &str,
            words: &[(String, f32)],
            _: usize,
            cancel: &CancelToken,
        ) -> Option<Vec<(usize, f32)>> {
            if left == "待つ" {
                while !cancel.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(2));
                }
                return None;
            }
            Some((0..words.len()).map(|i| (i, 0.0)).collect())
        }
    }
    let handle = EngineHandle::spawn(|| {
        Ok(Engine::new(
            test_dict(),
            Some(Box::new(Slow)),
            ScoreWeights::default(),
            DEFAULT_K,
        ))
    });
    wait_ready(&handle);
    let word = Learned {
        reading: "てんきよほう".to_owned(),
        surface: "天気予報".to_owned(),
        uses: 1,
    };
    let predict =
        |left: &str| handle.predict("てん", left, vec![word.clone()], 3, Duration::from_secs(5));
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| predict("待つ"));
        std::thread::sleep(Duration::from_millis(50));
        let start = Instant::now();
        assert!(handle.choose(req("キョウ"), Duration::from_secs(2)).is_ok());
        assert!(start.elapsed() < Duration::from_secs(1));
        assert_eq!(waiting.join().unwrap(), Err(ChooseError::Timeout));
    });
    let found = predict("").unwrap();
    assert_eq!(found[0].surface, "天気予報");
}
