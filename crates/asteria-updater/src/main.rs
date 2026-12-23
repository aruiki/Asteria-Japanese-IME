//! 新しい版を確かめて入れる小さなプログラム(docs/adr/0098)。
//!
//! - `--check`: 利用者の権限。タスクが 1 時間ごとに起こす。通信は 1 日 1 回。
//! - `--check --now`: 設定画面の「今すぐ確かめる」。手が空くのを待たない。
//! - `--install`: SYSTEM の権限。`--check` がタスクで起こす。引数で受け取るものはない。
//! - `--register`・`--unregister`: インストーラーがタスクを登録・削除する。
//!
//! 終了コード: 0 = 新しい版はない、10 = 見つけて入れ始めた、11 = 見つけたが手が空くのを待つ、12 = 設定で切ってある、
//! 13 = 新しい版はあるが、続けて失敗したのでもう自動では入れない、1 = 失敗(通信・署名など)。
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let code = match args.as_slice() {
        ["--check"] => app::check(false),
        ["--check", "--now"] => app::check(true),
        ["--install"] => app::install_from_copy(),
        ["--install-from-copy"] => app::install(),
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
    use asteria_updater::info::{Build, UpdateInfo};
    use asteria_updater::policy::{enabled, wants, CheckState, LastTry};
    use asteria_updater::{tasks, win};
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    const NOTHING_NEW: u8 = 0;
    const FAILED: u8 = 1;
    const STARTED: u8 = 10;
    const WAITING: u8 = 11;
    const TURNED_OFF: u8 = 12;
    const GAVE_UP: u8 = 13;

    /// 受け取ったもの・記録を置く、インストール先の下のフォルダー(管理者だけが書ける)。
    const WORK: &str = "update";
    /// Setup が入れ替えている間も動き続けられるように、`WORK` に写した自分の名前。
    const COPY: &str = "asteria_updater_run.exe";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn exe() -> Option<PathBuf> {
        std::env::current_exe().ok()
    }

    /// インストール先。`WORK` に写した自分から呼ばれても同じ場所を返す。
    fn install_dir() -> Option<PathBuf> {
        let exe = exe()?;
        let dir = exe.parent()?;
        if exe.file_name()? == COPY {
            return dir.parent().map(Path::to_path_buf);
        }
        Some(dir.to_path_buf())
    }

    fn installed(dir: &Path) -> Option<Build> {
        win::file_build(&dir.join("mozc_server.exe"))
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap_or_default()
    }

    fn last_try(dir: &Path) -> Option<LastTry> {
        LastTry::parse(&read(&dir.join(WORK).join("state.txt")))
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
        let Some(have) = installed(&dir) else {
            return FAILED;
        };
        let state_path = profile.join("update-state.txt");
        let mut state = CheckState::parse(&read(&state_path));
        let last = last_try(&dir);

        // 前に起きた後で版が上がっていて、それが自動の更新なら、変換サーバーを立ち上げておき(次に打つときに AI の
        // 読み込みを待たせない。ログオンのときと同じ呼び方)、終わったことを 1 回だけ知らせる。
        let updated = state.seen.is_some_and(|s| s < have);
        if updated && last.is_some_and(|l| l.build == have) {
            let _ = Command::new(dir.join("mozc_broker.exe"))
                .arg("--mode=prelaunch_processes")
                .spawn();
            let _ = win::show_updated_toast();
        }
        if state.seen != Some(have) {
            state.seen = Some(have);
            state.pending = state.pending.filter(|p| *p > have);
            let _ = std::fs::write(&state_path, state.to_text());
        }

        if !by_hand && !enabled(&read(&profile.join("update.ini"))) {
            return TURNED_OFF;
        }
        let mut newer = false;
        if by_hand || state.due(now()) {
            // 受け取れなかったときも時刻は残す(つながらない PC で 1 時間ごとに試し続けない)。
            state.last_check = now();
            let found = win::fetch_info();
            if let Ok(info) = &found {
                newer = info.build > have;
                // 少しずつ配っている間は、くじに外れた PC は次の日に見直す。自分で確かめたときは入れる。
                let mine = by_hand || state.chosen(info.build, info.percent, draw);
                state.pending = (mine && wants(have, info.build, last)).then_some(info.build);
            }
            let _ = std::fs::write(&state_path, state.to_text());
            if found.is_err() {
                return FAILED;
            }
        }
        if !state.pending.is_some_and(|p| wants(have, p, last)) {
            // 自分で確かめた人に「最新です」と言わない。
            return if by_hand && newer {
                GAVE_UP
            } else {
                NOTHING_NEW
            };
        }
        if !by_hand && !win::situation().may_install() {
            return WAITING;
        }
        if schtasks(&["/run", "/tn", tasks::INSTALL]) {
            STARTED
        } else {
            FAILED
        }
    }

    /// 自分を `WORK` に写し、そちらを起こして終わる。インストール先の exe は Setup が入れ替えるので、動かしたままにしない。
    pub fn install_from_copy() -> u8 {
        let (Some(dir), Some(exe)) = (install_dir(), exe()) else {
            return FAILED;
        };
        let work = dir.join(WORK);
        let copy = work.join(COPY);
        let started = std::fs::create_dir_all(&work)
            .and_then(|()| std::fs::copy(&exe, &copy))
            .and_then(|_| {
                Command::new(&copy)
                    .arg("--install-from-copy")
                    .current_dir(&work)
                    .spawn()
            });
        if started.is_ok() {
            STARTED
        } else {
            FAILED
        }
    }

    pub fn install() -> u8 {
        let Some(dir) = install_dir() else {
            return FAILED;
        };
        let Some(have) = installed(&dir) else {
            return FAILED;
        };
        let last = last_try(&dir);
        // 起こした側の言うことは使わず、自分で受け取り直して確かめる。
        let Ok(info) = win::fetch_info() else {
            return FAILED;
        };
        if !wants(have, info.build, last) {
            return NOTHING_NEW;
        }
        let code = run_setup(&dir, &info).unwrap_or(-1);
        // Setup が「できた」と言っても、版が上がっていなければ失敗とする。
        let code = match code {
            0 | 3010 if installed(&dir) != Some(info.build) => -2,
            c => c,
        };
        let state = LastTry::after(last, info.build, code);
        let _ = std::fs::write(dir.join(WORK).join("state.txt"), state.to_text());
        // 新しい版の `--check` が「更新しました」を出す。
        schtasks(&["/run", "/tn", tasks::CHECK]);
        STARTED
    }

    fn run_setup(dir: &Path, info: &UpdateInfo) -> Option<i64> {
        let work = dir.join(WORK);
        let setup = work.join("Asteria-Setup.exe");
        let data = win::fetch_setup(info).ok()?;
        std::fs::write(&setup, data).ok()?;
        let status = Command::new(&setup)
            .args(["/quiet", "/norestart", "/log"])
            .arg(work.join("setup.log"))
            .current_dir(&work)
            .status();
        let _ = std::fs::remove_file(&setup);
        status.ok()?.code().map(i64::from)
    }

    pub fn register() -> u8 {
        let (Some(dir), Some(exe)) = (install_dir(), exe()) else {
            return FAILED;
        };
        let work = dir.join(WORK);
        if std::fs::create_dir_all(&work).is_err() {
            return FAILED;
        }
        let exe = exe.to_string_lossy();
        let all = [
            (tasks::CHECK, tasks::check_xml(&exe, &win::local_time())),
            (tasks::INSTALL, tasks::install_xml(&exe)),
        ];
        let ok = all.iter().all(|(name, xml)| {
            let file = work.join("task.xml");
            let utf16: Vec<u8> = std::iter::once(0xFEFFu16)
                .chain(xml.encode_utf16())
                .flat_map(u16::to_le_bytes)
                .collect();
            let made = std::fs::write(&file, utf16).is_ok()
                && Command::new(system_tool("schtasks.exe"))
                    .args(["/create", "/f", "/tn", name, "/xml"])
                    .arg(&file)
                    .creation_flags(CREATE_NO_WINDOW)
                    .status()
                    .is_ok_and(|s| s.success());
            let _ = std::fs::remove_file(&file);
            made
        });
        if ok {
            0
        } else {
            FAILED
        }
    }

    pub fn unregister() -> u8 {
        for name in [tasks::CHECK, tasks::INSTALL] {
            schtasks(&["/delete", "/f", "/tn", name]);
        }
        if let Some(dir) = install_dir() {
            let _ = std::fs::remove_dir_all(dir.join(WORK));
        }
        0
    }

    fn schtasks(args: &[&str]) -> bool {
        Command::new(system_tool("schtasks.exe"))
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|s| s.success())
    }

    /// System32 の道具。名前だけで探すと、別の場所の同じ名前の exe を SYSTEM で動かしてしまうことがある。
    fn system_tool(name: &str) -> PathBuf {
        win::system_dir()
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32"))
            .join(name)
    }
}
