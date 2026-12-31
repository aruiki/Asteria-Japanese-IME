<#
.SYNOPSIS
  新しい版のお知らせ(docs/adr/0105)を、Windows Sandbox の中で最初から最後まで試す。7 分ほど。窓が開くので、使っている人には先に知らせる。

  1. -Old(公開中の版)を入れ、その上から -New を入れる。前の版の「SYSTEM で入れるタスク」と置き場が消え、確かめるタスクだけが
     利用者の権限で残ることを見る。
  2. 署名を壊した情報・前の形の情報・情報がないとき・同じ版・新しい版で、「確かめる」の答えを見る。
  3. タスクを起こし、通知が版ごとに 1 回だけ出ること、設定で止まること、くじに外れた PC には出ないことを見る。
  4. 通知と設定画面の「ダウンロード」を押し、ブラウザーが GitHub の Asteria-Setup.exe を受け取ることを見る(回線を使う。本物を受け取るが、開かない)。
  5. 消して、タスクとフォルダーが残らないことを見る。

  お知らせの情報は、GitHub の代わりに Sandbox の中の http://localhost:8080 に置く。-Updater は、そこを見に行く試しの更新役:
  cargo rustc --release -p asteria-updater --bin asteria_updater --features test-source -- -C target-feature=+crt-static
  (ASTERIA_UPDATE_TEST_KEY に -Key の公開鍵)。-New を入れた後に差し替える。違うのは、見に行く先と鍵だけ。

  powershell -File mozc/tools/sandbox_update_notice_test.ps1 -Old D:\t\old.msi -New D:\t\new.msi -NewVersion 5.16.6660.100 `
    -Updater D:\t\asteria_updater_test.exe -Key D:\t\test.pem -Out D:\t\out
#>
param(
  # 前の版。付けなければ、-New だけを入れる(お知らせだけを見るとき。4 分)。
  [string]$Old,
  [Parameter(Mandatory = $true)][string]$New,
  [Parameter(Mandatory = $true)][string]$NewVersion,
  [Parameter(Mandatory = $true)][string]$Updater,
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
foreach ($pair in @(@($Old, 'old.msi'), @($New, 'new.msi'), @($Updater, 'updater.exe'))) {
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
new = sign_update.body('$Published', '5.99.1.100')
put('good.txt', new)
put('few.txt', sign_update.body('$Published', '5.99.2.100', 1))
put('same.txt', sign_update.body('$Published', '$NewVersion'))
put('form1.txt', new.replace(b'asteria-update 2', b'asteria-update 1'))
(out / 'bad.txt').write_bytes(sign_update.signed(new, key).replace(b'5.99.1.100', b'5.99.9.100', 1))
"@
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
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, int[] rect);
[DllImport("user32.dll")] public static extern void mouse_event(int flags, int x, int y, int data, IntPtr extra);
"@
[void][Win.Api]::SetProcessDPIAware()
[void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]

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
      "$t(動かす人 $($who.GroupId)$($who.UserId)、権限 $($who.RunLevel)、引数 $($x.Task.Actions.Exec.Arguments))"
    } catch { }
  }
  Say "${when}: タスク [$($found -join '、')]、update フォルダー $(Test-Path "$dir\update")"
}
function Check { (Start-Process $exe -ArgumentList '--check', '--now' -Wait -PassThru).ExitCode }
function Toasts { @([Windows.UI.Notifications.ToastNotificationManager]::History.GetHistory('Aruiki.Asteria.Support')) }
function RunTask {
  schtasks /run /tn \Asteria\UpdateCheck | Out-Null
  $service = New-Object -ComObject Schedule.Service; $service.Connect()
  $task = $service.GetFolder('\Asteria').GetTask('UpdateCheck')
  for ($i = 0; $i -lt 30; $i++) { Start-Sleep -Milliseconds 500; if ($task.State -ne 4) { break } }
  $task.LastTaskResult
}
# 通知と設定画面のボタンは、部品を名前で探す方法では見つからない(Sandbox の中で試した)。いつも同じ所に出るので、場所で押す。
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

Say "情報がないとき: $(Check)(1 のはず)"
foreach ($case in @(@('bad', '署名を壊した情報', 1), @('form1', '前の形の情報', 1), @('same', '同じ版', 0), @('good', '新しい版', 10))) {
  Copy-Item "C:\files\$($case[0]).txt" C:\www\notice.txt -Force
  Say "$($case[1]): $(Check)($($case[2]) のはず)"
}
Say "「確かめる」だけでは通知は出ない: $((Toasts).Count) 件(0 のはず)"

"[General]`r`nenabled=false" | Set-Content "$profileDir\update.ini" -Encoding ascii
Remove-Item $state -ErrorAction SilentlyContinue
Say "設定で切ったときのタスク: $(RunTask)(12 のはず)、通知 $((Toasts).Count) 件(0 のはず)"
Remove-Item "$profileDir\update.ini"

$result = RunTask
$count = (Toasts).Count
Toasts | ForEach-Object { $_.Content.GetXml() } | Out-File "$o\toast.xml" -Encoding utf8
Say "新しい版があるときのタスク: $result(10 のはず)、通知 $count 件(1 のはず)"
Start-Sleep 2; Shot 'toast'
ClickAt -283 -93  # 「ダウンロード」
WaitDownload 1 '通知'

Say "20 時間たたないうちのタスク: $(RunTask)(0 のはず)"
[Windows.UI.Notifications.ToastNotificationManager]::History.Clear('Aruiki.Asteria.Support')
(Get-Content $state) -replace '^last_check=.*', 'last_check=1' | Set-Content $state -Encoding ascii
Say "同じ版をもう一度見つけたタスク: $(RunTask)(10 のはず)、通知 $((Toasts).Count) 件(0 のはず)"
Copy-Item C:\files\few.txt C:\www\notice.txt -Force
"last_check=1`nlot=5.99.2.100 50" | Set-Content $state -Encoding ascii
Say "くじに外れた PC のタスク: $(RunTask)(10 のはず)、通知 $((Toasts).Count) 件(0 のはず)"

# 設定画面の「更新を確認」。
if (Test-Path C:\webview2) {
  Copy-Item C:\webview2 C:\webview2-local -Recurse
  $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = 'C:\webview2-local'
}
Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force  # 前にあると、設定画面が隠れる
Start-Process "$dir\mozc_tool.exe" -ArgumentList '--mode=config_dialog'
Start-Sleep 12
ClickWindow 117 238; Start-Sleep 1  # 「一般」のページ
ClickWindow 802 675; Start-Sleep 5  # 「更新を確認」(専用 GPU のある PC での場所。ないと「メモリ」の欄が出ず、106 上になる)
Shot 'settings'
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
