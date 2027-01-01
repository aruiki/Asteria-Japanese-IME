# Rust のエンジンを Mac の GPU(Metal)で動かした結果(2027-01-01)

[ADR 0128](../adr/0128-macos.md) の段階 1。Mozc を通さず、エンジンだけを `asteria-ime-eval` で測った。

## 条件

- Mac: Apple M6、メモリ 32 GB、macOS(Darwin 27.2.0)。ほかに GPU を使う処理は動かしていない。1 本ずつ流した。
- モデル: `genmai-310M-q8_0.gguf`・`tinyswallow-1.5b-q5_k_m.gguf`(`mozc/tools/mac/build_models.sh`)。Standard、K=16。
- llama.cpp: b11259、Metal(`mozc/tools/mac/build_llama.sh`)。
- 辞書: `data/dict-src/fetch.sh` + `asteria-dictc`(1,284,925 語)。製品に入れる短文の語彙と固有名詞は入れていない。

## 精度(1 番目の候補)

| セット | Mac(Metal) | Windows(RTX 3060、[2026-11-30](engine-vs-ai-20261130.md)) |
| --- | ---: | ---: |
| ajimee(200) | 193(96.5%) | 191(95.5%) |
| homophone(40) | 40(100%) | 40(100%) |
| daily(81) | 81(100%) | 81(100%) |
| idioms(25) | 25(100%) | 25(100%) |

Windows の数字は 1 か月前の版なので、Mac の方が良いという意味ではない。同じ版どうしの比較はしていない。最終評価用の heldout は流していない。

## 速さ

`bench-lm`(108 問 × 5 回、候補は平均 16 件)。

| 中央値 | 95% | 99% | 最大 |
| ---: | ---: | ---: | ---: |
| 74.5 ms | 106.5 ms | 119.2 ms | 121.8 ms |

## GPU の部品がないとき

dylib のないフォルダを渡すと、CPU だけの計算に切り替わって動く(Low、idioms 25 問で 22 問)。

## 終了時に落ちる件

モデルを載せたままプロセスが終わると、ggml の Metal の片付けが `GGML_ASSERT([rsets->data count] == 0)` で `abort` していた(`converter_main` の異常終了の記録で確認)。変換サーバーはモデルを終了まで持つので、終わるたびに起きる。`mozc/tools/mac/llama_metal_exit.patch` で、終了時に機器を片付けないようにした。直した後は終了コード 0 で、異常終了の記録は増えない。

## テスト

- 変更の前: macOS では `cargo test -p asteria-lm` のリンクが失敗していた(Accelerate と Metal をつないでいない)。
- 変更の後: `just ci` と同じ 3 つ(`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`)が通る。
- Windows: 関数を引く所を 1 つの関数にまとめた。手元では確かめられないので、CI の Windows の job で確かめる。
