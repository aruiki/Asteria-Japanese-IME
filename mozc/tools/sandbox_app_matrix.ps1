<#
.SYNOPSIS
  アプリの表(app_matrix.py)を、手元で作った MSI で Windows Sandbox の中だけで動かす。

  GitHub の「App matrix」は main に入った後の MSI しか試せない。画面の見え方を main に入れる前に確かめるときに使う。
  Sandbox の窓が開くので、使っている人がいる PC では、先に知らせる。窓は最小化しない(画面が撮れなくなる)。

  powershell -File mozc/tools/sandbox_app_matrix.ps1 -Msi D:\x\AsteriaModels64.msi, D:\x\Asteria64.msi `
    -Out D:\x\apps -Apps edge,chrome,richedit -Cases mistake_notice,mistake_left -Python C:\Python312 -Packages D:\venv\Lib\site-packages

  -Python は Python を入れたフォルダー(venv ではない方)、-Packages は Pillow の入った site-packages。
  Chrome は、手元に入っていれば読み取り専用で見せる。Sandbox には Edge しか入っていない。メモ帳(ストア版)もない。
  -Engine に engine_stub.dll(mozc/tools/engine_stub.rs)を渡すと、AI の代わりに使い、校正の AI の項目(proofread_ai…)も試す。
  結果は <Out> に入る(apps.md・apps.json・画面の *.png・log.txt)。同時に 1 つしか動かない。
  外れがあれば 1 で終わる。
  途中でやめるときは、wsb list で出る番号を wsb stop --id に渡し、<Out> に done.txt を置く。次は 10 秒ほど空けて始める(すぐに始めると、
  窓だけが開いて、中の Windows が起動しない)。
#>
param(
  [Parameter(Mandatory = $true)][string[]]$Msi,
  [Parameter(Mandatory = $true)][string]$Out,
  [Parameter(Mandatory = $true)][string]$Python,
  [Parameter(Mandatory = $true)][string]$Packages,
  [string]$Apps = 'edge,edge_editable,chrome,wpf,edit,richedit',
  [string]$Cases = '',
  [string]$Engine = '',
  [int]$TimeoutMinutes = 30
)
$ErrorActionPreference = 'Stop'
$Msi = $Msi -split ',' | ForEach-Object { $_.Trim() }  # -File で呼ぶと、並べたものが 1 つの文字列で来る
$sandbox = Join-Path $env:WINDIR 'System32\WindowsSandbox.exe'
if (-not (Test-Path $sandbox)) { throw 'Windows サンドボックスが入っていない(Windows の機能で有効にする)' }
if (Get-Process vmmemWindowsSandbox -ErrorAction SilentlyContinue) { throw 'Sandbox がもう開いている。閉じてからやり直す' }

New-Item -ItemType Directory -Force $Out | Out-Null
$outFull = (Resolve-Path $Out).Path
Get-ChildItem $outFull -File | Remove-Item
# 作業用のフォルダは結果のフォルダと同じドライブに置く(大きい MSI をハードリンクで渡せるように)。
$work = "$outFull.work"
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$work\msi", "$work\script" | Out-Null
$names = foreach ($m in $Msi) {
  $src = (Resolve-Path $m).Path; $leaf = Split-Path $src -Leaf
  try { New-Item -ItemType HardLink -Path "$work\msi\$leaf" -Target $src | Out-Null } catch { Copy-Item $src "$work\msi\$leaf" }
  "C:\msi\$leaf"
}

$setEngine = ''
if ($Engine) {
  Copy-Item (Resolve-Path $Engine).Path "$work\script\engine.dll"
  # どのアプリから起動した変換サーバーも、代わりのエンジンを使う。mitsume は、エンジンを使うかどうかの見分けにだけ要る。
  $setEngine = @'
foreach ($n in 'ASTERIA_ENGINE_DLL', 'ASTERIA_MITSUME_DLL') {
  [Environment]::SetEnvironmentVariable($n, 'C:\script\engine.dll', 'Machine'); Set-Item "env:$n" 'C:\script\engine.dll'
}
'@
}
$list = ($names | ForEach-Object { "'$_'" }) -join ', '
$caseArgs = if ($Cases) { ", '--cases', '$Cases'" } else { '' }
@"
`$env:PYTHONUTF8 = '1'; `$env:PYTHONDONTWRITEBYTECODE = '1'; `$env:PYTHONPATH = 'C:\packages'
$setEngine
`$argv = @('-u', 'C:\repo\mozc\tools\app_matrix.py', '--msi', $list, '--out', 'C:\result', '--apps', '$Apps'$caseArgs)
& C:\python\python.exe @argv 2>&1 | ForEach-Object { "`$_" } | Out-File C:\out\log.txt -Encoding utf8
"exit=`$LASTEXITCODE" | Out-File C:\out\log.txt -Append -Encoding utf8
Copy-Item C:\result\* C:\out -Include *.json, *.md, *.png, *.log -ErrorAction SilentlyContinue
'done' | Out-File C:\out\done.txt -Encoding utf8
# 中から電源を切る。外から窓のプロセスを止めると、中の Windows だけが残る(2026-12-24)。
Stop-Computer -Force
"@ | Set-Content "$work\script\run.ps1" -Encoding UTF8

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$folders = [ordered]@{ "$work\msi" = 'C:\msi'; "$work\script" = 'C:\script'; $Python = 'C:\python'; $Packages = 'C:\packages'; $repo = 'C:\repo' }
$chrome = 'C:\Program Files\Google\Chrome'
if (Test-Path $chrome) { $folders[$chrome] = $chrome }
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
  <MemoryInMB>8192</MemoryInMB>
</Configuration>
"@ | Set-Content "$work\test.wsb" -Encoding UTF8
Start-Process $sandbox -ArgumentList "`"$work\test.wsb`""

$deadline = (Get-Date).AddMinutes($TimeoutMinutes)
while (-not (Test-Path "$outFull\done.txt")) {
  if ((Get-Date) -gt $deadline) { throw "時間内に終わらなかった($TimeoutMinutes 分)。Sandbox の窓と $outFull\log.txt を見る" }
  Start-Sleep -Seconds 5
}
for ($i = 0; $i -lt 60 -and (Get-Process vmmemWindowsSandbox -ErrorAction SilentlyContinue); $i++) { Start-Sleep 1 }
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Get-Content "$outFull\apps.md" -Encoding UTF8 -ErrorAction SilentlyContinue
$log = @(Get-Content "$outFull\log.txt" -Encoding UTF8)
$log | Select-Object -Last 12
if ($log[-1] -ne 'exit=0') { exit 1 }
