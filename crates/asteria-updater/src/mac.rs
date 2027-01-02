//! Mac の、通信と署名の確認(docs/adr/0145)。受け取るのは小さな情報のファイルだけで、pkg は受け取らず、入れもしない。
//!
//! 外のコマンドは、macOS に入っているものを絶対パスで呼ぶ。利用者の環境変数は渡さない。
#![allow(unsafe_code)] // Security.framework の FFI

use crate::info::{self, Build, UpdateInfo};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// 情報を置く場所と、署名を確かめる公開鍵。Windows の情報と同じ所に、別の名前で置き、Mac 用の鍵で署名する。
#[cfg(not(feature = "test-source"))]
mod source {
    pub const INFO_URL: &str =
        "https://github.com/aruiki/asteria-downloads/releases/download/update/mac-notice.txt";
    pub const PROTOCOL: &str = "=https";
    pub fn keys() -> Vec<[u8; 64]> {
        crate::info::MAC_PUBLIC_KEYS.to_vec()
    }
}
/// 試すとき: 同じ Mac の http://localhost:8080 から受け取り、試しの鍵で確かめる。
#[cfg(feature = "test-source")]
mod source {
    pub const INFO_URL: &str = "http://localhost:8080/mac-notice.txt";
    pub const PROTOCOL: &str = "=http";
    pub fn keys() -> Vec<[u8; 64]> {
        option_env!("ASTERIA_UPDATE_TEST_KEY")
            .and_then(crate::info::parse_hex)
            .into_iter()
            .collect()
    }
}

fn output(tool: &str, args: &[&str]) -> Option<Vec<u8>> {
    let done = Command::new(tool)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    done.status.success().then_some(done.stdout)
}

/// `Asteria.app/Contents`。この exe は、その中の `Resources` にある。
pub fn contents_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    Some(exe.parent()?.parent()?.to_path_buf())
}

/// 入っている版。
pub fn installed_build(contents: &Path) -> Option<Build> {
    let plist = contents.join("Info.plist");
    let args = ["-extract", "CFBundleVersion", "raw", plist.to_str()?];
    let text = output("/usr/bin/plutil", &args)?;
    Build::parse(std::str::from_utf8(&text).ok()?.trim())
}

/// 利用者ごとの設定と記録の場所(Mozc の側の `GetUserProfileDirectory` と同じ)。
pub fn profile_dir() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let dir = home.join("Library/Application Support/Asteria");
    (home.is_absolute() && dir.is_dir()).then_some(dir)
}

/// 新しい版の情報を受け取り、署名を確かめてから読む。送るのは GET だけ。
pub fn fetch_info() -> Option<UpdateInfo> {
    let limit = info::MAX_INFO_BYTES.to_string();
    let file = output(
        "/usr/bin/curl",
        &[
            "--disable", // ~/.curlrc を読まない
            "--silent",
            "--fail",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            source::PROTOCOL,
            "--proto-redir",
            source::PROTOCOL,
            "--connect-timeout",
            "20",
            "--max-time",
            "60",
            "--max-filesize",
            &limit,
            "--user-agent",
            "Asteria",
            source::INFO_URL,
        ],
    )?;
    let (body, signature) = info::split_signature(&file)?;
    source::keys()
        .iter()
        .any(|key| signature_is_valid(body, &signature, key))
        .then(|| info::parse_mac_body(body))?
}

/// r と s(32 バイトずつ)を、Security.framework が読む DER にする。
fn der_signature(raw: &[u8; 64]) -> Vec<u8> {
    let mut parts = Vec::with_capacity(70);
    for half in raw.chunks_exact(32) {
        let start = half.iter().position(|b| *b != 0).unwrap_or(31);
        let number = &half[start..];
        let pad = number[0] & 0x80 != 0;
        parts.push(0x02);
        parts.push(number.len() as u8 + u8::from(pad));
        if pad {
            parts.push(0);
        }
        parts.extend_from_slice(number);
    }
    let mut out = vec![0x30, parts.len() as u8];
    out.append(&mut parts);
    out
}

/// 持っている間だけ有効な CoreFoundation のもの。
struct Owned(*const c_void);

impl Owned {
    fn new(p: *const c_void) -> Option<Self> {
        // then_some は空のときも Self を作ってから捨て、空のものを CFRelease してしまう。
        if p.is_null() {
            None
        } else {
            Some(Self(p))
        }
    }

    fn data(bytes: &[u8]) -> Option<Self> {
        // SAFETY: 長さの分だけ読ませ、中身は CFData が写す。
        Self::new(unsafe { CFDataCreate(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize) })
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: Create の関数から受け取った、空でないもの。放すのはここだけ。
        unsafe { CFRelease(self.0) }
    }
}

/// `body` の SHA-256 に対する、ECDSA P-256 の署名を確かめる。`key` は X と Y。
fn signature_is_valid(body: &[u8], signature: &[u8; 64], key: &[u8; 64]) -> bool {
    let mut point = vec![4u8];
    point.extend_from_slice(key);
    let check = || {
        let point = Owned::data(&point)?;
        let body = Owned::data(body)?;
        let signature = Owned::data(&der_signature(signature))?;
        // SAFETY: 渡すのは Security.framework の定数と、上で作った有効なものだけ。失敗は空か偽で返る。
        unsafe {
            let names = [kSecAttrKeyType, kSecAttrKeyClass];
            let values = [kSecAttrKeyTypeECSECPrimeRandom, kSecAttrKeyClassPublic];
            let attributes = Owned::new(CFDictionaryCreate(
                std::ptr::null(),
                names.as_ptr(),
                values.as_ptr(),
                2,
                std::ptr::addr_of!(kCFTypeDictionaryKeyCallBacks).cast(),
                std::ptr::addr_of!(kCFTypeDictionaryValueCallBacks).cast(),
            ))?;
            let key = Owned::new(SecKeyCreateWithData(
                point.0,
                attributes.0,
                std::ptr::null_mut(),
            ))?;
            Some(
                SecKeyVerifySignature(
                    key.0,
                    kSecKeyAlgorithmECDSASignatureMessageX962SHA256,
                    body.0,
                    signature.0,
                    std::ptr::null_mut(),
                ) != 0,
            )
        }
    };
    check() == Some(true)
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFDataCreate(allocator: *const c_void, bytes: *const u8, length: isize) -> *const c_void;
    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        count: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> *const c_void;
    fn CFRelease(object: *const c_void);
}

#[link(name = "Security", kind = "framework")]
extern "C" {
    static kSecAttrKeyType: *const c_void;
    static kSecAttrKeyTypeECSECPrimeRandom: *const c_void;
    static kSecAttrKeyClass: *const c_void;
    static kSecAttrKeyClassPublic: *const c_void;
    static kSecKeyAlgorithmECDSASignatureMessageX962SHA256: *const c_void;
    fn SecKeyCreateWithData(
        data: *const c_void,
        attributes: *const c_void,
        error: *mut *const c_void,
    ) -> *const c_void;
    fn SecKeyVerifySignature(
        key: *const c_void,
        algorithm: *const c_void,
        data: *const c_void,
        signature: *const c_void,
        error: *mut *const c_void,
    ) -> u8;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::info::parse_hex;

    /// RFC 6979 の A.2.5(P-256、SHA-256、"sample")。
    const KEY: &str = "60fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb6\
                       7903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299";
    const SIGNATURE: &str = "efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716\
                             f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8";

    #[test]
    fn only_a_genuine_signature_passes() {
        let (Some(key), Some(good)) = (parse_hex::<64>(KEY), parse_hex::<64>(SIGNATURE)) else {
            panic!("試験の値が読めない");
        };
        assert!(signature_is_valid(b"sample", &good, &key));
        assert!(!signature_is_valid(b"Sample", &good, &key));
        for at in [0, 31, 32, 63] {
            let mut bad = good;
            bad[at] ^= 1;
            assert!(!signature_is_valid(b"sample", &bad, &key), "{at}");
        }
        assert!(!signature_is_valid(b"sample", &[0; 64], &key));
        assert!(!signature_is_valid(b"sample", &good, &[0; 64]));
    }

    #[test]
    fn short_numbers_make_valid_der() {
        let mut raw = [0u8; 64];
        raw[31] = 1;
        raw[32] = 0x80;
        let der = der_signature(&raw);
        assert_eq!(&der[..6], &[0x30, 38, 0x02, 1, 1, 0x02]);
        assert_eq!(&der[6..9], &[33, 0, 0x80]);
        assert_eq!(der.len(), 40);
    }
}
