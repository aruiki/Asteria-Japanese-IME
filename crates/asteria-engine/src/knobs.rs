//! 評価と調査のための環境変数の読み方を 1 か所にまとめたもの。製品では、どれも設定しない。
//!
//! 値の変数(差・件数)は、使うたびに読む。1 回の変換で数回なので、待ちには効かない。
//! 出力の変数([`trace`]・[`timing`])は内側のループからも見るので、最初の 1 回だけ読む。

use std::str::FromStr;
use std::sync::OnceLock;

/// 数の変数。ないか、読めなければ `default`。
pub(crate) fn number<T: FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// 0 以上の差の変数。ないか、読めないか、負か、有限でなければ `default`。
pub(crate) fn margin(name: &str, default: f32) -> f32 {
    let v = number(name, default);
    if v.is_finite() && v >= 0.0 {
        v
    } else {
        default
    }
}

/// 変数が `0` か(部品を切る)。
pub(crate) fn is_off(name: &str) -> bool {
    std::env::var(name).as_deref() == Ok("0")
}

/// 直しと見直しの点数を標準エラーに出すか(`ASTERIA_ENGINE_TYPO_DEBUG`)。
pub(crate) fn trace() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("ASTERIA_ENGINE_TYPO_DEBUG").is_some())
}

/// 段ごとの時間を標準エラーに出すか(`ASTERIA_ENGINE_TIME`)。
pub(crate) fn timing() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("ASTERIA_ENGINE_TIME").is_some())
}

/// 1 番目の文を残した・変えた理由を標準エラーに出すか(`ASTERIA_ENGINE_KEEP_DEBUG`)。
pub(crate) fn trace_keep() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("ASTERIA_ENGINE_KEEP_DEBUG").is_some())
}
