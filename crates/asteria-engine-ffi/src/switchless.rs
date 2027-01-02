//! 切り替えなし入力(`asteria-switchless`)の C ABI。約束は `include/asteria_engine.h`。

use std::ffi::{c_char, c_int};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::Arc;

use asteria_composer::RomajiTable;
use asteria_dict::Dictionary;
use asteria_switchless::{place, EnglishTable, KanaTyped, Lang, Place, Split, Splitter, Weights};

use crate::opt_str;

pub struct AsteriaSwitchless {
    dict: Dictionary,
    table: Arc<RomajiTable>,
    english: EnglishTable,
}

impl AsteriaSwitchless {
    fn open(dict: &Path, data: &Path) -> Option<Self> {
        let read = |name: &str| std::fs::read_to_string(data.join(name)).unwrap_or_default();
        let english = EnglishTable::parse(&read("mitsume/english.dat"), &read("KotoriEnglish.tsv"));
        Some(Self {
            dict: Dictionary::open(dict).ok()?,
            table: Arc::new(RomajiTable::mozc()),
            english,
        })
        .filter(|opened| !opened.english.is_empty())
    }

    fn splitter(&self) -> Splitter<'_> {
        Splitter {
            dict: &self.dict,
            table: &self.table,
            english: &self.english,
            weights: Weights::default(),
            kana: None,
        }
    }

    /// かな入力で `keys` を打って、画面が `kana` になっているとき。合わなければ `None`。
    fn kana_splitter(&self, keys: &str, kana: &str) -> Option<Splitter<'_>> {
        Some(Splitter {
            weights: Weights::for_kana(),
            kana: Some(KanaTyped::new(keys, kana)?),
            ..self.splitter()
        })
    }
}

/// # Safety
/// 文字列の引数は NULL か有効な NUL 終端の UTF-8。
#[no_mangle]
pub unsafe extern "C" fn asteria_switchless_open(
    dict_path: *const c_char,
    data_dir: *const c_char,
) -> *mut AsteriaSwitchless {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 引数は NULL か有効な文字列(関数の約束)。
        let (dict, data) = unsafe { (opt_str(dict_path), opt_str(data_dir)) };
        let opened = dict
            .zip(data)
            .and_then(|(dict, data)| AsteriaSwitchless::open(Path::new(dict), Path::new(data)));
        opened.map_or(std::ptr::null_mut(), |s| Box::into_raw(Box::new(s)))
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `this` は NULL か open が返した生きているもの。文字列は NULL か有効な UTF-8。`ends` と `english` は `capacity` 個分の書き込める
/// 場所。
#[no_mangle]
pub unsafe extern "C" fn asteria_switchless_split(
    this: *const AsteriaSwitchless,
    keys: *const c_char,
    left: *const c_char,
    finished: c_int,
    ends: *mut u32,
    english: *mut u8,
    capacity: usize,
) -> usize {
    if this.is_null() || ends.is_null() || english.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 引数は関数の約束どおりの有効なポインタ。
        let (this, keys, left) = unsafe { (&*this, opt_str(keys), opt_str(left)) };
        let Some(keys) = keys else { return 0 };
        let split = (this.splitter()).split(keys, left.unwrap_or(""), finished != 0);
        // SAFETY: 引数は関数の約束どおりの有効なポインタ。
        unsafe { write_pieces(&split, ends, english, capacity) }
    }))
    .unwrap_or(0)
}

/// # Safety
/// [`asteria_switchless_split`] と同じ。`kana` も NULL か有効な UTF-8。
#[no_mangle]
pub unsafe extern "C" fn asteria_switchless_split_kana(
    this: *const AsteriaSwitchless,
    keys: *const c_char,
    kana: *const c_char,
    left: *const c_char,
    ends: *mut u32,
    english: *mut u8,
    capacity: usize,
) -> usize {
    if this.is_null() || ends.is_null() || english.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 引数は関数の約束どおりの有効なポインタ。
        let (this, keys, kana, left) =
            unsafe { (&*this, opt_str(keys), opt_str(kana), opt_str(left)) };
        let Some((keys, kana)) = keys.zip(kana) else {
            return 0;
        };
        let Some(splitter) = this.kana_splitter(keys, kana) else {
            return 0;
        };
        let split = splitter.split(keys, left.unwrap_or(""), false);
        // SAFETY: 引数は関数の約束どおりの有効なポインタ。
        unsafe { write_pieces(&split, ends, english, capacity) }
    }))
    .unwrap_or(0)
}

/// 分けた所を書き込んで、その数を返す。英語の所がないか、入りきらなければ 0。
///
/// # Safety
/// `ends` と `english` は `capacity` 個分の書き込める場所。
unsafe fn write_pieces(split: &Split, ends: *mut u32, english: *mut u8, capacity: usize) -> usize {
    if !split.has_english() || split.pieces.len() > capacity {
        return 0;
    }
    for (i, piece) in split.pieces.iter().enumerate() {
        // SAFETY: i は capacity より小さい。
        unsafe {
            *ends.add(i) = piece.keys.end as u32;
            *english.add(i) = u8::from(piece.lang == Lang::English);
        }
    }
    split.pieces.len()
}

/// # Safety
/// `this` は NULL か open が返した生きているもの。文字列は NULL か有効な UTF-8。
#[no_mangle]
pub unsafe extern "C" fn asteria_switchless_is_japanese(
    this: *const AsteriaSwitchless,
    keys: *const c_char,
    left: *const c_char,
) -> c_int {
    if this.is_null() {
        return 1;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 引数は関数の約束どおりの有効なポインタ。
        let (this, keys, left) = unsafe { (&*this, opt_str(keys), opt_str(left)) };
        let japanese = |keys| this.splitter().is_japanese(keys, left.unwrap_or(""));
        c_int::from(keys.map_or(true, japanese))
    }))
    .unwrap_or(1)
}

/// # Safety
/// `this` は NULL か open が返した生きているもの。文字列は NULL か有効な UTF-8。
#[no_mangle]
pub unsafe extern "C" fn asteria_switchless_space_ends_word(
    this: *const AsteriaSwitchless,
    keys: *const c_char,
    left: *const c_char,
) -> c_int {
    if this.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 引数は関数の約束どおりの有効なポインタ。
        let (this, keys, left) = unsafe { (&*this, opt_str(keys), opt_str(left)) };
        let ends = |keys| this.splitter().space_ends_word(keys, left.unwrap_or(""));
        c_int::from(keys.is_some_and(ends))
    }))
    .unwrap_or(0)
}

/// # Safety
/// [`asteria_switchless_space_ends_word`] と同じ。`kana` も NULL か有効な UTF-8。
#[no_mangle]
pub unsafe extern "C" fn asteria_switchless_space_ends_word_kana(
    this: *const AsteriaSwitchless,
    keys: *const c_char,
    kana: *const c_char,
    left: *const c_char,
) -> c_int {
    if this.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 引数は関数の約束どおりの有効なポインタ。
        let (this, keys, kana, left) =
            unsafe { (&*this, opt_str(keys), opt_str(kana), opt_str(left)) };
        let ends = |(keys, kana)| {
            this.kana_splitter(keys, kana)
                .is_some_and(|s| s.space_ends_word(keys, left.unwrap_or("")))
        };
        c_int::from(keys.zip(kana).is_some_and(ends))
    }))
    .unwrap_or(0)
}

/// # Safety
/// 文字列は NULL か有効な UTF-8。
#[no_mangle]
pub unsafe extern "C" fn asteria_switchless_is_code(
    exe: *const c_char,
    title: *const c_char,
    left: *const c_char,
) -> c_int {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: 引数は NULL か有効な文字列(関数の約束)。
        let (exe, title, left) = unsafe { (opt_str(exe), opt_str(title), opt_str(left)) };
        c_int::from(place(exe.unwrap_or(""), title.unwrap_or(""), left) == Place::Code)
    }))
    .unwrap_or(0)
}

/// # Safety
/// `this` は NULL か open が返したもの。閉じた後は使わない。
#[no_mangle]
pub unsafe extern "C" fn asteria_switchless_close(this: *mut AsteriaSwitchless) {
    if !this.is_null() {
        // SAFETY: open が Box::into_raw で作ったもの(関数の約束)。
        drop(unsafe { Box::from_raw(this) });
    }
}
