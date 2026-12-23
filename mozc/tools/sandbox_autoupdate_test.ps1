<#
.SYNOPSIS
  自動更新(docs/adr/0098)を、Windows Sandbox の中で最初から最後まで試す。

  1. -Old(公開中の版)を入れる。
  2. -Mid(更新役の入った試しの版)を手で入れる。AI のモデルが残るか、どの MSI を受け取ったか、タスクの登録を記録する。
  3. 署名を壊した情報を置き、更新役が入れないことを見る。
  4. 正しい情報を置き、更新役のタスクを起こす。-New に上がるまで待ち、受け取ったもの・かかった時間・止まった時間を記録する。
     その間、Asteria を読み込んだアプリを 1 つ開いておき、閉じられないことを見る。
  5. 消して、タスクとフォルダーが残らないことを見る。

  配布の代わりに、Sandbox の中で http://localhost:8080 を動かす。-Mid と -New の Setup は
  build_bundle.ps1 -DownloadBase http://localhost:8080/<mid か new> で、更新役は
  cargo rustc --release -p asteria-updater --bin asteria_updater --features test-source -- -C target-feature=+crt-static(ASTERIA_UPDATE_TEST_KEY に -Key の公開鍵)で作る。

  Sandbox の回線は切らない: UpdateCheck は回線があるときだけ動くタスクなので、切ると始まらない。試しの更新役と -Mid・-New の Setup は
  localhost だけを見るので、GitHub からは何も受け取らない(http.log に、受け取りに来たものが全部残る)。

  フォルダーの中身: -Old は Asteria-Setup.exe と 3 つの MSI、-Mid・-New は Asteria-Setup.exe と 4 つの MSI。

  powershell -File mozc/tools/sandbox_autoupdate_test.ps1 -Old D:\t\old -Mid D:\t\mid -New D:\t\new -NewVersion 5.12.8 `
    -Key D:\t\test.pem -Out D:\t\out
#>
param(
  [Parameter(Mandatory = $true)][string]$Old,
  [Parameter(Mandatory = $true)][string]$Mid,
  [Parameter(Mandatory = $true)][string]$New,
  [Parameter(Mandatory = $true)][string]$NewVersion,
  [Parameter(Mandatory = $true)][string]$Key,
  [Parameter(Mandatory = $true)][string]$Out,
  [int]$TimeoutMinutes = 40
)
$ErrorActionPreference = 'Stop'
$sandbox = Join-Path $env:WINDIR 'System32\WindowsSandbox.exe'
if (-not (Test-Path $sandbox)) { throw 'Windows サンドボックスが入っていない(Windows の機能で有効にする)' }
# 窓(WindowsSandbox*)を閉じても、中の Windows(vmmemWindowsSandbox)が残っていることがある。
if (Get-Process '*WindowsSandbox*' -ErrorAction SilentlyContinue | Where-Object ProcessName -ne 'WindowsSandboxServer') {
  throw 'Sandbox がもう開いている。閉じてからやり直す'
}

New-Item -ItemType Directory -Force $Out | Out-Null
$outFull = (Resolve-Path $Out).Path
# 前に試したときの結果だけを消す(ほかのファイルには触らない)。
foreach ($name in 'result.txt', 'http.log', 'done.txt', '1-old.txt', '2-mid.txt', '3-auto.txt', '4-removed.txt', 'limited.txt', 'update-state.txt',
  'setup-old.log', 'setup-mid.log', 'setup-new.log', 'setup-auto.log') {
  $file = Join-Path $outFull $name
  if (Test-Path $file) { Remove-Item $file }
}
$scriptDir = Join-Path $outFull 'script'
New-Item -ItemType Directory -Force $scriptDir | Out-Null
$folders = @{ old = (Resolve-Path $Old).Path; mid = (Resolve-Path $Mid).Path; new = (Resolve-Path $New).Path }

# 新しい版の情報(正しいものと、1 文字だけ変えたもの)。
$code = @"
import pathlib, sys
sys.path.insert(0, r'$PSScriptRoot')
import check_release, parts, sign_update
new, out = pathlib.Path(r'$($folders.new)'), pathlib.Path(r'$scriptDir')
setup = new / 'Asteria-Setup.exe'
body = sign_update.body('$NewVersion', check_release.msi_version(new / 'Asteria64.msi'), setup.stat().st_size, parts.file_sha256(setup))
good = sign_update.signed(body, pathlib.Path(r'$((Resolve-Path $Key).Path)'))
(out / 'update-good.txt').write_bytes(good)
(out / 'update-bad.txt').write_bytes(good.replace(b'\nversion ', b'\nversion 9', 1))
"@
$code | python -X utf8 -
if ($LASTEXITCODE -ne 0) { throw '新しい版の情報を作れない' }

@'
# 配布の代わりのサーバー。受け取りに来たものを C:\out\http.log に残す。
$listener = New-Object Net.HttpListener
$listener.Prefixes.Add('http://localhost:8080/')
$listener.Start()
while ($true) {
  $ctx = $listener.GetContext()
  $path = $ctx.Request.Url.AbsolutePath
  $file = switch -Regex ($path) {
    '/update/update\.txt$' { 'C:\www\update.txt' }
    '/releases/download/v[^/]+/Asteria-Setup\.exe$' { 'C:\new\Asteria-Setup.exe' }
    '^/(mid|new)/([\w.-]+)$' { "C:\$($Matches[1])\$($Matches[2])" }
  }
  $sent = 0
  try {
    if (-not $file -or -not (Test-Path $file)) { $ctx.Response.StatusCode = 404 }
    else {
      $stream = [IO.File]::OpenRead($file)
      $from = 0
      if ($ctx.Request.Headers['Range'] -match 'bytes=(\d+)-') {
        $from = [int64]$Matches[1]
        $ctx.Response.StatusCode = 206
        $ctx.Response.AddHeader('Content-Range', "bytes $from-$($stream.Length - 1)/$($stream.Length)")
      }
      $ctx.Response.ContentLength64 = $stream.Length - $from
      if ($ctx.Request.HttpMethod -eq 'GET') {
        [void]$stream.Seek($from, 'Begin')
        $stream.CopyTo($ctx.Response.OutputStream, 1MB)
        $sent = $stream.Length - $from
      }
      $stream.Close()
    }
    $ctx.Response.Close()
  } catch { $sent = "途中で切れた: $($_.Exception.Message)" }
  "$(Get-Date -Format HH:mm:ss.f) $($ctx.Request.HttpMethod) $path $($ctx.Response.StatusCode) $sent" |
    Out-File C:\out\http.log -Append -Encoding utf8
}
'@ | Set-Content (Join-Path $scriptDir 'server.ps1') -Encoding UTF8

@'
$ErrorActionPreference = 'Continue'
$o = 'C:\out'
$dir = 'C:\Program Files (x86)\Asteria'
New-Item -ItemType Directory -Force C:\www | Out-Null
function Say([string]$text) { "$(Get-Date -Format HH:mm:ss.f) $text" | Tee-Object "$o\result.txt" -Append }
function Version { try { (Get-Item "$dir\mozc_server.exe" -ErrorAction Stop).VersionInfo.FileVersion } catch { 'ない' } }
function Dump([string]$name) {
  $lines = @("=== $name", "版 $(Version)")
  $lines += Get-ChildItem $dir -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object { "$($_.FullName.Substring($dir.Length)) $($_.Length)" }
  $lines += '--- 入っているもの'
  foreach ($v in 'Registry64', 'Registry32') {
    $u = [Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine', $v).OpenSubKey('SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall')
    foreach ($n in $u.GetSubKeyNames()) {
      $k = $u.OpenSubKey($n); $d = $k.GetValue('DisplayName')
      if ($d -like '*Asteria*') { $lines += "$n $d $($k.GetValue('DisplayVersion'))" }
    }
  }
  $lines += '--- 再起動のときに消す・替えるもの'
  $lines += (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' -Name PendingFileRenameOperations -ErrorAction SilentlyContinue).PendingFileRenameOperations | Where-Object { $_ }
  $lines += '--- タスク'
  $service = New-Object -ComObject Schedule.Service; $service.Connect()
  foreach ($t in 'UpdateCheck', 'UpdateInstall') {
    try {
      $task = $service.GetFolder('\Asteria').GetTask($t)
      $lines += "$t 前の結果 $($task.LastTaskResult) SDDL $($task.GetSecurityDescriptor(4))"
      $lines += $task.Xml
    } catch { $lines += "$t ない" }
  }
  $lines += '--- 動いている Asteria(利用者のセッションで、利用者の名前で動くこと。SYSTEM が残らないこと)'
  $lines += Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -like "$dir*" } | ForEach-Object {
    $owner = Invoke-CimMethod $_ -MethodName GetOwner; "$($_.Name) セッション $($_.SessionId) $($owner.User) $($_.CommandLine)" }
  $lines += '--- 入力方式の一覧(利用者)'
  $lines += (Get-WinUserLanguageList | ForEach-Object { "$($_.LanguageTag): $($_.InputMethodTips -join ' ')" })
  $lines += '--- 入力方式の一覧(ログオン画面。Asteria がないこと)'
  $lines += cmd /c 'reg query "HKU\.DEFAULT\Control Panel\International\User Profile" /s 2>&1'
  $lines += cmd /c 'reg query "HKU\.DEFAULT\Software\Microsoft\CTF" /s 2>&1'
  $lines += '--- update フォルダーの権限'
  $lines += icacls "$dir\update" 2>&1
  $lines | Out-File "$o\$name.txt" -Encoding utf8
}
function Setup([string]$name, [string[]]$more = @()) {
  $t = Get-Date
  $p = Start-Process "C:\$name\Asteria-Setup.exe" -ArgumentList (@('/quiet', '/norestart', '/log', "$o\setup-$name.log") + $more) -Wait -PassThru
  Say "$name の Setup $more 終了コード $($p.ExitCode)、$([int]((Get-Date) - $t).TotalSeconds) 秒、版 $(Version)"
}

Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\script\server.ps1' -WindowStyle Hidden
Setup old
Dump '1-old'
if ((Version) -eq 'ない') { Say '前の版が入らなかったので止める'; 'done' | Out-File "$o\done.txt" -Encoding utf8; Stop-Computer -Force; exit 1 }
# -Mid は MSI を隣に置かずに入れる。どれを受け取るかが http.log に残る。
New-Item -ItemType Directory -Force C:\midsetup | Out-Null
Copy-Item C:\mid\Asteria-Setup.exe C:\midsetup\
Say '--- 試しの版を手で入れる'
$t = Get-Date
$p = Start-Process C:\midsetup\Asteria-Setup.exe -ArgumentList '/quiet', '/norestart', '/log', "$o\setup-mid.log" -Wait -PassThru
Say "mid の Setup 終了コード $($p.ExitCode)、$([int]((Get-Date) - $t).TotalSeconds) 秒、版 $(Version)"
Dump '2-mid'
$mid = Version

Say '--- 署名を壊した情報'
Copy-Item C:\script\update-bad.txt C:\www\update.txt -Force
$p = Start-Process "$dir\asteria_updater.exe" -ArgumentList '--check', '--now' -Wait -PassThru
Say "確かめた結果 $($p.ExitCode)(1 = 断った)"
schtasks /run /tn \Asteria\UpdateInstall | Out-Null
Start-Sleep 20
Say "SYSTEM の側を直接起こしても、版は $(Version)(変わらないこと)"

Say '--- 管理者でない権限から(起こすことだけができて、書き換え・削除・フォルダーへの書き込みはできないこと)'
@"
@echo off
schtasks /run /tn \Asteria\UpdateInstall > C:\www\limited.txt 2>&1
echo run %errorlevel% >> C:\www\limited.txt
schtasks /change /disable /tn \Asteria\UpdateInstall >> C:\www\limited.txt 2>&1
echo disable %errorlevel% >> C:\www\limited.txt
schtasks /delete /f /tn \Asteria\UpdateInstall >> C:\www\limited.txt 2>&1
echo delete %errorlevel% >> C:\www\limited.txt
schtasks /change /disable /tn \Asteria\UpdateCheck >> C:\www\limited.txt 2>&1
echo disable-check %errorlevel% >> C:\www\limited.txt
copy /y C:\Windows\win.ini "$dir\update\x.txt" >> C:\www\limited.txt 2>&1
echo write %errorlevel% >> C:\www\limited.txt
whoami /groups | findstr /c:"S-1-5-32-544" /c:"S-1-5-4 " >> C:\www\limited.txt
echo done >> C:\www\limited.txt
"@ | Set-Content C:\www\limited.cmd -Encoding ascii
# 管理者の印を外した利用者として動かす(アカウントは作らない)。
runas /trustlevel:0x20000 C:\www\limited.cmd | Out-Null
for ($i = 0; $i -lt 60; $i++) {
  if ((Get-Content C:\www\limited.txt -ErrorAction SilentlyContinue) -match '^done') { break }
  Start-Sleep 1
}
Copy-Item C:\www\limited.txt "$o\limited.txt" -ErrorAction SilentlyContinue
Say (((Get-Content C:\www\limited.txt -ErrorAction SilentlyContinue) | Where-Object { $_ -match '^(run|disable|delete|disable-check|write) \d' }) -join '、')

Say '--- 正しい情報。タスクに任せる'
# 利用者がふだん使っているときと同じように、変換サーバーを動かしておく。
# -Wait は付けない(そこから起きた変換サーバーが終わるまで待ってしまう)。
Start-Process "$dir\mozc_broker.exe" -ArgumentList '--mode=prelaunch_processes'
Start-Sleep 10
# Asteria で入力しているアプリの代わり。更新で閉じられてはいけない。
Set-WinDefaultInputMethodOverride -InputTip '0411:{2A1ADAE4-8061-4AC0-A7D4-713BF8DCB591}{455A87E7-275F-4582-92CB-6600917A436D}'
$app = Start-Process powershell -PassThru -ArgumentList '-NoProfile', '-STA', '-ExecutionPolicy', 'Bypass', '-File', 'C:\script\app.ps1'
Start-Sleep 8
function AppState {
  $p = Get-Process -Id $app.Id -ErrorAction SilentlyContinue
  if (-not $p) { return '閉じられた' }
  $dll = ($p.Modules | Where-Object ModuleName -like 'mozc_tip64*').FileName -join ' '
  "動いている(読み込んだ IME: $(if ($dll) { $dll } else { 'なし' }))"
}
Say "開いておくアプリ: $(AppState)"
Copy-Item C:\script\update-good.txt C:\www\update.txt -Force
Remove-Item "$env:USERPROFILE\AppData\LocalLow\Asteria\update-state.txt" -ErrorAction SilentlyContinue
$start = Get-Date
$tries = 0
$running = $true; $changed = $false
# 変換サーバーがいなくなった時刻と戻った時刻を残す(その間は変換できない)。
while (((Get-Date) - $start).TotalMinutes -lt 20) {
  # 本当は 1 時間ごと。待たずに 1 分ごとに起こす(3 分触らなければ入れ始める)。
  if (-not $changed -and $tries -le ((Get-Date) - $start).TotalMinutes) { schtasks /run /tn \Asteria\UpdateCheck | Out-Null; $tries++ }
  $now = [bool](Get-Process mozc_server -ErrorAction SilentlyContinue)
  if ($now -ne $running) { Say "変換サーバーが$(if ($now) { '戻った' } else { 'いなくなった' })"; $running = $now }
  if (-not $changed -and (Version) -match '^\d' -and (Version) -ne $mid) {
    $changed = $true
    Say "版が $(Version) になった(起こした回数 $tries、$([int]((Get-Date) - $start).TotalSeconds) 秒)"
  }
  if ($changed -and $running -and (Test-Path "$dir\update\state.txt")) { break }
  Start-Sleep -Milliseconds 200
}
Say "更新役の記録: $((Get-Content "$dir\update\state.txt" -ErrorAction SilentlyContinue) -join ' ')"
Start-Sleep 15
Copy-Item "$dir\update\setup.log" "$o\setup-auto.log" -ErrorAction SilentlyContinue
Copy-Item "$env:USERPROFILE\AppData\LocalLow\Asteria\update-state.txt" "$o\update-state.txt" -ErrorAction SilentlyContinue
Say "開いておいたアプリ: $(AppState)"
Dump '3-auto'
$p = Start-Process "$dir\asteria_updater.exe" -ArgumentList '--check', '--now' -Wait -PassThru
Say "もう一度確かめた結果 $($p.ExitCode)(0 = 最新)"

Say '--- 消す'
Setup new '/uninstall'
Dump '4-removed'
'done' | Out-File "$o\done.txt" -Encoding utf8
# 中から電源を切る。外から窓のプロセスを止めると、中の Windows だけが残る(2026-12-24)。
Stop-Computer -Force
'@ | Set-Content (Join-Path $scriptDir 'run.ps1') -Encoding UTF8

@'
Add-Type -AssemblyName System.Windows.Forms
$form = New-Object Windows.Forms.Form
$form.Text = 'IME を使っているアプリ'
$box = New-Object Windows.Forms.TextBox
$box.Dock = 'Fill'
$box.Multiline = $true
$form.Controls.Add($box)
$form.Add_Shown({ $form.Activate(); [void]$box.Focus() })
[Windows.Forms.Application]::Run($form)
'@ | Set-Content (Join-Path $scriptDir 'app.ps1') -Encoding UTF8

$map = ($folders.GetEnumerator() | ForEach-Object {
    "<MappedFolder><HostFolder>$($_.Value)</HostFolder><SandboxFolder>C:\$($_.Key)</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>" }) -join "`n"
$wsb = @"
<Configuration>
  <MappedFolders>
    $map
    <MappedFolder><HostFolder>$scriptDir</HostFolder><SandboxFolder>C:\script</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$outFull</HostFolder><SandboxFolder>C:\out</SandboxFolder><ReadOnly>false</ReadOnly></MappedFolder>
  </MappedFolders>
  <LogonCommand><Command>powershell -NoProfile -ExecutionPolicy Bypass -File C:\script\run.ps1</Command></LogonCommand>
  <Networking>Enable</Networking>
  <MemoryInMB>8192</MemoryInMB>
</Configuration>
"@
$wsbPath = Join-Path $scriptDir 'test.wsb'
Set-Content -Path $wsbPath -Value $wsb -Encoding UTF8
Start-Process $sandbox -ArgumentList "`"$wsbPath`""

$deadline = (Get-Date).AddMinutes($TimeoutMinutes)
while (-not (Test-Path (Join-Path $outFull 'done.txt'))) {
  if ((Get-Date) -gt $deadline) { throw "時間内に終わらなかった($TimeoutMinutes 分)。Sandbox の窓を見る" }
  Start-Sleep -Seconds 10
}
for ($i = 0; $i -lt 60 -and (Get-Process vmmemWindowsSandbox -ErrorAction SilentlyContinue); $i++) { Start-Sleep 1 }
Get-Content (Join-Path $outFull 'result.txt') -Encoding UTF8
Get-Content (Join-Path $outFull 'http.log') -Encoding UTF8
