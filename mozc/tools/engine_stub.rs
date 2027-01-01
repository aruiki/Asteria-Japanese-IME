//! アプリの表(app_matrix.py)で、AI の代わりに使う asteria_engine.dll(docs/adr/0111)。
//!
//! 変換の間違いを AI が探すのは、GPU のある PC だけ。使い捨ての Windows には GPU がないので、決まった言葉だけを見つける
//! これを読み込ませ、見つかった文を開いて直すところまでを確かめる。文の選び直しはしない(Mozc の答えになる)。
//!
//! 作り方: rustc -O --crate-type cdylib engine_stub.rs -o engine_stub.dll
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr::null;
use std::time::Duration;

const OK: c_int = 0;
const FAILED: c_int = 2;
const STATUS_READY: c_int = 1;

pub struct Miswritten {
    begin: u32,
    length: u32,
    right: CString,
}

#[no_mangle]
pub extern "C" fn asteria_engine_abi_version() -> u32 {
    1
}

#[no_mangle]
pub extern "C" fn asteria_engine_open(
    _dict: *const c_char,
    _models: *const c_char,
    _runtime: *const c_char,
    _tier: *const c_char,
    _gpu: c_int,
    _history: *const c_char,
    _defaults: c_int,
) -> *mut c_void {
    std::ptr::NonNull::dangling().as_ptr()
}

#[no_mangle]
pub extern "C" fn asteria_engine_status(_engine: *const c_void) -> c_int {
    STATUS_READY
}

#[no_mangle]
pub extern "C" fn asteria_engine_close(_engine: *mut c_void) {}

/// 「機能は雨」「機能は雪」の「機能」を「昨日」の書き間違いとする。1 文に 0.2 秒、「ゆっくり」のある文には 3 秒かける。
///
/// # Safety
/// `text` は NUL で終わる UTF-8、`out` は書き込める場所。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_find_miswritten(
    _engine: *mut c_void,
    _left: *const c_char,
    _reading: *const c_char,
    text: *const c_char,
    _timeout_ms: u32,
    out: *mut *mut Vec<Miswritten>,
) -> c_int {
    // SAFETY: 関数の約束。
    let Ok(text) = (unsafe { CStr::from_ptr(text) }).to_str() else {
        return FAILED;
    };
    let slow = text.contains("ゆっくり");
    std::thread::sleep(Duration::from_millis(if slow { 3000 } else { 200 }));
    let found = ["機能は雨", "機能は雪"]
        .iter()
        .filter_map(|wrong| text.find(wrong))
        .map(|at| Miswritten {
            begin: text[..at].chars().count() as u32,
            length: 2,
            right: CString::new("昨日").unwrap(),
        })
        .collect();
    // SAFETY: 関数の約束。
    unsafe { *out = Box::into_raw(Box::new(found)) };
    OK
}

/// # Safety
/// `found` は find_miswritten が返したもの。
unsafe fn get<'a>(found: *const Vec<Miswritten>, i: usize) -> Option<&'a Miswritten> {
    // SAFETY: 関数の約束。
    unsafe { &*found }.get(i)
}

/// # Safety
/// `found` は find_miswritten が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_miswritten_count(found: *const Vec<Miswritten>) -> usize {
    // SAFETY: 関数の約束。
    unsafe { &*found }.len()
}

/// # Safety
/// `found` は find_miswritten が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_miswritten_begin(
    found: *const Vec<Miswritten>,
    i: usize,
) -> u32 {
    // SAFETY: 関数の約束。
    unsafe { get(found, i) }.map_or(0, |word| word.begin)
}

/// # Safety
/// `found` は find_miswritten が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_miswritten_length(
    found: *const Vec<Miswritten>,
    i: usize,
) -> u32 {
    // SAFETY: 関数の約束。
    unsafe { get(found, i) }.map_or(0, |word| word.length)
}

/// # Safety
/// `found` は find_miswritten が返したもの。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_miswritten_right(
    found: *const Vec<Miswritten>,
    i: usize,
) -> *const c_char {
    // SAFETY: 関数の約束。
    unsafe { get(found, i) }.map_or(null(), |word| word.right.as_ptr())
}

/// # Safety
/// `found` は find_miswritten が返したもの。1 度だけ渡す。
#[no_mangle]
pub unsafe extern "C" fn asteria_engine_miswritten_free(found: *mut Vec<Miswritten>) {
    // SAFETY: 関数の約束。
    drop(unsafe { Box::from_raw(found) });
}

/// 文の選び直しはしない。ほかの引数は見ない。
#[no_mangle]
pub extern "C" fn asteria_engine_choose() -> c_int {
    FAILED
}

macro_rules! no_result {
    ($($name:ident -> $kind:ty = $value:expr),* $(,)?) => {
        $(#[no_mangle] pub extern "C" fn $name() -> $kind { $value })*
    };
}
no_result! {
    asteria_engine_result_count -> usize = 0,
    asteria_engine_result_ai -> c_int = 0,
    asteria_engine_result_source -> c_int = 0,
    asteria_engine_result_reading -> *const c_char = null(),
    asteria_engine_result_surface -> *const c_char = null(),
    asteria_engine_result_segment_count -> usize = 0,
    asteria_engine_result_segment_reading_chars -> u32 = 0,
    asteria_engine_result_segment_surface -> *const c_char = null(),
    asteria_engine_result_free -> () = (),
}
