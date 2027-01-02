#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
MACOS_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$MACOS_DIR/../.." && pwd)"

APP_NAME="Asteria"
CODESIGN_IDENTITY="${CODESIGN_IDENTITY:--}"
CREATE_DMG="${CREATE_DMG:-0}"
OUT_DIR=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dmg)
      CREATE_DMG=1
      shift
      if [[ $# -gt 0 && "$1" != -* ]]; then
        OUT_DIR="$1"
        shift
      fi
      ;;
    --help|-h)
      echo "Usage: $0 [--dmg [output_dir]]"
      exit 0
      ;;
    *)
      echo "エラー: 不明な引数: $1" >&2
      exit 1
      ;;
  esac
done

OUT_DIR="${OUT_DIR:-$MACOS_DIR/build}"
mkdir -p "$OUT_DIR"
APP_BUNDLE="$OUT_DIR/${APP_NAME}.app"

echo "==> Swift アプリをリリースビルド中..."
cd "$MACOS_DIR"
swift build -c release

BIN_PATH="$(swift build -c release --show-bin-path)/${APP_NAME}"
if [[ ! -f "$BIN_PATH" ]]; then
  echo "エラー: ビルド成果物が見つかりません: $BIN_PATH" >&2
  exit 1
fi

echo "==> ${APP_BUNDLE} を組み立て中..."
rm -rf "$APP_BUNDLE"
mkdir -p \
  "$APP_BUNDLE/Contents/MacOS" \
  "$APP_BUNDLE/Contents/Resources" \
  "$APP_BUNDLE/Contents/Frameworks"

cp "$BIN_PATH" "$APP_BUNDLE/Contents/MacOS/${APP_NAME}"
chmod +x "$APP_BUNDLE/Contents/MacOS/${APP_NAME}"
cp "$MACOS_DIR/Resources/Info.plist" "$APP_BUNDLE/Contents/Info.plist"
for lproj in "$MACOS_DIR/Resources/"*.lproj; do
  if [[ -d "$lproj" ]]; then
    cp -R "$lproj" "$APP_BUNDLE/Contents/Resources/"
  fi
done

# Rust 成果物 (スタンドアロン単一プロセス構成: libasteria_engine_ffi.dylib と任意の asteria-dictc)
RUST_RELEASE_DIR="${RUST_RELEASE_DIR:-$REPO_ROOT/target/release}"
if [[ -f "$RUST_RELEASE_DIR/libasteria_engine_ffi.dylib" ]]; then
  echo "==> libasteria_engine_ffi.dylib を同梱"
  cp "$RUST_RELEASE_DIR/libasteria_engine_ffi.dylib" "$APP_BUNDLE/Contents/Frameworks/"
fi
if [[ -f "$RUST_RELEASE_DIR/asteria-dictc" ]]; then
  echo "==> asteria-dictc を同梱"
  cp "$RUST_RELEASE_DIR/asteria-dictc" "$APP_BUNDLE/Contents/MacOS/"
  chmod +x "$APP_BUNDLE/Contents/MacOS/asteria-dictc"
fi

# ライセンス通知ファイル
for notice in "$REPO_ROOT"/NOTICE*; do
  if [[ -f "$notice" ]]; then
    cp "$notice" "$APP_BUNDLE/Contents/Resources/"
  fi
done

echo "==> 署名中 (identity=${CODESIGN_IDENTITY})..."
codesign --force --deep --sign "$CODESIGN_IDENTITY" \
  --entitlements "$MACOS_DIR/Resources/Asteria.entitlements" \
  "$APP_BUNDLE"

if [[ "$CREATE_DMG" == "1" ]]; then
  DMG_PATH="$OUT_DIR/${APP_NAME}.dmg"
  STAGE="$(mktemp -d)"
  trap 'rm -rf "$STAGE"' EXIT
  cp -R "$APP_BUNDLE" "$STAGE/${APP_NAME}.app"
  ln -s "/Library/Input Methods" "$STAGE/Input Methods"
  echo "==> DMG を作成中: $DMG_PATH"
  rm -f "$DMG_PATH"
  hdiutil create -volname "Asteria Japanese IME" -srcfolder "$STAGE" -ov -format UDZO "$DMG_PATH"
fi

echo "==> 完了: $APP_BUNDLE"
