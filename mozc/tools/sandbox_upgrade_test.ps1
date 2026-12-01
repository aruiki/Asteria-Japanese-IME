<#
.SYNOPSIS
  Windows Sandbox で「古い版を入れる → 新しい MSI を入れる」を試し、入力方式の登録・一覧・
  「インストールされているアプリ」・ファイルの前後を記録する(2026-12-01)。

  実機を汚さずに、更新の経路(Rust 版 v5.5.x → Mozc 版など)を確かめるための道具。Sandbox の中は
  管理者なので、msiexec を /qn で動かす(UAC は出ない)。閉じると Sandbox の中身は消える。

  powershell -File mozc/tools/sandbox_upgrade_test.ps1 -OldMsi D:\dev\rollback-5.5.3\Asteria64.msi `
    -NewMsi D:\dev\test-msi\Asteria-5.6.0-test4-x64.msi -Out D:\dev\test-msi\sbx-out

  結果: <Out>\0-clean.txt・1-old.txt・2-new.txt(状態)、old.log・new.log(msiexec の詳しいログ)、exit.txt。
  Windows の機能「Windows サンドボックス」が要る。同時に 1 つしか動かない。
#>
param(
  [Parameter(Mandatory = $true)][string]$OldMsi,
  [Parameter(Mandatory = $true)][string]$NewMsi,
  [Parameter(Mandatory = $true)][string]$Out,
  [int]$TimeoutMinutes = 30
)
$ErrorActionPreference = 'Stop'

$sandbox = Join-Path $env:WINDIR 'System32\WindowsSandbox.exe'
if (-not (Test-Path $sandbox)) { throw 'Windows サンドボックスが入っていない(Windows の機能で有効にする)' }
foreach ($m in $OldMsi, $NewMsi) { if (-not (Test-Path $m)) { throw "MSI がない: $m" } }

New-Item -ItemType Directory -Force $Out | Out-Null
$outFull = (Resolve-Path $Out).Path
Get-ChildItem $outFull -File | Remove-Item
# 作業用のフォルダは結果のフォルダと同じドライブに置く(1.5 GB の MSI をハードリンクで渡せるように)。
$work = "$outFull.work"
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
$oldDir = Join-Path $work 'old'; $newDir = Join-Path $work 'new'; $scriptDir = Join-Path $work 'script'
New-Item -ItemType Directory -Force $oldDir, $newDir, $scriptDir | Out-Null
# 別のドライブならコピーする。
foreach ($pair in @(@($OldMsi, $oldDir), @($NewMsi, $newDir))) {
  $dest = Join-Path $pair[1] 'setup.msi'
  try { New-Item -ItemType HardLink -Path $dest -Target (Resolve-Path $pair[0]).Path | Out-Null }
  catch { Copy-Item $pair[0] $dest }
}

$inner = @'
$o = 'C:\out'
function Dump([string]$name) {
  $f = "$o\$name.txt"
  $lines = @("=== $name $(Get-Date -Format s)")
  foreach ($c in '{797AD563-3368-4DCB-B3E7-8B0306B42B67}', '{2A1ADAE4-8061-4AC0-A7D4-713BF8DCB591}') {
    $lines += "$c CLSID=$(Test-Path -LiteralPath "HKLM:\SOFTWARE\Classes\CLSID\$c") TIP=$(Test-Path -LiteralPath "HKLM:\SOFTWARE\Microsoft\CTF\TIP\$c") TIP32=$(Test-Path -LiteralPath "HKLM:\SOFTWARE\WOW6432Node\Microsoft\CTF\TIP\$c")"
  }
  $lines += '--- user input methods'
  $lines += Get-WinUserLanguageList | ForEach-Object { $_.LanguageTag + ' ' + ($_.InputMethodTips -join ',') }
  $lines += '--- installed apps'
  foreach ($v in 'Registry64', 'Registry32') {
    $u = [Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine', $v).OpenSubKey('SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall')
    foreach ($n in $u.GetSubKeyNames()) {
      $k = $u.OpenSubKey($n); $d = $k.GetValue('DisplayName')
      if ($d -like '*Asteria*') { $lines += "$v $n $d $($k.GetValue('DisplayVersion'))" }
    }
  }
  $lines += '--- files'
  foreach ($d in 'C:\Program Files\Asteria', 'C:\Program Files (x86)\Asteria') {
    if (Test-Path $d) { $lines += "$d : $((Get-ChildItem $d -Recurse -File).Count) files"; $lines += Get-ChildItem $d -Filter '*tip*' -Recurse | ForEach-Object FullName }
  }
  $lines += '--- pending delete at reboot'
  $lines += (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' -Name PendingFileRenameOperations -ErrorAction SilentlyContinue).PendingFileRenameOperations | Where-Object { $_ }
  $lines | Out-File $f -Encoding utf8
}
Dump '0-clean'
$p = Start-Process msiexec -ArgumentList '/i', 'C:\old\setup.msi', '/qn', '/norestart', '/l*v', "$o\old.log" -Wait -PassThru
"old exit $($p.ExitCode)" | Out-File "$o\exit.txt" -Encoding utf8
Dump '1-old'
$p = Start-Process msiexec -ArgumentList '/i', 'C:\new\setup.msi', '/qn', '/norestart', '/l*v', "$o\new.log" -Wait -PassThru
"new exit $($p.ExitCode)" | Out-File "$o\exit.txt" -Append -Encoding utf8
Dump '2-new'
'done' | Out-File "$o\done.txt" -Encoding utf8
'@
Set-Content -Path (Join-Path $scriptDir 'run.ps1') -Value $inner -Encoding UTF8

$wsb = @"
<Configuration>
  <MappedFolders>
    <MappedFolder><HostFolder>$oldDir</HostFolder><SandboxFolder>C:\old</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$newDir</HostFolder><SandboxFolder>C:\new</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$scriptDir</HostFolder><SandboxFolder>C:\script</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$outFull</HostFolder><SandboxFolder>C:\out</SandboxFolder><ReadOnly>false</ReadOnly></MappedFolder>
  </MappedFolders>
  <LogonCommand><Command>powershell -NoProfile -ExecutionPolicy Bypass -File C:\script\run.ps1</Command></LogonCommand>
  <MemoryInMB>8192</MemoryInMB>
</Configuration>
"@
$wsbPath = Join-Path $work 'test.wsb'
Set-Content -Path $wsbPath -Value $wsb -Encoding UTF8
Start-Process $sandbox -ArgumentList "`"$wsbPath`""

$deadline = (Get-Date).AddMinutes($TimeoutMinutes)
while (-not (Test-Path (Join-Path $Out 'done.txt'))) {
  if ((Get-Date) -gt $deadline) { throw "時間内に終わらなかった($TimeoutMinutes 分)。Sandbox の窓を見る" }
  Start-Sleep -Seconds 15
}
Get-Process WindowsSandbox* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Get-Content (Join-Path $Out 'exit.txt')
foreach ($n in '1-old', '2-new') { Get-Content (Join-Path $Out "$n.txt") }
