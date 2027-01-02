//! 新しい版の情報(`notice.txt`)の読み取り。
//!
//! ```text
//! asteria-update 2
//! version 5.16.0
//! build 5.16.6700.100
//! url https://github.com/aruiki/Asteria-Japanese-IME/releases/download/v5.16.0/Asteria-Setup.exe
//! notes https://github.com/aruiki/Asteria-Japanese-IME/releases/tag/v5.16.0
//! percent 10
//! change 決まり文句の打ち間違いを、2〜3 か所あっても直します
//! signature <128 桁の 16 進(ECDSA P-256 の r と s)>
//! ```
//!
//! `percent` は、知らせる PC の割合(1〜100)。なければ全部。はじめは少なくして、不具合の報告がないことを見てから 100 にする。
//! `change` は、知らせる窓に出す変更点(1 行に 1 つ、3 つまで)。なくてもよい。v5.22.0 までの版は読み飛ばす。
//! 形 1(`update.txt`)は、v5.13.0〜v5.15.0 の更新役が受け取って入れるためのもの(docs/adr/0105)。
//!
//! 署名は `signature` の行より前の全バイト(最後の改行を含む)の SHA-256 に対するもの。署名を確かめるまで中身を読まない。

/// 1 行目。形を変えるときは数を上げる(古い版は知らない形を無視する)。
const HEADER: &str = "asteria-update 2";
/// Mac の情報(`mac-notice.txt`)の 1 行目。中身の形は同じで、`url` は pkg を指す(docs/adr/0145)。
/// Windows の情報と取り違えないように、1 行目を変える。
const MAC_HEADER: &str = "asteria-mac-update 2";
/// 署名を確かめる公開鍵(P-256 の X と Y)。どれか 1 つで確かめられればよい(2 つ目は予備の鍵)。
/// 1 つ目は公開に使う PC の TPM の中の鍵(2026-12-24 に作った。`sign_update.py public-key` で出る)。
pub const PUBLIC_KEYS: &[[u8; 64]] = &[[
    0xc9, 0x7c, 0x9b, 0x05, 0x70, 0x21, 0x15, 0xf5, 0xa5, 0xa9, 0x10, 0x3b, 0x8b, 0x1c, 0xd0, 0xa9,
    0xe3, 0x9c, 0xf9, 0x75, 0xee, 0x24, 0x85, 0x2c, 0x3f, 0x17, 0xf3, 0xe9, 0x62, 0xd7, 0xf1, 0x64,
    0x44, 0x59, 0x37, 0xcf, 0xbe, 0x20, 0xa5, 0x27, 0xe4, 0x3a, 0x53, 0x07, 0xba, 0x2e, 0xf4, 0xbb,
    0x5f, 0xb3, 0xb2, 0x30, 0x04, 0x34, 0xd0, 0xc9, 0x97, 0xe6, 0xc0, 0x02, 0x62, 0xcc, 0x76, 0xd7,
]];
/// Mac の情報の署名を確かめる公開鍵。Windows とは別の、Mac 版を作っている人の鍵(docs/adr/0145)。
/// `mozc/tools/mac/sign_notice.py new-key` で出る。
pub const MAC_PUBLIC_KEYS: &[[u8; 64]] = &[[
    0x51, 0x03, 0x14, 0xc3, 0xcc, 0xed, 0x2c, 0x93, 0x88, 0xbf, 0x76, 0xfb, 0x1a, 0xaf, 0x0d, 0xa8,
    0x75, 0x70, 0x9e, 0x80, 0xc7, 0x41, 0x68, 0xca, 0x4d, 0x09, 0x52, 0x4a, 0x33, 0x93, 0xa0, 0x25,
    0xc3, 0x10, 0xac, 0x03, 0x68, 0x06, 0x4b, 0x4f, 0xfd, 0x84, 0x69, 0x1f, 0x19, 0x4b, 0x62, 0x88,
    0xc3, 0x04, 0x9d, 0xca, 0x7d, 0xa6, 0x38, 0xf8, 0xe9, 0x8f, 0x41, 0x18, 0xa0, 0xc4, 0x9d, 0xea,
]];
/// 情報のファイルの大きさの上限。これより大きいものは読まない。
pub const MAX_INFO_BYTES: usize = 16 * 1024;
/// Setup と説明を置く場所。署名の中の URL でも、ここ以外なら使わない。
const TRUSTED_PREFIX: &str = "https://github.com/aruiki/";

/// 窓に出す変更点の数と、1 つの長さ(文字数)の上限。
const MAX_CHANGES: usize = 3;
const MAX_CHANGE_CHARS: usize = 40;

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
    /// ブラウザーで開く `Asteria-Setup.exe` のリンク。
    pub url: String,
    pub notes: String,
    /// 知らせる PC の割合(1〜100)。
    pub percent: u8,
    /// 変更点(知らせる窓と設定画面に出す)。
    pub changes: Vec<String>,
}

impl UpdateInfo {
    /// 知らせる窓(`mozc_tool.exe --mode=update_notice`)と設定画面に渡す形。1 行に 1 つ、`名前 値`。
    pub fn to_notice(&self) -> String {
        let mut out = format!(
            "version {}\nbuild {}\nurl {}\nnotes {}\n",
            self.version, self.build, self.url, self.notes
        );
        for change in &self.changes {
            out.push_str(&format!("change {change}\n"));
        }
        out
    }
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
    parse_with(HEADER, body)
}

/// Mac の情報を読む。
pub fn parse_mac_body(body: &[u8]) -> Option<UpdateInfo> {
    parse_with(MAC_HEADER, body).filter(|info| info.url.ends_with(".pkg"))
}

fn parse_with(header: &str, body: &[u8]) -> Option<UpdateInfo> {
    let text = std::str::from_utf8(body).ok()?;
    let mut lines = text.lines();
    if lines.next()? != header {
        return None;
    }
    let (mut version, mut build, mut url, mut notes, mut percent) = (None, None, None, None, None);
    let mut changes = Vec::new();
    for line in lines {
        let (key, value) = line.split_once(' ')?;
        // 同じ項目が 2 回あるものは使わない。
        let fresh = match key {
            "version" => version.replace(value.to_owned()).is_none(),
            "build" => build.replace(Build::parse(value)?).is_none(),
            "url" => url.replace(value.to_owned()).is_none(),
            "notes" => notes.replace(value.to_owned()).is_none(),
            "percent" => {
                let value = value.parse::<u8>().ok()?;
                (1..=100).contains(&value) && percent.replace(value).is_none()
            }
            // 長すぎるものや多すぎるものは出さない。新しい版があることは知らせる。
            "change" => {
                let value = value.trim();
                if changes.len() < MAX_CHANGES
                    && !value.is_empty()
                    && value.chars().count() <= MAX_CHANGE_CHARS
                    && !value.chars().any(char::is_control)
                {
                    changes.push(value.to_owned());
                }
                true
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
        notes: notes?,
        percent: percent.unwrap_or(100),
        changes,
    };
    let version_ok = !info.version.is_empty()
        && info.version.len() <= 20
        && info
            .version
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".-".contains(&b));
    (version_ok && trusted_url(&info.url) && trusted_url(&info.notes)).then_some(info)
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
        edit(
            "asteria-update 2\nversion 5.13.0\nbuild 5.13.6620.100\n\
             url https://github.com/aruiki/Asteria-Japanese-IME/releases/download/v5.13.0/Asteria-Setup.exe\n\
             notes https://github.com/aruiki/Asteria-Japanese-IME/releases/tag/v5.13.0\n",
        )
        .into_bytes()
    }

    #[test]
    fn reads_a_well_formed_body() {
        let info = parse_body(&body(str::to_owned));
        let info = info.as_ref();
        assert_eq!(info.map(|i| i.version.as_str()), Some("5.13.0"));
        assert_eq!(info.map(|i| i.build), Build::parse("5.13.6620.100"));
        assert!(info.is_some_and(|i| i.url.ends_with("/v5.13.0/Asteria-Setup.exe")));
        assert_eq!(info.map(|i| i.percent), Some(100));
        let few = parse_body(&body(|t| format!("{t}percent 10\n")));
        assert_eq!(few.map(|i| i.percent), Some(10));
    }

    #[test]
    fn unknown_items_are_skipped_but_broken_ones_are_refused() {
        assert!(parse_body(&body(|t| format!("{t}later something\n"))).is_some());
        let broken: [fn(&str) -> String; 9] = [
            |t| t.replace("asteria-update 2", "asteria-update 1"),
            |t| t.replace("build 5.13.6620.100\n", ""),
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
    fn mac_and_windows_notices_are_not_mixed_up() {
        let mac = |t: &str| t.replace("asteria-update 2", "asteria-mac-update 2");
        let pkg = |t: &str| mac(t).replace("Asteria-Setup.exe", "Asteria.pkg");
        let info = parse_mac_body(&body(pkg));
        assert!(info.is_some_and(|i| i.url.ends_with("/v5.13.0/Asteria.pkg")));
        assert_eq!(parse_body(&body(pkg)), None);
        assert_eq!(parse_mac_body(&body(str::to_owned)), None);
        assert_eq!(parse_mac_body(&body(mac)), None);
        // Mac は試験版も知らせる。
        let beta = parse_mac_body(&body(|t| {
            pkg(t).replace("version 5.13.0", "version 5.13.0-beta.2")
        }));
        assert_eq!(beta.map(|i| i.version).as_deref(), Some("5.13.0-beta.2"));
    }

    #[test]
    fn mac_notices_have_their_own_keys() {
        assert!(!MAC_PUBLIC_KEYS.is_empty(), "Mac 用の公開鍵がない");
        assert!(MAC_PUBLIC_KEYS.iter().all(|k| !PUBLIC_KEYS.contains(k)));
    }

    #[test]
    fn changes_are_short_and_few() {
        let read = |text: &str| parse_body(&body(|t| format!("{t}{text}"))).map(|i| i.changes);
        let list = |items: &[&str]| Some(items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        assert_eq!(read(""), list(&[]));
        assert_eq!(
            read("change 速くなりました\nchange <b>&\n"),
            list(&["速くなりました", "<b>&"])
        );
        let info = parse_body(&body(|t| format!("{t}change 一\nchange 二\n")));
        assert_eq!(
            info.map(|i| i.to_notice()),
            Some(
                String::from_utf8_lossy(&body(
                    |t| t.replace("asteria-update 2\n", "") + "change 一\nchange 二\n"
                ))
                .into_owned()
            )
        );
        // 4 つ目、空のもの、41 文字のものは出さない。
        assert_eq!(
            read(&format!(
                "change {}\nchange  \nchange 一\nchange 二\nchange 三\nchange 四\n",
                "あ".repeat(41)
            )),
            list(&["一", "二", "三"])
        );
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
