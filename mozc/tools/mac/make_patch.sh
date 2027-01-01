#!/usr/bin/env bash
# Mozc の作業ツリーの変更から mozc/patches/mac/0004-asteria-macos.patch を作り直す(docs/adr/0128)。
#
# 使い方: make_patch.sh [作業ツリー]   (既定は ~/mz。setup_mozc_tree.sh で作ったもの)
# 0001〜0003 を当てた印(asteria-base)との差だけを書き出す。作業ツリーと索引は変えない。
# 最後に、印のコミットへ当て直して、作業ツリーと同じになるかを確かめる。
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
tree="${1:-$HOME/mz}"
out="$root/mozc/patches/mac/0004-asteria-macos.patch"
git -C "$tree" rev-parse -q --verify asteria-base^{commit} > /dev/null || { echo "$tree に印 asteria-base がない" >&2; exit 1; }

work="$(mktemp -d "${TMPDIR:-/tmp}/asteria-mac-patch.XXXXXX")"
trap 'rm -rf "$work"' EXIT
# 新しいファイルも差に入れるため、写しの索引に足す(元の索引は触らない)。
# 生成したもの(variant_rule.txt は gen_single_kanji_extra.py、アイコンは make_icons.sh)は入れない。
index="$(git -C "$tree" rev-parse --absolute-git-dir)/index"
cp "$index" "$work/index"
export GIT_INDEX_FILE="$work/index"
git -C "$tree" add -A -- . ':!src/data/single_kanji/variant_rule.txt' \
  ':!src/data/images/mac/product_icon.icns' ':!src/data/images/mac/candidate_window_logo.tiff'
want="$(git -C "$tree" write-tree)"
mkdir -p "$(dirname "$out")"
git -C "$tree" -c core.quotepath=off diff --cached --binary --no-renames asteria-base > "$work/0004.patch"

GIT_INDEX_FILE="$work/check" git -C "$tree" read-tree asteria-base
GIT_INDEX_FILE="$work/check" git -C "$tree" apply --cached --whitespace=nowarn "$work/0004.patch"
got="$(GIT_INDEX_FILE="$work/check" git -C "$tree" write-tree)"
[ "$got" = "$want" ] || { echo "作ったパッチを当てても作業ツリーと同じにならない" >&2; exit 1; }
cp "$work/0004.patch" "$out"
git -C "$tree" diff --cached --shortstat asteria-base
