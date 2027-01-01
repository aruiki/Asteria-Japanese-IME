#!/usr/bin/env bash
# Mac 版に同梱する AI のモデル(GGUF)を作る(docs/adr/0128)。中身は Windows 版と同じ 3 つで、作り方も CI
# (.github/workflows/mozc-windows.yml の「モデルを作る」「LLM を作る」)と同じ。モデルはコミットしない。
#
# 使い方: build_models.sh   (先に build_llama.sh を実行する。出力は target/kotori/*.gguf)
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
mac="$root/target/mac"
out="$root/target/kotori"
venv="$mac/venv"
mkdir -p "$out" "$mac"

if [ ! -x "$venv/bin/python" ]; then
  python3.12 -m venv "$venv"
  "$venv/bin/pip" install -q -r "$root/third_party/llama.cpp/requirements/requirements-convert_hf_to_gguf.txt" huggingface_hub
fi
py="$venv/bin/python"

if [ ! -f "$out/zenz-v2.5-small-q8_0.gguf" ]; then
  bash "$root/training/zenz/fetch.sh" small
  "$py" "$root/training/zenz/convert.py" "$root/training/zenz/models/zenz-v2.5-small" "$out/zenz-v2.5-small-q8_0.gguf" --outtype q8_0
fi

# genmai の配布元は 2026-12-27 に作り直され、training/genmai/fetch.sh が固定しているコミットが消えた。重み・設定・
# トークナイザーは同じなので(違うのは README だけ)、新しいコミットから取り、SHA-256 は同じ表で確かめる。
# training/genmai を直すと、Windows の AI のモデルの MSI が作り直しになり(mozc/tools/parts.py)、更新する人が
# 1.5 GB を受け取り直すので、ここだけで替える。
if [ ! -f "$out/genmai-310M-q8_0.gguf" ]; then
  src="$mac/models-src/genmai-310M"
  revision=4faabbb5329b66eeb527a4f475e82847fddbf584
  mkdir -p "$src"
  while read -r expected name; do
    case "$name" in ''|README.md) continue ;; esac
    if [ -f "$src/$name" ] && [ "$(shasum -a 256 "$src/$name" | cut -d' ' -f1)" = "$expected" ]; then
      continue
    fi
    echo "取得: $name" >&2
    curl -fsSL --retry 3 -o "$src/$name.part" "https://huggingface.co/subdiox/genmai-310M/resolve/$revision/$name"
    actual="$(shasum -a 256 "$src/$name.part" | cut -d' ' -f1)"
    if [ "$actual" != "$expected" ]; then
      rm -f "$src/$name.part"
      echo "SHA-256 が一致しない: $name (期待 $expected, 実際 $actual)" >&2
      exit 1
    fi
    mv "$src/$name.part" "$src/$name"
  done < "$root/training/genmai/genmai-310M.sha256"
  "$py" "$root/training/genmai/convert.py" "$src" "$out/genmai-310M-q8_0.gguf" --outtype q8_0
fi

if [ ! -f "$out/tinyswallow-1.5b-q5_k_m.gguf" ]; then
  tools="$mac/llama-tools"
  cmake -S "$mac/llama-src" -B "$tools" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF \
    -DGGML_METAL=OFF -DGGML_BLAS=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF \
    -DLLAMA_BUILD_SERVER=OFF -DLLAMA_OPENSSL=OFF > "$tools.log" 2>&1
  cmake --build "$tools" --target llama-quantize -j "$(sysctl -n hw.ncpu)" >> "$tools.log" 2>&1
  PYTHON="$py" bash "$root/training/llm/make.sh" "$tools/bin/llama-quantize"
fi
ls -l "$out"/*.gguf >&2
