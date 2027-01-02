#!/usr/bin/env bash
# Mac 版に同梱する llama.cpp の dylib(Metal と CPU)を、固定したコミット(third_party/llama.cpp、b11259)から作る
# (docs/adr/0128)。Windows 版と同じく、変換サーバーと asteria_engine が実行時に同じものを読む。
# 大きなバッファを確保できないときに落ちない直し(mozc/patches/0002 の src/bazel/llama_oom.patch)も、Windows 版と同じに当てる。
#
# 使い方: build_llama.sh [出力ディレクトリ]   (既定は target/mac/runtime)
# 出力: libllama.dylib libggml.dylib libggml-base.dylib libggml-cpu.dylib libggml-metal.dylib
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
out="${1:-$root/target/mac/runtime}"
src="$root/third_party/llama.cpp"
work="$root/target/mac/llama-src"
build="$root/target/mac/llama-build"
libs=(libllama libggml libggml-base libggml-cpu libggml-metal)

[ "$(uname -s)-$(uname -m)" = "Darwin-arm64" ] || { echo "Apple シリコンの Mac で実行する" >&2; exit 1; }
[ -f "$src/CMakeLists.txt" ] || { echo "$src がない。git submodule update --init を実行する" >&2; exit 1; }

# 作業ツリーを汚さないよう、写しに直しを当てる。
mkdir -p "$work" "$build" "$out"
rsync -a --delete --exclude .git "$src/" "$work/"
python3 - "$root/mozc/patches/0002-kotori-lm-rerank.patch" "$build/llama_oom.patch" <<'PY'
import sys

text = open(sys.argv[1], encoding="utf-8", errors="surrogateescape").read()
head = "diff --git a/src/bazel/llama_oom.patch b/src/bazel/llama_oom.patch\n"
assert text.count(head) == 1, "0002 に llama_oom.patch がない"
body = text.split(head, 1)[1].split("\ndiff --git a/src/", 1)[0]
lines = body.split("\n")
start = next(i for i, line in enumerate(lines) if line.startswith("@@ ")) + 1
with open(sys.argv[2], "w", encoding="utf-8") as f:
    f.write("\n".join(line[1:] for line in lines[start:] if line.startswith("+")) + "\n")
PY
patch -d "$work" -p1 --forward < "$build/llama_oom.patch"
# 終了時に落ちる件の直し(Mac だけ)。
patch -d "$work" -p1 --forward < "$root/mozc/tools/mac/llama_metal_exit.patch"

# Flash Attention のシェーダーは、製品が使う KV の型(F16)の分だけを残す。macOS は、初めて使うシェーダーをその場で
# 組み立てる。使わない型の分が 563 個のうち 469 個あり、初めての起動で AI の準備が 10 秒ほど遅れていた
# (docs/verification/macos-first-start-20270102.md)。
python3 - "$work/ggml/src/ggml-metal/kernels" <<'PY'
import pathlib
import re
import sys

removed = 0
for path in pathlib.Path(sys.argv[1]).glob("*.metal"):
    lines = path.read_text(encoding="utf-8").split("\n")
    kept = []
    for line in lines:
        m = re.search(r'host_name\("kernel_flash_attn_ext_(?:vec_)?(q\w+?|bf16|f32|f16|kv_\w+?)_(?:dk|f16)', line)
        if m and m[1] != "f16":
            removed += 1
        else:
            kept.append(line)
    if len(kept) != len(lines):
        path.write_text("\n".join(kept), encoding="utf-8")
assert removed == 469, f"省いた関数の数が違う: {removed}。llama.cpp を上げたら、名前の形を確かめる"
PY

# dylib は互いを同じフォルダから探す(@loader_path)。Metal のシェーダーは dylib の中に入れる。
# ビルドした人のフォルダの名前を、配る物に残さない。
map="-ffile-prefix-map=$work=llama.cpp"
cmake -S "$work" -B "$build" \
  -DCMAKE_C_FLAGS="$map" -DCMAKE_CXX_FLAGS="$map" -DCMAKE_OBJC_FLAGS="$map" \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_OSX_ARCHITECTURES=arm64 \
  -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0 \
  -DCMAKE_PLATFORM_NO_VERSIONED_SONAME=ON \
  -DCMAKE_BUILD_WITH_INSTALL_RPATH=ON \
  -DCMAKE_INSTALL_RPATH=@loader_path \
  -DBUILD_SHARED_LIBS=ON \
  -DGGML_METAL=ON -DGGML_METAL_EMBED_LIBRARY=ON \
  -DGGML_BLAS=OFF -DGGML_OPENMP=OFF -DGGML_NATIVE=OFF \
  -DLLAMA_BUILD_COMMON=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_TOOLS=OFF \
  -DLLAMA_BUILD_EXAMPLES=OFF -DLLAMA_BUILD_SERVER=OFF -DLLAMA_BUILD_APP=OFF \
  -DLLAMA_OPENSSL=OFF > "$build/configure.log"
cmake --build "$build" --target llama -j "$(sysctl -n hw.ncpu)" > "$build/build.log"

for name in "${libs[@]}"; do
  cp -fL "$build/bin/$name.dylib" "$out/$name.dylib"
done
# よその場所の dylib を読む作りになっていないか、ビルドした人のフォルダの名前が残っていないかを確かめる。
for name in "${libs[@]}"; do
  if otool -L "$out/$name.dylib" | tail -n +2 | grep -vE '^\s+(@rpath/|@loader_path/|/usr/lib/|/System/Library/)'; then
    echo "$name.dylib が同梱していないものを読む" >&2
    exit 1
  fi
  if strings - "$out/$name.dylib" | grep -qF "$HOME/"; then
    echo "$name.dylib にホームのパスが残っている" >&2
    exit 1
  fi
done
cp -f "$src/LICENSE" "$out/LICENSE-llama.cpp.txt"
echo "llama.cpp の dylib を $out に作った" >&2
