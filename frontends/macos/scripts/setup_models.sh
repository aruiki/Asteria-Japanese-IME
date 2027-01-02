#!/usr/bin/env bash
# macOS 版 Asteria 向けに辞書 (system.dict) と AI モデル (GGUF) を
# ~/Library/Application Support/Asteria/ にまとめて取得・配置する。
#
# 使い方:
#   ./frontends/macos/scripts/setup_models.sh [オプション]
#
# オプション:
#   --dict-only          辞書 (system.dict) のみ生成・配置する
#   --skip-llm           TinySwallow-1.5B の取得・量子化をスキップする
#   --models-dir <dir>   変換済み GGUF が置いてあるディレクトリからコピーする
#   --dest <dir>         配置先ディレクトリ (既定: ~/Library/Application Support/Asteria)
#   -h, --help           ヘルプを表示
#
# 注意:
#   - 既に配置済みのファイルは上書きせずスキップする(再実行可能)。
#   - subdiox/genmai-310M の固定リビジョンが 404 の場合は、公開済みビルドの
#     genmai-310M-q8_0.gguf を --models-dir で渡してください(docs/HANDOFF.md)。
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
MACOS_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$MACOS_DIR/../.." && pwd)"

DEST="${ASTERIA_DATA_DIR:-$HOME/Library/Application Support/Asteria}"
DICT_ONLY=0
SKIP_LLM=0
MODELS_DIR=""

usage() {
  sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dict-only)
      DICT_ONLY=1
      shift
      ;;
    --skip-llm)
      SKIP_LLM=1
      shift
      ;;
    --models-dir)
      if [[ $# -lt 2 ]]; then
        echo "エラー: --models-dir にはディレクトリパスが必要です" >&2
        exit 2
      fi
      MODELS_DIR="$2"
      shift 2
      ;;
    --dest)
      if [[ $# -lt 2 ]]; then
        echo "エラー: --dest にはディレクトリパスが必要です" >&2
        exit 2
      fi
      DEST="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "エラー: 不明なオプション: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

MODELS_DEST="$DEST/models"
mkdir -p "$DEST" "$MODELS_DEST"

find_dictc() {
  local candidates=(
    "$HOME/Library/Input Methods/Asteria.app/Contents/MacOS/asteria-dictc"
    "$MACOS_DIR/build/Asteria.app/Contents/MacOS/asteria-dictc"
    "$REPO_ROOT/target/release/asteria-dictc"
  )
  for c in "${candidates[@]}"; do
    if [[ -x "$c" ]]; then
      echo "$c"
      return 0
    fi
  done
  if command -v asteria-dictc >/dev/null 2>&1; then
    command -v asteria-dictc
    return 0
  fi
  return 1
}

setup_dict() {
  local out_dict="$DEST/system.dict"
  if [[ -f "$out_dict" ]]; then
    echo "==> 辞書は配置済みのためスキップ: $out_dict"
    return 0
  fi

  echo "==> Mozc 辞書ソースを取得・SHA-256 検証中..."
  bash "$REPO_ROOT/data/dict-src/fetch.sh" "$REPO_ROOT/data/dict-src/mozc"

  echo "==> system.dict をビルド中..."
  local tmp_dict="$out_dict.part"
  if dictc_bin="$(find_dictc)"; then
    echo "    asteria-dictc: $dictc_bin"
    "$dictc_bin" "$REPO_ROOT/data/dict-src/mozc" "$tmp_dict"
  else
    if ! command -v cargo >/dev/null 2>&1; then
      echo "エラー: asteria-dictc も cargo も見つかりません。" >&2
      echo "  Asteria.app を先に ~/Library/Input Methods/ へ入れるか、Rust を導入してください。" >&2
      exit 1
    fi
    (
      cd "$REPO_ROOT"
      cargo run --release --locked -p asteria-dictc -- data/dict-src/mozc "$tmp_dict"
    )
  fi
  mv "$tmp_dict" "$out_dict"
  echo "==> 辞書を配置しました: $out_dict"
}

copy_from_models_dir() {
  local copied=0
  local name
  for name in zenz-v2.5-small-q8_0.gguf genmai-310M-q8_0.gguf tinyswallow-1.5b-q5_k_m.gguf; do
    if [[ "$name" == "tinyswallow-1.5b-q5_k_m.gguf" && "$SKIP_LLM" == "1" ]]; then
      continue
    fi
    local src="$MODELS_DIR/$name"
    local dst="$MODELS_DEST/$name"
    if [[ -f "$dst" ]]; then
      echo "==> 配置済みのためスキップ: $dst"
      copied=$((copied + 1))
    elif [[ -f "$src" ]]; then
      echo "==> コピー中: $src -> $dst"
      cp "$src" "$dst.part"
      mv "$dst.part" "$dst"
      copied=$((copied + 1))
    else
      echo "注意: $src が見つかりませんでした" >&2
    fi
  done
  echo "==> --models-dir からの確認完了 ($copied 件)"
}

setup_models_from_upstream() {
  local python_bin="${PYTHON:-python3}"
  if ! command -v "$python_bin" >/dev/null 2>&1; then
    echo "エラー: python3 が見つかりません。" >&2
    exit 1
  fi
  if [[ ! -f "$REPO_ROOT/third_party/llama.cpp/convert_hf_to_gguf.py" ]]; then
    echo "エラー: third_party/llama.cpp が初期化されていません。" >&2
    echo "  実行してください: git submodule update --init --recursive" >&2
    exit 1
  fi

  # 1. zenz-v2.5-small-q8_0.gguf
  local zenz_out="$MODELS_DEST/zenz-v2.5-small-q8_0.gguf"
  if [[ -f "$zenz_out" ]]; then
    echo "==> zenz-v2.5-small は配置済みのためスキップ: $zenz_out"
  else
    echo "==> zenz-v2.5-small を取得・GGUF 変換中..."
    bash "$REPO_ROOT/training/zenz/fetch.sh" small "$REPO_ROOT/training/zenz/models/zenz-v2.5-small"
    "$python_bin" "$REPO_ROOT/training/zenz/convert.py" \
      "$REPO_ROOT/training/zenz/models/zenz-v2.5-small" \
      "$zenz_out.part" \
      --outtype q8_0
    mv "$zenz_out.part" "$zenz_out"
    echo "==> 配置完了: $zenz_out"
  fi

  # 2. genmai-310M-q8_0.gguf
  local genmai_out="$MODELS_DEST/genmai-310M-q8_0.gguf"
  if [[ -f "$genmai_out" ]]; then
    echo "==> genmai-310M は配置済みのためスキップ: $genmai_out"
  else
    echo "==> genmai-310M を取得・GGUF 変換中..."
    if bash "$REPO_ROOT/training/genmai/fetch.sh" "$REPO_ROOT/training/genmai/models/genmai-310M"; then
      "$python_bin" "$REPO_ROOT/training/genmai/convert.py" \
        "$REPO_ROOT/training/genmai/models/genmai-310M" \
        "$genmai_out.part" \
        --outtype q8_0
      mv "$genmai_out.part" "$genmai_out"
      echo "==> 配置完了: $genmai_out"
    else
      echo "警告: subdiox/genmai-310M の取得に失敗しました(固定リビジョンが 404 の可能性があります)。" >&2
      echo "  公開済みビルド等から genmai-310M-q8_0.gguf を入手し、--models-dir で配置してください。" >&2
      echo "  詳細: docs/HANDOFF.md" >&2
    fi
  fi

  # 3. tinyswallow-1.5b-q5_k_m.gguf
  if [[ "$SKIP_LLM" == "1" ]]; then
    echo "==> --skip-llm のため TinySwallow-1.5B をスキップします"
    return 0
  fi

  local llm_out="$MODELS_DEST/tinyswallow-1.5b-q5_k_m.gguf"
  if [[ -f "$llm_out" ]]; then
    echo "==> TinySwallow-1.5B は配置済みのためスキップ: $llm_out"
  else
    local quantize_bin=""
    if command -v llama-quantize >/dev/null 2>&1; then
      quantize_bin="$(command -v llama-quantize)"
    elif [[ -x "$REPO_ROOT/third_party/llama.cpp/build/bin/llama-quantize" ]]; then
      quantize_bin="$REPO_ROOT/third_party/llama.cpp/build/bin/llama-quantize"
    else
      echo "警告: llama-quantize が見つからないため TinySwallow-1.5B の変換をスキップします。" >&2
      echo "  Homebrew (`brew install llama.cpp`) または third_party/llama.cpp をビルドしてから再実行してください。" >&2
      return 0
    fi
    echo "==> TinySwallow-1.5B を取得・Q5_K_M 量子化中..."
    bash "$REPO_ROOT/training/llm/make.sh" "$quantize_bin"
    cp "$REPO_ROOT/target/kotori/tinyswallow-1.5b-q5_k_m.gguf" "$llm_out.part"
    mv "$llm_out.part" "$llm_out"
    echo "==> 配置完了: $llm_out"
  fi
}

setup_dict

if [[ "$DICT_ONLY" == "1" ]]; then
  echo "==> --dict-only のため辞書のみで終了します。"
  exit 0
fi

if [[ -n "$MODELS_DIR" ]]; then
  if [[ ! -d "$MODELS_DIR" ]]; then
    echo "エラー: --models-dir がディレクトリではありません: $MODELS_DIR" >&2
    exit 2
  fi
  copy_from_models_dir
else
  setup_models_from_upstream
fi

echo ""
echo "==> 完了: $DEST"
echo "    辞書:   $DEST/system.dict"
echo "    モデル: $MODELS_DEST/"
ls -lh "$DEST/system.dict" "$MODELS_DEST" 2>/dev/null || true
echo ""
echo "Asteria を再起動するには: killall Asteria"
