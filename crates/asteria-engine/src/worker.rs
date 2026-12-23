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
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use asteria_lm::rerank::Generation;

use crate::{knobs, ChooseRequest, ChooseResult, Engine, LearnSegment};

/// 変換の panic が続けて何回起きたら、エンジンを閉じるか。間に 1 回でも成功すれば数え直す。
const MAX_PANICS: u32 = 3;

/// エンジンの状態。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineStatus {
    /// 辞書とモデルを読んでいる。
    Loading,
    Ready,
    /// 読めなかった(理由)。
    Failed(String),
}

/// 文を選べなかった理由。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChooseError {
    /// まだ読み込み中。
    NotReady,
    /// 読み込みに失敗した。
    Failed(String),
    /// 時間の上限を超えた(走っていた採点は打ち切った)。
    Timeout,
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
    Learn {
        reading: String,
        left_context: String,
        segments: Vec<LearnSegment>,
    },
}

/// 専用のスレッドで動く [`Engine`] への入口。複数のスレッドから同時に使える。
pub struct EngineHandle {
    jobs: Mutex<Option<mpsc::Sender<Job>>>,
    generation: Generation,
    status: Arc<Mutex<EngineStatus>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl EngineHandle {
    /// スレッドで `load` を呼んでエンジンを作ってから、要求の処理を始める。
    pub fn spawn<F>(load: F) -> Self
    where
        F: FnOnce() -> anyhow::Result<Engine> + Send + 'static,
    {
        let generation = Generation::new();
        let status = Arc::new(Mutex::new(EngineStatus::Loading));
        let (tx, rx) = mpsc::channel::<Job>();
        let gen = generation.clone();
        let shared = Arc::clone(&status);
        let worker = std::thread::spawn(move || {
            let set = |s: EngineStatus| {
                if let Ok(mut st) = shared.lock() {
                    *st = s;
                }
            };
            let loaded = catch_unwind(AssertUnwindSafe(load))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("読み込みの途中で異常が起きた")));
            let mut engine = match loaded {
                Ok(e) => e,
                Err(e) => {
                    set(EngineStatus::Failed(format!("{e:#}")));
                    return;
                }
            };
            // 読み込んだ後に 1 回だけ試しに変換して、GPU と CPU の最初の 1 回の遅さをここで済ませる
            // (最初の変換が 2 倍ほど遅かった、2026-12-02)。ASTERIA_ENGINE_WARMUP=0 でしない。
            if !knobs::is_off("ASTERIA_ENGINE_WARMUP") {
                let _ = catch_unwind(AssertUnwindSafe(|| warm_up(&mut engine)));
            }
            set(EngineStatus::Ready);
            if let Err(reason) = serve(&mut engine, &rx, &gen) {
                set(EngineStatus::Failed(reason));
            }
        });
        Self {
            jobs: Mutex::new(Some(tx)),
            generation,
            status,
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
        // 前の要求がまだ走っていれば打ち切る(新しい読みのほうが大事)。
        let generation = self.generation.advance();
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

    /// 確定した結果を学習へ渡す(待たない)。
    pub fn learn(&self, reading: &str, left_context: &str, segments: Vec<LearnSegment>) -> bool {
        self.send(Job::Learn {
            reading: reading.to_owned(),
            left_context: left_context.to_owned(),
            segments,
        })
    }

    /// 走っている採点を打ち切る。
    pub fn cancel(&self) {
        self.generation.advance();
    }
}

impl Drop for EngineHandle {
    fn drop(&mut self) {
        self.cancel();
        if let Ok(mut g) = self.jobs.lock() {
            g.take();
        }
        if let Some(w) = self.worker.lock().ok().and_then(|mut g| g.take()) {
            let _ = w.join();
        }
    }
}

/// 要求を順に処理する。入口が閉じたら `Ok`、変換の panic が続いたら `Err`(理由)。
fn serve(
    engine: &mut Engine,
    jobs: &mpsc::Receiver<Job>,
    generations: &Generation,
) -> Result<(), String> {
    let mut panics = 0;
    for job in jobs {
        match job {
            Job::Choose {
                request,
                generation,
                deadline,
                reply,
            } => {
                let cancel = generations.token(generation).until(deadline);
                if cancel.is_cancelled() {
                    continue;
                }
                // 送り先がもう待っていなければ送れないが、それでよい。
                match catch_unwind(AssertUnwindSafe(|| engine.choose(&request, &cancel))) {
                    Ok(result) => {
                        panics = 0;
                        let _ = reply.send(Ok(result));
                    }
                    Err(_) => {
                        panics += 1;
                        let reason = "変換の途中で異常が起きた".to_owned();
                        let _ = reply.send(Err(ChooseError::Failed(reason.clone())));
                        if panics >= MAX_PANICS {
                            return Err(reason);
                        }
                    }
                }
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
