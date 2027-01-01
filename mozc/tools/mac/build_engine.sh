#!/usr/bin/env bash
# Mac 版に同梱する選び直しのエンジン(asteria_engine.dylib)と、エンジンが使う Rust のライブラリの使用許諾
# (LICENSE-rust-crates.txt)を作る(docs/adr/0093、0128)。
#
# 使い方: build_engine.sh [出力ディレクトリ]   (既定は target/mac/runtime。build_llama.sh と同じ所)
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
out="${1:-$root/target/mac/runtime}"
lib="$out/asteria_engine.dylib"
mkdir -p "$out"
cd "$root"

# ビルドした人のフォルダの名前を、配る物に残さない。ふだんの target/release と混ざらないよう、置き場も分ける。
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
map="-ffile-prefix-map=$root=asteria -ffile-prefix-map=$cargo_home=cargo"
MACOSX_DEPLOYMENT_TARGET=13.0 CFLAGS="$map" CXXFLAGS="$map" \
  CARGO_ENCODED_RUSTFLAGS="$(printf -- '--remap-path-prefix=%s=asteria\037--remap-path-prefix=%s=cargo' "$root" "$cargo_home")" \
  cargo build --release --locked -p asteria-engine-ffi --target-dir "$root/target/mac/engine"

cp -f "$root/target/mac/engine/release/libasteria_engine_ffi.dylib" "$lib"
# 中の名前もビルドした場所のパスなので、ファイルの名前だけにする。書き換えると署名が合わなくなるので付け直す。
install_name_tool -id @rpath/asteria_engine.dylib "$lib"
codesign --force --sign - "$lib"
if strings - "$lib" | grep -qF "$HOME/"; then
  echo "$lib にホームのパスが残っている" >&2
  exit 1
fi
cargo fetch --locked --target aarch64-apple-darwin
python3 mozc/tools/mac/make_rust_licenses.py --engine "$lib" "$out/LICENSE-rust-crates.txt"
echo "エンジンを $lib に作った" >&2
