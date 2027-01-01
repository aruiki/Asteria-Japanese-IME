<#
.SYNOPSIS
  新しい版のお知らせ(docs/adr/0105・0134)を、Windows Sandbox の中で最初から最後まで試す。7 分ほど。窓が開くので、使っている人には先に知らせる。

  1. -Old(公開中の版)を入れ、その上から -New を入れる。前の版の「SYSTEM で入れるタスク」と置き場が消え、確かめるタスクだけが
     利用者の権限で残ることを見る。
  2. 署名を壊した情報・前の形の情報・情報がないとき・同じ版・新しい版で、「確かめる」の答えを見る。
  3. タスクを起こし、知らせる窓が版ごとに 1 回だけ出ること、タスクが終わっても残ること、1 分で閉じること、設定で止まること、全画面のアプリが
     前にあるときと、くじに外れた PC では出ないことを見る。
  4. 窓の「ダウンロード」を押し、ブラウザーが GitHub の Asteria-Setup.exe を受け取ることを見る(回線を使う。本物を受け取るが、開かない)。
     「今後は知らせない」でお知らせが止まること、設定画面を開いたときに変更点と一緒に知らせることを見る。
  5. 消して、タスクとフォルダーが残らないことを見る。

  お知らせの情報は、GitHub の代わりに Sandbox の中の http://localhost:8080 に置く。-Updater は、そこを見に行く試しの更新役:
  cargo rustc --release -p asteria-updater --bin asteria_updater --features test-source -- -C target-feature=+crt-static
  (ASTERIA_UPDATE_TEST_KEY に -Key の公開鍵)。-New を入れた後に差し替える。違うのは、見に行く先と鍵だけ。
  -Tool を付けると、mozc_tool.exe も差し替える(インストーラーを組み立てずに、窓と設定画面を見るとき)。

  powershell -File mozc/tools/sandbox_update_notice_test.ps1 -Old D:\t\old.msi -New D:\t\new.msi -NewVersion 5.16.6660.100 `
    -Updater D:\t\asteria_updater_test.exe -Key D:\t\test.pem -Out D:\t\out
#>
param(
  # 前の版。付けなければ、-New だけを入れる(お知らせだけを見るとき。4 分)。
  [string]$Old,
  [Parameter(Mandatory = $true)][string]$New,
  [Parameter(Mandatory = $true)][string]$NewVersion,
  [Parameter(Mandatory = $true)][string]$Updater,
  [string]$Tool,
  [Parameter(Mandatory = $true)][string]$Key,
  [Parameter(Mandatory = $true)][string]$Out,
  # 「ダウンロード」で開く、公開中の版。
  [string]$Published = '5.15.0',
  [int]$TimeoutMinutes = 20
)
$ErrorActionPreference = 'Stop'
$sandbox = Join-Path $env:WINDIR 'System32\WindowsSandbox.exe'
if (-not (Test-Path $sandbox)) { throw 'Windows サンドボックスが入っていない(Windows の機能で有効にする)' }
if (Get-Process vmmemWindowsSandbox -ErrorAction SilentlyContinue) { throw 'Sandbox がもう開いている。閉じてからやり直す' }

New-Item -ItemType Directory -Force $Out | Out-Null
$outFull = (Resolve-Path $Out).Path
Get-ChildItem $outFull -File | Remove-Item
$work = "$outFull.work"
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$work\files", "$work\script" | Out-Null
foreach ($pair in @(@($Old, 'old.msi'), @($New, 'new.msi'), @($Updater, 'updater.exe'), @($Tool, 'tool.exe'))) {
  if (-not $pair[0]) { continue }
  $src = (Resolve-Path $pair[0]).Path
  try { New-Item -ItemType HardLink -Path "$work\files\$($pair[1])" -Target $src | Out-Null } catch { Copy-Item $src "$work\files\$($pair[1])" }
}

# 情報は sign_update.py と同じ作り方にする。説明とリンクは公開中の版のものなので、「ダウンロード」は本物を受け取る。
$code = @"
import pathlib, sys
sys.path.insert(0, r'$PSScriptRoot')
import sign_update
out, key = pathlib.Path(r'$work\files'), pathlib.Path(r'$((Resolve-Path $Key).Path)')
def put(name, body): (out / name).write_bytes(sign_update.signed(body, key))
new = sign_update.body('$Published', '5.99.1.100', changes=['決まり文句の打ち間違いを直します', '同じ読みの言葉を、文の前後から選び分けます', 'お知らせに、変わったところを書きます'])
put('good.txt', new)
put('few.txt', sign_update.body('$Published', '5.99.2.100', 1))
put('same.txt', sign_update.body('$Published', '$NewVersion'))
put('form1.txt', new.replace(b'asteria-update 2', b'asteria-update 1'))
(out / 'bad.txt').write_bytes(sign_update.signed(new, key).replace(b'5.99.1.100', b'5.99.9.100', 1))
"@
$OutputEncoding = [Text.UTF8Encoding]::new($false)  # 変更点の日本語が ? にならないように
$code | python -X utf8 -
if ($LASTEXITCODE -ne 0) { throw 'お知らせの情報を作れない' }

@'
$listener = New-Object Net.HttpListener
$listener.Prefixes.Add('http://localhost:8080/')
$listener.Start()
while ($true) {
  $ctx = $listener.GetContext()
  $path = $ctx.Request.Url.AbsolutePath
  if ($path -like '*/update/notice.txt' -and (Test-Path C:\www\notice.txt)) {
    $bytes = [IO.File]::ReadAllBytes('C:\www\notice.txt')
    $ctx.Response.OutputStream.Write($bytes, 0, $bytes.Length)
  } else { $ctx.Response.StatusCode = 404 }
  "$(Get-Date -Format HH:mm:ss) $path $($ctx.Response.StatusCode)" | Out-File C:\out\http.log -Append -Encoding utf8
  $ctx.Response.Close()
}
'@ | Set-Content "$work\script\server.ps1" -Encoding UTF8

@'
$ErrorActionPreference = 'Continue'
$o = 'C:\out'; $dir = 'C:\Program Files (x86)\Asteria'; $exe = "$dir\asteria_updater.exe"
$profileDir = "$env:USERPROFILE\AppData\LocalLow\Asteria"; $state = "$profileDir\update-state.txt"
New-Item -ItemType Directory -Force C:\www, $profileDir | Out-Null
function Say([string]$text) { "$(Get-Date -Format HH:mm:ss) $text" | Tee-Object "$o\result.txt" -Append }
trap { Say "止まった: $_ $($_.ScriptStackTrace)"; continue }
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Win -Name Api -MemberDefinition @"
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, int[] rect);
[DllImport("user32.dll")] public static extern void mouse_event(int flags, int x, int y, int data, IntPtr extra);
"@
[void][Win.Api]::SetProcessDPIAware()

function Shot([string]$name) {
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = New-Object Drawing.Bitmap $b.Width, $b.Height
  [Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $b.Size)
  $image.Save("$o\$name.png")
}
function Install([string]$name) {
  $t = Get-Date
  $p = Start-Process msiexec -ArgumentList '/i', "C:\files\$name.msi", '/qn', '/norestart', '/l*v', "$o\$name.log" -Wait -PassThru
  $v = (Get-Item "$dir\mozc_server.exe" -ErrorAction SilentlyContinue).VersionInfo.FileVersion
  Say "$name を入れた: 終了コード $($p.ExitCode)、$([int]((Get-Date) - $t).TotalSeconds) 秒、版 $v"
}
function Tasks([string]$when) {
  $service = New-Object -ComObject Schedule.Service; $service.Connect()
  $found = foreach ($t in 'UpdateCheck', 'UpdateInstall') {
    try {
      $x = [xml]$service.GetFolder('\Asteria').GetTask($t).Xml
      $who = $x.Task.Principals.Principal
      "$t(動かす人 $($who.GroupId)$($who.UserId)、権限 $($who.RunLevel)、引数 $($x.Task.Actions.Exec.Arguments)、起こし方 $(@($x.Task.Triggers.ChildNodes | ForEach-Object { "$($_.LocalName) $($_.Delay)$($_.Repetition.Interval)" }) -join '+'))"
    } catch { }
  }
  Say "${when}: タスク [$($found -join '、')]、update フォルダー $(Test-Path "$dir\update")"
}
function Check { (Start-Process $exe -ArgumentList '--check', '--now' -Wait -PassThru).ExitCode }
# 知らせる窓。なければ 0。
function Notice {
  $w = [Win.Api]::FindWindow([NullString]::Value, 'Asteria の新しい版')
  if ($w -ne [IntPtr]::Zero -and [Win.Api]::IsWindowVisible($w)) { $w } else { [IntPtr]::Zero }
}
function Shown { if ((Notice) -ne [IntPtr]::Zero) { '出ている' } else { '出ていない' } }
# 窓が出るまで待つ(20 秒まで)。初めての起動は遅い。
function Appear {
  $t = Get-Date
  while ((Notice) -eq [IntPtr]::Zero -and ((Get-Date) - $t).TotalSeconds -lt 20) { Start-Sleep -Milliseconds 200 }
  "$(Shown)($([Math]::Round(((Get-Date) - $t).TotalSeconds, 1)) 秒待った)"
}
# 窓が閉じるまでの秒数。
function WaitClosed([int]$limit) {
  $t = Get-Date
  while ((Notice) -ne [IntPtr]::Zero -and ((Get-Date) - $t).TotalSeconds -lt $limit) { Start-Sleep -Milliseconds 300 }
  [int]((Get-Date) - $t).TotalSeconds
}
# 前に確かめたことと、知らせたことを忘れさせる。
function Forget { Remove-Item $state -ErrorAction SilentlyContinue }
function RunTask {
  schtasks /run /tn \Asteria\UpdateCheck | Out-Null
  $service = New-Object -ComObject Schedule.Service; $service.Connect()
  $task = $service.GetFolder('\Asteria').GetTask('UpdateCheck')
  for ($i = 0; $i -lt 30; $i++) { Start-Sleep -Milliseconds 500; if ($task.State -ne 4) { break } }
  Start-Sleep 3
  $task.LastTaskResult
}
# 窓と設定画面のボタンは、部品を名前で探す方法では見つからない(Sandbox の中で試した)。いつも同じ所に出るので、場所で押す。
# 数は拡大率 100% での点。負の数は、画面の右下から。
$scale = [Drawing.Graphics]::FromHwnd([IntPtr]::Zero).DpiX / 96
function ClickAt([int]$x, [int]$y) {
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $px = [int]($x * $scale) + $(if ($x -lt 0) { $b.Width }); $py = [int]($y * $scale) + $(if ($y -lt 0) { $b.Height })
  [void][Win.Api]::SetCursorPos($px, $py); Start-Sleep -Milliseconds 300
  foreach ($flag in 2, 4) { [Win.Api]::mouse_event($flag, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 80 }
}
# 前に出ている窓の左上から数えた場所を押す(窓の出る場所が変わってもよいように)。
function ClickWindow([int]$x, [int]$y) {
  $r = New-Object 'int[]' 4
  [void][Win.Api]::GetWindowRect([Win.Api]::GetForegroundWindow(), $r)
  ClickAt ([int]($r[0] / $scale) + $x) ([int]($r[1] / $scale) + $y)
}
# 知らせる窓の、右下から数えた場所を押す。
function ClickNotice([int]$x, [int]$y) {
  $r = New-Object 'int[]' 4
  [void][Win.Api]::GetWindowRect((Notice), $r)
  ClickAt ([int]($r[2] / $scale) + $x) ([int]($r[3] / $scale) + $y)
}
function WaitDownload([int]$count, [string]$from) {
  for ($i = 0; $i -lt 45; $i++) {
    $files = @(Get-ChildItem "$env:USERPROFILE\Downloads" -File -ErrorAction SilentlyContinue)
    # Edge は、署名のない exe を受け取り終えても、残すかを聞く間は「未確認 ….crdownload」のままにする。中身は同じ。
    if (@($files | Where-Object Length -gt 1MB).Count -ge $count) { Start-Sleep 3; break }
    Start-Sleep 1
  }
  Shot "download-$from"
  # Edge が名前を変えている途中だと読めないので、少し待って読み直す。
  $lines = foreach ($f in $files) {
    for ($i = 0; $i -lt 5 -and -not ($hash = (Get-FileHash $f.FullName -ErrorAction SilentlyContinue).Hash); $i++) {
      Start-Sleep 1; $f = Get-ChildItem "$env:USERPROFILE\Downloads" -File | Where-Object Length -eq $f.Length | Select-Object -First 1
    }
    "$($f.Name) $($f.Length) $(if ($hash) { $hash.Substring(0, 16) } else { '読めない' })"
  }
  Say "${from}: 受け取ったもの [$($lines -join '、')]"
}

# 初めて開いた Edge の案内を出さない(試験のじゃまになる)。
reg add HKLM\SOFTWARE\Policies\Microsoft\Edge /v HideFirstRunExperience /t REG_DWORD /d 1 /f | Out-Null
Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\script\server.ps1' -WindowStyle Hidden
if (Test-Path C:\files\old.msi) { Install old; Tasks '前の版' }
Install new
Tasks '上から入れた後'
Copy-Item C:\files\updater.exe $exe -Force
if (Test-Path C:\files\tool.exe) {
  Get-Process mozc_tool -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1
  Copy-Item C:\files\tool.exe "$dir\mozc_tool.exe" -Force
  Start-Process $exe -ArgumentList '--register' -Wait
  Tasks '差し替えた後'
}

Say "情報がないとき: $(Check)(1 のはず)"
foreach ($case in @(@('bad', '署名を壊した情報', 1), @('form1', '前の形の情報', 1), @('same', '同じ版', 0), @('good', '新しい版', 10))) {
  Copy-Item "C:\files\$($case[0]).txt" C:\www\notice.txt -Force
  Say "$($case[1]): $(Check)($($case[2]) のはず)"
}
Say "「確かめる」だけでは窓は出ない: $(Shown)"

"[General]`r`nenabled=false" | Set-Content "$profileDir\update.ini" -Encoding ascii
Forget
Say "設定で切ったときのタスク: $(RunTask)(12 のはず)、窓は $(Shown)(出ないはず)"
Remove-Item "$profileDir\update.ini"

# 全画面のアプリの代わりに、画面の全体を覆う窓を前に出す。
function FullScreen {
  Start-Process powershell -PassThru -ArgumentList '-NoProfile', '-WindowStyle', 'Hidden', '-Command', "Add-Type -AssemblyName System.Windows.Forms; `$f = New-Object Windows.Forms.Form; `$f.FormBorderStyle = 'None'; `$f.WindowState = 'Maximized'; `$f.TopMost = `$true; `$f.BackColor = 'Black'; `$f.Add_Shown({ `$f.Activate() }); [void]`$f.ShowDialog()"
}
$game = FullScreen
Start-Sleep 6
Say "全画面のアプリが前にあるときのタスク: $(RunTask)(11 のはず)、窓は $(Shown)(出ないはず)"
Shot 'full-screen'
Stop-Process -Id $game.Id -Force; Start-Sleep 2

$result = RunTask
Say "新しい版があるときのタスク: $result(10 のはず)、窓は $(Appear)(出るはず)"
Start-Sleep 1; Shot 'notice'
Start-Sleep 10
Say "タスクが終わって 10 秒後、窓は $(Shown)(残っているはず)"
Say "20 時間たたないうちのタスク: $(RunTask)(0 のはず)"
ClickNotice -366 -115  # 「ダウンロード」
WaitDownload 1 '窓'
Say "押した後、窓は $(Shown)(閉じるはず)"

(Get-Content $state) -replace '^last_check=.*', 'last_check=1' | Set-Content $state -Encoding ascii
Say "同じ版をもう一度見つけたタスク: $(RunTask)(10 のはず)、窓は $(Shown)(出ないはず)"
Copy-Item C:\files\few.txt C:\www\notice.txt -Force
"last_check=1`nlot=5.99.2.100 50" | Set-Content $state -Encoding ascii
Say "くじに外れた PC のタスク: $(RunTask)(10 のはず)、窓は $(Shown)(出ないはず)"

Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force
Copy-Item C:\files\good.txt C:\www\notice.txt -Force
Forget
Say "何も押さないとき: $(RunTask)、窓は $(Appear)、$(WaitClosed 90) 秒で閉じた(60 秒ほどのはず)"
Forget
$seen = "$(RunTask)、窓は $(Appear)"
$game = FullScreen
Say "窓が出ている間に全画面のアプリが前に来たとき: $seen、$(WaitClosed 40) 秒で閉じた(アプリの起動を含めて数秒のはず)"
Shot 'full-screen-after'
Stop-Process -Id $game.Id -Force; Start-Sleep 2
Forget
Say "もう一度: $(RunTask)、窓は $(Appear)"
ClickNotice -258 -51  # 「今後は知らせない」
Start-Sleep 2
Say "「今後は知らせない」の後、窓は $(Shown)、設定 [$((Get-Content "$profileDir\update.ini" -ErrorAction SilentlyContinue) -join ' ')]、タスク $(RunTask)(12 のはず)"

# 設定画面。お知らせを切ってあれば出さず、入れてあれば、開いたときに知らせる。
if (Test-Path C:\webview2) {
  Copy-Item C:\webview2 C:\webview2-local -Recurse
  $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = 'C:\webview2-local'
}
foreach ($case in 'off', 'on') {
  if ($case -eq 'on') { Remove-Item "$profileDir\update.ini" -ErrorAction SilentlyContinue }
  Start-Process "$dir\mozc_tool.exe" -ArgumentList '--mode=config_dialog'
  Start-Sleep 15
  Shot "settings-$case"
  if ($case -eq 'off') { Get-Process mozc_tool -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 2 }
}
[Windows.Forms.SendKeys]::SendWait('{TAB}'); Start-Sleep -Milliseconds 300
[Windows.Forms.SendKeys]::SendWait('{ENTER}')  # 「ダウンロード」(はじめは「キャンセル」が選ばれている)
WaitDownload 2 '設定'
Get-Process mozc_tool -ErrorAction SilentlyContinue | Stop-Process

$p = Start-Process msiexec -ArgumentList '/x', 'C:\files\new.msi', '/qn', '/norestart' -Wait -PassThru
Tasks "消した後(終了コード $($p.ExitCode))"
'done' | Out-File "$o\done.txt" -Encoding utf8
# 中から電源を切る。外から窓のプロセスを止めると、中の Windows だけが残る(2026-12-24)。
Stop-Computer -Force
'@ | Set-Content "$work\script\run.ps1" -Encoding UTF8

# 設定画面は Edge の表示部品(WebView2)で開く。Sandbox には入っていないので、この PC のものを渡す。
$webView = Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application" -Directory -ErrorAction SilentlyContinue |
  Where-Object Name -match '^[\d.]+$' | Sort-Object { [version]$_.Name } | Select-Object -Last 1
$folders = [ordered]@{ "$work\files" = 'C:\files'; "$work\script" = 'C:\script' }
if ($webView) { $folders[$webView.FullName] = 'C:\webview2' }
$mapped = foreach ($k in $folders.Keys) {
  "    <MappedFolder><HostFolder>$k</HostFolder><SandboxFolder>$($folders[$k])</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>"
}
@"
<Configuration>
  <MappedFolders>
$($mapped -join "`n")
    <MappedFolder><HostFolder>$outFull</HostFolder><SandboxFolder>C:\out</SandboxFolder><ReadOnly>false</ReadOnly></MappedFolder>
  </MappedFolders>
  <LogonCommand><Command>powershell -NoProfile -ExecutionPolicy Bypass -File C:\script\run.ps1</Command></LogonCommand>
  <Networking>Enable</Networking>
  <MemoryInMB>8192</MemoryInMB>
</Configuration>
"@ | Set-Content "$work\test.wsb" -Encoding UTF8
Start-Process $sandbox -ArgumentList "`"$work\test.wsb`""

$deadline = (Get-Date).AddMinutes($TimeoutMinutes)
while (-not (Test-Path "$outFull\done.txt")) {
  if ((Get-Date) -gt $deadline) { throw "時間内に終わらなかった($TimeoutMinutes 分)。Sandbox の窓と $outFull\result.txt を見る" }
  Start-Sleep -Seconds 3
}
for ($i = 0; $i -lt 60 -and (Get-Process vmmemWindowsSandbox -ErrorAction SilentlyContinue); $i++) { Start-Sleep 1 }
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Get-Content "$outFull\result.txt" -Encoding UTF8
Get-Content "$outFull\http.log" -Encoding UTF8
