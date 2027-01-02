//! 新しい版があるかを確かめて知らせる小さなプログラム(docs/adr/0105・0134)。受け取りも、入れることもしない。
//!
//! - `--check`: サインインの後にタスクが起こす。新しい版があれば、版ごとに 1 回だけ、知らせる窓
//!   (`mozc_tool.exe --mode=update_notice`)を出す。
//! - `--check --settings`: 設定画面を開いたとき。窓は出さず、結果を返す(設定画面が知らせる)。
//! - `--check --now`: 設定画面の「更新を確認」。切ってあっても、少しずつ知らせる途中でも、答える。
//! - `--register`・`--unregister`: インストーラーがタスクを登録・削除する。
//!
//! 終了コード: 0 = 新しい版はない、10 = 新しい版がある(その情報を標準出力に出す)、11 = 全画面のアプリが前にあるので
//! 見送る、12 = 設定で切ってある、1 = 失敗(通信・署名など)。
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let code = match args.as_slice() {
        ["--check"] => app::check_after_sign_in(),
        ["--check", "--settings"] => app::check_for_settings(false),
        ["--check", "--now"] => app::check_for_settings(true),
        ["--register"] => app::register(),
        ["--unregister"] => app::unregister(),
        _ => 1,
    };
    std::process::ExitCode::from(code)
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let code = match args.as_slice() {
        ["--check"] => mac_app::check_in_background(),
        ["--check", "--settings"] => mac_app::check_for_settings(false),
        ["--check", "--now"] => mac_app::check_for_settings(true),
        _ => 1,
    };
    std::process::ExitCode::from(code)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() {}

/// Mac(docs/adr/0145)。launchd が 1 時間ごとに `--check` で起こし、設定画面が `--settings` と `--now` で起こす。
/// 終了コードは Windows と同じ。
#[cfg(target_os = "macos")]
mod mac_app {
    use asteria_updater::info::UpdateInfo;
    use asteria_updater::mac;
    use asteria_updater::policy::{enabled, CheckState};
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{SystemTime, UNIX_EPOCH};

    const NOTHING_NEW: u8 = 0;
    const FAILED: u8 = 1;
    const FOUND: u8 = 10;
    const TURNED_OFF: u8 = 12;

    struct Here {
        contents: PathBuf,
        profile: PathBuf,
        state: CheckState,
    }

    impl Here {
        fn open() -> Option<Self> {
            let (contents, profile) = (mac::contents_dir()?, mac::profile_dir()?);
            let state = CheckState::parse(&read(&profile.join("update-state.txt")));
            Some(Self {
                contents,
                profile,
                state,
            })
        }

        fn enabled(&self) -> bool {
            enabled(&read(&self.profile.join("update.ini")))
        }

        fn save(&self) {
            let file = self.profile.join("update-state.txt");
            let _ = std::fs::write(file, self.state.to_text());
        }

        /// 公開中の版が、入っている版より新しければ、その情報。
        fn newer(&self) -> Result<Option<UpdateInfo>, u8> {
            let have = mac::installed_build(&self.contents).ok_or(FAILED)?;
            let info = mac::fetch_info().ok_or(FAILED)?;
            Ok((info.build > have).then_some(info))
        }

        /// 少しずつ知らせる版で、この Mac の番が来ているか。くじの数は、この Mac の中だけに残す。
        fn in_turn(&mut self, info: &UpdateInfo) -> bool {
            self.state.in_turn(info.build, info.percent, || {
                (RandomState::new().build_hasher().finish() % 100) as u8
            })
        }
    }

    fn read(file: &Path) -> String {
        std::fs::read_to_string(file).unwrap_or_default()
    }

    pub fn check_in_background() -> u8 {
        let Some(mut here) = Here::open() else {
            return FAILED;
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if !here.enabled() {
            return TURNED_OFF;
        }
        if !here.state.due(now) {
            return NOTHING_NEW;
        }
        // 受け取れなかったときも時刻は残す。
        here.state.last_check = now;
        let code = match here.newer() {
            Err(code) => code,
            Ok(None) => NOTHING_NEW,
            Ok(Some(info)) => {
                if here.in_turn(&info)
                    && here.state.told != Some(info.build)
                    && open_notice(&here.contents, &info.to_notice()).is_ok()
                {
                    here.state.told = Some(info.build);
                }
                FOUND
            }
        };
        here.save();
        code
    }

    pub fn check_for_settings(by_hand: bool) -> u8 {
        let Some(mut here) = Here::open() else {
            return FAILED;
        };
        if !by_hand && !here.enabled() {
            return TURNED_OFF;
        }
        let info = match here.newer() {
            Err(code) => return code,
            Ok(None) => return NOTHING_NEW,
            Ok(Some(info)) => info,
        };
        // 自分で確かめたときは、くじに関係なく教える。
        if !by_hand {
            let in_turn = here.in_turn(&info);
            here.save();
            if !in_turn {
                return NOTHING_NEW;
            }
        }
        let _ = std::io::stdout().write_all(info.to_notice().as_bytes());
        FOUND
    }

    /// 知らせるパネルを出す。中身は標準入力で渡す(ほかのプログラムが書き換えられる場所に置かない)。
    fn open_notice(contents: &Path, text: &str) -> std::io::Result<()> {
        let tool = contents.join("Resources/ConfigDialog.app/Contents/MacOS/ConfigDialog");
        let mut child = Command::new(tool)
            .arg("--mode=update_notice")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        match child.stdin.take() {
            Some(mut input) => input.write_all(text.as_bytes()),
            None => Ok(()),
        }
    }
}

#[cfg(windows)]
mod app {
    use asteria_updater::policy::{enabled, CheckState};
    use asteria_updater::{info::UpdateInfo, tasks, win};
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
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

    /// 利用者ごとの設定と記録。
    struct Profile {
        dir: PathBuf,
        state: CheckState,
    }

    impl Profile {
        fn open() -> Option<Self> {
            let dir = win::profile_dir()?;
            let state = CheckState::parse(&read(&dir.join("update-state.txt")));
            Some(Self { dir, state })
        }

        fn enabled(&self) -> bool {
            enabled(&read(&self.dir.join("update.ini")))
        }

        fn save(&self) {
            let _ = std::fs::write(self.dir.join("update-state.txt"), self.state.to_text());
        }
    }

    fn read(file: &Path) -> String {
        std::fs::read_to_string(file).unwrap_or_default()
    }

    /// 公開中の版が、入っている版より新しければ、その情報。
    fn newer(dir: &Path) -> Result<Option<UpdateInfo>, u8> {
        let have = win::file_build(&dir.join("mozc_server.exe")).ok_or(FAILED)?;
        let info = win::fetch_info().map_err(|_| FAILED)?;
        Ok((info.build > have).then_some(info))
    }

    pub fn check_after_sign_in() -> u8 {
        let (Some(dir), Some(mut profile)) = (install_dir(), Profile::open()) else {
            return FAILED;
        };
        if !profile.enabled() {
            return TURNED_OFF;
        }
        if !profile.state.due(now()) {
            return NOTHING_NEW;
        }
        // ゲームや発表の間は出さない。次に起動したときか、設定画面を開いたときに知らせる。
        if win::full_screen() {
            return WAITING;
        }
        // 受け取れなかったときも時刻は残す。
        profile.state.last_check = now();
        let code = match newer(&dir) {
            Err(code) => code,
            Ok(None) => NOTHING_NEW,
            Ok(Some(info)) => {
                if profile.state.in_turn(info.build, info.percent, draw)
                    && profile.state.told != Some(info.build)
                    && open_notice(&dir, &info.to_notice()).is_ok()
                {
                    profile.state.told = Some(info.build);
                }
                FOUND
            }
        };
        profile.save();
        code
    }

    pub fn check_for_settings(by_hand: bool) -> u8 {
        let (Some(dir), Some(mut profile)) = (install_dir(), Profile::open()) else {
            return FAILED;
        };
        if !by_hand && !profile.enabled() {
            return TURNED_OFF;
        }
        let info = match newer(&dir) {
            Err(code) => return code,
            Ok(None) => return NOTHING_NEW,
            Ok(Some(info)) => info,
        };
        // 自分で確かめたときは、くじに関係なく教える。
        if !by_hand {
            let in_turn = profile.state.in_turn(info.build, info.percent, draw);
            profile.save();
            if !in_turn {
                return NOTHING_NEW;
            }
        }
        let _ = std::io::stdout().write_all(info.to_notice().as_bytes());
        FOUND
    }

    /// 知らせる窓を出す。中身は標準入力で渡す(ほかのプログラムが書き換えられる場所に置かない)。
    fn open_notice(dir: &Path, text: &str) -> std::io::Result<()> {
        let mut child = Command::new(dir.join("mozc_tool.exe"))
            .arg("--mode=update_notice")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        match child.stdin.take() {
            Some(mut input) => input.write_all(text.as_bytes()),
            None => Ok(()),
        }
    }

    pub fn register() -> u8 {
        let (Some(dir), Ok(exe)) = (install_dir(), std::env::current_exe()) else {
            return FAILED;
        };
        forget_old_updater(&dir);
        let xml = tasks::check_xml(&exe.to_string_lossy());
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
