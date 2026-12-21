//! 思考時間(速さと正確さのつまみ、2026-12-03)。
//!
//! 同じモデルのまま、考える量だけを変える。0 = 速い、1 = 標準(既定)、2 = じっくり。
//! 設定画面の値を Mozc が `asteria_engine_set_effort` で渡す。評価では `ASTERIA_ENGINE_EFFORT` で上書きできる。
//! 個々の部品の環境変数(`ASTERIA_ENGINE_REVIEW` など)を付ければ、そちらが優先する。

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// 速い: AI が作る文の本数を絞り(6 → 3)、打ち間違いの直しを絞り、見直しをしない。
pub const FAST: u8 = 0;
/// 標準: 今までどおり。
pub const STANDARD: u8 = 1;
/// じっくり: 打ち間違いの読みを増やし、選んだ文を見直す(文節・カタカナ)。
pub const DEEP: u8 = 2;

static LEVEL: AtomicU8 = AtomicU8::new(STANDARD);
/// 思考時間の目盛り(1〜8)。0 = 目盛りを使わず段(LEVEL)だけで決める。
static PRESET: AtomicU8 = AtomicU8::new(0);

/// 打ち間違いを直すか(設定画面の「打ち間違いを補正する」。既定はオン)。
static TYPO: AtomicBool = AtomicBool::new(true);

/// 打ち間違いの直しを入れる・切る。プロセス全体で 1 つ。
pub fn set_typo(on: bool) {
    TYPO.store(on, Ordering::Relaxed);
}

/// 打ち間違いを直すか。
pub fn typo_on() -> bool {
    TYPO.load(Ordering::Relaxed)
}

/// 目盛りの数(設定画面の「思考時間」の 1〜8)。
pub const PRESETS: u8 = 8;

/// 段を変える(範囲の外は端に寄せる)。プロセス全体で 1 つ。
pub fn set(level: u8) {
    PRESET.store(0, Ordering::Relaxed);
    LEVEL.store(level.min(DEEP), Ordering::Relaxed);
    sync();
}

/// 思考時間の目盛り(1〜8)を選ぶ。目盛りが、考える量(段)と AI が作る文の本数の両方を決める
/// (2026-12-21 の利用者の指示「思考時間と本数のどちらも変えたおすすめを 8 段階」)。
///
/// | 目盛り | 段 | 本数 |
/// | --- | --- | --- |
/// | 1〜3 | 速い | 1〜3 本 |
/// | 4〜5 | 標準 | 4〜5 本 |
/// | 6 | 標準 | 品質の本数(Standard 6、High・Unreal 8。今までの標準) |
/// | 7 | じっくり | 品質の本数(今までのじっくり) |
/// | 8 | じっくり | 8 本 |
pub fn set_preset(preset: u8) {
    let preset = preset.clamp(1, PRESETS);
    LEVEL.store(preset_level(preset), Ordering::Relaxed);
    PRESET.store(preset, Ordering::Relaxed);
    sync();
}

/// 目盛りの段。
pub fn preset_level(preset: u8) -> u8 {
    match preset {
        0..=3 => FAST,
        4..=6 => STANDARD,
        _ => DEEP,
    }
}

/// 目盛りの本数の (上限, 下限)。0 は「決めない」(品質の本数のまま)。
pub fn preset_beams(preset: u8) -> (usize, usize) {
    match preset {
        1..=5 => (usize::from(preset), 0),
        8 => (0, 8),
        _ => (0, 0),
    }
}

/// 今の段(`ASTERIA_ENGINE_EFFORT` を含む)を、段で決まる下の層の値に写す。選ぶ前に呼ぶ。
pub fn sync() {
    let preset = PRESET.load(Ordering::Relaxed);
    let (cap, floor) = if preset > 0 && std::env::var_os("ASTERIA_ENGINE_EFFORT").is_none() {
        preset_beams(preset)
    } else {
        (gen_beams_cap(level()), 0)
    };
    asteria_lm::multi_model::GEN_BEAMS_CAP.store(cap, Ordering::Relaxed);
    asteria_lm::multi_model::GEN_BEAMS_FLOOR.store(floor, Ordering::Relaxed);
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
    fn presets_raise_both_effort_and_beams() {
        let levels: Vec<u8> = (1..=PRESETS).map(preset_level).collect();
        assert_eq!(
            levels,
            [FAST, FAST, FAST, STANDARD, STANDARD, STANDARD, DEEP, DEEP]
        );
        let beams: Vec<(usize, usize)> = (1..=PRESETS).map(preset_beams).collect();
        assert_eq!(
            beams,
            [
                (1, 0),
                (2, 0),
                (3, 0),
                (4, 0),
                (5, 0),
                (0, 0),
                (0, 0),
                (0, 8)
            ]
        );
    }

    #[test]
    fn fast_caps_generation_beams() {
        assert_eq!(gen_beams_cap(FAST), FAST_GEN_BEAMS);
        assert_eq!(gen_beams_cap(STANDARD), 0);
        assert_eq!(gen_beams_cap(DEEP), 0);
    }
}
