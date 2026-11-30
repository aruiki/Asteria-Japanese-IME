# 精度の伸びはどこから来たか(Mozc 版と Rust 版、AI あり・なし、2026-11-30)

利用者の問い: Rust のエンジンにしてから精度 100% になったのは、文字の解釈を自前の経路にしたからか、変換エンジンによるのか。
docs/adr/0093 の根拠。

## 条件

- PC: RTX 3060(ほかに GPU を使うアプリなし。開始時の使用率 5%)。GPU の評価は 1 つずつ順に流した。
- モデル: どちらも `C:\Program Files\Asteria` の `genmai-310M-q8_0.gguf`・`tinyswallow-1.5b-q5_k_m.gguf`(Standard)。
- Mozc 版: `D:\dev\bins\v521`(v5.2.1)の `converter_main`。v5.4.0 の `mozc/tools/ab_suite.py`(文脈あり、`KOTORI_LM_PRELOAD=0`)。
  AI なしは `MODELS` を空のフォルダにした(モデルがなければ AI は何もしない)。
- Rust 版: main(94b7bee 時点)で作った `target/release/asteria-ime-eval.exe run`、辞書は導入済みの `data/system.dict`。
  AI ありは `--bundle "C:/Program Files/Asteria" --tier standard`(K=16)、AI なしは `--bundle` を付けない。
- セット: v5.4.0 の `kotori-*.json` と main の `asteria-*.json` は、入力と正解が全問同じことを確かめた。
- 評価の入力はかなで渡す。**ローマ字の解釈(Composer)はどちらも通らない**。

## 結果(Acc@1、1 番目の候補)

| セット | Mozc・AI なし | Rust・AI なし | Mozc＋AI(v5.2.1) | Rust＋AI(main) |
| --- | ---: | ---: | ---: | ---: |
| homophone(40) | 29(72.5%) | 25(62.5%) | 39(97.5%) | 40(100%) |
| daily(81) | 69(85.2%) | 65(80.2%) | 79(97.5%) | 81(100%) |
| idioms(25) | 22(88.0%) | 21(84.0%) | 25(100%) | 25(100%) |
| heldout(300、調整に使わない) | 249(83.0%) | 248(82.7%) | 288(96.0%) | 296(98.7%) |
| ajimee(200) | 105(52.5%) | 109(54.5%) | 187(93.5%) | 191(95.5%) |

Rust・AI なしの Acc@10: homophone 100%、daily 100%、idioms 96.0%、heldout 96.0%、ajimee 85.0%。
Rust＋AI の Acc@10: 100%・100%・100%・100%・98.5%。

## 同梱の文脈の手がかりの影響

`crates/asteria-learn/data/context_defaults.tsv`(1,094 組、v5.5.0 で追加)を外して測った(`ASTERIA_EVAL_NO_CONTEXT_DEFAULTS=1`)。

| セット | 手がかりあり | 手がかりなし |
| --- | ---: | ---: |
| homophone | 100% | 100% |
| daily | 100% | 98.8% |

## 読み取れること

1. 辞書とラティスだけ(AI なし)では、Rust は Mozc と同じくらいか少し下。エンジンを替えたことは伸びの理由ではない。
2. 伸びは AI で文を選び直す層(Rust の `asteria-lattice` の文の候補 K=16 ＋ `asteria-lm` の `MultiModelScorer` ＋
   重みの合わせ方)にある。heldout で 96.0% → 98.7%、AJIMEE で 93.5% → 95.5%。
3. 「100%」は 25〜81 問の小さいセットで、Mozc 版との差は 1〜2 問。
4. 同梱の手がかりは、ほとんど効いていない。評価の答えを覚えさせた形でもない。

## 限り

- Mozc 版は v5.2.1 で比べた(v5.3〜5.4 の打ち間違いの補正・生成の変更は入っていない)。
- 変換器の経路だけを測った。製品の経路(先回りの変換・Space の時間)は測っていない。
- Rust 版の数値は `asteria-ime-eval` の経路で、`asteria-server` の経路で同じになることは確かめていない。
