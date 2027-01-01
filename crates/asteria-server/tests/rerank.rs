//! サーバーでの LM のリランクと2段階応答(REQ-4-4、REQ-6-2、docs/adr/0008)。

#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use asteria_lm::rerank::{CancelToken, RerankRequest, Reranker, Scorer};
use asteria_lm::ScoreWeights;
use asteria_proto::ipc::{self, request, response};
use asteria_server::{Engine, Server};
use asteria_session::{Converter, SegmentCandidates, Sentence};

/// 「キョウ」の文全体の候補は「今日」(コスト 0)と「京」(コスト 100)。
struct Fake;

impl Converter for Fake {
    fn convert(&self, reading: &str) -> Vec<SegmentCandidates> {
        let candidates = match reading {
            "キョウ" => vec!["今日".into(), "京".into()],
            r => vec![r.into()],
        };
        vec![SegmentCandidates {
            len: reading.chars().count(),
            candidates,
        }]
    }

    fn sentences(&self, reading: &str, _k: usize) -> Vec<Sentence> {
        if reading != "キョウ" {
            return Vec::new();
        }
        [("今日", 0), ("京", 100)]
            .iter()
            .map(|&(s, cost)| Sentence {
                segments: vec![(3, s.into())],
                cost,
            })
            .collect()
    }
}

/// 「京」を好む LM。`delay` だけかかり、その間に打ち切られたら結果を返さない。
struct Lm {
    delay: Duration,
}

impl Scorer for Lm {
    fn score(&mut self, request: &RerankRequest, cancel: &CancelToken) -> Option<Vec<f32>> {
        let end = Instant::now() + self.delay;
        while Instant::now() < end {
            if cancel.is_cancelled() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(request.left_context, "昨日と");
        Some(
            request
                .candidates
                .iter()
                .map(|c| if c == "京" { -1.0 } else { -5.0 })
                .collect(),
        )
    }
}

/// 最初の答えの期限(25 ms)に必ず遅れる LM の時間。CI の混んだ実行機では、期限を見るまでに 100 ms 以上止まることが
/// あり、150 ms では間に合ってしまった(macOS の実行機、2027-01-01)。
const LATE: Duration = Duration::from_millis(700);

fn start(delay: Duration) -> (Server, u64) {
    let engine = Engine::with_converter(Arc::new(Fake))
        .with_reranker(Reranker::new(Lm { delay }), ScoreWeights::default());
    let mut server = Server::with_engine(engine);
    let id = match server.handle(Some(request::Body::CreateSession(ipc::CreateSession {
        app_id: "test.exe".into(),
        input_scope: ipc::InputScope::Default.into(),
    }))) {
        response::Body::SessionCreated(c) => c.session_id,
        other => panic!("{other:?}"),
    };
    server.handle(Some(request::Body::SetContext(ipc::SetContext {
        session_id: id,
        left_context: "昨日と".into(),
        ..Default::default()
    })));
    (server, id)
}

fn key(server: &mut Server, id: u64, vk: u32, text: &str) -> ipc::Output {
    match server.handle(Some(request::Body::SendKey(ipc::SendKey {
        session_id: id,
        virtual_key: vk,
        text: text.into(),
        modifiers: None,
        key_up: false,
    }))) {
        response::Body::Output(o) => o,
        other => panic!("{other:?}"),
    }
}

/// 「kyou」を打って Space で変換する。
fn convert(server: &mut Server, id: u64) -> ipc::Output {
    for c in "kyou".chars() {
        key(server, id, c.to_ascii_uppercase() as u32, &c.to_string());
    }
    key(server, id, 0x20, "")
}

fn poll(server: &mut Server, id: u64) -> ipc::Output {
    match server.handle(Some(request::Body::PollUpdate(ipc::PollUpdate {
        session_id: id,
    }))) {
        response::Body::Output(o) => o,
        other => panic!("{other:?}"),
    }
}

/// 変化が届くまで尋ね続ける(最大 2 秒)。
fn poll_until_changed(server: &mut Server, id: u64) -> Option<ipc::Output> {
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        let out = poll(server, id);
        if out.consumed {
            return Some(out);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

#[test]
fn rerank_within_the_deadline_changes_the_first_answer() {
    let (mut server, id) = start(Duration::ZERO);
    let out = convert(&mut server, id);
    assert_eq!(out.preedit[0].text, "京");
    assert!(!poll(&mut server, id).consumed, "反映済みなので変化はない");
    // 候補ウィンドウでは、選ばれた表記が先頭にある。
    let w = key(&mut server, id, 0x20, "").candidate_window.unwrap();
    let texts: Vec<_> = w.candidates.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["京", "今日"]);
}

#[test]
fn late_rerank_arrives_through_poll_update() {
    let (mut server, id) = start(LATE);
    let out = convert(&mut server, id);
    assert_eq!(out.preedit[0].text, "今日", "まずラティスの第1候補で返す");
    let out = poll_until_changed(&mut server, id).expect("リランクの結果が届く");
    assert_eq!(out.preedit[0].text, "京");
    assert_eq!(out.preedit[0].attribute(), ipc::SegmentAttribute::Focused);
    assert!(!poll(&mut server, id).consumed, "届けたあとは変化なし");
    assert_eq!(key(&mut server, id, 0x0D, "").committed_text, "京");
}

#[test]
fn a_new_key_drops_the_late_rerank() {
    let (mut server, id) = start(LATE);
    convert(&mut server, id);
    // 候補ウィンドウを開いた(次候補へ移った)ので、表示中の順位を変えない(REQ-6-2)。
    let out = key(&mut server, id, 0x20, "");
    assert_eq!(out.preedit[0].text, "京");
    std::thread::sleep(LATE + Duration::from_millis(300));
    assert!(!poll(&mut server, id).consumed);

    // 確定したあとも届かない。
    let (mut server, id) = start(LATE);
    convert(&mut server, id);
    assert_eq!(key(&mut server, id, 0x0D, "").committed_text, "今日");
    std::thread::sleep(LATE + Duration::from_millis(300));
    assert!(!poll(&mut server, id).consumed);
}

#[test]
fn bundled_defaults_and_user_learning_guide_tied_rerank() {
    struct FastFake;
    impl Converter for FastFake {
        fn convert(&self, reading: &str) -> Vec<SegmentCandidates> {
            let cands = if reading == "ハヤクオキル" {
                vec!["速く起きる".into(), "早く起きる".into()]
            } else {
                vec!["今日".into(), "京".into()]
            };
            vec![SegmentCandidates {
                len: reading.chars().count(),
                candidates: cands,
            }]
        }
        fn sentences(&self, reading: &str, _k: usize) -> Vec<Sentence> {
            if reading == "ハヤクオキル" {
                vec![
                    Sentence {
                        segments: vec![(reading.chars().count(), "速く起きる".into())],
                        cost: 1000,
                    },
                    Sentence {
                        segments: vec![(reading.chars().count(), "早く起きる".into())],
                        cost: 1000,
                    },
                ]
            } else {
                vec![
                    Sentence {
                        segments: vec![(reading.chars().count(), "今日".into())],
                        cost: 1000,
                    },
                    Sentence {
                        segments: vec![(reading.chars().count(), "京".into())],
                        cost: 1000,
                    },
                ]
            }
        }
    }
    struct TieLm;
    impl Scorer for TieLm {
        fn score(&mut self, request: &RerankRequest, _cancel: &CancelToken) -> Option<Vec<f32>> {
            Some(vec![-1.0; request.candidates.len()])
        }
    }

    let engine = Engine::with_converter(Arc::new(FastFake))
        .with_reranker(Reranker::new(TieLm), ScoreWeights::default());
    let mut server = Server::with_engine(engine);
    let id = match server.handle(Some(request::Body::CreateSession(ipc::CreateSession {
        app_id: "test.exe".into(),
        input_scope: ipc::InputScope::Default.into(),
    }))) {
        response::Body::SessionCreated(c) => c.session_id,
        other => panic!("{other:?}"),
    };
    server.handle(Some(request::Body::SetContext(ipc::SetContext {
        session_id: id,
        left_context: "明日は学校で".into(),
        ..Default::default()
    })));
    for ch in "hayakuokiru".chars() {
        key(
            &mut server,
            id,
            ch.to_ascii_uppercase() as u32,
            &ch.to_string(),
        );
    }
    let out = key(&mut server, id, 0x20, "");
    assert_eq!(out.preedit[0].text, "早く起きる");
    key(&mut server, id, 0x0D, "");

    // 同点だった「京」を1回選んで確定すると、次から同文脈で「京」が選ばれる。
    let id2 = match server.handle(Some(request::Body::CreateSession(ipc::CreateSession {
        app_id: "test.exe".into(),
        input_scope: ipc::InputScope::Default.into(),
    }))) {
        response::Body::SessionCreated(c) => c.session_id,
        other => panic!("{other:?}"),
    };
    server.handle(Some(request::Body::SetContext(ipc::SetContext {
        session_id: id2,
        left_context: "京都府".into(),
        ..Default::default()
    })));
    convert(&mut server, id2);
    key(&mut server, id2, 0x20, "");
    assert_eq!(key(&mut server, id2, 0x0D, "").committed_text, "京");

    let id3 = match server.handle(Some(request::Body::CreateSession(ipc::CreateSession {
        app_id: "test.exe".into(),
        input_scope: ipc::InputScope::Default.into(),
    }))) {
        response::Body::SessionCreated(c) => c.session_id,
        other => panic!("{other:?}"),
    };
    server.handle(Some(request::Body::SetContext(ipc::SetContext {
        session_id: id3,
        left_context: "京都府".into(),
        ..Default::default()
    })));
    let learned_out = convert(&mut server, id3);
    assert_eq!(learned_out.preedit[0].text, "京");
}
