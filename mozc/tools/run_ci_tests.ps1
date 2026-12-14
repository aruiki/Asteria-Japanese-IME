<#
.SYNOPSIS
  CI(.github/workflows/mozc-windows.yml)と同じテストを手元の Mozc の木で回す(カード 100)。

  テストの一覧は workflow の「bazelisk test」の行から毎回読むので、CI にテストが足されても直さずに済む。
  Qt を使う画面のテストも、CI と同じく画面なし(offscreen)で回す。

  powershell -File mozc/tools/run_ci_tests.ps1 -Tree D:\Asteria\mozc\trees\<名前>\src

  結果: -Log のファイル(既定 D:\Asteria\logs\ci-tests-<時刻>.log)。最後の行が exit=0 なら全部通った。
#>
param(
  [Parameter(Mandatory = $true)][string]$Tree,
  [string]$Log = (Join-Path 'D:\Asteria\logs' ("ci-tests-{0}.log" -f (Get-Date -Format 'yyyyMMdd-HHmmss'))),
  [string]$Llvm = 'D:/Asteria/mozc/base/src/third_party/llvm',
  [string]$DiskCache = 'D:/Asteria/cache/bazel'
)
$ErrorActionPreference = 'Stop'
# 古い場所(消した C:\dev など)が残っていたら使わない。
if (-not $env:BAZELISK_HOME -or -not (Test-Path $env:BAZELISK_HOME)) { $env:BAZELISK_HOME = 'D:\Asteria\cache\bazelisk' }

$workflow = Join-Path $PSScriptRoot '..\..\.github\workflows\mozc-windows.yml'
$targets = Select-String -Path $workflow -Pattern 'bazelisk test ' |
  ForEach-Object { [regex]::Matches($_.Line, '//[\w/]+:\w+') | ForEach-Object { $_.Value } } |
  Sort-Object -Unique
if (-not $targets) { throw "テストの一覧を読めない: $workflow" }

New-Item -ItemType Directory -Force (Split-Path $Log) | Out-Null
Set-Location $Tree
$qt = Join-Path $Tree 'third_party\qt'
$env:PATH = "$qt\bin;$env:PATH"
$env:QT_PLUGIN_PATH = "$qt\plugins"
$bazelArgs = @('test') + $targets + @('--config', 'release_build',
  "--repo_env=BAZEL_LLVM=$Llvm", "--disk_cache=$DiskCache",
  '--define=asteria_name_lexicon=true', '--test_output=errors',
  "--test_env=PATH=$qt\bin", "--test_env=QT_PLUGIN_PATH=$qt\plugins", '--test_env=QT_QPA_PLATFORM=offscreen')
"テスト $($targets.Count) 本: $Tree" | Out-File -Encoding utf8 $Log
# bazel は経過を標準エラーに書く。PowerShell 5.1 は Stop のままだとそれで止まるので、ここだけ続ける。
$ErrorActionPreference = 'Continue'
# *>> は UTF-16 で足すので、頭の行(UTF-8)と混ざって読めなくなる。UTF-8 にそろえて書く。
& bazelisk @bazelArgs 2>&1 | ForEach-Object { "$_" } | Out-File -Append -Encoding utf8 $Log
$code = $LASTEXITCODE
"exit=$code" | Out-File -Append -Encoding utf8 $Log
Write-Output "テスト $($targets.Count) 本、exit=$code、記録: $Log"
exit $code
