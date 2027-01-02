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
    let text = std::str::from_utf8(body).ok()?;
    let mut lines = text.lines();
    if lines.next()? != HEADER {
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
            .all(|b| b.is_ascii_digit() || b == b'.');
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
