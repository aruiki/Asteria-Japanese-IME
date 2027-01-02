#!/usr/bin/env bash
# Mac 版の Mozc の作業ツリーを作る(mozc/tools/setup_mozc_tree.ps1 の Mac 版。docs/adr/0128)。
#
# 使い方: setup_mozc_tree.sh [--patches-only] [作業ツリー]   (既定は ~/mz)
#   1. google/mozc の固定したコミット(mozc-windows.yml の MOZC_COMMIT)に 0001〜0003 を当て、手元だけのコミットと
#      印(asteria-base)を残す。その上に mac/0004 を当てる。0004 の中身は、いつも「asteria-base との差」になる
#   2. Mozc の依存を取得する。Xcode があれば Qt も作る
#   3. Asteria のアイコンを作り、製品と同じ辞書の材料を src/data/kotori に、変換サーバーが読む AI のモデル・辞書・dylib を src/data/asteria_mac に置く
#      (Windows の CI と同じ道具)
#   --patches-only は 1 だけを行う(パッチが当たるかの確認用)
# 途中で止まったら、そのまま実行し直せる。作業ツリーがあれば 1 は飛ばす。
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
patches_only=0
if [ "${1:-}" = --patches-only ]; then
  patches_only=1
  shift
fi
tree="${1:-$HOME/mz}"
py="${PYTHON:-python3.12}"
commit="$(sed -nE 's/^ *MOZC_COMMIT: *([0-9a-f]{40}).*/\1/p' "$root/.github/workflows/mozc-windows.yml" | head -1)"
[ -n "$commit" ] || { echo "MOZC_COMMIT が見つからない" >&2; exit 1; }

# --- 1. 作業ツリー ---
if [ ! -e "$tree" ]; then
  # 途中で失敗した木を「できている」と間違えないよう、別の名前で作ってから移す。
  new="$tree.new"
  [ ! -e "$new" ] || { echo "$new が残っている。中身を確かめて消してから実行し直す" >&2; exit 1; }
  git init -q "$new"
  git -C "$new" config core.autocrlf false
  git -C "$new" fetch -q --depth 1 https://github.com/google/mozc "$commit"
  git -C "$new" checkout -q --detach FETCH_HEAD
  cat > "$new/.git/info/exclude" <<'EX'
# 取得・生成したもの(コミットもパッチにもしない)
*.gguf
/src/data/kotori/fast_collocations.*
/src/data/kotori/NOTICE-fast-collocations.txt
/src/data/kotori/short_lexicon.*
/src/data/kotori/NOTICE-short-lexicon.txt
/src/data/kotori/name_lexicon.tsv
/src/data/asteria_mac/asteria_system.dict
/src/data/asteria_mac/*.dylib
/src/data/asteria_mac/LICENSE
/src/data/asteria_mac/LICENSE-llama.cpp.txt
/src/data/asteria_mac/LICENSE-rust-crates.txt
/src/data/asteria_mac/mitsume/english.dat
/src/data/asteria_mac/mitsume/LICENSE
/src/data/single_kanji/single_kanji_extra.tsv
/src/third_party
/src/third_party_cache
/src/bazel-*
EX
  for p in "$root"/mozc/patches/*.patch; do
    git -C "$new" apply --whitespace=nowarn "$p"
    echo "当てた: $(basename "$p")"
  done
  git -C "$new" add -A
  git -C "$new" -c user.name=local -c user.email=local@localhost commit -q -m "base: google/mozc ${commit:0:8} + Asteria 0001-0003"
  git -C "$new" tag asteria-base
  for p in "$root"/mozc/patches/mac/*.patch; do
    git -C "$new" apply --whitespace=nowarn "$p"
    echo "当てた: mac/$(basename "$p")"
  done
  mv "$new" "$tree"
fi
[ "$patches_only" = 0 ] || exit 0

[ "$(uname -s)-$(uname -m)" = "Darwin-arm64" ] || { echo "Apple シリコンの Mac で実行する" >&2; exit 1; }
src="$tree/src"
data="$src/data/kotori"
runtime="$src/data/asteria_mac"

# 版の先頭 2 つを、公開の版(mozc/VERSION)に合わせる。設定画面などに出る。Windows の MSI と同じ道具を使う。
"$py" "$root/mozc/tools/set_msi_version.py" "$src/version.bzl" --version-file "$root/mozc/VERSION"

# --- 2. Mozc の依存 ---
# Android の部品(約 4 GB)は、Mac 版では使わない。
(cd "$src" && "$py" build_tools/update_deps.py --nondk)
if xcodebuild -version > /dev/null 2>&1; then
  # 前に作った Qt に、macOS の見た目の部品(パッチの build_qt.py で作る)がなければ、作り直す。
  [ -f "$src/third_party/qt/plugins/styles/libqmacstyle.dylib" ] || (
    # ビルドした人のフォルダの名前(Qt の __FILE__)を、配る物に残さない。
    cd "$src"
    map="-ffile-prefix-map=$src/third_party/qt_src=qt"
    CFLAGS="$map" CXXFLAGS="$map" OBJCFLAGS="$map" OBJCXXFLAGS="$map" \
      "$py" build_tools/build_qt.py --release --confirm_license
  )
else
  echo "Xcode がないので Qt を飛ばした。設定画面と pkg は作れない" >&2
fi

# --- 3. アイコン・辞書・モデル・dylib ---
cd "$root"
mozc/tools/mac/make_icons.sh "$src"
git submodule update --init --depth 1 third_party/llama.cpp
if [ ! -f "$data/fast_collocations.txt" ]; then
  # 前に別の作業ツリーで作ったものがあると止まるので、作り直す(取得した原文は使い回す)。
  rm -rf target/kotori/fast-collocations-v1/generated target/kotori/fast-collocations-v1/usage-generated
  "$py" training/collocations/stage.py --baseline "$src/data/dictionary_oss/collocation.txt" --out target/kotori/fast-collocations-v1
  cp target/kotori/fast-collocations-v1/{fast_collocations.txt,fast_collocations.json,NOTICE-fast-collocations.txt} "$data/"
fi
[ -f "$data/short_lexicon.tsv" ] || "$py" training/lexicon/stage_package.py --out "$data"
[ -f "$data/name_lexicon.tsv" ] || "$py" mozc/tools/stage_ut_lexicon.py --mozc-src "$src" --out "$data"
[ -f "$src/data/single_kanji/single_kanji_extra.tsv" ] || "$py" mozc/tools/gen_single_kanji_extra.py --mozc-src "$src"

mozc/tools/mac/build_llama.sh
mozc/tools/mac/build_models.sh
mozc/tools/mac/build_engine.sh
mozc/tools/mac/build_updater.sh
bash data/dict-src/fetch.sh
cp "$data/short_lexicon.tsv" "$data/name_lexicon.tsv" data/dict-src/mozc/
cargo run --release --locked -p asteria-dictc -- data/dict-src/mozc target/asteria/system.dict

cp target/mac/runtime/*.dylib target/mac/runtime/LICENSE-{llama.cpp,rust-crates}.txt target/mac/runtime/asteria_updater "$runtime/"
cp target/kotori/{zenz-v2.5-small-q8_0,genmai-310M-q8_0,tinyswallow-1.5b-q5_k_m}.gguf "$runtime/"
cp LICENSE "$runtime/LICENSE"  # Asteria 本体の使用許諾(AGPL-3.0)。アプリと、インストーラーの最初の画面に入る
mkdir -p "$runtime/mitsume"
cp target/kotori/mitsume/{english.dat,LICENSE} "$runtime/mitsume/"
cp target/asteria/system.dict "$runtime/asteria_system.dict"
echo "できた: $tree" >&2
