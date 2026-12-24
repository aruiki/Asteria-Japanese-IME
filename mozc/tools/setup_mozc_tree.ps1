<#
.SYNOPSIS
Asteria のパッチを当てた Mozc の作業ツリーを作り、評価用のバイナリを名前を付けて保存する(2026-11-23)。

.DESCRIPTION
手で作ると、固定コミットの取り出し・パッチ・third_party の接合点・未追跡のデータ(モデル・短文語彙・連語)・
BAZEL_LLVM・runfiles の写しを毎回そろえることになる。この 1 本でそろえる。

  1. 作業ツリー: -MozcRepo(google/mozc の clone)から、ワークフローの MOZC_COMMIT を git worktree で取り出し、
     -AsteriaRef の mozc/patches/0001〜0003 を当てる。既にあれば作り直さない(-Recreate で作り直す)。
  2. third_party(llvm・msys64・ninja・qt)を -ThirdParty への接合点にする(数 GB を写さない)。
  3. src/data/kotori の未追跡のデータを、-AsteriaRef の製品と同じ中身で置く。
     -DataFrom から写すのは、版が変わっても同じモデル(同じドライブならハードリンク)・短文語彙・連語だけ。
     名前の辞書と単漢字の追加分は版ごとに変わるので、その版の道具で、GitHub の実行と同じように作る。
  4. -Snapshot <名前>: converter_main と session_handler_main を製品と同じ辞書でビルドし、runfiles ごと
     -BinRoot\<名前> に写して Bazel のサーバーを止める(make_patches.sh の前に止める必要がある)。

例:
  # v5.2.1 のパッチの木を作って保存する
  powershell -File mozc/tools/setup_mozc_tree.ps1 -Name mz-v521 -AsteriaRef v5.2.1 -Snapshot v521
  # 既存の木(手で変えた後)をビルドして保存する(前の版の木なら、作ったときの -AsteriaRef も付ける)
  powershell -File mozc/tools/setup_mozc_tree.ps1 -Name mz-p1 -Snapshot p3-try1
#>
param(
  [Parameter(Mandatory = $true)][string]$Name,
  [string]$AsteriaRef = 'origin/main',
  # 置き場は D:\Asteria にまとめる(2026-12-14。docs/DEVELOPMENT.md の 1.6)。
  [string]$Root = 'D:\Asteria\mozc\trees',
  [string]$MozcRepo = 'D:\Asteria\mozc\base',
  [string]$ThirdParty = 'D:\Asteria\mozc\base\src\third_party',
  [string]$DataFrom = 'D:\Asteria\mozc\base\src\data\kotori',
  [string]$BinRoot = 'D:\Asteria\builds\bins',
  [string]$DiskCache = 'D:/Asteria/cache/bazel',
  [string]$Snapshot = '',
  [switch]$Recreate
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$tree = Join-Path $Root $Name
$src = Join-Path $tree 'src'

function Invoke-Checked([string]$what, [scriptblock]$block) {
  & $block
  if ($LASTEXITCODE -ne 0) { throw "$what に失敗した(終了コード $LASTEXITCODE)" }
}

$workflow = git -C $repo show "${AsteriaRef}:.github/workflows/mozc-windows.yml"
if ($LASTEXITCODE -ne 0) { throw "$AsteriaRef のワークフローを読めない" }

# --- 1. 作業ツリー ---
if ($Recreate -and (Test-Path $tree)) {
  Invoke-Checked 'worktree の削除' { git -C $MozcRepo worktree remove --force $tree }
}
if (-not (Test-Path $tree)) {
  $commit = ($workflow | Select-String -Pattern '^\s*MOZC_COMMIT:\s*([0-9a-f]{40})').Matches[0].Groups[1].Value
  if (-not $commit) { throw 'MOZC_COMMIT が見つからない' }
  Write-Host "作業ツリー: $tree (google/mozc $commit + $AsteriaRef のパッチ)"
  Invoke-Checked 'worktree の作成' { git -C $MozcRepo worktree add --detach $tree $commit }
  $tmp = New-Item -ItemType Directory -Force (Join-Path ([IO.Path]::GetTempPath()) "asteria-patches-$Name")
  foreach ($p in '0001-kotori-branding.patch', '0002-kotori-lm-rerank.patch', '0003-kotori-bundle-model.patch') {
    $file = Join-Path $tmp $p
    # git show の出力をそのままのバイトで書く(PowerShell の文字列を通すと改行と文字コードが変わる)。
    cmd /c "git -C `"$repo`" show ${AsteriaRef}:mozc/patches/$p > `"$file`""
    if ($LASTEXITCODE -ne 0) { throw "$p を取り出せない" }
    Invoke-Checked "$p の適用" { git -C $tree apply --whitespace=nowarn $file }
    Write-Host "  当てた: $p"
  }
} else {
  Write-Host "作業ツリーは既にある: $tree"
}

# --- 2. third_party ---
$tp = Join-Path $src 'third_party'
New-Item -ItemType Directory -Force $tp | Out-Null
foreach ($d in 'llvm', 'msys64', 'ninja', 'qt') {
  $link = Join-Path $tp $d
  if (-not (Test-Path $link)) {
    New-Item -ItemType Junction -Path $link -Target (Join-Path $ThirdParty $d) | Out-Null
    Write-Host "  接合点: third_party\$d"
  }
}

# --- 3. 未追跡のデータ ---
$data = Join-Path $src 'data\kotori'
$names = Join-Path $data 'name_lexicon.tsv'
# この道具の前の版は、名前の辞書を -DataFrom からハードリンクで写していた。版が合わないことがあるので、その木では止まる。
if ((Test-Path $names) -and @(fsutil hardlink list $names).Count -gt 1) {
  throw "$names は、この道具の前の版が写したもので、製品と違うことがある。消して、木を作ったときの -AsteriaRef で動かし直す"
}

# 写すのは、版が変わっても中身が同じものだけ。版ごとに変わるものまで写すと、-DataFrom に残った古いものが黙って入る
# (2026-12-24 まで、今の版の木に v5.12.6 の名前の辞書が入り、製品と違う辞書で評価していた)。
$shared = '*.gguf', 'short_lexicon.*', 'NOTICE-short-lexicon.txt', 'fast_collocations.*', 'NOTICE-fast-collocations.txt'
# 短文語彙と連語は、その版で固定した SHA-256 と比べてから写す。
function Read-RefJson([string]$path) { git -C $repo show "${AsteriaRef}:$path" | Out-String | ConvertFrom-Json }
$pinned = @{ 'fast_collocations.txt' = (Read-RefJson 'training/collocations/sources.json').result_sha256 }
foreach ($f in (Read-RefJson 'training/lexicon/package.json').files) { $pinned[$f.name] = $f.sha256 }
$sameDrive = ([IO.Path]::GetPathRoot($data) -eq [IO.Path]::GetPathRoot($DataFrom))
foreach ($f in Get-ChildItem "$DataFrom\*" -File -Include $shared -Exclude 'zenz-v2.5-native-generator*') {
  $dest = Join-Path $data $f.Name
  if (Test-Path $dest) { continue }
  $want = $pinned[$f.Name]
  if ($want -and (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash -ne $want) {
    throw "$($f.FullName) が、$AsteriaRef で固定した中身(SHA-256 $want)と違う"
  }
  # ハードリンクは大きいモデルだけ。辞書までつなぐと、1 つの木で上書きしたときに -DataFrom とほかの木も変わる。
  if ($sameDrive -and $f.Extension -eq '.gguf') { New-Item -ItemType HardLink -Path $dest -Target $f.FullName | Out-Null }
  else { Copy-Item -LiteralPath $f.FullName -Destination $dest }
  Write-Host "  データ: $($f.Name)"
}

# 版ごとに変わる辞書は、その版の道具で作る(GitHub の実行と同じ)。今の道具で作ると、比べるために作った前の版の木にも
# 今の辞書が入る。その版にない道具は、その版の製品でも使っていないので飛ばす。
$refDir = Join-Path ([IO.Path]::GetTempPath()) "asteria-tools-$Name"
if (Test-Path $refDir) { Remove-Item -Recurse -Force $refDir }
New-Item -ItemType Directory $refDir | Out-Null
Invoke-Checked '道具の取り出し' { git -C $repo archive --format=zip "--output=$refDir\tools.zip" $AsteriaRef mozc/tools }
Expand-Archive "$refDir\tools.zip" $refDir
function Invoke-RefTool([string]$tool, [string[]]$toolArgs) {
  $path = Join-Path $refDir "mozc\tools\$tool"
  if (Test-Path $path) { Invoke-Checked $tool { python -X utf8 $path --mozc-src $src @toolArgs } }
}
# 新しい固有名詞の辞書(短文語彙を置いた後)と、単漢字の一覧にない字(#388)。
$extra = Join-Path $src 'data\single_kanji\single_kanji_extra.tsv'
if (-not (Test-Path $names)) { Invoke-RefTool 'stage_ut_lexicon.py' '--out', $data }
if (-not (Test-Path $extra)) { Invoke-RefTool 'gen_single_kanji_extra.py' }
Remove-Item -Recurse -Force $refDir

# エンジンの DLL と辞書・更新役を使うのは MSI のビルドだけ。Rust のビルドが要るので、ここでは置かない。
if (-not (Test-Path (Join-Path $data 'asteria_engine.dll'))) {
  Write-Host '  MSI も作るなら、エンジンの DLL と辞書・更新役を作って置く(docs/DEVELOPMENT.md の 1.3)'
}

# --- 4. ビルドと保存 ---
if ($Snapshot) {
  $llvm = (Join-Path $ThirdParty 'llvm') -replace '\\', '/'
  # 製品の MSI と同じ --define を付ける。2026-12-24 まで付けていなくて、名前の辞書が丸ごと入っていなかった。
  $defines = @([regex]::Matches("$($workflow -match 'bazelisk build package')", '--define=\S+') | ForEach-Object { $_.Value })
  if ((Test-Path $names) -and $defines -notcontains '--define=asteria_name_lexicon=true') {
    throw "名前の辞書があるのに、$AsteriaRef の MSI のビルドの行(bazelisk build package)に --define=asteria_name_lexicon=true がない。-AsteriaRef が、木を作ったときの版かを確かめる"
  }
  Push-Location $src
  try {
    Invoke-Checked 'ビルド' {
      bazelisk build //converter:converter_main //session:session_handler_main --config release_build @defines `
        "--repo_env=BAZEL_LLVM=$llvm" "--disk_cache=$DiskCache"
    }
    $out = Join-Path $BinRoot $Snapshot
    if (Test-Path $out) { Remove-Item -Recurse -Force $out }
    foreach ($t in @(@('converter', 'converter_main'), @('session', 'session_handler_main'))) {
      $dir = Join-Path $out $t[0]
      New-Item -ItemType Directory -Force $dir | Out-Null
      $bin = Join-Path $src "bazel-bin\$($t[0])\$($t[1]).exe"
      Copy-Item -LiteralPath $bin -Destination $dir
      # runfiles は記号リンクの木。robocopy で実体を写す(/SL を付けないので中身を写す)。
      robocopy "$bin.runfiles" (Join-Path $dir "$($t[1]).exe.runfiles") /E /NFL /NDL /NJH /NJS /NP | Out-Null
      if ($LASTEXITCODE -ge 8) { throw "runfiles の写しに失敗した($($t[1]))" }
    }
    $commit = git -C $repo rev-parse --short $AsteriaRef
    # 入れた名前の辞書。製品のものと同じかは、GitHub の実行の記録に出る SHA-256 と比べる。
    $lexicon = if (Test-Path $names) { (Get-FileHash $names -Algorithm SHA256).Hash.ToLower() } else { '' }
    @{ name = $Snapshot; tree = $tree; asteria_ref = $AsteriaRef; asteria_commit = $commit; name_lexicon_sha256 = $lexicon;
       built = (Get-Date).ToString('s'); note = '作業ツリーに手の変更があれば asteria_commit とは一致しない' } |
      ConvertTo-Json | Out-File -Encoding utf8 (Join-Path $out 'snapshot.json')
    Write-Host "保存した: $out"
  } finally {
    bazelisk shutdown 2>$null | Out-Null
    Pop-Location
  }
}
$global:LASTEXITCODE = 0
