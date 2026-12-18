#!/usr/bin/env bash
# mitsume-v1-medium(Hugging Face の sizumita/mitsume-v1-medium)を取得して SHA-256 を検証する(docs/adr/0096)。
# GPU のない PC の変換に使う。重みは Apache-2.0、lexicon.dict は Mozc(BSD-3-Clause)と SudachiDict(Apache-2.0)
# から作られている。モデルはコミットしない。取得先は training/mitsume/models/mitsume。
#
# 使い方: fetch.sh [出力ディレクトリ]
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
out="${1:-$here/models/mitsume}"
REPO="sizumita/mitsume-v1-medium"
REVISION="45bda2ec1a10bc71b407940744a03b692f7b5fe8"

if command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum "$1" | cut -d' ' -f1; }
else
  sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }
fi

mkdir -p "$out"
while read -r expected name; do
  [ -z "$name" ] && continue
  dest="$out/$name"
  if [ -f "$dest" ] && [ "$(sha256 "$dest")" = "$expected" ]; then
    continue
  fi
  echo "取得: $name" >&2
  curl -fsSL --retry 3 -o "$dest.part" "https://huggingface.co/$REPO/resolve/$REVISION/$name"
  actual="$(sha256 "$dest.part")"
  if [ "$actual" != "$expected" ]; then
    rm -f "$dest.part"
    echo "SHA-256 が一致しない: $name (期待 $expected, 実際 $actual)" >&2
    exit 1
  fi
  mv "$dest.part" "$dest"
done < "$here/mitsume-v1-medium.sha256"
echo "mitsume-v1-medium を $out に用意した" >&2
