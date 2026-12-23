//! 新しい版の情報(`update.txt`)の読み取り。
//!
//! ```text
//! asteria-update 1
//! version 5.13.0
//! build 5.13.6620.100
//! url https://github.com/aruiki/Asteria-Japanese-IME/releases/download/v5.13.0/Asteria-Setup.exe
//! size 1601536
//! sha256 <64 桁の 16 進>
//! notes https://github.com/aruiki/Asteria-Japanese-IME/releases/tag/v5.13.0
//! percent 10
//! signature <128 桁の 16 進(ECDSA P-256 の r と s)>
//! ```
//!
//! `percent` は、自動で入れる PC の割合(1〜100)。なければ全部。配り始めは少なくして、不具合の報告がないことを見てから
//! 100 にする(docs/adr/0098 の 5)。
//!
//! 署名は `signature` の行より前の全バイト(最後の改行を含む)の SHA-256 に対するもの。署名を確かめるまで中身を読まない。

/// 1 行目。形を変えるときは数を上げる(古い版は知らない形を無視する)。
const HEADER: &str = "asteria-update 1";
/// 情報のファイルの大きさの上限。これより大きいものは読まない。
pub const MAX_INFO_BYTES: usize = 16 * 1024;
/// Setup の大きさの上限(今は約 1.6 MB。MSI は Setup が自分で受け取る)。
pub const MAX_SETUP_BYTES: u64 = 100 * 1024 * 1024;
/// Setup と説明を置く場所。署名の中の URL でも、ここ以外なら使わない。
const TRUSTED_PREFIX: &str = "https://github.com/aruiki/";

/// 4 つの数の版(5.13.6620.100)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Build(pub [u16; 4]);

impl Build {
    pub fn parse(text: &str) -> Option<Self> {
        let mut out = [0u16; 4];
        let mut parts = text.split('.');
        for slot in &mut out {
            let part = parts.next()?;
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            *slot = part.parse().ok()?;
        }
        parts.next().is_none().then_some(Self(out))
    }
}

impl std::fmt::Display for Build {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b, c, d] = self.0;
        write!(f, "{a}.{b}.{c}.{d}")
    }
}

/// 新しい版の情報。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    /// 利用者に見せる版(5.13.0)。
    pub version: String,
    /// 入っている `mozc_server.exe` の版と比べる数。
    pub build: Build,
    pub url: String,
    pub size: u64,
    pub sha256: [u8; 32],
    pub notes: String,
    /// 自動で入れる PC の割合(1〜100)。
    pub percent: u8,
}

/// ファイルを、署名の対象と署名に分ける。
pub fn split_signature(file: &[u8]) -> Option<(&[u8], [u8; 64])> {
    if file.len() > MAX_INFO_BYTES {
        return None;
    }
    const KEY: &[u8] = b"\nsignature ";
    let at = file.windows(KEY.len()).rposition(|w| w == KEY)?;
    let body = &file[..=at];
    let hex = std::str::from_utf8(&file[at + KEY.len()..]).ok()?;
    Some((body, parse_hex(hex.trim_end_matches(['\r', '\n']))?))
}

/// 署名を確かめた後の本文を読む。知らない形・足りない項目・決めた場所以外の URL なら `None`。
pub fn parse_body(body: &[u8]) -> Option<UpdateInfo> {
    let text = std::str::from_utf8(body).ok()?;
    let mut lines = text.lines();
    if lines.next()? != HEADER {
        return None;
    }
    let (mut version, mut build, mut url, mut size, mut sha256, mut notes, mut percent) =
        (None, None, None, None, None, None, None);
    for line in lines {
        let (key, value) = line.split_once(' ')?;
        // 同じ項目が 2 回あるものは使わない。
        let fresh = match key {
            "version" => version.replace(value.to_owned()).is_none(),
            "build" => build.replace(Build::parse(value)?).is_none(),
            "url" => url.replace(value.to_owned()).is_none(),
            "size" => size.replace(value.parse::<u64>().ok()?).is_none(),
            "sha256" => sha256.replace(parse_hex::<32>(value)?).is_none(),
            "notes" => notes.replace(value.to_owned()).is_none(),
            "percent" => {
                let value = value.parse::<u8>().ok()?;
                (1..=100).contains(&value) && percent.replace(value).is_none()
            }
            // 後の版で足す項目は読み飛ばす。
            _ => true,
        };
        if !fresh {
            return None;
        }
    }
    let info = UpdateInfo {
        version: version?,
        build: build?,
        url: url?,
        size: size?,
        sha256: sha256?,
        notes: notes?,
        percent: percent.unwrap_or(100),
    };
    let version_ok = !info.version.is_empty()
        && info.version.len() <= 20
        && info
            .version
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'.');
    (version_ok
        && trusted_url(&info.url)
        && trusted_url(&info.notes)
        && (1..=MAX_SETUP_BYTES).contains(&info.size))
    .then_some(info)
}

fn trusted_url(url: &str) -> bool {
    url.starts_with(TRUSTED_PREFIX)
        && url
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~:/".contains(&b))
        && !url.contains("/..")
}

/// ちょうど `N` バイト分の 16 進。
pub fn parse_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let raw = text.as_bytes();
    if raw.len() != N * 2 {
        return None;
    }
    let digit = |b: u8| (b as char).to_digit(16);
    let mut out = [0u8; N];
    for (slot, pair) in out.iter_mut().zip(raw.chunks_exact(2)) {
        *slot = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(edit: impl Fn(&str) -> String) -> Vec<u8> {
        let sha = "ab".repeat(32);
        edit(&format!(
            "asteria-update 1\nversion 5.13.0\nbuild 5.13.6620.100\n\
             url https://github.com/aruiki/Asteria-Japanese-IME/releases/download/v5.13.0/Asteria-Setup.exe\n\
             size 1601536\nsha256 {sha}\n\
             notes https://github.com/aruiki/Asteria-Japanese-IME/releases/tag/v5.13.0\n"
        ))
        .into_bytes()
    }

    #[test]
    fn reads_a_well_formed_body() {
        let info = parse_body(&body(str::to_owned));
        let info = info.as_ref();
        assert_eq!(info.map(|i| i.version.as_str()), Some("5.13.0"));
        assert_eq!(info.map(|i| i.build), Build::parse("5.13.6620.100"));
        assert_eq!(info.map(|i| i.size), Some(1_601_536));
        assert_eq!(info.map(|i| i.sha256), Some([0xab; 32]));
        assert_eq!(info.map(|i| i.percent), Some(100));
        let few = parse_body(&body(|t| format!("{t}percent 10\n")));
        assert_eq!(few.map(|i| i.percent), Some(10));
    }

    #[test]
    fn unknown_items_are_skipped_but_broken_ones_are_refused() {
        assert!(parse_body(&body(|t| format!("{t}later something\n"))).is_some());
        let broken: [fn(&str) -> String; 12] = [
            |t| t.replace("asteria-update 1", "asteria-update 2"),
            |t| t.replace("size 1601536\n", ""),
            |t| t.replace("size 1601536", "size 0"),
            |t| t.replace("size 1601536", "size 999999999999"),
            |t| t.replace("sha256 ab", "sha256 "),
            |t| t.replace("url https://github.com/aruiki/", "url https://example.com/"),
            |t| t.replace("url https://", "url http://"),
            |t| t.replace("releases/download", "releases/../download"),
            |t| format!("{t}version 9.9.9\n"),
            |t| format!("{t}percent 0\n"),
            |t| format!("{t}percent 101\n"),
            |t| format!("{t}percent 10\npercent 100\n"),
        ];
        for (i, edit) in broken.iter().enumerate() {
            assert_eq!(parse_body(&body(edit)), None, "{i} 番目");
        }
    }

    #[test]
    fn signature_covers_everything_before_its_line() {
        let mut file = body(str::to_owned);
        let signed = file.clone();
        file.extend_from_slice(format!("signature {}\n", "0f".repeat(64)).as_bytes());
        assert_eq!(split_signature(&file), Some((&signed[..], [0x0f; 64])));
        // 署名の後ろに足したものは受け付けない。
        file.extend_from_slice(b"version 9.9.9\n");
        assert_eq!(split_signature(&file), None);
        assert_eq!(split_signature(&signed), None);
        assert_eq!(split_signature(&vec![b'a'; MAX_INFO_BYTES + 1]), None);
    }

    #[test]
    fn builds_are_compared_as_numbers() {
        let b = |t: &str| Build::parse(t);
        assert!(b("5.13.6620.100") > b("5.12.6613.100"));
        assert!(b("5.9.1.0") < b("5.10.0.0"));
        for bad in [
            "5.13.0",
            "5.13.0.0.0",
            "5.x.0.0",
            "5..0.0",
            "5.13.70000.0",
            "+5.1.1.1",
        ] {
            assert_eq!(b(bad), None, "{bad}");
        }
    }
}
