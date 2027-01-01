# Asteria 日本語入力 (macOS InputMethodKit フロントエンド)

macOS 13 (Ventura) 以降向けのネイティブ InputMethodKit フロントエンドです。
外部の変換サーバープロセスや IPC を持たず、`Asteria.app` の単一プロセス内で
`libasteria_engine_ffi.dylib` を直接呼び出して動作します。

## 構成

- `Package.swift`: Swift Package 定義 (Swift 5.9+, `.macOS(.v13)`)
- `Sources/AsteriaCore/`: AppKit / InputMethodKit 非依存の純粋 Swift ライブラリ
  - `EngineTypes.swift`: 共通型定義 (`Candidate`, `CandidateSource`, `InputMode`, `EnginePaths`, `AsteriaConstants`)
  - `RomajiConverter.swift`: インプロセス入力向けのローマ字 → ひらがな変換器
  - `InputStateMachine.swift`: ADR 0067 に基づく AI ファースト入力状態機械 (待機・0.4 秒キュー・3.0 秒タイムアウトフォールバック・世代失効)
  - `SettingsModel.swift`: ADR 0116 準拠の 5 ページ設定モデル (`ホーム` / `入力` / `変換` / `辞書` / `一般`)
- `Sources/AsteriaApp/`: macOS アプリ本体 (`#if os(macOS)`)
  - `main.swift`: `IMKServer` 起動と `EngineBridge.shared` のバックグラウンドウォームアップ
  - `AsteriaInputController.swift`: `IMKInputController` 実装 (`RomajiConverter` + `InputStateMachine` + `EngineBridge`)
  - `CandidatePanelController.swift`: AppKit 浮動候補パネル (`NSPanel` / `NSTableView`)
  - `SettingsView.swift`: SwiftUI 5 ページ設定画面 (ADR 0116)
  - `EngineBridge.swift`: `libasteria_engine_ffi.dylib` のスレッドセーフな `dlopen` / `dlsym` ラッパー (ABI version 1)
- `Tests/AsteriaCoreTests/`: `AsteriaCore` 単体テスト
- `Resources/`: `Info.plist`, `Asteria.entitlements`
- `scripts/`: `build_app.sh`, `install.sh`

## エンジンリソース配置

`EnginePaths` は次の順で辞書とモデルを探します:

1. `~/Library/Application Support/Asteria/system.dict` および `models/`
2. `Asteria.app/Contents/Resources/system.dict` および `models/`

学習履歴は `~/Library/Application Support/Asteria/context_history.bin` に保存されます。

## ビルド

```bash
cd frontends/macos
swift test
./scripts/build_app.sh
```

DMG も作成する場合:

```bash
./scripts/build_app.sh --dmg
# または出力先を指定:
./scripts/build_app.sh --dmg dist/macos
```

`build_app.sh` は `libasteria_engine_ffi.dylib` (存在すれば `Contents/Frameworks/` へ) と任意の `asteria-dictc` を同梱します。

Developer ID で署名する場合:

```bash
CODESIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" ./scripts/build_app.sh
```

## インストール

```bash
./scripts/install.sh          # ~/Library/Input Methods/ へ導入
./scripts/install.sh --system # /Library/Input Methods/ へ導入
```

導入後の有効化手順:
1. 「システム設定」→「キーボード」→「テキスト入力」→「編集…」
2. 左下の「＋」→「日本語」→「Asteria」→「追加」
3. 一覧に出ない場合は一度ログアウト・再ログインしてください。

## トラブルシューティング

- **候補が「思考中...」のまま 3 秒後に読みが確定する**: `Asteria.app/Contents/Frameworks/libasteria_engine_ffi.dylib` や `system.dict` / `models/` が見つからないか、AI エンジンの初期化に失敗しています。ADR 0067 に従い、打鍵を失わないよう 3 秒で AI なしの確定にフォールバックします。
- **入力ソースに追加できない**: `plutil -lint build/Asteria.app/Contents/Info.plist` で `Info.plist` を確認し、`codesign --verify --deep --strict build/Asteria.app` で署名状態を確認してください。
