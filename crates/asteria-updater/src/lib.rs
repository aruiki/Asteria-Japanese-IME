//! Asteria日本語入力の新しい版を確かめて入れる(docs/adr/0098)。
//!
//! - [`info`][]: 新しい版の情報の読み取り。署名を確かめてから中身を読む。
//! - [`policy`][]: いつ入れてよいか、前の結果。
//! - [`tasks`][]: タスク スケジューラに登録する 2 つのタスク。
//! - `win`: 通信・署名の確認・PC の様子(Windows だけ)。

pub mod info;
pub mod policy;
pub mod tasks;
#[cfg(windows)]
pub mod win;
