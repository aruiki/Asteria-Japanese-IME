#![allow(clippy::unwrap_used)]

use std::ffi::{CStr, CString};
use std::time::{Duration, Instant};

use asteria_dict::{DictBuilder, PosClass};

use super::*;

fn dict_file(dir: &Path) -> PathBuf {
    let mut b = DictBuilder::new();
    for (r, s, id, cost) in [
        ("キョウ", "今日", 1, 1000),
        ("キョウ", "京", 1, 3000),
        ("ハ", "は", 2, 200),
        ("テンキ", "天気", 1, 1000),
    ] {
        b.add(r, s, id, id, cost, 0).unwrap();
    }
    b.set_connection(3, 3, vec![0; 9]).unwrap();
    b.set_pos_classes(vec![
        PosClass::Content,
        PosClass::Content,
        PosClass::Function,
    ]);
    let path = dir.join("system.dict");
    std::fs::write(&path, b.build().unwrap()).unwrap();
    path
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("asteria-engine-ffi-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn wait_ready(e: *const AsteriaEngine) -> c_int {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        // SAFETY: open が返した engine。
        let s = unsafe { asteria_engine_status(e) };
        if s != STATUS_LOADING || Instant::now() > deadline {
            return s;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn s(p: *const c_char) -> String {
    assert!(!p.is_null());
    // SAFETY: 結果が持つ NUL 終端の文字列。
    unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned()
}

#[test]
fn abi_version_matches_header() {
    let h = include_str!("../include/asteria_engine.h");
    assert!(h.contains(&format!(
        "#define ASTERIA_ENGINE_ABI_VERSION {}u",
        ABI_VERSION
    )));
    assert!(h.contains("void asteria_engine_set_idle_unload(AsteriaEngine* engine, int seconds);"));
    assert_eq!(asteria_engine_abi_version(), ABI_VERSION);
}

#[test]
fn open_choose_read_and_free_without_ai() {
    let dir = temp_dir("choose");
    let dict = CString::new(dict_file(&dir).to_string_lossy().as_bytes()).unwrap();
    let history = CString::new(dir.join("history.tsv").to_string_lossy().as_bytes()).unwrap();
    // SAFETY: 有効な文字列。model_dir が NULL なので AI なし。
    let e = unsafe {
        asteria_engine_open(
            dict.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            history.as_ptr(),
            0,
        )
    };
    assert!(!e.is_null());
    assert_eq!(wait_ready(e), STATUS_READY);

    let reading = CString::new("きょうはてんき").unwrap();
    let left = CString::new("明日の").unwrap();
    let k = CString::new("k").unwrap();
    let keys = [AsteriaEngineKey {
        key: k.as_ptr(),
        time_ms: 1,
    }];
    let seg_a = CString::new("京は").unwrap();
    let seg_b = CString::new("天気").unwrap();
    let segs = [
        AsteriaEngineSegment {
            reading_chars: 3,
            surface: seg_a.as_ptr(),
        },
        AsteriaEngineSegment {
            reading_chars: 3,
            surface: seg_b.as_ptr(),
        },
    ];
    let extras = [AsteriaEngineSentence {
        segments: segs.as_ptr(),
        segment_count: segs.len(),
    }];
    let mut out: *mut AsteriaEngineResult = std::ptr::null_mut();
    // SAFETY: すべて有効なポインタと件数。
    let rc = unsafe {
        asteria_engine_choose(
            e,
            keys.as_ptr(),
            keys.len(),
            reading.as_ptr(),
            left.as_ptr(),
            std::ptr::null(),
            extras.as_ptr(),
            extras.len(),
            5000,
            &mut out,
        )
    };
    assert_eq!(rc, OK);
    // SAFETY: choose が返した result。
    unsafe {
        assert_eq!(asteria_engine_result_ai(out), 1); // AI なし
        let n = asteria_engine_result_count(out);
        assert!(n >= 1);
        assert_eq!(s(asteria_engine_result_surface(out, 0)), "今日は天気");
        assert_eq!(s(asteria_engine_result_reading(out, 0)), "キョウハテンキ");
        assert_eq!(asteria_engine_result_source(out, 0), 0);
        let segs = asteria_engine_result_segment_count(out, 0);
        let mut total = 0;
        let mut joined = String::new();
        for j in 0..segs {
            total += asteria_engine_result_segment_reading_chars(out, 0, j);
            joined.push_str(&s(asteria_engine_result_segment_surface(out, 0, j)));
        }
        assert_eq!(total, 7);
        assert_eq!(joined, "今日は天気");
        // 範囲の外は NULL / 0。
        assert!(asteria_engine_result_surface(out, n).is_null());
        assert_eq!(asteria_engine_result_segment_count(out, n), 0);
        assert!(asteria_engine_result_segment_surface(out, 0, segs).is_null());
        asteria_engine_result_free(out);
    }

    // 学習(選び直した文節がある)。待たないので OK が返ればよい。
    let r1 = CString::new("キョウハ").unwrap();
    let c1 = CString::new("京は").unwrap();
    let f1 = CString::new("今日は").unwrap();
    let learn = [AsteriaEngineLearnSegment {
        reading: r1.as_ptr(),
        chosen: c1.as_ptr(),
        first: f1.as_ptr(),
    }];
    // SAFETY: 有効なポインタと件数。
    let rc = unsafe {
        asteria_engine_learn(
            e,
            reading.as_ptr(),
            left.as_ptr(),
            learn.as_ptr(),
            learn.len(),
        )
    };
    assert_eq!(rc, OK);

    // 思考時間: 範囲の外は端に寄せる。最後は標準に戻す(段はプロセス全体で 1 つ)。
    asteria_engine_set_effort(e, 99);
    assert_eq!(
        asteria_engine::effort::level(),
        asteria_engine::effort::DEEP
    );
    asteria_engine_set_effort(e, -1);
    assert_eq!(
        asteria_engine::effort::level(),
        asteria_engine::effort::FAST
    );
    // 思考時間の目盛り(1〜8): 段と生成の本数をまとめて決める。範囲の外は端に寄せる。
    asteria_engine_set_think_preset(e, 0);
    assert_eq!(
        asteria_engine::effort::level(),
        asteria_engine::effort::FAST
    );
    assert_eq!(
        asteria_lm::multi_model::GEN_BEAMS_CAP.load(std::sync::atomic::Ordering::Relaxed),
        1
    );
    asteria_engine_set_think_preset(e, 99);
    assert_eq!(
        asteria_engine::effort::level(),
        asteria_engine::effort::DEEP
    );
    assert_eq!(
        asteria_lm::multi_model::GEN_BEAMS_FLOOR.load(std::sync::atomic::Ordering::Relaxed),
        8
    );
    asteria_engine_set_effort(e, 1);
    assert_eq!(
        asteria_lm::multi_model::GEN_BEAMS_FLOOR.load(std::sync::atomic::Ordering::Relaxed),
        0
    );

    // アイドル解放秒数: NULL でも開いた engine でも設定でき、0 以下は常駐(None)。最後に未設定へ戻す。
    if std::env::var_os("ASTERIA_IDLE_UNLOAD_SECS").is_none() {
        // SAFETY: NULL と開いた engine の両方を検証する。
        unsafe {
            asteria_engine_set_idle_unload(std::ptr::null_mut(), 45);
            assert_eq!(
                asteria_engine::idle_unload_duration(),
                Some(Duration::from_secs(45))
            );
            asteria_engine_set_idle_unload(e, 30);
            assert_eq!(
                asteria_engine::idle_unload_duration(),
                Some(Duration::from_secs(30))
            );
            asteria_engine_set_idle_unload(e, 0);
            assert_eq!(asteria_engine::idle_unload_duration(), None);
            asteria_engine_set_idle_unload(e, -5);
            assert_eq!(asteria_engine::idle_unload_duration(), None);
        }
        asteria_engine::reset_idle_unload_override();
    }

    // SAFETY: open が返した engine を 1 回だけ閉じる。
    unsafe {
        asteria_engine_cancel(e);
        asteria_engine_close(e);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_arguments_and_missing_dictionary() {
    let mut out: *mut AsteriaEngineResult = std::ptr::null_mut();
    // SAFETY: NULL の engine は INVALID を返すだけ。
    unsafe {
        assert_eq!(
            asteria_engine_choose(
                std::ptr::null_mut(),
                std::ptr::null(),
                0,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                10,
                &mut out,
            ),
            INVALID
        );
        assert_eq!(asteria_engine_status(std::ptr::null()), STATUS_FAILED);
        assert!(asteria_engine_open(
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            std::ptr::null(),
            0
        )
        .is_null());
        asteria_engine_close(std::ptr::null_mut());
        asteria_engine_result_free(std::ptr::null_mut());
    }

    let missing = CString::new("Z:/no/such/system.dict").unwrap();
    // SAFETY: 有効な文字列。
    let e = unsafe {
        asteria_engine_open(
            missing.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            std::ptr::null(),
            0,
        )
    };
    assert!(!e.is_null());
    assert_eq!(wait_ready(e), STATUS_FAILED);
    let reading = CString::new("きょう").unwrap();
    // SAFETY: 有効なポインタ。
    unsafe {
        assert_eq!(
            asteria_engine_choose(
                e,
                std::ptr::null(),
                0,
                reading.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                10,
                &mut out,
            ),
            FAILED
        );
        assert!(out.is_null());
        asteria_engine_close(e);
    }
}
