//! いつ確かめ、いつ知らせるか(docs/adr/0105)と、その記録。

use crate::info::Build;

/// 新しい版があるかを確かめに行く間隔。タスクは 1 時間ごとに起きるが、これより短い間は通信しない。
pub const CHECK_INTERVAL_SECONDS: u64 = 20 * 60 * 60;

/// 利用者ごとの記録(`update-state.txt`)。前の版が書いた、知らない行は読み飛ばす。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CheckState {
    /// 最後に確かめに行った時刻(1970 年からの秒)。
    pub last_check: u64,
    /// 通知を出した版。同じ版では 2 回出さない。
    pub told: Option<Build>,
    /// 少しずつ知らせる版で、この PC が引いた数(0〜99)。版ごとに 1 回だけ引く。どこにも送らない。
    pub lot: Option<(Build, u8)>,
}

impl CheckState {
    pub fn parse(text: &str) -> Self {
        let value = |key: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
        };
        Self {
            last_check: value("last_check")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            told: value("told").and_then(Build::parse),
            lot: value("lot").and_then(|v| {
                let (build, drawn) = v.split_once(' ')?;
                Some((
                    Build::parse(build)?,
                    drawn.parse().ok().filter(|n| *n < 100)?,
                ))
            }),
        }
    }

    pub fn to_text(self) -> String {
        let mut out = format!("last_check={}\n", self.last_check);
        if let Some(build) = self.told {
            out.push_str(&format!("told={build}\n"));
        }
        if let Some((build, drawn)) = self.lot {
            out.push_str(&format!("lot={build} {drawn}\n"));
        }
        out
    }

    /// 今の割合(`percent`)で、この PC に `build` を知らせるか。割合が増えたときに外れないよう、引いた数を覚えておく。
    pub fn should_tell(&mut self, build: Build, percent: u8, draw: impl FnOnce() -> u8) -> bool {
        let drawn = match self.lot {
            Some((b, drawn)) if b == build => drawn,
            _ => draw() % 100,
        };
        self.lot = Some((build, drawn));
        drawn < percent && self.told != Some(build)
    }

    /// 確かめに行く時か。時計が戻されていたら確かめる。
    pub fn due(&self, now: u64) -> bool {
        now < self.last_check || now - self.last_check >= CHECK_INTERVAL_SECONDS
    }
}

/// 設定(`update.ini`)で切っていなければ `true`。ファイルがなければ既定のオン。
pub fn enabled(ini: &str) -> bool {
    !ini.lines()
        .filter_map(|l| l.split_once('='))
        .any(|(k, v)| k.trim() == "enabled" && matches!(v.trim(), "false" | "0"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: Build = Build([5, 13, 6620, 100]);
    const NEXT: Build = Build([5, 13, 6621, 100]);

    #[test]
    fn checks_about_once_a_day() {
        let state = CheckState {
            last_check: 1_000_000,
            told: Some(NEW),
            lot: Some((NEW, 42)),
        };
        assert_eq!(CheckState::parse(&state.to_text()), state);
        assert!(!state.due(1_000_000 + 3600));
        assert!(state.due(1_000_000 + CHECK_INTERVAL_SECONDS));
        assert!(state.due(5));
        assert!(CheckState::parse("こわれた").due(1_000_000));
    }

    #[test]
    fn tells_about_each_version_once() {
        let mut state = CheckState::default();
        assert!(state.should_tell(NEW, 100, || 0));
        state.told = Some(NEW);
        assert!(!state.should_tell(NEW, 100, || 0));
        assert!(state.should_tell(NEXT, 100, || 0));
    }

    #[test]
    fn a_few_computers_hear_about_a_new_version_first() {
        let mut state = CheckState::default();
        assert!(!state.should_tell(NEW, 10, || 42));
        // 同じ版では引き直さない。割合が上がれば知らせ、下がらない限り外れない。
        assert!(!state.should_tell(NEW, 42, || 0));
        assert!(state.should_tell(NEW, 43, || 99));
        assert!(state.should_tell(NEW, 100, || 99));
        // 次の版では引き直す。
        assert!(state.should_tell(NEXT, 10, || 109));
        assert_eq!(state.lot, Some((NEXT, 9)));
        // 壊れた記録は、引いていないのと同じ。
        assert_eq!(CheckState::parse("lot=5.13.6620.100 100").lot, None);
        assert_eq!(CheckState::parse("lot=5.13 4").lot, None);
    }

    #[test]
    fn reads_what_the_previous_updater_left() {
        let state = CheckState::parse(
            "last_check=7\npending=5.13.6620.100\nseen=5.12.6613.100\nlot=5.13.6620.100 9\n",
        );
        assert_eq!(state.last_check, 7);
        assert_eq!(state.told, None);
        assert_eq!(state.lot, Some((NEW, 9)));
    }

    #[test]
    fn can_be_turned_off() {
        assert!(enabled(""));
        assert!(enabled("[General]\nenabled=true\n"));
        assert!(!enabled("[General]\r\nenabled=false\r\n"));
        assert!(!enabled("enabled = 0"));
    }
}
