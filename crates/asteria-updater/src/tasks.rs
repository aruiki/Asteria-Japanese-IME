//! タスク スケジューラに登録するタスク(docs/adr/0105)。

/// 利用者の権限で新しい版を確かめるタスク。
pub const CHECK: &str = r"\Asteria\UpdateCheck";
/// v5.13.0〜v5.15.0 にあった、SYSTEM の権限で入れるタスク。もう作らない。残っていれば消す。
pub const OLD_INSTALL: &str = r"\Asteria\UpdateInstall";

/// ログオンの 15 分後と、登録した時刻(`from`、この PC の時刻の `2026-12-23T14:30:00`)から 1 時間ごと。ログオンだけを
/// きっかけにすると、スリープだけで使い続ける PC で始まらない。登録した時刻からにすると、起きる時刻が PC ごとにばらける。
/// 通信するのは 1 日 1 回([`crate::policy::CHECK_INTERVAL_SECONDS`])で、ふだんは時刻を見てすぐ終わる。
/// 電池で動いている間・回線がない間は起こさない。
pub fn check_xml(exe: &str, from: &str) -> String {
    let exe = escape(exe);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>Asteria</Author>
    <Description>Asteria日本語入力の新しい版があるかを 1 日 1 回確かめて、あれば知らせます。設定の「新しい版が出たら知らせる」で止められます。</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <Delay>PT15M</Delay>
    </LogonTrigger>
    <TimeTrigger>
      <Repetition><Interval>PT1H</Interval></Repetition>
      <StartBoundary>{from}</StartBoundary>
      <Enabled>true</Enabled>
    </TimeTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author"><GroupId>S-1-5-32-545</GroupId><RunLevel>LeastPrivilege</RunLevel></Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>true</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <RunOnlyIfNetworkAvailable>true</RunOnlyIfNetworkAvailable>
    <ExecutionTimeLimit>PT10M</ExecutionTimeLimit>
    <Priority>8</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>--check</Arguments></Exec></Actions>
</Task>
"#
    )
}

/// XML の文と属性の値に入れられる形にする。
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\'', "&apos;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_task_runs_without_extra_rights() {
        let xml = check_xml(
            r"C:\Program Files (x86)\A & B\asteria_updater.exe",
            "2026-12-23T14:30:00",
        );
        assert!(xml
            .contains(r"<Command>C:\Program Files (x86)\A &amp; B\asteria_updater.exe</Command>"));
        assert!(xml.contains("<StartBoundary>2026-12-23T14:30:00</StartBoundary>"));
        assert!(xml.contains("LeastPrivilege"));
        assert!(!xml.contains("S-1-5-18"));
        assert!(!xml.contains("HighestAvailable"));
    }
}
