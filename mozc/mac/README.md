# Mozc for macOS 統合リファレンス

このディレクトリは、[ADR 0093](../../docs/adr/0093-mozc-shell-rust-engine.md) と同じ構成(Mozc の殻 + Rust の選び直しエンジン)を macOS で実現するための参照資料と差分パッチです。

現在の macOS 向けフロントエンドは、ビルドの軽さと保守性を優先してネイティブ Swift `InputMethodKit` 版(`frontends/macos/`)を先行させています([ADR 0131](../../docs/adr/0131-macos-port.md))。将来的に Mozc の macOS 版へ完全移行・併用する際は、ここに置いた手順と差分を起点にします。

## 構成の対応(Windows → macOS)

| 層 | Windows (現行製品) | macOS (Mozc 統合経路) |
| --- | --- | --- |
| OS 入力統合 | Mozc TSF TIP (`src/win32/tip/`) | Mozc InputMethodKit (`src/mac/`) |
| 変換サーバー | `mozc_server.exe` (`src/engine/`, `src/converter/`, `src/rewriter/`, `src/session/`) | `MozcConverter` (`src/mac/` + 同じクロスプラットフォーム層) |
| Rust 選び直しエンジン | `asteria_engine.dll` (`LoadLibraryExW`) | `libasteria_engine.dylib` (`dlopen` / `dlsym`) |
| 推論バックエンド | CUDA / Vulkan / CPU | Metal (Apple Silicon) / CPU |

`mozc/patches/0002-kotori-lm-rerank.patch` の `src/rewriter/`・`src/engine/`・`src/converter/`・`src/session/` は 4 万行規模の大部分が OS 非依存の C++ であり、macOS でもそのまま再利用できます。OS 依存の動的ロード箇所だけを POSIX の `dlopen` / `dlsym` に対応させます。

## `asteria_engine_client_posix.patch` の使い方

`asteria_engine_client_posix.patch` は、`src/rewriter/asteria_engine_client.cc` に `#else` (POSIX `dlopen`/`dlsym`) 経路を追加するための参照 unified diff です。

> 注意: `mozc/patches/0001..0003` は `mozc/tools/make_patches.sh` で生成するため、手で直接編集しないでください。

macOS 上に Mozc 作業ツリーを用意できた際の手順:

1. 固定コミットの `google/mozc` を取得し、既存の `mozc/patches/0001..0003` を順に適用する。
2. `asteria_engine_client_posix.patch` を適用する:
   ```bash
   git apply /path/to/repo/mozc/mac/asteria_engine_client_posix.patch
   ```
3. `cargo build --release -p asteria-engine-ffi` で `target/release/libasteria_engine_ffi.dylib` を作成し、`libasteria_engine.dylib` として `MozcConverter` と同じディレクトリ(アプリバンドルの `Contents/MacOS/` または `ASTERIA_ENGINE_DLL` の指定先)に配置する。
4. `ASTERIA_ENGINE_DICT` と `ASTERIA_ENGINE_RUNTIME_DIR` は必要に応じて環境変数で指定する(未指定時は実行ファイルと同じディレクトリの `asteria_system.dict` と引数の `runtime_dir` を使用)。
5. macOS の Bazel ターゲットでビルド・単体テストが通ったことを確認した後、`mozc/tools/make_patches.sh` で `0002-kotori-lm-rerank.patch` を再生成してコミットする。

## 補足

- Metal リンクの確認: `otool -L libasteria_engine.dylib | grep Metal`
- CPU フォールバックの確認: `KOTORI_LM_DEVICE=cpu`(Mozc 側) / `ASTERIA_LM_DEVICE=cpu`(`asteria-server` 側)
- 既存の `AsteriaEngineClient::Get` は `#ifdef _WIN32` ガードの中だけ実装されていたため、このパッチを当てるだけで Windows 側の挙動を変えずに macOS / Linux での動的ロードを有効にできます。
