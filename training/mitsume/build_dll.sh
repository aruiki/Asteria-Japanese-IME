#!/usr/bin/env bash
# mitsume_ggml.dll(github.com/sizumita/mitsume-engine、Apache-2.0。ggml は MIT)を固定したコミットから作る
# (docs/adr/0096)。Windows 向けの修正を 2 つ当てる(上流に報告する): ggml-cpu がレジストリを読むので advapi32 をつなぐ、
# Ninja があると PATH の先頭のコンパイラ(CI では MinGW の g++)を使って落ちるので、Visual Studio の生成器にする。
#
# 使い方: build_dll.sh <作業ディレクトリ> <出力する DLL のパス>
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
work="$1"
out="$2"
COMMIT="2eb502377e1b4fcb04fdd3fa20f801dca2b86772"

if [ ! -d "$work/.git" ]; then
  git -c core.autocrlf=false clone --filter=blob:none https://github.com/sizumita/mitsume-engine "$work"
fi
git -C "$work" fetch --depth 1 origin "$COMMIT"
git -C "$work" checkout --force "$COMMIT"
git -C "$work" submodule update --init --depth 1
git -C "$work" apply --ignore-whitespace "$here/mitsume-engine-windows.patch"
(cd "$work" && cargo build --release -p mitsume-ggml --target x86_64-pc-windows-msvc)
cp "$work/target/x86_64-pc-windows-msvc/release/mitsume_ggml.dll" "$out"
echo "mitsume_ggml.dll を $out に作った" >&2
