# Asteria日本語入力の追加パッケージ「GPU のない PC の変換(mitsume)」を作る(docs/adr/0096)。
#
# モデルは training/mitsume/fetch.sh(版と SHA-256 を固定)、DLL は training/mitsume/build_dll.sh(コミットを固定)で
# 用意したものを渡す。ここではもう一度 SHA-256 を確かめ、NOTICE を添えて AsteriaMitsume64.msi にする。
#
# 使い方: pwsh mozc/mitsume-addon/build_addon.ps1 -ModelDir <mitsume のフォルダ> -Dll <mitsume_ggml.dll> -Out AsteriaMitsume64.msi [-Wix wix]
param(
  [Parameter(Mandatory = $true)][string]$ModelDir,
  [Parameter(Mandatory = $true)][string]$Dll,
  [string]$Out = 'AsteriaMitsume64.msi',
  [string]$Wix = 'wix',
  [string]$Work = (Join-Path ([IO.Path]::GetTempPath()) 'asteria-mitsume-addon')
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$repo = Resolve-Path (Join-Path $here '..\..')
# MSI の版: 1.<作り直しの回数>.0。モデルか DLL を変えたら真ん中を上げる。
$AddonVersion = '1.0.0'

# モデルのファイルは training/mitsume/mitsume-v1-medium.sha256 と同じものだけを使う。
$sums = Get-Content (Join-Path $repo 'training\mitsume\mitsume-v1-medium.sha256') | Where-Object { $_.Trim() }
if (Test-Path $Work) { Remove-Item -Recurse -Force $Work }
$src = New-Item -ItemType Directory -Force $Work
$dst = New-Item -ItemType Directory -Force (Join-Path $src 'mitsume')
foreach ($line in $sums) {
  $want, $name = $line -split '\s+', 2
  $p = Join-Path $ModelDir $name
  if (-not (Test-Path $p)) { throw "$name がない: $ModelDir" }
  $got = (Get-FileHash $p -Algorithm SHA256).Hash.ToLower()
  if ($got -ne $want) { throw "$name の SHA-256 が違う: $got" }
  Copy-Item $p $dst
}
Copy-Item (Join-Path $here 'NOTICE-mitsume.txt') $dst
Copy-Item $Dll (Join-Path $src 'mitsume_ggml.dll')

& $Wix build -nologo -arch x64 -d "AddonVersion=$AddonVersion" -d "SrcDir=$src" `
  -o $Out (Join-Path $here 'AsteriaMitsume.wxs')
if ($LASTEXITCODE -ne 0) { throw 'wix build に失敗した' }
Get-Item $Out | ForEach-Object { Write-Host "$($_.FullName) $([math]::Round($_.Length / 1MB)) MB" }
