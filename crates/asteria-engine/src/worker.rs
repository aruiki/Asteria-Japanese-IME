//! [`Engine`] を専用のスレッドで動かす(採点器はスレッドをまたげないことがある)。
//!
//! Mozc の変換サーバーは別々のスレッドから呼ぶので、要求をこのスレッドへ送り、答えを待つ。
//! 待つ時間には上限があり、超えたら走っている採点を打ち切って [`ChooseError::Timeout`] を返す
//! (Mozc は今の C++ の順のまま続ける)。

use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use asteria_lm::rerank::Generation;

use crate::{ChooseRequest, ChooseResult, Engine, LearnSegment};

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
        reply: mpsc::Sender<ChooseResult>,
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
            let mut engine = match load() {
                Ok(mut e) => {
                    // 読み込んだ後に 1 回だけ試しに変換して、GPU と CPU の最初の 1 回の遅さをここで済ませる
                    // (最初の変換が 2 倍ほど遅かった、2026-12-02)。ASTERIA_ENGINE_WARMUP=0 でしない。
                    if std::env::var("ASTERIA_ENGINE_WARMUP").as_deref() != Ok("0") {
                        warm_up(&mut e);
                    }
                    set(EngineStatus::Ready);
                    e
                }
                Err(e) => {
                    set(EngineStatus::Failed(format!("{e:#}")));
                    return;
                }
            };
            for job in rx {
                match job {
                    Job::Choose {
                        request,
                        generation,
                        reply,
                    } => {
                        let cancel = gen.token(generation);
                        if cancel.is_cancelled() {
                            continue;
                        }
                        let result = engine.choose(&request, &cancel);
                        let _ = reply.send(result);
                    }
                    Job::Learn {
                        reading,
                        left_context,
                        segments,
                    } => engine.learn(&reading, &left_context, &segments),
                }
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
            reply,
        }) {
            return Err(ChooseError::Disconnected);
        }
        match rx.recv_timeout(timeout) {
            Ok(r) => Ok(r),
            Err(RecvTimeoutError::Timeout) => {
                self.cancel();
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
