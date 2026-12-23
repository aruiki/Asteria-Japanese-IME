//! いつ入れてよいか(docs/adr/0098 の 3)と、前の結果の記録。

use crate::info::Build;
use std::time::Duration;

/// これだけ触っていなければ、手が空いているとみなす。
pub const IDLE_BEFORE_INSTALL: Duration = Duration::from_secs(3 * 60);
/// 新しい版があるかを確かめに行く間隔。タスクは 1 時間ごとに起きるが、これより短い間は通信しない。
pub const CHECK_INTERVAL_SECONDS: u64 = 20 * 60 * 60;
/// 同じ版で続けて失敗してよい回数。過ぎたらその版は入れない(次の版を待つ)。
pub const MAX_FAILURES: u32 = 3;

/// 今の PC の様子。
#[derive(Debug, Clone, Copy)]
pub struct Situation {
    /// 最後にキーかマウスを触ってからの時間。
    pub idle: Duration,
    /// 全画面のアプリ(ゲーム・動画・発表)が前にある。
    pub full_screen: bool,
    pub on_battery: bool,
    /// 従量制の回線。
    pub metered: bool,
}

impl Situation {
    pub fn may_install(&self) -> bool {
        self.idle >= IDLE_BEFORE_INSTALL && !self.full_screen && !self.on_battery && !self.metered
    }
}

/// SYSTEM の側が残す、前に入れようとした結果(`<インストール先>\update\state.txt`)。設定画面も読む。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastTry {
    pub build: Build,
    /// Setup の終了コード。0 と 3010(再起動を待つ)は成功。
    pub exit_code: i64,
    /// この版で続けて失敗した回数。
    pub failures: u32,
}

impl LastTry {
    pub fn parse(text: &str) -> Option<Self> {
        let value = |key: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
        };
        Some(Self {
            build: Build::parse(value("build")?)?,
            exit_code: value("exit_code")?.parse().ok()?,
            failures: value("failures")?.parse().ok()?,
        })
    }

    pub fn to_text(self) -> String {
        format!(
            "build={}\nexit_code={}\nfailures={}\n",
            self.build, self.exit_code, self.failures
        )
    }

    /// `build` を入れた結果を重ねる。
    pub fn after(previous: Option<Self>, build: Build, exit_code: i64) -> Self {
        let before = previous
            .filter(|p| p.build == build)
            .map_or(0, |p| p.failures);
        let ok = matches!(exit_code, 0 | 3010);
        Self {
            build,
            exit_code,
            failures: if ok { 0 } else { before + 1 },
        }
    }
}

/// 利用者の側が残す記録(`update-state.txt`)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CheckState {
    /// 最後に確かめに行った時刻(1970 年からの秒)。
    pub last_check: u64,
    /// 見つけてまだ入っていない版。手が空くのを待っている。
    pub pending: Option<Build>,
    /// 前に起きたときに入っていた版。上がっていたら「更新しました」を出す。
    pub seen: Option<Build>,
    /// 少しずつ配る版で、この PC が引いた数(0〜99)。版ごとに 1 回だけ引く。どこにも送らない。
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
            pending: value("pending").and_then(Build::parse),
            seen: value("seen").and_then(Build::parse),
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
        for (key, build) in [("pending", self.pending), ("seen", self.seen)] {
            if let Some(b) = build {
                out.push_str(&format!("{key}={b}\n"));
            }
        }
        if let Some((build, drawn)) = self.lot {
            out.push_str(&format!("lot={build} {drawn}\n"));
        }
        out
    }

    /// 今の割合(`percent`)で、この PC に `build` を自動で入れるか。割合が増えたときに外れないよう、引いた数を覚えておく。
    pub fn chosen(&mut self, build: Build, percent: u8, draw: impl FnOnce() -> u8) -> bool {
        let drawn = match self.lot {
            Some((b, drawn)) if b == build => drawn,
            _ => draw() % 100,
        };
        self.lot = Some((build, drawn));
        drawn < percent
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

/// `offered` を入れるべきか。今より新しく、同じ版で続けて失敗していないときだけ。
pub fn wants(installed: Build, offered: Build, last: Option<LastTry>) -> bool {
    offered > installed && !last.is_some_and(|l| l.build == offered && l.failures >= MAX_FAILURES)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: Build = Build([5, 12, 6613, 100]);
    const NEW: Build = Build([5, 13, 6620, 100]);

    #[test]
    fn installs_only_when_nobody_is_disturbed() {
        let free = Situation {
            idle: IDLE_BEFORE_INSTALL,
            full_screen: false,
            on_battery: false,
            metered: false,
        };
        assert!(free.may_install());
        let typing = Situation {
            idle: Duration::from_secs(5),
            ..free
        };
        let gaming = Situation {
            full_screen: true,
            ..free
        };
        let battery = Situation {
            on_battery: true,
            ..free
        };
        let tethered = Situation {
            metered: true,
            ..free
        };
        for busy in [typing, gaming, battery, tethered] {
            assert!(!busy.may_install(), "{busy:?}");
        }
    }

    #[test]
    fn never_goes_back_to_an_older_version() {
        assert!(wants(OLD, NEW, None));
        assert!(!wants(NEW, NEW, None));
        assert!(!wants(NEW, OLD, None));
    }

    #[test]
    fn gives_up_a_version_after_repeated_failures() {
        let mut last = None;
        for _ in 0..MAX_FAILURES {
            assert!(wants(OLD, NEW, last));
            last = Some(LastTry::after(last, NEW, 1603));
        }
        assert!(!wants(OLD, NEW, last));
        // 次の版は試す。
        let next = Build([5, 13, 6621, 100]);
        assert!(wants(OLD, next, last));
        assert_eq!(LastTry::after(last, next, 1603).failures, 1);
        assert_eq!(LastTry::after(last, NEW, 3010).failures, 0);
    }

    #[test]
    fn checks_about_once_a_day() {
        let state = CheckState {
            last_check: 1_000_000,
            pending: Some(NEW),
            seen: Some(OLD),
            lot: Some((NEW, 42)),
        };
        assert_eq!(CheckState::parse(&state.to_text()), state);
        assert!(!state.due(1_000_000 + 3600));
        assert!(state.due(1_000_000 + CHECK_INTERVAL_SECONDS));
        assert!(state.due(5));
        assert!(CheckState::parse("こわれた").due(1_000_000));
    }

    #[test]
    fn a_few_computers_get_a_new_version_first() {
        let mut state = CheckState::default();
        assert!(!state.chosen(NEW, 10, || 42));
        // 同じ版では引き直さない。割合が上がれば入り、下がらない限り外れない。
        assert!(!state.chosen(NEW, 42, || 0));
        assert!(state.chosen(NEW, 43, || 99));
        assert!(state.chosen(NEW, 100, || 99));
        // 次の版では引き直す。
        let next = Build([5, 13, 6621, 100]);
        assert!(state.chosen(next, 10, || 109));
        assert_eq!(state.lot, Some((next, 9)));
        // 壊れた記録は、引いていないのと同じ。
        assert_eq!(CheckState::parse("lot=5.13.6620.100 100").lot, None);
        assert_eq!(CheckState::parse("lot=5.13 4").lot, None);
    }

    #[test]
    fn can_be_turned_off() {
        assert!(enabled(""));
        assert!(enabled("[General]\nenabled=true\n"));
        assert!(!enabled("[General]\r\nenabled=false\r\n"));
        assert!(!enabled("enabled = 0"));
    }

    #[test]
    fn last_try_survives_writing_and_reading() {
        let last = LastTry::after(None, NEW, -2_147_024_894);
        assert_eq!(LastTry::parse(&last.to_text()), Some(last));
        assert_eq!(
            LastTry::parse("build=5.13\nexit_code=0\nfailures=0\n"),
            None
        );
        assert_eq!(LastTry::parse(""), None);
    }
}
