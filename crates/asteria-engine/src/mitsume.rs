//! mitsume(sizumita/mitsume-engine、Apache-2.0)の変換を、選び直しの候補の出どころとして使う(試作、2026-12-17)。
//!
//! mitsume は自分の ggml を中に持つので、Asteria の llama.cpp と同じ DLL にはまとめず、`mitsume_ggml.dll` を
//! 実行時に読む。`ASTERIA_MITSUME_DLL`(DLL の場所)と `ASTERIA_MITSUME_MODEL`(`mitsume-v1-*` のフォルダ)が
//! 両方あるときだけ使う。`ASTERIA_MITSUME_N` は足す候補の数(既定 3)、`ASTERIA_MITSUME_DEVICE` は cpu(既定)か gpu。

// FFI の境界(mitsume_ggml.dll を呼ぶ)だけで unsafe を使う。
#![allow(unsafe_code)]

use std::ffi::{c_char, c_void, CStr, CString};
use std::path::Path;

#[repr(C)]
struct Config {
    model_dir: *const c_char,
    device_mode: i32,
    lm_quant: i32,
    n_threads: i32,
}

#[repr(C)]
struct Candidate {
    text: *mut c_char,
    score: f32,
    english: bool,
    user: bool,
}

#[repr(C)]
struct CandidateList {
    items: *mut Candidate,
    count: usize,
}

type OpenFn = unsafe extern "C" fn(*const Config) -> *mut c_void;
type CloseFn = unsafe extern "C" fn(*mut c_void);
type ConvertFn =
    unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, u32, *mut CandidateList) -> i32;
type FreeFn = unsafe extern "C" fn(*mut CandidateList);

/// 読みから文を作るもの(mitsume。試験では決まった文を返すもの)。
pub trait Converter: Send {
    /// 読み(ひらがな)と左の文脈から、良い順の文と点数(自然対数)を返す。失敗したら空。
    fn convert(&mut self, left_context: &str, reading_hira: &str) -> Vec<(String, f32)>;

    /// 文を `n` 個まで返す。数を選べないものは [`Converter::convert`] と同じ。
    fn convert_many(&mut self, left: &str, reading_hira: &str, _n: u32) -> Vec<(String, f32)> {
        self.convert(left, reading_hira)
    }

    /// 文の終わりの「。」を外して変換し、答えに付け直す。「。」を打っても打たなくても、同じ文なら同じ答えになる
    /// ([`crate::closing`] の、GPU のない PC での形)。`n` があれば、その数まで返す。
    fn convert_sentence(
        &mut self,
        left: &str,
        reading_hira: &str,
        n: Option<u32>,
    ) -> Vec<(String, f32)> {
        let mut convert = |reading: &str| match n {
            Some(n) => self.convert_many(left, reading, n),
            None => self.convert(left, reading),
        };
        let body = reading_hira.trim_end_matches('。');
        if body.is_empty() {
            return convert(reading_hira);
        }
        let mark = &reading_hira[body.len()..];
        let mut made = convert(body);
        for (text, _) in &mut made {
            text.push_str(mark);
        }
        made
    }
}

/// mitsume_ggml.dll を読む。依存の DLL は、同じフォルダと System32 だけから探す(カレントディレクトリや
/// PATH は見ない)。
#[cfg(windows)]
fn load_library(dll: &Path) -> Result<libloading::Library, libloading::Error> {
    use libloading::os::windows::{
        Library, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };
    // この探し方では、フォルダの区切りに / を使えない。
    let path = dll.to_string_lossy().replace('/', "\\");
    let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
    // SAFETY: 読み込みで走る初期化は ggml のもので、副作用は持たない。
    unsafe { Library::load_with_flags(path, flags) }.map(Into::into)
}

#[cfg(not(windows))]
fn load_library(dll: &Path) -> Result<libloading::Library, libloading::Error> {
    // SAFETY: 読み込みで走る初期化は ggml のもので、副作用は持たない。
    unsafe { libloading::Library::new(dll) }
}

/// 開いた mitsume。
pub struct Mitsume {
    // 関数の指す先を生かしておくために持つ(最後に落とす)。
    _lib: libloading::Library,
    rt: *mut c_void,
    close: CloseFn,
    convert: ConvertFn,
    free: FreeFn,
    n: u32,
}

// SAFETY: mitsume の GgmlRuntime はスレッドをまたいで渡してよい(docs/rust-api.md の Thread Safety)。
// 同時に 2 つのスレッドから呼ばないことは、`&mut self` で守る。
unsafe impl Send for Mitsume {}

impl Mitsume {
    /// 環境変数があれば開く。なければ、または開けなければ `None`。
    pub fn from_env() -> Option<Self> {
        let dll = std::env::var_os("ASTERIA_MITSUME_DLL")?;
        let model = std::env::var("ASTERIA_MITSUME_MODEL").ok()?;
        let n = std::env::var("ASTERIA_MITSUME_N")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(3);
        let gpu = std::env::var("ASTERIA_MITSUME_DEVICE").as_deref() == Ok("gpu");
        match Self::open(Path::new(&dll), &model, n, gpu) {
            Ok(m) => {
                eprintln!("mitsume: 開いた({model}、{n} 件)");
                Some(m)
            }
            Err(e) => {
                eprintln!("mitsume: 開けなかった: {e}");
                None
            }
        }
    }

    /// 同梱の mitsume を開く(GPU のない PC の主な変換。docs/adr/0096)。DLL は `runtime_dir` の
    /// `mitsume_ggml.dll`、モデルは `model_dir` の `mitsume`。環境変数(`from_env`)があればそちらを使う。
    pub fn from_dirs(runtime_dir: &Path, model_dir: &Path) -> Option<Self> {
        if let Some(m) = Self::from_env() {
            return Some(m);
        }
        let dll = runtime_dir.join("mitsume_ggml.dll");
        let model = model_dir.join("mitsume");
        if !dll.is_file() || !model.join("lexicon.dict").is_file() {
            return None;
        }
        // 同梱の mitsume_ggml.dll は AVX2・FMA・F16C を使う(training/mitsume/build_dll.sh)。持たない CPU で
        // 読むと、計算の最初で不正な命令になり、変換サーバーごと落ちる(2026-12-19、v5.12.0)。
        if !cpu_supports_mitsume() {
            eprintln!("mitsume: この CPU は AVX2 を持たないので使わない");
            return None;
        }
        let model = model.to_string_lossy().into_owned();
        match Self::open(&dll, &model, 3, false) {
            Ok(m) => {
                eprintln!("mitsume: 開いた({model}、3 件)");
                Some(m)
            }
            Err(e) => {
                eprintln!("mitsume: 開けなかった: {e}");
                None
            }
        }
    }

    pub fn open(dll: &Path, model: &str, n: u32, gpu: bool) -> anyhow::Result<Self> {
        let lib = load_library(dll)?;
        // SAFETY: 型は mitsume-ggml の src/ffi.rs の extern "C" の宣言と同じ。
        let (open, close, convert, free) = unsafe {
            (
                *lib.get::<OpenFn>(b"mitsume_ggml_open\0")?,
                *lib.get::<CloseFn>(b"mitsume_ggml_close\0")?,
                *lib.get::<ConvertFn>(b"mitsume_ggml_convert\0")?,
                *lib.get::<FreeFn>(b"mitsume_ggml_candidate_list_free\0")?,
            )
        };
        let model_c = CString::new(model)?;
        let cfg = Config {
            model_dir: model_c.as_ptr(),
            device_mode: if gpu { 2 } else { 1 },
            lm_quant: -1,
            // 0 は mitsume に任せる。
            n_threads: crate::knobs::number("ASTERIA_MITSUME_THREADS", 0),
        };
        // SAFETY: cfg と model_c はこの呼び出しの間生きている。
        let rt = unsafe { open(&cfg) };
        anyhow::ensure!(!rt.is_null(), "mitsume_ggml_open が NULL を返した({model})");
        Ok(Self {
            _lib: lib,
            rt,
            close,
            convert,
            free,
            n,
        })
    }

    /// 読み(ひらがな)と左の文脈から、良い順の文と点数を返す。失敗したら空。
    pub fn convert(&mut self, left_context: &str, reading_hira: &str) -> Vec<(String, f32)> {
        self.convert_n(left_context, reading_hira, self.n)
    }

    /// 同じく、`n` 個まで返す。
    fn convert_n(&mut self, left_context: &str, reading_hira: &str, n: u32) -> Vec<(String, f32)> {
        let (Ok(ctx), Ok(reading)) = (CString::new(left_context), CString::new(reading_hira))
        else {
            return Vec::new();
        };
        let mut list = CandidateList {
            items: std::ptr::null_mut(),
            count: 0,
        };
        // SAFETY: rt は open が返した生きたもの。文字列は呼び出しの間生きている。
        let rc = unsafe { (self.convert)(self.rt, ctx.as_ptr(), reading.as_ptr(), n, &mut list) };
        if rc != 0 {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(list.count);
        for i in 0..list.count {
            // SAFETY: items は count 個並んでいて、text は NUL で終わる UTF-8(mitsume の約束)。
            let (text, score) = unsafe {
                let item = &*list.items.add(i);
                (CStr::from_ptr(item.text), item.score)
            };
            out.push((text.to_string_lossy().into_owned(), score));
        }
        // SAFETY: convert が埋めた list を 1 回だけ返す。
        unsafe { (self.free)(&mut list) };
        out
    }
}

impl Converter for Mitsume {
    fn convert(&mut self, left_context: &str, reading_hira: &str) -> Vec<(String, f32)> {
        Mitsume::convert(self, left_context, reading_hira)
    }

    fn convert_many(&mut self, left: &str, reading_hira: &str, n: u32) -> Vec<(String, f32)> {
        self.convert_n(left, reading_hira, n)
    }
}

impl Drop for Mitsume {
    fn drop(&mut self) {
        // SAFETY: rt は open が返したもので、ここで 1 回だけ閉じる。
        unsafe { (self.close)(self.rt) };
    }
}

/// 同梱の mitsume_ggml.dll が動く CPU か(AVX2・FMA・F16C)。
pub fn cpu_supports_mitsume() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("avx2")
            && std::arch::is_x86_feature_detected!("fma")
            && std::arch::is_x86_feature_detected!("f16c")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}
