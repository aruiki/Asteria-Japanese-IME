# 0131. macOS 移植: Metal 版 Rust エンジンとネイティブ InputMethodKit フロントエンド

- 状態: 提案(実装中、2027-01-01)
- 関係: [ADR 0067](0067-ai-first-candidate-publication.md)(AI の初回結果を待つ)、
  [ADR 0093](0093-mozc-shell-rust-engine.md)(Mozc の殻 + Rust エンジン)、
  [ADR 0116](0116-settings-with-evidence.md)(根拠のある設定画面)

## 背景

現在の製品(`Asteria64.msi`、v5.22.0)は Windows 向けで、Mozc を殻として `asteria_engine.dll` を呼び出す構成になっている(ADR 0093)。一方で、精度と文の選び直しの中核である `asteria-lm`・`asteria-engine`・`asteria-engine-ffi` はクロスプラットフォームの Rust クレートであり、Apple Silicon (arm64) では llama.cpp の Metal バックエンドを利用できる。

macOS へ展開する際、Mozc の macOS 版ビルド環境を最初から CI に持ち込むと構築コストと維持負荷が高い。一方、凍結済みの `asteria-server`(protobuf IPC)を持ち込む理由もない。Windows 版で培った AI 変換パイプラインと設定・待機の設計方針を macOS でもそのまま共有し、今後の精度改善に追随しやすい構成を選ぶ。

## 決めたこと

1. **単独プロセス構成(凍結済み `asteria-server`・protobuf IPC 不使用)**:
   - macOS 版は `asteria-server`(凍結済み・protobuf IPC)を介さない **単独プロセス構成** とし、`Asteria.app` が `libasteria_engine_ffi.dylib` を直接ロード・呼び出しする。
   - **理由**:
     - 本体の今後の精度改善は `asteria-engine` / `asteria-engine-ffi` に入るため、IPC 層を挟まず直接呼ぶ方が追随しやすい。
     - macOS の `IMKServer` は単一の常駐プロセスで動くため、Windows のように各アプリのプロセスへ IME の DLL が読み込まれる制約(DLL 注入問題)がない。
2. **共通の Rust エンジン層(Metal 対応)**:
   - `libasteria_engine_ffi.dylib` と `asteria-dictc` を macOS arm64 (`macos-15` ランナー)向けにビルドし、Metal による GPU 推論を既定にする(`ASTERIA_LM_DEVICE=cpu` で CPU フォールバック可能)。
   - C ABI (`crates/asteria-engine-ffi/include/asteria_engine.h`)は Windows と共通にする。
3. **ネイティブ Swift `InputMethodKit` フロントエンド(`frontends/macos/`)**:
   - `AsteriaCore`(AppKit 非依存の状態機械・ローマ字変換・エンジン型・設定モデル)と `AsteriaApp`(`IMKInputController`・候補パネル・SwiftUI 設定画面・`dlopen` ブリッジ)に分離し、単体テストを回しやすくする。
   - `Asteria.app` の中に `libasteria_engine_ffi.dylib`、`asteria-dictc`、およびライセンス通知ファイルを同梱する(`asteria-server` は同梱しない)。
4. **Mozc-for-macOS 統合経路の維持(`mozc/mac/`)**:
   - ADR 0093 と同じ Mozc + `libasteria_engine.dylib` 構成へ将来移行できるよう、`mozc/mac/README.md` と `mozc/mac/asteria_engine_client_posix.patch`(POSIX `dlopen`/`dlsym` の参照差分)を残す。
   - `mozc/patches/0001..0003` は手で編集せず、`make_patches.sh` で生成する方針を守る。
5. **CI とキャッシュ上限の配慮(`.github/workflows/macos.yml`)**:
   - `macos-15` 上でクロスプラットフォームの Rust エンジンテスト、`libasteria_engine_ffi.dylib` の Metal リンク検査(`otool -L`)、`swift test`、`Asteria-macOS-arm64.dmg` の組み立てとアップロードを行う。
   - GitHub Actions のキャッシュ上限(10 GB)を圧迫しないよう、`Swatinem/rust-cache@v2` の保存は `main` のみに限定する。

## ADR 0067 / 0116 との整合

- **ADR 0067(AI の初回結果を待つ)**: `InputStateMachine` は推論中も読みの表示・編集を継続し、候補一覧と Space 変換は AI の初回結果を待つ。待機中の Space/Up/Down のキュー(0.4 秒)、世代・文脈による失効、3.0 秒タイムアウト時の確定フォールバック(`commitWithoutAI`)を実装する。
- **ADR 0116(根拠のある設定画面)**: SwiftUI の設定画面は `ホーム`・`入力`・`変換`・`辞書`・`一般` の 5 ページ構成とし、重複ヘッダー帯を置かず、主操作ボタンを 1 画面 1 つに絞り、スイッチに「オン/オフ」の文字を付けず、アプリ名・アイコン・版は `一般` の最下部に置く。虹色アクセントは選択中のサイドバー項目・思考時間スライダー・オンのスイッチ・応援リンクだけに限定する。

## ライセンスとオフライン原則

- アプリ・エンジン本体は `AGPL-3.0-only`、同梱する辞書・モデルは CC BY-SA 4.0 等の既存ライセンス条件に従い、`NOTICE-*` をアプリバンドルに含める。
- 実行時にネットワークへ出ない(モデルと推論ランタイムはローカルに配置し、`Asteria.app`・IMK フロントエンド・エンジンは通信しない)。

## 影響

- Windows 版(`mozc-windows.yml`)や既存パッチを変更せずに macOS 対応を進められる。
- 署名(Developer ID)・公証(notarization)は未導入のため、当面はアドホック署名(`codesign --force --deep --sign -`)と `.dmg` 配布で検証する。
- JIS かな直接入力や Mozc macOS 版との完全な挙動一致は今後の課題として `docs/MACOS.md` に記録する。
