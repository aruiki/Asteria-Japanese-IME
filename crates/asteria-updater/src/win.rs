//! 通信・署名の確認・通知(Windows)。
#![allow(unsafe_code)]

use crate::info::{self, Build, UpdateInfo};
use crate::tasks::escape;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::Security::Cryptography::{
    BCryptDestroyKey, BCryptHash, BCryptImportKeyPair, BCryptVerifySignature,
    BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_P256_ALG_HANDLE, BCRYPT_ECDSA_PUBLIC_P256_MAGIC,
    BCRYPT_FLAGS, BCRYPT_KEY_HANDLE, BCRYPT_SHA256_ALG_HANDLE,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemDirectoryW};
use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppDataLow, SHGetKnownFolderPath, SHQueryUserNotificationState, KF_FLAG_DEFAULT,
    QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

#[cfg(not(feature = "test-source"))]
mod source {
    use super::*;
    use windows::Win32::Networking::WinHttp::{INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_FLAG_SECURE};

    pub const HOST: PCWSTR = w!("github.com");
    pub const PORT: u16 = INTERNET_DEFAULT_HTTPS_PORT;
    pub const FLAGS: WINHTTP_OPEN_REQUEST_FLAGS = WINHTTP_FLAG_SECURE;

    /// 署名を確かめる公開鍵(P-256 の X と Y)。どれか 1 つで確かめられればよい(2 つ目は予備の鍵)。
    /// 1 つ目は公開に使う PC の TPM の中の鍵(2026-12-24 に作った。`sign_update.py public-key` で出る)。
    const PUBLIC_KEYS: &[[u8; 64]] = &[[
        0xc9, 0x7c, 0x9b, 0x05, 0x70, 0x21, 0x15, 0xf5, 0xa5, 0xa9, 0x10, 0x3b, 0x8b, 0x1c, 0xd0,
        0xa9, 0xe3, 0x9c, 0xf9, 0x75, 0xee, 0x24, 0x85, 0x2c, 0x3f, 0x17, 0xf3, 0xe9, 0x62, 0xd7,
        0xf1, 0x64, 0x44, 0x59, 0x37, 0xcf, 0xbe, 0x20, 0xa5, 0x27, 0xe4, 0x3a, 0x53, 0x07, 0xba,
        0x2e, 0xf4, 0xbb, 0x5f, 0xb3, 0xb2, 0x30, 0x04, 0x34, 0xd0, 0xc9, 0x97, 0xe6, 0xc0, 0x02,
        0x62, 0xcc, 0x76, 0xd7,
    ]];

    pub fn keys() -> Vec<[u8; 64]> {
        PUBLIC_KEYS.to_vec()
    }
}

/// 更新の流れを Sandbox で試すとき(Cargo.toml の features)。
#[cfg(feature = "test-source")]
mod source {
    use super::*;

    pub const HOST: PCWSTR = w!("localhost");
    pub const PORT: u16 = 8080;
    pub const FLAGS: WINHTTP_OPEN_REQUEST_FLAGS = WINHTTP_OPEN_REQUEST_FLAGS(0);

    pub fn keys() -> Vec<[u8; 64]> {
        option_env!("ASTERIA_UPDATE_TEST_KEY")
            .and_then(info::parse_hex)
            .into_iter()
            .collect()
    }
}

/// 新しい版の情報。署名して置いたときに知らせ始める(公開とは別)。`update.txt` は v5.13.0〜v5.15.0 の更新役が読み、
/// SYSTEM の権限で入れてしまうので、もう使わない(docs/adr/0105)。
const INFO_PATH: &str = "/aruiki/asteria-downloads/releases/download/update/notice.txt";

/// スタートメニューのショートカットに付いている名前(応援のお願いの通知と同じ)。
const AUMID: &str = "Aruiki.Asteria.Support";
/// 通知の中身。「ダウンロード」は、GitHub の `Asteria-Setup.exe` をブラウザーで直接受け取る。受け取ったものを開くのは利用者。
fn new_version_toast(info: &UpdateInfo) -> String {
    let (version, url, notes) = (
        escape(&info.version),
        escape(&info.url),
        escape(&info.notes),
    );
    format!(
        "<toast activationType='protocol' launch='{notes}'><visual><binding template='ToastGeneric'>\
<text>Asteria日本語入力 v{version} が出ました</text>\
<text>ダウンロードした Asteria-Setup.exe を開くと、今の版の上から入ります。</text>\
</binding></visual><actions>\
<action content='ダウンロード' activationType='protocol' arguments='{url}'/>\
<action content='変わったところ' activationType='protocol' arguments='{notes}'/>\
</actions><audio silent='true'/></toast>"
    )
}

#[derive(Debug)]
pub enum Error {
    /// 通信できない・相手がエラーを返した(HTTP の番号。0 は通信そのものの失敗)。
    Network(u32),
    /// 署名が合わない・形がおかしい・受け取ったものが情報と違う。
    NotGenuine,
    Os(windows::core::Error),
    Io(std::io::Error),
}

impl From<windows::core::Error> for Error {
    fn from(e: windows::core::Error) -> Self {
        Self::Os(e)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// 新しい版の情報を受け取り、署名を確かめてから読む。
pub fn fetch_info() -> Result<UpdateInfo, Error> {
    let file = get(INFO_PATH, info::MAX_INFO_BYTES)?;
    let (body, signature) = info::split_signature(&file).ok_or(Error::NotGenuine)?;
    if !source::keys().iter().any(|k| verify(k, body, &signature)) {
        return Err(Error::NotGenuine);
    }
    info::parse_body(body).ok_or(Error::NotGenuine)
}

struct Http(*mut c_void);

impl Http {
    fn new(handle: *mut c_void) -> Result<Self, Error> {
        if handle.is_null() {
            return Err(Error::Network(0));
        }
        Ok(Self(handle))
    }
}

impl Drop for Http {
    fn drop(&mut self) {
        // SAFETY: WinHTTP が返したハンドルで、ここでだけ閉じる。
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// github.com から https で受け取る。`limit` バイトを超えたら失敗。転送(objects.githubusercontent.com など)は WinHTTP が
/// たどり、https から http へは落とさない(WinHTTP の既定)。
fn get(path: &str, limit: usize) -> Result<Vec<u8>, Error> {
    let net = |_| Error::Network(0);
    // SAFETY: 文字列は呼び出しの間生きている。ハンドルは `Http` が閉じる(宣言と逆の順)。
    unsafe {
        let session = Http::new(WinHttpOpen(
            w!("Asteria-Updater/1.0"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 30_000).map_err(net)?;
        let connect = Http::new(WinHttpConnect(session.0, source::HOST, source::PORT, 0))?;
        let request = Http::new(WinHttpOpenRequest(
            connect.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            source::FLAGS,
        ))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(net)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(net)?;
        let mut status = 0u32;
        let mut len = 4u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(std::ptr::from_mut(&mut status).cast()),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(net)?;
        if status != 200 {
            return Err(Error::Network(status));
        }
        let mut out = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut read,
            )
            .map_err(net)?;
            if read == 0 {
                return Ok(out);
            }
            out.extend_from_slice(&chunk[..read as usize]);
            if out.len() > limit {
                return Err(Error::NotGenuine);
            }
        }
    }
}

pub fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    // SAFETY: 入力も出力もスライスの長さで渡る。
    let status = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) };
    status.is_ok().then_some(out)
}

/// `body` の SHA-256 に対する ECDSA P-256 の署名(r と s)を、公開鍵(X と Y)で確かめる。
pub fn verify(public_key: &[u8; 64], body: &[u8], signature: &[u8; 64]) -> bool {
    let Some(hash) = sha256(body) else {
        return false;
    };
    // BCRYPT_ECCKEY_BLOB: 種類、座標 1 つの長さ、X、Y。
    let mut blob = Vec::with_capacity(72);
    blob.extend_from_slice(&BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes());
    blob.extend_from_slice(&32u32.to_le_bytes());
    blob.extend_from_slice(public_key);
    let mut key = BCRYPT_KEY_HANDLE::default();
    // SAFETY: 鍵のハンドルは取り込みに成功したときだけ使い、ここで閉じる。
    unsafe {
        let imported = BCryptImportKeyPair(
            BCRYPT_ECDSA_P256_ALG_HANDLE,
            None,
            BCRYPT_ECCPUBLIC_BLOB,
            &mut key,
            &blob,
            0,
        );
        if imported.is_err() {
            return false;
        }
        let ok = BCryptVerifySignature(key, None, &hash, signature, BCRYPT_FLAGS(0)).is_ok();
        let _ = BCryptDestroyKey(key);
        ok
    }
}

/// ファイルの版(`mozc_server.exe` など)。
pub fn file_build(path: &Path) -> Option<Build> {
    let name = HSTRING::from(path);
    // SAFETY: 版の情報は `data` の中を指し、`data` より長く使わない。
    unsafe {
        let len = GetFileVersionInfoSizeW(&name, None);
        if len == 0 {
            return None;
        }
        let mut data = vec![0u8; len as usize];
        GetFileVersionInfoW(&name, 0, len, data.as_mut_ptr().cast()).ok()?;
        let mut found: *mut c_void = std::ptr::null_mut();
        let mut size = 0u32;
        let ok = VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut found, &mut size);
        if !ok.as_bool() || (size as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let v = found.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        Some(Build([
            (v.dwFileVersionMS >> 16) as u16,
            v.dwFileVersionMS as u16,
            (v.dwFileVersionLS >> 16) as u16,
            v.dwFileVersionLS as u16,
        ]))
    }
}

/// 利用者ごとの設定と記録の場所(`LocalLow\Asteria`。Mozc の側の `GetUserProfileDirectory` と同じ)。
pub fn profile_dir() -> Option<PathBuf> {
    // SAFETY: 返った文字列は写してから解放する。
    unsafe {
        let raw = SHGetKnownFolderPath(&FOLDERID_LocalAppDataLow, KF_FLAG_DEFAULT, None).ok()?;
        let path = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0.cast()));
        Some(PathBuf::from(path?).join("Asteria"))
    }
}

/// System32。
pub fn system_dir() -> Option<PathBuf> {
    let mut buffer = [0u16; 260];
    // SAFETY: 書き込みはスライスの長さまで。
    let len = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    (1..buffer.len())
        .contains(&len)
        .then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..len])))
}

/// この PC の時刻(タスクの `StartBoundary` の形)。
pub fn local_time() -> String {
    // SAFETY: 値を返すだけの問い合わせ。
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// 「新しい版が出ました」の通知。同じ場所に 1 つだけ残る(次の版の通知で置き換わる)。
pub fn show_new_version_toast(info: &UpdateInfo) -> windows::core::Result<()> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(new_version_toast(info)))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    toast.SetGroup(&HSTRING::from("asteria"))?;
    toast.SetTag(&HSTRING::from("update"))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AUMID))?.Show(&toast)
}

/// 全画面のアプリ(ゲーム・動画・発表)が前にあるか。分からなければ、あるとみなす。
pub fn full_screen() -> bool {
    // SAFETY: 値を返すだけの問い合わせ。
    unsafe { SHQueryUserNotificationState() }.map_or(true, |s| {
        matches!(
            s,
            QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows が通知として読めて、押した先がどれも署名の中の URL であること。
    #[test]
    fn toast_only_opens_the_signed_links() {
        let page = "https://github.com/aruiki/Asteria-Japanese-IME/releases";
        let info = UpdateInfo {
            version: "5.16.0".into(),
            build: Build([5, 16, 6700, 100]),
            url: format!("{page}/download/v5.16.0/Asteria-Setup.exe"),
            notes: format!("{page}/tag/v5.16.0"),
            percent: 100,
        };
        let text = new_version_toast(&info);
        let read = XmlDocument::new().and_then(|x| x.LoadXml(&HSTRING::from(&text)));
        assert!(read.is_ok(), "{read:?}");
        assert!(text.contains(&format!(
            "content='ダウンロード' activationType='protocol' arguments='{}'",
            info.url
        )));
        assert_eq!(text.matches("https://").count(), 3);
        assert_eq!(text.matches(page).count(), 3);
    }

    #[test]
    fn hash_matches_the_published_example() {
        let want = info::parse_hex::<32>(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        );
        assert_eq!(sha256(b"abc"), want);
    }

    /// RFC 6979 A.2.5(P-256、SHA-256、"sample")。
    #[test]
    fn signature_matches_the_published_example() {
        let key = info::parse_hex::<64>(concat!(
            "60fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb6",
            "7903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299"
        ));
        let sig = info::parse_hex::<64>(concat!(
            "efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716",
            "f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8"
        ));
        let (Some(key), Some(mut sig)) = (key, sig) else {
            panic!("例の値が読めない");
        };
        assert!(verify(&key, b"sample", &sig));
        assert!(!verify(&key, b"Sample", &sig));
        sig[63] ^= 1;
        assert!(!verify(&key, b"sample", &sig));
    }

    /// 配る exe の公開鍵が、公開に使う PC の本物の鍵と組になっている。署名した文は更新の情報の形ではないので、
    /// 写しても更新には使えない。
    #[cfg(not(feature = "test-source"))]
    #[test]
    fn accepts_the_real_signing_key() {
        let signature: [u8; 64] = [
            0x1a, 0xc6, 0x37, 0xbb, 0xb3, 0xe6, 0x1b, 0xc9, 0xde, 0xfc, 0x16, 0x41, 0x47, 0x6f,
            0x93, 0x93, 0x55, 0x02, 0xa2, 0x8b, 0x10, 0x5c, 0x9e, 0x3f, 0xf3, 0xc6, 0x9e, 0x44,
            0xba, 0xee, 0xe0, 0xd8, 0x14, 0xe0, 0xc5, 0x21, 0x10, 0xb7, 0xee, 0x7e, 0x7d, 0x6c,
            0xb0, 0xb5, 0xcb, 0x69, 0x78, 0x91, 0x63, 0x76, 0xc8, 0x3c, 0xbf, 0x27, 0x2e, 0xd4,
            0x3d, 0x79, 0x66, 0x04, 0xb5, 0xd6, 0xb9, 0x7d,
        ];
        let accepted = |body: &[u8]| {
            source::keys()
                .iter()
                .any(|key| verify(key, body, &signature))
        };
        assert!(accepted(b"asteria key check\n"));
        assert!(!accepted(b"asteria key check!\n"));
    }

    #[test]
    fn reads_the_version_of_a_windows_file() {
        let system = std::env::var_os("SystemRoot").map(PathBuf::from);
        let build = system.and_then(|s| file_build(&s.join("System32").join("kernel32.dll")));
        assert!(build.is_some_and(|b| b.0[0] >= 6));
        assert_eq!(file_build(Path::new("ない.exe")), None);
    }
}
