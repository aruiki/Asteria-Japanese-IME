<#
.SYNOPSIS
  Windows Sandbox で「古い版を入れる → 新しい版を入れる」を試し、入力方式の登録・一覧・
  「インストールされているアプリ」・ファイルの前後を記録する(2026-12-01)。

  実機を汚さずに、更新の経路(Rust 版 v5.5.x → Mozc 版など)を確かめるための道具。Sandbox の中は
  管理者なので、UAC は出ない。閉じると Sandbox の中身は消える。

  powershell -File mozc/tools/sandbox_upgrade_test.ps1 -Old D:\dev\rollback-5.5.3\Asteria64.msi `
    -New D:\dev\test-msi\Asteria-5.6.0-test4-x64.msi -Out D:\dev\test-msi\sbx-out

  -Old・-New には、順に入れるものを並べられる(例: 本体の MSI と高速化の MSI)。.msi は msiexec /qn、
  .exe(Asteria-Setup.exe)は /quiet で動かす。.exe には同じフォルダーの *.msi も渡す(Burn は exe の隣の
  同じ名前の MSI を、受け取らずに使う)。Sandbox は手元の GPU のドライバーを引き継ぐ(2026-12-18 に確認。nvcuda.dll が見える)ので、NVIDIA の PC では
  Setup.exe は高速化を入れ、mitsume(GPU のない PC 向け)は入れない。mitsume を試すときは MSI を -New に並べる。

  結果: <Out>\0-clean.txt・1-old.txt・2-new.txt(状態)、old-<n>.log・new-<n>.log(詳しいログ)、exit.txt。
  新しい版の設定画面も撮る(settings-<ページ>-<上から何枚目>.png)。使っている PC で新しい版の mozc_tool を開くと、動いている
  変換サーバーが起動し直されるので、ここで見る。画面だけを見るときは、-Old を付けずに本体の MSI だけを -New に渡す。
  Windows の機能「Windows サンドボックス」が要る。同時に 1 つしか動かない。
#>
param(
  [string[]]$Old = @(),
  [Parameter(Mandatory = $true)][string[]]$New,
  [Parameter(Mandatory = $true)][string]$Out,
  [int]$TimeoutMinutes = 40
)
$ErrorActionPreference = 'Stop'

$sandbox = Join-Path $env:WINDIR 'System32\WindowsSandbox.exe'
if (-not (Test-Path $sandbox)) { throw 'Windows サンドボックスが入っていない(Windows の機能で有効にする)' }
# 窓を閉じても、中の Windows(vmmemWindowsSandbox)が残っていることがある。
if (Get-Process vmmemWindowsSandbox -ErrorAction SilentlyContinue) { throw 'Sandbox がもう開いている。閉じてからやり直す' }
foreach ($m in $Old + $New) { if (-not (Test-Path $m)) { throw "ない: $m" } }

New-Item -ItemType Directory -Force $Out | Out-Null
$outFull = (Resolve-Path $Out).Path
Get-ChildItem $outFull -File | Remove-Item
# 作業用のフォルダは結果のフォルダと同じドライブに置く(1.5 GB の MSI をハードリンクで渡せるように)。
$work = "$outFull.work"
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
$oldDir = Join-Path $work 'old'; $newDir = Join-Path $work 'new'; $scriptDir = Join-Path $work 'script'
New-Item -ItemType Directory -Force $oldDir, $newDir, $scriptDir | Out-Null

function Add-File([string]$src, [string]$dir) {
  $dest = Join-Path $dir (Split-Path $src -Leaf)
  if (Test-Path $dest) { return }
  # 別のドライブならコピーする。
  try { New-Item -ItemType HardLink -Path $dest -Target (Resolve-Path $src).Path | Out-Null }
  catch { Copy-Item $src $dest }
}
# 1 つずつ別のフォルダー(old\1、old\2 …)に置き、Sandbox の中で順に入れる。
foreach ($set in @(@{ Items = $Old; Dir = $oldDir }, @{ Items = $New; Dir = $newDir })) {
  $i = 0
  foreach ($item in $set.Items) {
    $i++
    $dir = Join-Path $set.Dir $i
    New-Item -ItemType Directory -Force $dir | Out-Null
    Add-File $item $dir
    if ($item -like '*.exe') {
      Get-ChildItem (Split-Path (Resolve-Path $item).Path) -Filter '*.msi' | ForEach-Object { Add-File $_.FullName $dir }
    }
  }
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
  $lines += '--- installed apps (SystemComponent=1 is hidden)'
  foreach ($v in 'Registry64', 'Registry32') {
    $u = [Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine', $v).OpenSubKey('SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall')
    foreach ($n in $u.GetSubKeyNames()) {
      $k = $u.OpenSubKey($n); $d = $k.GetValue('DisplayName')
      if ($d -like '*Asteria*') { $lines += "$v $n $d $($k.GetValue('DisplayVersion')) SystemComponent=$($k.GetValue('SystemComponent'))" }
    }
  }
  $lines += '--- files'
  foreach ($d in 'C:\Program Files\Asteria', 'C:\Program Files (x86)\Asteria') {
    if (Test-Path $d) {
      $lines += "$d : $((Get-ChildItem $d -Recurse -File).Count) files"
      $lines += Get-ChildItem $d -Recurse -Include '*tip*', 'asteria_engine.dll', '*.dict', 'ggml-cuda.dll' | ForEach-Object FullName
    }
  }
  $lines += '--- pending delete at reboot'
  $lines += (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' -Name PendingFileRenameOperations -ErrorAction SilentlyContinue).PendingFileRenameOperations | Where-Object { $_ }
  $lines | Out-File $f -Encoding utf8
}
function Install-Set([string]$name) {
  foreach ($d in Get-ChildItem "C:\$name" -Directory | Sort-Object { [int]$_.Name }) {
    $exe = Get-ChildItem $d.FullName -Filter '*.exe' | Select-Object -First 1
    $log = "$o\$name-$($d.Name).log"
    if ($exe) {
      $p = Start-Process $exe.FullName -ArgumentList '/quiet', '/norestart', '/log', $log -Wait -PassThru
      $what = $exe.Name
    } else {
      $msi = Get-ChildItem $d.FullName -Filter '*.msi' | Select-Object -First 1
      $p = Start-Process msiexec -ArgumentList '/i', "`"$($msi.FullName)`"", '/qn', '/norestart', '/l*v', $log -Wait -PassThru
      $what = $msi.Name
    }
    "$name $($d.Name) $what exit $($p.ExitCode)" | Out-File "$o\exit.txt" -Append -Encoding utf8
  }
}
Dump '0-clean'
Install-Set 'old'
Dump '1-old'
Install-Set 'new'
Dump '2-new'
# 新しい版の設定画面を、ページごとに上から下まで撮る(Ctrl+Tab で次のページへ移る)。
$tool = 'C:\Program Files (x86)\Asteria\mozc_tool.exe'
if (Test-Path $tool) {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  Add-Type -Namespace Win -Name Api -MemberDefinition @"
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, int[] rect);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(int flags, int x, int y, int data, int extra);
"@
  [void][Win.Api]::SetProcessDPIAware()  # 付けないと、拡大した画面の左上だけが撮れる
  if (Test-Path 'C:\webview2') {  # ネットワークの場所からは動かないので、写してから使う
    Copy-Item 'C:\webview2' 'C:\webview2-local' -Recurse
    $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = 'C:\webview2-local'
  }
  Start-Process $tool -ArgumentList '--mode=config_dialog'
  Start-Sleep 20
  $r = New-Object 'int[]' 4
  [void][Win.Api]::GetWindowRect([Win.Api]::GetForegroundWindow(), $r)
  $size = New-Object Drawing.Size ($r[2] - $r[0]), ($r[3] - $r[1])
  foreach ($page in 1..5) {
    foreach ($part in 1..4) {
      $image = New-Object Drawing.Bitmap $size.Width, $size.Height
      [Drawing.Graphics]::FromImage($image).CopyFromScreen($r[0], $r[1], 0, 0, $size)
      $image.Save("$o\settings-$page-$part.png")
      [void][Win.Api]::SetCursorPos($r[0] + $size.Width * 0.6, $r[1] + $size.Height * 0.6)
      [Win.Api]::mouse_event(0x0800, 0, 0, -600, 0)  # 下へ 5 目盛り
      Start-Sleep -Milliseconds 700
    }
    [Windows.Forms.SendKeys]::SendWait('^{TAB}')
    Start-Sleep 1
  }
}
'done' | Out-File "$o\done.txt" -Encoding utf8
# 中から電源を切る。外から窓のプロセスを止めると、中の Windows だけが残る(2026-12-24)。
Stop-Computer -Force
'@
Set-Content -Path (Join-Path $scriptDir 'run.ps1') -Value $inner -Encoding UTF8

# 設定画面は Edge の表示部品(WebView2)で開く。Sandbox には入っていないので、この PC のものを渡す(なければ古い形の画面になる)。
$webView = Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application" -Directory -ErrorAction SilentlyContinue |
  Where-Object Name -match '^[\d.]+$' | Sort-Object { [version]$_.Name } | Select-Object -Last 1
$webViewFolder = if ($webView) {
  "<MappedFolder><HostFolder>$($webView.FullName)</HostFolder><SandboxFolder>C:\webview2</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>"
}

$wsb = @"
<Configuration>
  <MappedFolders>
    <MappedFolder><HostFolder>$oldDir</HostFolder><SandboxFolder>C:\old</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$newDir</HostFolder><SandboxFolder>C:\new</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$scriptDir</HostFolder><SandboxFolder>C:\script</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$outFull</HostFolder><SandboxFolder>C:\out</SandboxFolder><ReadOnly>false</ReadOnly></MappedFolder>
    $webViewFolder
  </MappedFolders>
  <LogonCommand><Command>powershell -NoProfile -ExecutionPolicy Bypass -File C:\script\run.ps1</Command></LogonCommand>
  <MemoryInMB>8192</MemoryInMB>
</Configuration>
"@
$wsbPath = Join-Path $work 'test.wsb'
Set-Content -Path $wsbPath -Value $wsb -Encoding UTF8
Start-Process $sandbox -ArgumentList "`"$wsbPath`""

$deadline = (Get-Date).AddMinutes($TimeoutMinutes)
while (-not (Test-Path (Join-Path $outFull 'done.txt'))) {
  if ((Get-Date) -gt $deadline) { throw "時間内に終わらなかった($TimeoutMinutes 分)。Sandbox の窓を見る" }
  Start-Sleep -Seconds 15
}
for ($i = 0; $i -lt 60 -and (Get-Process vmmemWindowsSandbox -ErrorAction SilentlyContinue); $i++) { Start-Sleep 1 }
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Get-Content (Join-Path $outFull 'exit.txt')
foreach ($n in '1-old', '2-new') { Get-Content (Join-Path $outFull "$n.txt") }
