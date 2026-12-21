//! 思考時間(速さと正確さのつまみ、2026-12-03)。
//!
//! 同じモデルのまま、考える量だけを変える。0 = 速い、1 = 標準(既定)、2 = じっくり。
//! 設定画面の値を Mozc が `asteria_engine_set_effort` で渡す。評価では `ASTERIA_ENGINE_EFFORT` で上書きできる。
//! 個々の部品の環境変数(`ASTERIA_ENGINE_REVIEW` など)を付ければ、そちらが優先する。

use std::sync::atomic::{AtomicU8, Ordering};

/// 速い: AI が作る文の本数を絞り(6 → 3)、打ち間違いの直しを絞り、見直しをしない。
pub const FAST: u8 = 0;
/// 標準: 今までどおり。
pub const STANDARD: u8 = 1;
/// じっくり: 打ち間違いの読みを増やし、選んだ文を見直す(文節・カタカナ)。
pub const DEEP: u8 = 2;

static LEVEL: AtomicU8 = AtomicU8::new(STANDARD);

/// 段を変える(範囲の外は端に寄せる)。プロセス全体で 1 つ。
pub fn set(level: u8) {
    LEVEL.store(level.min(DEEP), Ordering::Relaxed);
    sync();
}

/// 今の段(`ASTERIA_ENGINE_EFFORT` を含む)を、段で決まる下の層の値に写す。選ぶ前に呼ぶ。
pub fn sync() {
    asteria_lm::multi_model::GEN_BEAMS_CAP.store(gen_beams_cap(level()), Ordering::Relaxed);
}

/// 段ごとの生成の本数の上限(0 = 上限なし)。生成の本数が Space の待ちの大半を決める
/// (docs/verification/space-latency-20261221.md: 6 本 172 ms / AJIMEE 190、3 本 140 ms / 186)。
pub fn gen_beams_cap(level: u8) -> usize {
    if level == FAST {
        FAST_GEN_BEAMS
    } else {
        0
    }
}

/// 「速い」の生成の本数。
pub const FAST_GEN_BEAMS: usize = 3;

/// 今の段。
pub fn level() -> u8 {
    std::env::var("ASTERIA_ENGINE_EFFORT")
        .ok()
        .and_then(|v| v.parse::<u8>().ok())
        .map_or_else(|| LEVEL.load(Ordering::Relaxed), |l| l.min(DEEP))
}

/// 部品の環境変数が "1" / "0" ならそれに従い、なければ段で決める。
pub fn switch(env: &str, on_at: u8) -> bool {
    match std::env::var(env).as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        _ => level() >= on_at,
    }
}

/// 打ち間違いで AI に比べさせる読みの数と、読みごとの文の数(子音が残らないとき)。
pub fn typo_budget() -> (usize, usize) {
    match level() {
        FAST => (4, 1),
        STANDARD => (crate::typo::MAX_AI, crate::typo::NORMAL_SENTENCES),
        _ => (10, 3),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_caps_generation_beams() {
        assert_eq!(gen_beams_cap(FAST), FAST_GEN_BEAMS);
        assert_eq!(gen_beams_cap(STANDARD), 0);
        assert_eq!(gen_beams_cap(DEEP), 0);
    }
}
