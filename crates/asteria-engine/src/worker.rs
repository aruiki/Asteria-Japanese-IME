//! [`Engine`] を専用のスレッドで動かす(採点器はスレッドをまたげないことがある)。
//!
//! Mozc の変換サーバーは別々のスレッドから呼ぶので、要求をこのスレッドへ送り、答えを待つ。
//! 待つ時間には上限があり、超えたら走っている採点を打ち切って [`ChooseError::Timeout`] を返す
//! (Mozc は今の C++ の順のまま続ける)。
//!
//! このスレッドの中の panic は、ここで止める。止めないとスレッドだけが終わり、状態は「使える」や「読み込み中」の
//! まま残るので、呼ぶ側は変換サーバーを起動し直すまで、失敗する要求を送り続けるか、読み終わりを待ち続ける。
//! - 読み込みの panic: 読めなかった([`EngineStatus::Failed`])とする。
//! - 変換の panic: その要求だけを失敗にし、次の要求は続ける。続けて [`MAX_PANICS`] 回起きたら
//!   エンジンを閉じて [`EngineStatus::Failed`] にする(Mozc は C++ の経路に切り替える)。

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use asteria_lm::rerank::{CancelToken, Generation, Scorer};
use asteria_lm::ScoreWeights;

use crate::{knobs, ChooseRequest, ChooseResult, Engine, LearnSegment, Learned, Predicted, Trial};

#[cfg(test)]
#[path = "worker_tests.rs"]
mod worker_tests;

/// 変換の panic が続けて何回起きたら、エンジンを閉じるか。間に 1 回でも成功すれば数え直す。
const MAX_PANICS: u32 = 3;

/// 解放状態から同期ロードして同じ要求の採点まで行うのに必要な最小の残り時間。
/// これより短い先回り要求はラティスの順(`AiOutcome::NoScorer`)で即答し、直後に裏で温めロードする。
pub const MIN_SYNC_LOAD_BUDGET: Duration = Duration::from_millis(350);

/// オンデマンド読み込みが失敗したあと、再試行するまでの既定の待ち時間。
pub const DEFAULT_LOAD_RETRY_COOLDOWN: Duration = Duration::from_secs(10);

const PREWARM_CHUNK_BYTES: usize = 256 * 1024;

/// FFI から設定されたアイドル解放秒数(`-1` = 未設定、`0` = 常駐、`1` 以上 = 秒数)。
static IDLE_UNLOAD_OVERRIDE: AtomicI64 = AtomicI64::new(-1);

/// 文字列からアイドル解放の秒数を読む。`0` 以下・未設定・不正な値は `None`(常駐)。
pub fn parse_idle_unload_secs(val: Option<&str>) -> Option<Duration> {
    let secs: u64 = val?.trim().parse().ok()?;
    (secs > 0).then(|| Duration::from_secs(secs))
}

/// プロセス全体の既定のアイドル解放秒数を設定する(`0` は常駐)。
pub fn set_idle_unload_secs(secs: u64) {
    let clamped = i64::try_from(secs).unwrap_or(i64::MAX);
    IDLE_UNLOAD_OVERRIDE.store(clamped, Ordering::Relaxed);
}

#[doc(hidden)]
pub fn reset_idle_unload_override() {
    IDLE_UNLOAD_OVERRIDE.store(-1, Ordering::Relaxed);
}

/// いまの既定のアイドル解放時間を返す。
/// 評価用の `ASTERIA_IDLE_UNLOAD_SECS` があればそれを優先し、次に `set_idle_unload_secs` の値、
/// どちらもなければ `KOTORI_LM_IDLE_UNLOAD` を読む(既定は `None` = 常駐)。
pub fn idle_unload_duration() -> Option<Duration> {
    if let Ok(v) = std::env::var("ASTERIA_IDLE_UNLOAD_SECS") {
        return parse_idle_unload_secs(Some(&v));
    }
    let ov = IDLE_UNLOAD_OVERRIDE.load(Ordering::Relaxed);
    if ov >= 0 {
        let secs = u64::try_from(ov).unwrap_or(0);
        return (secs > 0).then(|| Duration::from_secs(secs));
    }
    let env_val = std::env::var("KOTORI_LM_IDLE_UNLOAD").ok();
    parse_idle_unload_secs(env_val.as_deref())
}

/// 採点器を開く関数。引数の `wait_judge` が `true` なら判定役の読み込み完了まで待つ(常駐時)、
/// `false` なら主モデルが読めた時点で返す(アイドル解放からの復帰時)。
pub type ScorerLoadFn =
    Box<dyn FnMut(bool) -> anyhow::Result<(Box<dyn Scorer>, ScoreWeights)> + Send>;

/// GPU 採点器のオンデマンド読み込み・アイドル解放の設定。
pub struct ManagedScorer {
    pub loader: ScorerLoadFn,
    /// 入力がないままこの時間が経ったら採点器を外す。`None` なら常駐(外さない)。
    pub idle_unload: Option<Duration>,
    /// 読み込みに失敗したあと再試行するまでの待ち時間。
    pub retry_cooldown: Duration,
    /// オンデマンド起動時に OS のファイルキャッシュへ先読みしておく GGUF ファイル群。
    pub prewarm_files: Vec<PathBuf>,
}

/// エンジンの状態。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineStatus {
    /// 辞書とモデルを読んでいる。
    Loading,
    Ready,
    /// 読めなかった(理由)。
    Failed(String),
}

/// 文を選べなかった(変換の間違いを探せなかった)理由。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChooseError {
    /// まだ読み込み中(校正では、打たない間に外した AI を読み込み直している間も)。
    NotReady,
    /// 読み込みに失敗した。
    Failed(String),
    /// 時間の上限を超えたか、変換に譲った(走っていた採点は打ち切った)。
    Timeout,
    /// 文の自然さを比べる AI がない PC。
    NoAi,
    /// スレッドが止まっている。
    Disconnected,
}

enum Job {
    Choose {
        request: ChooseRequest,
        generation: u64,
        /// 呼ぶ側が答えをあきらめる時刻。
        deadline: Instant,
        reply: mpsc::Sender<Result<ChooseResult, ChooseError>>,
    },
    FindMiswritten {
        reading: String,
        surface: String,
        left_context: String,
        cancel: CancelToken,
        reply: mpsc::Sender<Result<Vec<Trial>, ChooseError>>,
    },
    Predict {
        reading: String,
        left_context: String,
        learned: Vec<Learned>,
        limit: usize,
        cancel: CancelToken,
        reply: mpsc::Sender<Result<Vec<Predicted>, ChooseError>>,
    },
    Learn {
        reading: String,
        left_context: String,
        segments: Vec<LearnSegment>,
    },
    SetIdleUnload(Option<Duration>),
}

struct PrewarmGuard {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl PrewarmGuard {
    fn spawn(files: Vec<PathBuf>, stop: Arc<AtomicBool>) -> Self {
        if files.is_empty() {
            return Self { stop, handle: None };
        }
        let flag = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            use std::io::Read;
            let mut buf = vec![0u8; PREWARM_CHUNK_BYTES];
            for path in files {
                if flag.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(mut file) = std::fs::File::open(path) else {
                    continue;
                };
                loop {
                    if flag.load(Ordering::Relaxed) {
                        return;
                    }
                    match file.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                }
            }
        });
        Self {
            stop,
            handle: Some(handle),
        }
    }

    fn stop_and_join(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for PrewarmGuard {
    fn drop(&mut self) {
        self.stop_and_join();
    }
}

/// 専用のスレッドで動く [`Engine`] への入口。複数のスレッドから同時に使える。
pub struct EngineHandle {
    jobs: Mutex<Option<mpsc::Sender<Job>>>,
    generation: Generation,
    /// 書き終えた文を調べる要求の世代。変換が来たら進めて、そちらに譲る。
    proofreading: Generation,
    /// 打ち始めの言葉を予測する要求の世代。次の予測か変換が来たら進めて、そちらに譲る。
    predicting: Generation,
    status: Arc<Mutex<EngineStatus>>,
    pending_idle_unload: Arc<Mutex<Option<Option<Duration>>>>,
    stop_prewarm: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl EngineHandle {
    /// スレッドで `load` を呼んでエンジンを作ってから、要求の処理を始める。
    pub fn spawn<F>(load: F) -> Self
    where
        F: FnOnce() -> anyhow::Result<Engine> + Send + 'static,
    {
        Self::spawn_managed(move || Ok((load()?, None)))
    }

    /// オンデマンド読み込み・アイドル解放に対応したエンジンを専用スレッドで起動する。
    /// `ManagedScorer::idle_unload` が `None`(既定)なら起動時に採点器を最後まで読み込んで常駐し、
    /// `Some(_)` なら起動時の GPU モデル読み込みを省いて最初の変換時に読み込む。
    pub fn spawn_managed<F>(load: F) -> Self
    where
        F: FnOnce() -> anyhow::Result<(Engine, Option<ManagedScorer>)> + Send + 'static,
    {
        let generation = Generation::new();
        let status = Arc::new(Mutex::new(EngineStatus::Loading));
        let pending_idle_unload = Arc::new(Mutex::new(None));
        let stop_prewarm = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel::<Job>();
        let gen = generation.clone();
        let shared = Arc::clone(&status);
        let shared_idle = Arc::clone(&pending_idle_unload);
        let stop_flag = Arc::clone(&stop_prewarm);
        let worker = std::thread::spawn(move || {
            let set = |s: EngineStatus| {
                if let Ok(mut st) = shared.lock() {
                    *st = s;
                }
            };
            let loaded = catch_unwind(AssertUnwindSafe(load))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("読み込みの途中で異常が起きた")));
            let (mut engine, mut managed) = match loaded {
                Ok(pair) => pair,
                Err(e) => {
                    set(EngineStatus::Failed(format!("{e:#}")));
                    return;
                }
            };
            if let Some(m) = &mut managed {
                if let Ok(mut ov) = shared_idle.lock() {
                    if let Some(d) = ov.take() {
                        m.idle_unload = d;
                    }
                }
            }
            let mut prewarm = None;
            if let Some(m) = &mut managed {
                if m.idle_unload.is_none() {
                    if !engine.has_scorer() {
                        if let Err(e) = try_load_managed(&mut engine, m, &mut prewarm, true) {
                            set(EngineStatus::Failed(format!("{e:#}")));
                            return;
                        }
                    }
                } else if !m.prewarm_files.is_empty() {
                    let files = std::mem::take(&mut m.prewarm_files);
                    prewarm = Some(PrewarmGuard::spawn(files, Arc::clone(&stop_flag)));
                }
            }
            // 読み込んだ後に 1 回だけ試しに変換して、GPU と CPU の最初の 1 回の遅さをここで済ませる
            // (最初の変換が 2 倍ほど遅かった、2026-12-02)。ASTERIA_ENGINE_WARMUP=0 でしない。
            if !knobs::is_off("ASTERIA_ENGINE_WARMUP") {
                let _ = catch_unwind(AssertUnwindSafe(|| warm_up(&mut engine)));
            }
            set(EngineStatus::Ready);
            if let Err(reason) = serve_managed(&mut engine, managed, prewarm, &rx, &gen) {
                set(EngineStatus::Failed(reason));
            }
        });
        Self {
            jobs: Mutex::new(Some(tx)),
            generation,
            proofreading: Generation::new(),
            predicting: Generation::new(),
            status,
            pending_idle_unload,
            stop_prewarm,
            worker: Mutex::new(Some(worker)),
        }
    }

    pub fn status(&self) -> EngineStatus {
        self.status
            .lock()
            .map_or(EngineStatus::Failed("状態を読めない".into()), |s| {
                s.clone()
            })
    }

    fn send(&self, job: Job) -> bool {
        self.jobs
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|tx| tx.send(job).is_ok()))
            .unwrap_or(false)
    }

    /// 文を選ぶ。`timeout` を超えたら走っている採点を打ち切って [`ChooseError::Timeout`]。
    pub fn choose(
        &self,
        request: ChooseRequest,
        timeout: Duration,
    ) -> Result<ChooseResult, ChooseError> {
        match self.status() {
            EngineStatus::Loading => return Err(ChooseError::NotReady),
            EngineStatus::Failed(e) => return Err(ChooseError::Failed(e)),
            EngineStatus::Ready => {}
        }
        // 前の要求がまだ走っていれば打ち切る(新しい読みのほうが大事)。書き終えた文を調べていれば、それも止める。
        let generation = self.generation.advance();
        self.proofreading.advance();
        self.predicting.advance();
        let (reply, rx) = mpsc::channel();
        if !self.send(Job::Choose {
            request,
            generation,
            deadline: Instant::now() + timeout,
            reply,
        }) {
            return Err(ChooseError::Disconnected);
        }
        match rx.recv_timeout(timeout) {
            Ok(r) => r,
            Err(RecvTimeoutError::Timeout) => {
                // この要求だけを打ち切る。別のスレッドの新しい要求が始まっていれば、そちらは止めない。
                self.generation.cancel(generation);
                Err(ChooseError::Timeout)
            }
            Err(RecvTimeoutError::Disconnected) => Err(ChooseError::Disconnected),
        }
    }

    /// 書き終えた文 `surface`(読み `reading`)の、変換の間違いを前から順に返す。走っている変換は止めず、終わるのを待つ。
    /// 変換が来たら譲って [`ChooseError::Timeout`]、AI を読み込んでいる間は [`ChooseError::NotReady`]。どちらも、もう一度頼めばよい。
    pub fn find_miswritten(
        &self,
        reading: &str,
        surface: &str,
        left_context: &str,
        timeout: Duration,
    ) -> Result<Vec<Trial>, ChooseError> {
        match self.status() {
            EngineStatus::Loading => return Err(ChooseError::NotReady),
            EngineStatus::Failed(e) => return Err(ChooseError::Failed(e)),
            EngineStatus::Ready => {}
        }
        let generation = self.proofreading.advance();
        let (reply, rx) = mpsc::channel();
        if !self.send(Job::FindMiswritten {
            reading: reading.to_owned(),
            surface: surface.to_owned(),
            left_context: left_context.to_owned(),
            cancel: self
                .proofreading
                .token(generation)
                .until(Instant::now() + timeout),
            reply,
        }) {
            return Err(ChooseError::Disconnected);
        }
        match rx.recv_timeout(timeout) {
            Ok(r) => r,
            Err(RecvTimeoutError::Timeout) => {
                self.proofreading.cancel(generation);
                Err(ChooseError::Timeout)
            }
            Err(RecvTimeoutError::Disconnected) => Err(ChooseError::Disconnected),
        }
    }

    /// 打ち始めの読みから、次に書く言葉を予測する。走っている変換は止めない。次の予測か変換が来たら譲って
    /// [`ChooseError::Timeout`]、AI を読み込んでいる間は [`ChooseError::NotReady`]。
    pub fn predict(
        &self,
        reading: &str,
        left_context: &str,
        learned: Vec<Learned>,
        limit: usize,
        timeout: Duration,
    ) -> Result<Vec<Predicted>, ChooseError> {
        match self.status() {
            EngineStatus::Loading => return Err(ChooseError::NotReady),
            EngineStatus::Failed(e) => return Err(ChooseError::Failed(e)),
            EngineStatus::Ready => {}
        }
        let generation = self.predicting.advance();
        let (reply, rx) = mpsc::channel();
        if !self.send(Job::Predict {
            reading: reading.to_owned(),
            left_context: left_context.to_owned(),
            learned,
            limit,
            cancel: self
                .predicting
                .token(generation)
                .until(Instant::now() + timeout),
            reply,
        }) {
            return Err(ChooseError::Disconnected);
        }
        match rx.recv_timeout(timeout) {
            Ok(r) => r,
            Err(RecvTimeoutError::Timeout) => {
                self.predicting.cancel(generation);
                Err(ChooseError::Timeout)
            }
            Err(RecvTimeoutError::Disconnected) => Err(ChooseError::Disconnected),
        }
    }

    /// 確定した結果を学習へ渡す(待たない)。
    pub fn learn(&self, reading: &str, left_context: &str, segments: Vec<LearnSegment>) -> bool {
        self.send(Job::Learn {
            reading: reading.to_owned(),
            left_context: left_context.to_owned(),
            segments,
        })
    }

    /// アイドル時に採点器を外すまでの時間を変える(`None` なら常駐に戻す)。
    pub fn set_idle_unload(&self, idle_unload: Option<Duration>) -> bool {
        if let Ok(mut ov) = self.pending_idle_unload.lock() {
            *ov = Some(idle_unload);
        }
        self.send(Job::SetIdleUnload(idle_unload))
    }

    /// 走っている採点を打ち切る。
    pub fn cancel(&self) {
        self.generation.advance();
        self.proofreading.advance();
        self.predicting.advance();
    }
}

impl Drop for EngineHandle {
    fn drop(&mut self) {
        self.stop_prewarm.store(true, Ordering::Relaxed);
        self.cancel();
        if let Ok(mut g) = self.jobs.lock() {
            g.take();
        }
        if let Some(w) = self.worker.lock().ok().and_then(|mut g| g.take()) {
            let _ = w.join();
        }
    }
}

fn try_load_managed(
    engine: &mut Engine,
    managed: &mut ManagedScorer,
    prewarm: &mut Option<PrewarmGuard>,
    wait_judge: bool,
) -> anyhow::Result<()> {
    if let Some(mut g) = prewarm.take() {
        g.stop_and_join();
    }
    let loaded = catch_unwind(AssertUnwindSafe(|| (managed.loader)(wait_judge)))
        .unwrap_or_else(|_| Err(anyhow::anyhow!("採点器の読み込み中に異常が起きた")))?;
    engine.set_scorer(loaded.0, loaded.1);
    Ok(())
}

/// 要求を順に処理する。入口が閉じたら `Ok`、変換の panic が続いたら `Err`(理由)。
fn serve_managed(
    engine: &mut Engine,
    mut managed: Option<ManagedScorer>,
    mut prewarm: Option<PrewarmGuard>,
    jobs: &mpsc::Receiver<Job>,
    generations: &Generation,
) -> Result<(), String> {
    let mut panics = 0;
    let mut last_used = Instant::now();
    let mut retry_not_before: Option<Instant> = None;

    loop {
        let wait_timeout = managed.as_ref().and_then(|m| {
            if engine.has_scorer() {
                m.idle_unload
            } else {
                None
            }
        });

        let job = if let Some(idle_dur) = wait_timeout {
            let elapsed = Instant::now().saturating_duration_since(last_used);
            if elapsed >= idle_dur {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    engine.drop_scorer();
                }));
                continue;
            }
            match jobs.recv_timeout(idle_dur - elapsed) {
                Ok(j) => j,
                Err(RecvTimeoutError::Timeout) => {
                    if Instant::now().saturating_duration_since(last_used) >= idle_dur {
                        let _ = catch_unwind(AssertUnwindSafe(|| {
                            engine.drop_scorer();
                        }));
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match jobs.recv() {
                Ok(j) => j,
                Err(_) => break,
            }
        };

        match job {
            Job::Choose {
                request,
                generation,
                deadline,
                reply,
            } => {
                let cancel = generations.token(generation).until(deadline);
                if cancel.is_cancelled() {
                    let _ = reply.send(Err(ChooseError::Timeout));
                    continue;
                }

                let mut warm_after_reply = false;
                if let Some(m) = &mut managed {
                    if !engine.has_scorer()
                        && retry_not_before.map_or(true, |until| Instant::now() >= until)
                    {
                        let remaining = deadline.saturating_duration_since(Instant::now());
                        if remaining >= MIN_SYNC_LOAD_BUDGET {
                            if try_load_managed(engine, m, &mut prewarm, false).is_ok() {
                                retry_not_before = None;
                                last_used = Instant::now();
                            } else {
                                retry_not_before = Some(Instant::now() + m.retry_cooldown);
                            }
                        } else {
                            warm_after_reply = true;
                        }
                    }
                }

                if cancel.is_cancelled() {
                    if engine.has_scorer() {
                        last_used = Instant::now();
                    }
                    let _ = reply.send(Err(ChooseError::Timeout));
                    continue;
                }

                // 送り先がもう待っていなければ送れないが、それでよい。
                match catch_unwind(AssertUnwindSafe(|| engine.choose(&request, &cancel))) {
                    Ok(result) => {
                        panics = 0;
                        if engine.has_scorer() {
                            last_used = Instant::now();
                        }
                        let _ = reply.send(Ok(result));
                    }
                    Err(_) => {
                        panics += 1;
                        if engine.has_scorer() {
                            last_used = Instant::now();
                        }
                        let reason = "変換の途中で異常が起きた".to_owned();
                        let _ = reply.send(Err(ChooseError::Failed(reason.clone())));
                        if panics >= MAX_PANICS {
                            return Err(reason);
                        }
                    }
                }

                if warm_after_reply {
                    if let Some(m) = &mut managed {
                        if !engine.has_scorer() {
                            if try_load_managed(engine, m, &mut prewarm, false).is_ok() {
                                retry_not_before = None;
                                last_used = Instant::now();
                            } else {
                                retry_not_before = Some(Instant::now() + m.retry_cooldown);
                            }
                        }
                    }
                }
            }
            Job::FindMiswritten {
                reading,
                surface,
                left_context,
                cancel,
                reply,
            } => {
                if cancel.is_cancelled() {
                    let _ = reply.send(Err(ChooseError::Timeout));
                    continue;
                }
                // 打たない間に採点器を外していたら、読み込み直す(docs/adr/0117)。
                if let Some(m) = &mut managed {
                    if !engine.has_scorer()
                        && retry_not_before.map_or(true, |until| Instant::now() >= until)
                    {
                        retry_not_before = try_load_managed(engine, m, &mut prewarm, false)
                            .is_err()
                            .then(|| Instant::now() + m.retry_cooldown);
                    }
                }
                // 外す PC では、いま AI を使えなくても(GPU のメモリが空いていないなど)、次は使えるかもしれない。
                let may_come_back = managed.as_ref().is_some_and(|m| m.idle_unload.is_some());
                let found = catch_unwind(AssertUnwindSafe(|| {
                    // 文の自然さを比べる AI は、変換用の AI より遅れて使えるようになる。ここでは待たず、変換を先に通す。
                    if engine.lm_loading() {
                        return Err(ChooseError::NotReady);
                    }
                    engine
                        .miswritten(&reading, &surface, &left_context, &cancel)
                        .ok_or_else(|| {
                            if cancel.is_cancelled() {
                                ChooseError::Timeout
                            } else if may_come_back {
                                ChooseError::Failed("校正の AI を読み込めない".to_owned())
                            } else {
                                ChooseError::NoAi
                            }
                        })
                }));
                if engine.has_scorer() {
                    last_used = Instant::now();
                }
                let _ = reply.send(found.unwrap_or_else(|_| {
                    Err(ChooseError::Failed("校正の途中で異常が起きた".to_owned()))
                }));
            }
            Job::Predict {
                reading,
                left_context,
                learned,
                limit,
                cancel,
                reply,
            } => {
                if cancel.is_cancelled() {
                    let _ = reply.send(Err(ChooseError::Timeout));
                    continue;
                }
                // 打たない間に外した採点器は、ここでは読み込み直さない。すぐ後に来る変換が読み込む。
                let found = catch_unwind(AssertUnwindSafe(|| {
                    if engine.lm_loading() {
                        return Err(ChooseError::NotReady);
                    }
                    engine
                        .predict(&reading, &left_context, &learned, limit, &cancel)
                        .ok_or(ChooseError::Timeout)
                }));
                if engine.has_scorer() {
                    last_used = Instant::now();
                }
                let _ = reply.send(found.unwrap_or_else(|_| {
                    Err(ChooseError::Failed("予測の途中で異常が起きた".to_owned()))
                }));
            }
            Job::Learn {
                reading,
                left_context,
                segments,
            } => {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    engine.learn(&reading, &left_context, &segments);
                }));
            }
            Job::SetIdleUnload(new_idle) => {
                if let Some(m) = &mut managed {
                    m.idle_unload = new_idle;
                    retry_not_before = None;
                    if m.idle_unload.is_none() && !engine.has_scorer() {
                        if try_load_managed(engine, m, &mut prewarm, true).is_ok() {
                            if !knobs::is_off("ASTERIA_ENGINE_WARMUP") {
                                let _ = catch_unwind(AssertUnwindSafe(|| warm_up(engine)));
                            }
                            last_used = Instant::now();
                        } else {
                            retry_not_before = Some(Instant::now() + m.retry_cooldown);
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// 試しに 1 回変換する(結果は捨てる)。打ったキーも渡して、打ち間違いの直しの道具も温める。
fn warm_up(engine: &mut Engine) {
    let keys = "kyouhaiitenkidesune"
        .chars()
        .map(|c| crate::KeyStroke {
            key: c.to_string(),
            time_ms: 0,
        })
        .collect();
    let request = crate::ChooseRequest {
        keys,
        reading: "きょうはいいてんきですね".to_owned(),
        left_context: String::new(),
        following: String::new(),
        extra: Vec::new(),
    };
    let cancel = Generation::new().token(0);
    let _ = engine.choose(&request, &cancel);
}
