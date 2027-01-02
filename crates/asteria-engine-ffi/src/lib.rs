//! `asteria_engine.dll`: Mozc の変換サーバーから呼ぶ文の選び直し(docs/adr/0093)。
//!
//! C の関数の形は `include/asteria_engine.h`。中身は [`asteria_engine::EngineHandle`] で、評価の道具と同じ手順で選ぶ。
//! Rust 側の panic はここで止め(`catch_unwind`)、失敗の値として返す。
#![allow(unsafe_code)]

pub mod switchless;
#[cfg(test)]
mod tests;

use std::ffi::{c_char, c_int, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use asteria_dict::Dictionary;
use asteria_engine::{
    idle_unload_duration, open_scorer, open_scorer_nonblocking, set_idle_unload_secs, AiOutcome,
    ChooseError, ChooseRequest, ChooseResult, Engine, EngineHandle, EngineStatus, KeyStroke,
    LearnSegment, Learned, ManagedScorer, Predicted, ScorerOptions, SentenceCandidate, Source,
    Trial, DEFAULT_K, DEFAULT_LOAD_RETRY_COOLDOWN,
};
use asteria_learn::ContextHistory;
use asteria_lm::catalog::{LmQuality, ModelBundlePaths};
use asteria_lm::ScoreWeights;

pub const ABI_VERSION: u32 = 1;

pub const OK: c_int = 0;
pub const NOT_READY: c_int = 1;
pub const FAILED: c_int = 2;
pub const TIMEOUT: c_int = 3;
pub const INVALID: c_int = 4;
pub const NO_AI: c_int = 5;

pub const STATUS_LOADING: c_int = 0;
pub const STATUS_READY: c_int = 1;
pub const STATUS_FAILED: c_int = 2;

/// 開いたエンジン(C には中身を見せない)。
pub struct AsteriaEngine {
    handle: EngineHandle,
}

struct ResultSegment {
    reading_chars: u32,
    surface: CString,
}

/// 打ち始めから予測した言葉。
const SOURCE_PREDICTED: c_int = 4;

struct ResultChoice {
    source: c_int,
    reading: CString,
    surface: CString,
    segments: Vec<ResultSegment>,
}

/// 文を選んだ結果(C には中身を見せない)。
pub struct AsteriaEngineResult {
    ai: c_int,
    choices: Vec<ResultChoice>,
}

struct Miswritten {
    begin: u32,
    length: u32,
    right: CString,
}

/// 書き終えた文の、変換の間違い(C には中身を見せない)。
pub struct AsteriaEngineMiswritten {
    found: Vec<Miswritten>,
}

#[repr(C)]
pub struct AsteriaEngineKey {
    pub key: *const c_char,
    pub time_ms: u64,
}

#[repr(C)]
pub struct AsteriaEngineSegment {
    pub reading_chars: u32,
    pub surface: *const c_char,
}

#[repr(C)]
pub struct AsteriaEngineSentence {
    pub segments: *const AsteriaEngineSegment,
    pub segment_count: usize,
}

#[repr(C)]
pub struct AsteriaEngineLearnSegment {
    pub reading: *const c_char,
    pub chosen: *const c_char,
    pub first: *const c_char,
}

/// 前に確定した言葉 1 つ。
#[repr(C)]
pub struct AsteriaEngineLearned {
    pub reading: *const c_char,
    pub surface: *const c_char,
    pub uses: u32,
}

/// NUL 終端の UTF-8 を読む。NULL なら `Some("")` ではなく `None`。
///
/// # Safety
/// `p` は NULL か、有効な NUL 終端の文字列を指す。
unsafe fn opt_str<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        None
    } else {
        // SAFETY: 呼び出し側が有効な NUL 終端の文字列を渡す(関数の約束)。
        unsafe { CStr::from_ptr(p) }.to_str().ok()
    }
}

/// `ptr` から `len` 個の要素を切り出す。NULL か 0 件なら空。
///
/// # Safety
/// `ptr` が NULL でなければ、`len` 個の有効な `T` を指す。
unsafe fn slice<'a, T>(ptr: *const T, len: usize) -> &'a [T] {
    if ptr.is_null() || len == 0 {
        &[]
    } else {
        // SAFETY: 呼び出し側が len 個の有効な要素を渡す(関数の約束)。
        unsafe { std::slice::from_raw_parts(ptr, len) }
    }
}

fn cstring(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

struct OpenedBase {
    dict: Arc<Dictionary>,
    user: Option<Arc<ContextHistory>>,
    histories: Vec<Arc<ContextHistory>>,
}

fn open_dict_and_histories(
    dict_path: &Path,
    history_path: Option<&Path>,
    context_defaults: bool,
) -> anyhow::Result<OpenedBase> {
    let dict = Arc::new(
        Dictionary::open(dict_path)
            .map_err(|e| anyhow::anyhow!("{} を辞書として読めない: {e}", dict_path.display()))?,
    );
    let user = history_path.map(|p| Arc::new(ContextHistory::open(p)));
    let mut histories = Vec::new();
    if let Some(u) = &user {
        histories.push(Arc::clone(u));
    }
    if context_defaults {
        let h = ContextHistory::in_memory();
        h.load_bundled_defaults();
        histories.push(Arc::new(h));
    }
    Ok(OpenedBase {
        dict,
        user,
        histories,
    })
}

fn attach_user_and_english(
    mut engine: Engine,
    user: Option<Arc<ContextHistory>>,
    model_dir: Option<&Path>,
) -> Engine {
    if let Some(u) = user {
        engine = engine.with_user_history(u);
    }
    // 英単語の一覧。カタカナ英語辞書(Mozc 版と同じ。モデルと同じフォルダにある)と、mitsume が持つ出やすさの表
    // (GPU のある PC にも入っている)。
    let read = |name: &str| model_dir.and_then(|d| std::fs::read_to_string(d.join(name)).ok());
    if let Some(text) = read("KotoriEnglish.tsv") {
        engine = engine.with_english_lexicon(asteria_dict::EnglishLexicon::parse_tsv(&text));
    }
    if let Some(text) = read("mitsume/english.dat") {
        engine = engine.with_english_counts(&text);
    }
    engine
}

/// 辞書・モデルを読み、エンジンを作る(専用のスレッドで呼ばれる)。
#[allow(clippy::too_many_arguments)]
pub fn load_engine(
    dict_path: &Path,
    model_dir: Option<&Path>,
    runtime_dir: Option<&Path>,
    tier: LmQuality,
    gpu: bool,
    integrated: bool,
    history_path: Option<&Path>,
    context_defaults: bool,
) -> anyhow::Result<Engine> {
    let base = open_dict_and_histories(dict_path, history_path, context_defaults)?;
    // GPU のない PC は、同梱の mitsume があれば採点器(LLM)を読まずに mitsume で選ぶ(docs/adr/0096)。
    // CPU で LLM を回すより速く、開発用のセットでの正解も多い(973 → 1007/1127)。
    let cpu_mitsume = if gpu {
        None
    } else {
        model_dir.and_then(|dir| {
            asteria_engine::mitsume::Mitsume::from_dirs(runtime_dir.unwrap_or(dir), dir)
        })
    };
    let engine = match model_dir {
        Some(_) if cpu_mitsume.is_some() => {
            Engine::new(base.dict, None, ScoreWeights::default(), DEFAULT_K)
                .with_mitsume(cpu_mitsume)
        }
        Some(dir) => {
            let (scorer, weights, _desc) = open_scorer(ScorerOptions {
                bundle_dir: Some(dir),
                lm_file: None,
                runtime_dir: runtime_dir.unwrap_or(dir),
                tier,
                gpu,
                integrated,
                dict: Some(Arc::clone(&base.dict)),
                histories: base.histories,
            })?;
            Engine::new(base.dict, Some(scorer), weights, DEFAULT_K)
        }
        None => Engine::new(base.dict, None, ScoreWeights::default(), DEFAULT_K),
    };
    Ok(attach_user_and_english(engine, base.user, model_dir))
}

#[allow(clippy::too_many_arguments)]
fn load_managed_engine(
    dict_path: &Path,
    model_dir: Option<&Path>,
    runtime_dir: Option<&Path>,
    tier: LmQuality,
    gpu: bool,
    integrated: bool,
    history_path: Option<&Path>,
    context_defaults: bool,
) -> anyhow::Result<(Engine, Option<ManagedScorer>)> {
    let Some(dir) = model_dir.filter(|_| gpu) else {
        return load_engine(
            dict_path,
            model_dir,
            runtime_dir,
            tier,
            gpu,
            integrated,
            history_path,
            context_defaults,
        )
        .map(|e| (e, None));
    };

    let rt_dir = runtime_dir.unwrap_or(dir);
    let backend = asteria_lm::init_runtime(Some(rt_dir), true, integrated);
    if !backend.has_gpu {
        return load_engine(
            dict_path,
            model_dir,
            runtime_dir,
            tier,
            gpu,
            integrated,
            history_path,
            context_defaults,
        )
        .map(|e| (e, None));
    }

    let bundle = ModelBundlePaths::discover(dir, None, tier);
    let primary_path = if tier <= LmQuality::Low {
        bundle.zenz_small.clone().or_else(|| bundle.genmai.clone())
    } else {
        bundle.genmai.clone().or_else(|| bundle.zenz_small.clone())
    }
    .or_else(|| bundle.native_generator.clone())
    .ok_or_else(|| anyhow::anyhow!("利用可能な GGUF モデルがありません"))?;

    let judge_path = if tier >= LmQuality::High {
        bundle.judge.as_ref().or(bundle.tinyswallow.as_ref())
    } else if tier >= LmQuality::Standard {
        bundle.tinyswallow.as_ref()
    } else {
        None
    }
    .filter(|p| p.as_path() != primary_path.as_path())
    .cloned();

    let mut prewarm_files = vec![primary_path];
    if let Some(j) = judge_path {
        prewarm_files.push(j);
    }

    let base = open_dict_and_histories(dict_path, history_path, context_defaults)?;
    let dict = base.dict;
    let histories = base.histories;
    let engine = attach_user_and_english(
        Engine::new(Arc::clone(&dict), None, ScoreWeights::default(), DEFAULT_K),
        base.user,
        model_dir,
    );

    let dir_owned = dir.to_path_buf();
    let rt_owned = rt_dir.to_path_buf();
    let managed = ManagedScorer {
        loader: Box::new(move |wait_judge| {
            let opts = ScorerOptions {
                bundle_dir: Some(&dir_owned),
                lm_file: None,
                runtime_dir: &rt_owned,
                tier,
                gpu: true,
                integrated,
                dict: Some(Arc::clone(&dict)),
                histories: histories.clone(),
            };
            let (scorer, weights, _desc) = if wait_judge {
                open_scorer(opts)?
            } else {
                open_scorer_nonblocking(opts)?
            };
            Ok((scorer, weights))
        }),
        idle_unload: idle_unload_duration(),
        retry_cooldown: DEFAULT_LOAD_RETRY_COOLDOWN,
        prewarm_files,
    };
    Ok((engine, Some(managed)))
}

fn to_result(r: ChooseResult) -> AsteriaEngineResult {
    AsteriaEngineResult {
        ai: match r.ai {
            AiOutcome::Ranked => 0,
            AiOutcome::NoScorer => 1,
            AiOutcome::Failed => 2,
        },
        choices: r
            .choices
            .iter()
            .map(|c| ResultChoice {
                source: match c.source {
                    Source::Lattice => 0,
                    Source::Extra => 1,
                    Source::Generated => 2,
                    Source::Corrected => 3,
                },
                reading: cstring(&c.reading),
                surface: cstring(&c.surface()),
                segments: c
                    .segments
                    .iter()
                    .map(|(n, s)| ResultSegment {
                        reading_chars: u32::try_from(*n).unwrap_or(u32::MAX),
                        surface: cstring(s),
                    })
                    .collect(),
            })
            .collect(),
    }
}

#[no_mangle]
pub extern "C" fn asteria_engine_abi_version() -> u32 {
    ABI_VERSION
}

/// # Safety
/// 文字列の引数は NULL か有効な NUL 終端の UTF-8。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_open(
    dict_path: *const c_char,
    model_dir: *const c_char,
    runtime_dir: *const c_char,
    tier: *const c_char,
    gpu: c_int,
    history_path: *const c_char,
    context_defaults: c_int,
) -> *mut AsteriaEngine {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 引数は NULL か有効な文字列(関数の約束)。
        let (dict, model, runtime, tier, history) = unsafe {
            (
                opt_str(dict_path).map(PathBuf::from),
                opt_str(model_dir).map(PathBuf::from),
                opt_str(runtime_dir).map(PathBuf::from),
                LmQuality::parse(opt_str(tier).unwrap_or("standard")),
                opt_str(history_path).map(PathBuf::from),
            )
        };
        let Some(dict) = dict else {
            return std::ptr::null_mut();
        };
        let defaults = context_defaults != 0;
        let handle = EngineHandle::spawn_managed(move || {
            load_managed_engine(
                &dict,
                model.as_deref(),
                runtime.as_deref(),
                tier,
                gpu != 0,
                // 2 は内蔵 GPU も使ってよい(docs/adr/0078)。0 と 1 は前と同じ。
                gpu == 2,
                history.as_deref(),
                defaults,
            )
        });
        Box::into_raw(Box::new(AsteriaEngine { handle }))
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `engine` は NULL か `asteria_engine_open` が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_status(engine: *const AsteriaEngine) -> c_int {
    if engine.is_null() {
        return STATUS_FAILED;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: NULL でない engine は open が返した生きているもの(関数の約束)。
        match unsafe { &*engine }.handle.status() {
            EngineStatus::Loading => STATUS_LOADING,
            EngineStatus::Ready => STATUS_READY,
            EngineStatus::Failed(_) => STATUS_FAILED,
        }
    }))
    .unwrap_or(STATUS_FAILED)
}

/// # Safety
/// `engine` は open が返したもの。文字列は NULL か有効な UTF-8。`keys`・`extras` は NULL か件数分の有効な要素。
/// `out` は書き込める場所。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_choose(
    engine: *mut AsteriaEngine,
    keys: *const AsteriaEngineKey,
    key_count: usize,
    reading: *const c_char,
    left: *const c_char,
    following: *const c_char,
    extras: *const AsteriaEngineSentence,
    extra_count: usize,
    timeout_ms: u32,
    out: *mut *mut AsteriaEngineResult,
) -> c_int {
    asteria_engine::effort::sync();
    if engine.is_null() || out.is_null() {
        return INVALID;
    }
    // SAFETY: out は書き込める場所(関数の約束)。失敗のときも NULL にしておく。
    unsafe { *out = std::ptr::null_mut() };
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 引数は関数の約束どおりの有効なポインタ。
        let request = unsafe {
            let Some(reading) = opt_str(reading) else {
                return INVALID;
            };
            let mut req = ChooseRequest {
                reading: reading.to_owned(),
                left_context: opt_str(left).unwrap_or("").to_owned(),
                following: opt_str(following).unwrap_or("").to_owned(),
                ..ChooseRequest::default()
            };
            for k in slice(keys, key_count) {
                req.keys.push(KeyStroke {
                    key: opt_str(k.key).unwrap_or("").to_owned(),
                    time_ms: k.time_ms,
                });
            }
            for e in slice(extras, extra_count) {
                let mut segments = Vec::with_capacity(e.segment_count);
                for s in slice(e.segments, e.segment_count) {
                    let Some(surface) = opt_str(s.surface) else {
                        return INVALID;
                    };
                    segments.push((s.reading_chars as usize, surface.to_owned()));
                }
                req.extra.push(SentenceCandidate { segments });
            }
            req
        };
        // SAFETY: engine は open が返した生きているもの。
        let handle = unsafe { &(*engine).handle };
        match handle.choose(request, Duration::from_millis(u64::from(timeout_ms))) {
            Ok(r) => {
                let boxed = Box::into_raw(Box::new(to_result(r)));
                // SAFETY: out は書き込める場所。
                unsafe { *out = boxed };
                OK
            }
            Err(e) => failure(&e),
        }
    }))
    .unwrap_or(FAILED)
}

fn failure(e: &ChooseError) -> c_int {
    match e {
        ChooseError::NotReady => NOT_READY,
        ChooseError::Timeout => TIMEOUT,
        ChooseError::NoAi => NO_AI,
        ChooseError::Failed(_) | ChooseError::Disconnected => FAILED,
    }
}

/// 予測した言葉。読み全体で 1 文節にする。
fn to_predicted(words: &[Predicted]) -> AsteriaEngineResult {
    AsteriaEngineResult {
        ai: 0,
        choices: words
            .iter()
            .map(|w| ResultChoice {
                source: SOURCE_PREDICTED,
                reading: cstring(&w.reading),
                surface: cstring(&w.surface),
                segments: Vec::new(),
            })
            .collect(),
    }
}

fn to_miswritten(found: &[Trial]) -> AsteriaEngineMiswritten {
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    AsteriaEngineMiswritten {
        found: found
            .iter()
            .map(|t| Miswritten {
                begin: count(t.at.start),
                length: count(t.at.len()),
                right: cstring(&t.right),
            })
            .collect(),
    }
}

/// # Safety
/// `engine` は open が返したもの。文字列は NULL か有効な NUL 終端の UTF-8。`out` は書き込める場所。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_find_miswritten(
    engine: *mut AsteriaEngine,
    left: *const c_char,
    reading: *const c_char,
    text: *const c_char,
    timeout_ms: u32,
    out: *mut *mut AsteriaEngineMiswritten,
) -> c_int {
    if engine.is_null() || out.is_null() {
        return INVALID;
    }
    // SAFETY: out は書き込める場所(関数の約束)。失敗のときも NULL にしておく。
    unsafe { *out = std::ptr::null_mut() };
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 引数は関数の約束どおりの有効なポインタ。
        let (left, reading, text) = unsafe { (opt_str(left), opt_str(reading), opt_str(text)) };
        let (Some(reading), Some(text)) = (reading, text) else {
            return INVALID;
        };
        // SAFETY: engine は open が返した生きているもの。
        let handle = unsafe { &(*engine).handle };
        let timeout = Duration::from_millis(u64::from(timeout_ms));
        match handle.find_miswritten(reading, text, left.unwrap_or(""), timeout) {
            Ok(found) => {
                let boxed = Box::into_raw(Box::new(to_miswritten(&found)));
                // SAFETY: out は書き込める場所。
                unsafe { *out = boxed };
                OK
            }
            Err(e) => failure(&e),
        }
    }))
    .unwrap_or(FAILED)
}

/// # Safety
/// `engine` は open が返したもの。文字列は NULL か有効な NUL 終端の UTF-8。`learned` は NULL か件数分の有効な要素。
/// `out` は書き込める場所。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_predict(
    engine: *mut AsteriaEngine,
    reading: *const c_char,
    left: *const c_char,
    learned: *const AsteriaEngineLearned,
    learned_count: usize,
    limit: usize,
    timeout_ms: u32,
    out: *mut *mut AsteriaEngineResult,
) -> c_int {
    if engine.is_null() || out.is_null() {
        return INVALID;
    }
    // SAFETY: out は書き込める場所(関数の約束)。失敗のときも NULL にしておく。
    unsafe { *out = std::ptr::null_mut() };
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 引数は関数の約束どおりの有効なポインタ。
        let (reading, left, learned) = unsafe {
            let Some(reading) = opt_str(reading) else {
                return INVALID;
            };
            let learned: Vec<Learned> = slice(learned, learned_count)
                .iter()
                .filter_map(|w| {
                    Some(Learned {
                        reading: opt_str(w.reading)?.to_owned(),
                        surface: opt_str(w.surface)?.to_owned(),
                        uses: w.uses,
                    })
                })
                .collect();
            (reading, opt_str(left).unwrap_or(""), learned)
        };
        // SAFETY: engine は open が返した生きているもの。
        let handle = unsafe { &(*engine).handle };
        let timeout = Duration::from_millis(u64::from(timeout_ms));
        match handle.predict(reading, left, learned, limit, timeout) {
            Ok(words) => {
                let boxed = Box::into_raw(Box::new(to_predicted(&words)));
                // SAFETY: out は書き込める場所。
                unsafe { *out = boxed };
                OK
            }
            Err(e) => failure(&e),
        }
    }))
    .unwrap_or(FAILED)
}

/// i 番目の間違い。範囲の外や NULL なら `None`。
///
/// # Safety
/// `found` は NULL か find_miswritten が返したもの。
unsafe fn miswritten<'a>(
    found: *const AsteriaEngineMiswritten,
    i: usize,
) -> Option<&'a Miswritten> {
    if found.is_null() {
        return None;
    }
    // SAFETY: NULL でない found は find_miswritten が返した生きているもの。
    unsafe { &*found }.found.get(i)
}

/// # Safety
/// `found` は NULL か find_miswritten が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_miswritten_count(
    found: *const AsteriaEngineMiswritten,
) -> usize {
    if found.is_null() {
        return 0;
    }
    // SAFETY: NULL でない found は find_miswritten が返した生きているもの。
    unsafe { &*found }.found.len()
}

/// # Safety
/// `found` は NULL か find_miswritten が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_miswritten_begin(
    found: *const AsteriaEngineMiswritten,
    i: usize,
) -> u32 {
    // SAFETY: 関数の約束どおり。
    unsafe { miswritten(found, i) }.map_or(0, |m| m.begin)
}

/// # Safety
/// `found` は NULL か find_miswritten が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_miswritten_length(
    found: *const AsteriaEngineMiswritten,
    i: usize,
) -> u32 {
    // SAFETY: 関数の約束どおり。
    unsafe { miswritten(found, i) }.map_or(0, |m| m.length)
}

/// # Safety
/// `found` は NULL か find_miswritten が返したもの。返した文字列は free するまで有効。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_miswritten_right(
    found: *const AsteriaEngineMiswritten,
    i: usize,
) -> *const c_char {
    // SAFETY: 関数の約束どおり。
    unsafe { miswritten(found, i) }.map_or(std::ptr::null(), |m| m.right.as_ptr())
}

/// # Safety
/// `found` は NULL か find_miswritten が返したもの。1 回だけ呼ぶ。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_miswritten_free(found: *mut AsteriaEngineMiswritten) {
    if !found.is_null() {
        // SAFETY: find_miswritten が Box::into_raw で渡したもの。
        drop(unsafe { Box::from_raw(found) });
    }
}

/// 結果の i 番目の候補。範囲の外や NULL なら `None`。
///
/// # Safety
/// `result` は NULL か choose が返したもの。
unsafe fn choice<'a>(result: *const AsteriaEngineResult, i: usize) -> Option<&'a ResultChoice> {
    if result.is_null() {
        return None;
    }
    // SAFETY: NULL でない result は choose が返した生きているもの。
    unsafe { &*result }.choices.get(i)
}

/// # Safety
/// `result` は NULL か choose が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_result_count(result: *const AsteriaEngineResult) -> usize {
    if result.is_null() {
        0
    } else {
        // SAFETY: NULL でない result は生きているもの。
        unsafe { &*result }.choices.len()
    }
}

/// # Safety
/// `result` は NULL か choose が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_result_ai(result: *const AsteriaEngineResult) -> c_int {
    if result.is_null() {
        2
    } else {
        // SAFETY: NULL でない result は生きているもの。
        unsafe { &*result }.ai
    }
}

/// # Safety
/// `result` は NULL か choose が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_result_source(
    result: *const AsteriaEngineResult,
    i: usize,
) -> c_int {
    // SAFETY: 約束どおりの result。
    unsafe { choice(result, i) }.map_or(0, |c| c.source)
}

/// # Safety
/// `result` は NULL か choose が返したもの。返す文字列は result を解放するまで使える。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_result_reading(
    result: *const AsteriaEngineResult,
    i: usize,
) -> *const c_char {
    // SAFETY: 約束どおりの result。
    unsafe { choice(result, i) }.map_or(std::ptr::null(), |c| c.reading.as_ptr())
}

/// # Safety
/// `result` は NULL か choose が返したもの。返す文字列は result を解放するまで使える。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_result_surface(
    result: *const AsteriaEngineResult,
    i: usize,
) -> *const c_char {
    // SAFETY: 約束どおりの result。
    unsafe { choice(result, i) }.map_or(std::ptr::null(), |c| c.surface.as_ptr())
}

/// # Safety
/// `result` は NULL か choose が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_result_segment_count(
    result: *const AsteriaEngineResult,
    i: usize,
) -> usize {
    // SAFETY: 約束どおりの result。
    unsafe { choice(result, i) }.map_or(0, |c| c.segments.len())
}

/// # Safety
/// `result` は NULL か choose が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_result_segment_reading_chars(
    result: *const AsteriaEngineResult,
    i: usize,
    j: usize,
) -> u32 {
    // SAFETY: 約束どおりの result。
    unsafe { choice(result, i) }
        .and_then(|c| c.segments.get(j))
        .map_or(0, |s| s.reading_chars)
}

/// # Safety
/// `result` は NULL か choose が返したもの。返す文字列は result を解放するまで使える。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_result_segment_surface(
    result: *const AsteriaEngineResult,
    i: usize,
    j: usize,
) -> *const c_char {
    // SAFETY: 約束どおりの result。
    unsafe { choice(result, i) }
        .and_then(|c| c.segments.get(j))
        .map_or(std::ptr::null(), |s| s.surface.as_ptr())
}

/// # Safety
/// `result` は NULL か choose が返したもので、まだ解放していない。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_result_free(result: *mut AsteriaEngineResult) {
    if !result.is_null() {
        // SAFETY: choose が Box::into_raw で渡したものを 1 回だけ戻す。
        drop(unsafe { Box::from_raw(result) });
    }
}

/// # Safety
/// `engine` は open が返したもの。文字列は NULL か有効な UTF-8。`segments` は NULL か件数分の有効な要素。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_learn(
    engine: *mut AsteriaEngine,
    reading: *const c_char,
    left: *const c_char,
    segments: *const AsteriaEngineLearnSegment,
    segment_count: usize,
) -> c_int {
    if engine.is_null() {
        return INVALID;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 引数は関数の約束どおり。
        let (reading, left, segs) = unsafe {
            let Some(reading) = opt_str(reading) else {
                return INVALID;
            };
            let mut segs = Vec::with_capacity(segment_count);
            for s in slice(segments, segment_count) {
                let (Some(r), Some(c), Some(f)) =
                    (opt_str(s.reading), opt_str(s.chosen), opt_str(s.first))
                else {
                    return INVALID;
                };
                segs.push(LearnSegment {
                    reading: r.to_owned(),
                    chosen: c.to_owned(),
                    first: f.to_owned(),
                });
            }
            (reading, opt_str(left).unwrap_or(""), segs)
        };
        // SAFETY: engine は open が返した生きているもの。
        if unsafe { &(*engine).handle }.learn(reading, left, segs) {
            OK
        } else {
            FAILED
        }
    }))
    .unwrap_or(FAILED)
}

/// # Safety
/// `engine` は NULL か open が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_cancel(engine: *mut AsteriaEngine) {
    if engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: engine は open が返した生きているもの。
        unsafe { &(*engine).handle }.cancel();
    }));
}

/// 思考時間の目盛り(1〜8)を選ぶ。考える量と AI が作る文の本数の両方を決める(`effort::set_preset`)。
/// プロセス全体で 1 つ。
#[no_mangle]
pub extern "C" fn asteria_engine_set_think_preset(_engine: *mut AsteriaEngine, preset: c_int) {
    let _ = catch_unwind(|| {
        asteria_engine::effort::set_preset(u8::try_from(preset.clamp(1, 8)).unwrap_or(6));
    });
}

/// 思考時間の段を変える(0 = 速い、1 = 標準、2 = じっくり)。段はプロセス全体で 1 つ。
#[no_mangle]
pub extern "C" fn asteria_engine_set_effort(_engine: *mut AsteriaEngine, level: c_int) {
    let _ = catch_unwind(|| {
        asteria_engine::effort::set(u8::try_from(level.max(0)).unwrap_or(u8::MAX));
    });
}

/// 入力がないときに GPU のモデルを外すまでの秒数を変える(0 以下 = 外さない[既定])。
/// `engine` が NULL でもプロセス全体の既定値を更新する(`open` の前に呼ぶと起動時の読み込みも省く)。
///
/// # Safety
/// `engine` は NULL か `asteria_engine_open` が返した生きているもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_set_idle_unload(
    engine: *mut AsteriaEngine,
    seconds: c_int,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let secs = u64::try_from(seconds.max(0)).unwrap_or(0);
        set_idle_unload_secs(secs);
        if !engine.is_null() {
            let dur = idle_unload_duration();
            // SAFETY: NULL でない engine は open が返した生きているもの(関数の約束)。
            let _ = unsafe { &(*engine).handle }.set_idle_unload(dur);
        }
    }));
}

/// AI を載せる専用 GPU を名前で選ぶ(NULL か空なら自動)。次の `open` から効く。
///
/// # Safety
/// `name` は NULL か有効な NUL 終端の UTF-8。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_set_gpu(name: *const c_char) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 引数は NULL か有効な文字列(関数の約束)。
        asteria_lm::want_gpu(unsafe { opt_str(name) }.unwrap_or(""));
    }));
}

/// # Safety
/// `engine` は NULL か open が返したもので、まだ閉じていない。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_close(engine: *mut AsteriaEngine) {
    if engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: open が Box::into_raw で渡したものを 1 回だけ戻す。
        drop(unsafe { Box::from_raw(engine) });
    }));
}
