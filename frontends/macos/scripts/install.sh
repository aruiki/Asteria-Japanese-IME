#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
MACOS_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
APP_BUNDLE="$MACOS_DIR/build/Asteria.app"

INSTALL_DIR="${INSTALL_DIR:-$HOME/Library/Input Methods}"
if [[ "${1:-}" == "--system" ]]; then
  INSTALL_DIR="/Library/Input Methods"
fi

if [[ ! -d "$APP_BUNDLE" ]]; then
  echo "エラー: $APP_BUNDLE が見つかりません。先に scripts/build_app.sh を実行してください。" >&2
  exit 1
fi

echo "==> ${INSTALL_DIR} へインストール中..."
mkdir -p "$INSTALL_DIR"
rm -rf "$INSTALL_DIR/Asteria.app"
cp -R "$APP_BUNDLE" "$INSTALL_DIR/Asteria.app"

LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
if [[ -x "$LSREGISTER" ]]; then
  echo "==> LaunchServices の登録を更新中..."
  "$LSREGISTER" -u "$APP_BUNDLE" >/dev/null 2>&1 || true
  "$LSREGISTER" -f "$INSTALL_DIR/Asteria.app" >/dev/null 2>&1 || true
fi

echo "==> 既存の Asteria プロセスを再起動中..."
pkill -x "Asteria" >/dev/null 2>&1 || true

cat <<'EOF'

インストールが完了しました。

次の手順で有効化してください:
1. 「システム設定」→「キーボード」→「テキスト入力」の「編集…」を開く
2. 左下の「＋」ボタンを押す
3. 「日本語」→「Asteria」を選んで「追加」を押す
4. 必要に応じて一度ログアウト・再ログインする
EOF
