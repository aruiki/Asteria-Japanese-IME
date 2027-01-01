//! タスク スケジューラに登録するタスク(docs/adr/0105・0134)。

/// 利用者の権限で新しい版を確かめるタスク。
pub const CHECK: &str = r"\Asteria\UpdateCheck";
/// v5.13.0〜v5.15.0 にあった、SYSTEM の権限で入れるタスク。もう作らない。残っていれば消す。
pub const OLD_INSTALL: &str = r"\Asteria\UpdateInstall";

/// サインインの 2 分後に 1 回だけ。作業やゲームの途中に急に出ないよう、ほかの時刻には起こさない。スリープだけで使い続ける
/// PC には、設定画面を開いたときに知らせる。回線がない間は起こさない。
pub fn check_xml(exe: &str) -> String {
    let exe = escape(exe);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>Asteria</Author>
    <Description>Asteria日本語入力のサインインした後に、新しい版があるかを確かめて、あれば知らせます。設定の「新しい版が出たら知らせる」で止められます。</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <Delay>PT2M</Delay>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author"><GroupId>S-1-5-32-545</GroupId><RunLevel>LeastPrivilege</RunLevel></Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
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
        let xml = check_xml(r"C:\Program Files (x86)\A & B\asteria_updater.exe");
        assert!(xml
            .contains(r"<Command>C:\Program Files (x86)\A &amp; B\asteria_updater.exe</Command>"));
        // 作業の途中に起きるきっかけを持たない。
        assert!(xml.contains("<LogonTrigger>"));
        assert!(!xml.contains("TimeTrigger"));
        assert!(xml.contains("LeastPrivilege"));
        assert!(!xml.contains("S-1-5-18"));
        assert!(!xml.contains("HighestAvailable"));
    }
}
