# macOS 版 Asteria 日本語入力

Apple Silicon (arm64) の macOS 向けに、ネイティブ Swift `InputMethodKit` フロントエンド(`frontends/macos/`)から Metal 対応の Rust AI エンジン(`libasteria_engine_ffi.dylib`)を直接呼び出す **単独プロセス構成** です。設計判断は [ADR 0131](adr/0131-macos-port.md) を参照してください。

## 構成

- `Asteria.app`(`IMKServer` の単一常駐プロセス)が C ABI 経由で `Contents/Frameworks/libasteria_engine_ffi.dylib` を直接ロード・呼び出しします。
- 別プロセスの変換サーバー(`asteria-server`)やプロセス間通信(IPC)は使わず、辞書・モデルも同じプロセス内で読み込みます。

## 動作要件

- **Mac**: Apple Silicon (M1 以降 / arm64)
- **OS**: macOS 13 (Ventura) 以降
- **ローカルビルドする場合**: Xcode Command Line Tools (`swift`, `clang`)、Rust stable ツールチェーン、CMake

## 入手方法

### GitHub Actions からダウンロード

1. GitHub の Actions タブで **macOS (Apple Silicon)** ワークフローの成功した実行を開く。
2. Artifacts から `Asteria-macOS-arm64.dmg` をダウンロードする(保持期間 14 日)。

### ローカルでビルド

```bash
git submodule update --init --recursive
cargo build --release --locked -p asteria-engine-ffi -p asteria-dictc
otool -L target/release/libasteria_engine_ffi.dylib | grep Metal
cd frontends/macos
swift test
./scripts/build_app.sh
```

`Asteria.app` が組み立てられ、アドホック署名されます。

## インストール

1. `Asteria.app` を `~/Library/Input Methods/` へコピーする(`.dmg` の `Input Methods` ショートカットへドラッグ、または `frontends/macos/scripts/install.sh` を実行)。
2. 辞書 (`system.dict`) と AI モデル (GGUF) を用意して `~/Library/Application Support/Asteria/` に配置する:
   ```bash
   # 辞書 + モデルを一括取得・変換して配置
   ./frontends/macos/scripts/setup_models.sh

   # まず辞書だけで動作確認したい場合
   ./frontends/macos/scripts/setup_models.sh --dict-only

   # 既に変換済み GGUF を持っている場合 (Windows 版などからコピー)
   ./frontends/macos/scripts/setup_models.sh --models-dir /path/to/models
   ```
   実行時にネットワークから自動ダウンロードしません。Windows 版と同じ GGUF モデル(genmai / TinySwallow / zenz)と辞書ファイルを利用できます。
   `subdiox/genmai-310M` の固定リビジョンが 404 の場合は、公開済みビルドの `genmai-310M-q8_0.gguf` を `--models-dir` で指定してください(`docs/HANDOFF.md`)。
3. **システム設定** → **キーボード** → **入力ソース** → **編集…** → **+** → **日本語** → **Asteria** を追加する。
4. 初回反映されない場合は、一度ログアウト・ログインするか、アクティビティモニタから `Asteria` を終了して入力ソースを切り替え直す。

## CPU フォールバック

GPU (Metal) を使わずに動作確認や切り分けをする場合は、環境変数 `ASTERIA_LM_DEVICE=cpu` を設定してから `Asteria` を再起動します。

```bash
launchctl setenv ASTERIA_LM_DEVICE cpu
killall Asteria
```

元に戻す場合は `launchctl unsetenv ASTERIA_LM_DEVICE` を実行し、同様に `Asteria` を再起動してください。

## トラブルシューティング

- **「開発元が未確認のため開けません」と出る**: 当面の CI ビルドはアドホック署名です。確認のうえ **システム設定** → **プライバシーとセキュリティ** から許可するか、`xattr -dr com.apple.quarantine ~/Library/Input\ Methods/Asteria.app` を実行してください。
- **変換候補が出ない**:
  - `~/Library/Application Support/Asteria/models/` にモデルファイルがあるか確認する。
  - `~/Library/Application Support/Asteria/system.dict`(またはアプリ同梱リソース)が配置されているか確認する。
- **Metal リンクを確認したい**:
  ```bash
  otool -L ~/Library/Input\ Methods/Asteria.app/Contents/Frameworks/libasteria_engine_ffi.dylib
  ```

## 今後のロードマップ

- Mozc for macOS との完全な機能一致(`mozc/mac/` の POSIX 差分を `make_patches.sh` へ取り込み)
- Developer ID 署名と Apple 公証(notarization)
- JIS かな直接入力の対応
- 学習辞書・ユーザー辞書の移行と統合テストの拡充
