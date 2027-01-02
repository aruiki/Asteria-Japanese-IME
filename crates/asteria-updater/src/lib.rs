//! Asteria日本語入力の新しい版を確かめて知らせる(docs/adr/0105)。
//!
//! - [`info`][]: 新しい版の情報の読み取り。署名を確かめてから中身を読む。
//! - [`policy`][]: いつ確かめ、いつ知らせるか。
//! - [`tasks`][]: タスク スケジューラに登録するタスク。
//! - `win`: 通信・署名の確認・通知(Windows だけ)。
//! - `mac`: 通信・署名の確認(Mac だけ。docs/adr/0145)。

pub mod info;
#[cfg(target_os = "macos")]
pub mod mac;
pub mod policy;
pub mod tasks;
#[cfg(windows)]
pub mod win;
