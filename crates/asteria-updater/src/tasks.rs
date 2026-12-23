//! タスク スケジューラに登録する 2 つのタスク(docs/adr/0098 の 2)。

/// 利用者の権限で新しい版を確かめるタスク。
pub const CHECK: &str = r"\Asteria\UpdateCheck";
/// SYSTEM の権限で入れるタスク。`CHECK` から起こされたときだけ動く。
pub const INSTALL: &str = r"\Asteria\UpdateInstall";

/// ログオンの 15 分後と、登録した時刻(`from`、この PC の時刻の `2026-12-23T14:30:00`)から 1 時間ごと。ログオンだけを
/// きっかけにすると、スリープだけで使い続ける PC で始まらない。登録した時刻からにすると、起きる時刻が PC ごとにばらける。通信するのは 1 日 1 回([`crate::policy::CHECK_INTERVAL_SECONDS`])で、ふだんは
/// 前に見つけた版がないことを見てすぐ終わる。電池で動いている間・回線がない間は起こさない。
pub fn check_xml(exe: &str, from: &str) -> String {
    let exe = escape(exe);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>Asteria</Author>
    <Description>Asteria日本語入力の新しい版があるかを 1 日 1 回確かめます。設定の「自動で更新する」で止められます。</Description>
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

/// 起こせるのは、管理者と、この PC の前で使っている人(IU)。渡せるものは何もない。
pub fn install_xml(exe: &str) -> String {
    let exe = escape(exe);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>Asteria</Author>
    <Description>Asteria日本語入力の新しい版を、署名を確かめてから入れます。</Description>
    <SecurityDescriptor>D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;GRGX;;;IU)</SecurityDescriptor>
  </RegistrationInfo>
  <Triggers />
  <Principals>
    <Principal id="Author"><UserId>S-1-5-18</UserId><RunLevel>HighestAvailable</RunLevel></Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT2H</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>--install</Arguments></Exec></Actions>
</Task>
"#
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_task_takes_nothing_from_the_caller() {
        let xml = install_xml(r"C:\Program Files (x86)\A & B\asteria_updater.exe");
        assert!(xml
            .contains(r"<Command>C:\Program Files (x86)\A &amp; B\asteria_updater.exe</Command>"));
        assert!(xml.contains("<Arguments>--install</Arguments>"));
        // タスクへ渡された引数($(Arg0) など)を使わない。
        assert!(!xml.contains("$("));
        assert!(!xml.contains("Trigger>"));
    }

    #[test]
    fn check_task_runs_without_extra_rights() {
        let xml = check_xml("a.exe", "2026-12-23T14:30:00");
        assert!(xml.contains("<StartBoundary>2026-12-23T14:30:00</StartBoundary>"));
        assert!(xml.contains("LeastPrivilege"));
        assert!(!xml.contains("S-1-5-18"));
    }
}
