# Asteria日本語入力の「AI のモデル」の MSI を作る(docs/adr/0098)。
#
# 使い方: pwsh mozc/models-addon/build_addon.ps1 -ModelDir <3 つの GGUF のフォルダー> -Out AsteriaModels64.msi [-Wix wix]
# 公開した後、モデルが変わらない間は作り直さない(mozc/tools/parts.py)。作り直すと、更新する人が全員受け取り直す。
param(
  [Parameter(Mandatory = $true)][string]$ModelDir,
  [string]$Out = 'AsteriaModels64.msi',
  [string]$Wix = 'wix'
)
$ErrorActionPreference = 'Stop'
# MSI の版: 1.<作り直しの回数>.0。モデルを変えたら真ん中を上げる。
$AddonVersion = '1.0.0'

foreach ($name in 'genmai-310M-q8_0.gguf', 'tinyswallow-1.5b-q5_k_m.gguf', 'zenz-v2.5-small-q8_0.gguf') {
  $p = Join-Path $ModelDir $name
  if (-not (Test-Path $p)) { throw "$name がない: $ModelDir" }
  Write-Host "$name $((Get-Item $p).Length) $((Get-FileHash $p -Algorithm SHA256).Hash.ToLower())"
}
& $Wix build -nologo -arch x64 -d "AddonVersion=$AddonVersion" -d "ModelDir=$(Resolve-Path $ModelDir)" `
  -o $Out (Join-Path $PSScriptRoot 'AsteriaModels.wxs')
if ($LASTEXITCODE -ne 0) { throw 'wix build に失敗した' }
$size = (Get-Item $Out).Length
if ($size -gt 1.8GB) { throw "$Out が 1.8 GiB を超えた($size)" }
Write-Host "$Out $([math]::Round($size / 1MB)) MB"
