#!/usr/bin/env bash
# Mac 版の pkg を作り、試験をして、中身を確かめる(docs/adr/0144)。GitHub(mozc-macos.yml)でも手元でも、これを使う。
#
# 使い方: build_pkg.sh [--build-add 数] [作業ツリー] [出力ディレクトリ]   (既定は ~/mz と target/mac/pkg)
#   先に setup_mozc_tree.sh で作業ツリーを作る。出力は Asteria.pkg と checksums.txt。1 つでも外れたら、何も置かずに終わる。
#   --build-add は、版の 3 つ目の数(version.bzl の BUILD)に足す数。配るたびに版を上げるため、GitHub では実行の番号を渡す。
#   BAZEL_DISK_CACHE に場所を入れると、Bazel の結果をそこに残して使い回す。
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
add=0
if [ "${1:-}" = --build-add ]; then
  add="$2"
  shift 2
fi
tree="${1:-$HOME/mz}"
out="${2:-$root/target/mac/pkg}"
py="${PYTHON:-python3.12}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cd "$tree/src"
if [ "$add" != 0 ]; then
  build="$(sed -nE 's/^BUILD = ([0-9]+)$/\1/p' version.bzl)"
  sed -i '' -E "s/^BUILD = $build\$/BUILD = $((build + add))/" version.bzl
  grep -qx "BUILD = $((build + add))" version.bzl || { echo "version.bzl の BUILD を書き換えられない" >&2; exit 1; }
fi

options=(--config release_build --define=asteria_name_lexicon=true)
[ -z "${BAZEL_DISK_CACHE:-}" ] || options+=("--disk_cache=$BAZEL_DISK_CACHE")
tests=($("$py" "$root/mozc/tools/mac/test_targets.py" "$tree/src"))
qt_tests=(settings_test settings_service_test)
echo "試験: ${#tests[@]} 本 + 設定画面 ${#qt_tests[@]} 本"

# ヘッダーや版だけの変更を見落とすことがあるので、いつも消してから作る(docs/DEVELOPMENT.md 1.7)。
bazelisk clean
bazelisk build "${options[@]}" package "${qt_tests[@]/#///gui/asteria_mac:}" "${tests[@]}"
# Asteria を入れた Mac でも、入っている AI のモデルを使わない。
mkdir "$work/no-models"
bazelisk test "${options[@]}" --test_env=KOTORI_MODEL_DIR="$work/no-models" --test_output=errors "${tests[@]}"
# Qt の部品を探す場所の都合で、bazelisk test では始まらない。
for name in "${qt_tests[@]}"; do
  DYLD_FRAMEWORK_PATH="$PWD/third_party/qt/lib" QT_PLUGIN_PATH="$PWD/third_party/qt/plugins" QT_QPA_PLATFORM=offscreen \
    "bazel-bin/gui/asteria_mac/$name"
done

"$py" "$root/mozc/tools/mac/check_pkg.py" bazel-bin/mac/Asteria.pkg --src "$tree/src" --forbid "$HOME/" "$root/" "$tree/"
cp -cf bazel-bin/mac/Asteria.pkg "$work/Asteria.pkg"
mv -f "$work/Asteria.pkg" "$out/Asteria.pkg"
(cd "$out" && shasum -a 256 -b Asteria.pkg > checksums.txt && cat checksums.txt)
