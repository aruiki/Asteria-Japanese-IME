#!/usr/bin/env bash
# Mac 版に同梱する更新役(asteria_updater)を作る(docs/adr/0145)。
#
# 使い方: build_updater.sh [出力ディレクトリ]   (既定は target/mac/runtime。build_engine.sh と同じ所)
# 試すための --features test-source は、ここでは付けない(配る exe に、別の場所と鍵を入れない)。
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
out="${1:-$root/target/mac/runtime}"
exe="$out/asteria_updater"
mkdir -p "$out"
cd "$root"

# ビルドした人のフォルダの名前を、配る物に残さない。置き場は build_engine.sh と同じで、ふだんの target とは分ける。
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
MACOSX_DEPLOYMENT_TARGET=13.0 \
  CARGO_ENCODED_RUSTFLAGS="$(printf -- '--remap-path-prefix=%s=asteria\037--remap-path-prefix=%s=cargo' "$root" "$cargo_home")" \
  cargo build --release --locked -p asteria-updater --bin asteria_updater --target-dir "$root/target/mac/engine"

cp -f "$root/target/mac/engine/release/asteria_updater" "$exe"
strip -x "$exe"
codesign --force --sign - "$exe"
if strings - "$exe" | grep -qF -e "$HOME/" -e 'localhost:8080'; then
  echo "$exe に、ホームのパスか、試すための場所が残っている" >&2
  exit 1
fi
echo "更新役を $exe に作った" >&2
