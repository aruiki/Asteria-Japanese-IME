//! 切り替えなし入力(半角/全角を押さずに、日本語と英語を打つ)の見分け。docs/adr/0115。

pub mod english;
pub mod kana;
pub mod place;
pub mod split;

pub use english::EnglishTable;
pub use kana::KanaTyped;
pub use place::{place, Place};
pub use split::{Before, Lang, Piece, Split, Splitter, Weights};

#[cfg(test)]
mod tests;
