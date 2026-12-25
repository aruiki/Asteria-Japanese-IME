//! 新しい版があるかを確かめて知らせる小さなプログラム(docs/adr/0105)。受け取りも、入れることもしない。
//!
//! - `--check`: タスクが 1 時間ごとに起こす。通信は 1 日 1 回。新しい版があれば、版ごとに 1 回だけ通知する。
//! - `--check --now`: 設定画面の「確かめる」。通知は出さず、終了コードで返す(設定画面が窓で知らせる)。
//! - `--register`・`--unregister`: インストーラーがタスクを登録・削除する。
//!
//! 終了コード: 0 = 新しい版はない、10 = 新しい版がある、11 = 全画面のアプリが前にあるので後で見る、12 = 設定で切ってある、
//! 1 = 失敗(通信・署名など)。
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let code = match args.as_slice() {
        ["--check"] => app::check(false),
        ["--check", "--now"] => app::check(true),
        ["--register"] => app::register(),
        ["--unregister"] => app::unregister(),
        _ => 1,
    };
    std::process::ExitCode::from(code)
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod app {
    use asteria_updater::policy::{enabled, CheckState};
    use asteria_updater::{tasks, win};
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    const NOTHING_NEW: u8 = 0;
    const FAILED: u8 = 1;
    const FOUND: u8 = 10;
    const WAITING: u8 = 11;
    const TURNED_OFF: u8 = 12;

    /// v5.13.0〜v5.15.0 の更新役が、受け取ったものと自分の写しを置いていたフォルダー(インストール先の下)。
    const OLD_WORK: &str = "update";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn install_dir() -> Option<PathBuf> {
        let exe = std::env::current_exe().ok()?;
        exe.parent().map(Path::to_path_buf)
    }

    fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }

    /// 0〜99 のでたらめな数。標準ライブラリのハッシュの種(プロセスごとに OS の乱数で決まる)を使う。
    fn draw() -> u8 {
        let seed = RandomState::new().build_hasher().finish();
        (seed % 100) as u8
    }

    pub fn check(by_hand: bool) -> u8 {
        let (Some(dir), Some(profile)) = (install_dir(), win::profile_dir()) else {
            return FAILED;
        };
        let Some(have) = win::file_build(&dir.join("mozc_server.exe")) else {
            return FAILED;
        };
        let read = |name: &str| std::fs::read_to_string(profile.join(name)).unwrap_or_default();
        let mut state = CheckState::parse(&read("update-state.txt"));
        if !by_hand {
            if !enabled(&read("update.ini")) {
                return TURNED_OFF;
            }
            if !state.due(now()) {
                return NOTHING_NEW;
            }
            // ゲームや発表の間は、通知を出さず、確かめに行くのも次の回にする。
            if win::full_screen() {
                return WAITING;
            }
        }
        // 受け取れなかったときも時刻は残す(つながらない PC で 1 時間ごとに試し続けない)。
        state.last_check = now();
        let code = match win::fetch_info() {
            Err(_) => FAILED,
            Ok(info) if info.build <= have => NOTHING_NEW,
            Ok(info) => {
                // 自分で確かめたときは、くじに関係なく教える。
                if !by_hand
                    && state.should_tell(info.build, info.percent, draw)
                    && win::show_new_version_toast(&info).is_ok()
                {
                    state.told = Some(info.build);
                }
                FOUND
            }
        };
        let _ = std::fs::write(profile.join("update-state.txt"), state.to_text());
        code
    }

    pub fn register() -> u8 {
        let (Some(dir), Ok(exe)) = (install_dir(), std::env::current_exe()) else {
            return FAILED;
        };
        forget_old_updater(&dir);
        let xml = tasks::check_xml(&exe.to_string_lossy(), &win::local_time());
        let utf16: Vec<u8> = std::iter::once(0xFEFFu16)
            .chain(xml.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        let file = dir.join("update-task.xml");
        let made = std::fs::write(&file, utf16).is_ok()
            && schtasks(&["/create", "/f", "/tn", tasks::CHECK, "/xml"], Some(&file));
        let _ = std::fs::remove_file(&file);
        if made {
            0
        } else {
            FAILED
        }
    }

    pub fn unregister() -> u8 {
        schtasks(&["/delete", "/f", "/tn", tasks::CHECK], None);
        if let Some(dir) = install_dir() {
            forget_old_updater(&dir);
        }
        0
    }

    /// v5.13.0〜v5.15.0 の、SYSTEM の権限で入れるタスクと、その置き場を消す。
    fn forget_old_updater(dir: &Path) {
        schtasks(&["/delete", "/f", "/tn", tasks::OLD_INSTALL], None);
        let _ = std::fs::remove_dir_all(dir.join(OLD_WORK));
    }

    /// System32 の schtasks.exe。名前だけで探すと、別の場所の同じ名前の exe を動かしてしまうことがある。
    fn schtasks(args: &[&str], file: Option<&Path>) -> bool {
        let tool = win::system_dir()
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32"))
            .join("schtasks.exe");
        Command::new(tool)
            .args(args)
            .args(file)
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|s| s.success())
    }
}
