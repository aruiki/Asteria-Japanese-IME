# GPU 向けの新しい変換モデルの下調べ(2026-12-18)

利用者の方針(2026-12-17「最新のオープンソースの変換モデルはどんどん取り込む」)で、GPU のある PC の変換の中心
(genmai-310M)を置き換えたり補ったりできるモデルを探した。この PC(RTX 3060)。

## 見つけたもの(2026-11〜12 に公開)

| モデル | 取得元(版) | SHA-256 | 大きさ | ライセンス | 結論 |
| --- | --- | --- | --- | --- | --- |
| nagamochi-v1-stage2(RWKV-7) | Miwa-Keita/nagamochi-v1-stage2-gguf@f8c94fb3、`model-Q5_K_M.gguf` | bac5d6a0… | 99.7M、79 MB | 重み Apache-2.0、字の表 CC BY-SA 4.0 | 単体では genmai に届かない(下) |
| zenz-v3.2-small | Miwa-Keita/zenz-v3.2-small-gguf@ef3e66e3、`ggml-model-Q5_K_M.gguf` | 29c223d4… | 95M | CC BY-SA 4.0 | 公式の llama.cpp(b11259)で読めない(字の分け方 `gpt2-small-japanese-char` が未対応)。11/03 と同じ |
| zenz-v3.5-xsmall | Miwa-Keita/zenz-v3.5-xsmall-gguf@3f1dd14a、`ggml-model-Q8_0.gguf` | 47267b11… | 31M | — | 公式の llama.cpp で読めない(独自の形 `zenz-hc4`)。小さく、GPU 向けの中心にはならない |
| VimeML ja v6(20M・200M) | Voltline/vimeml-ja-v6 | — | — | GPL-3.0 | 独自の PyTorch・Core ML の形で llama.cpp で動かない。GPL のため同梱しにくい。試していない |

## nagamochi と genmai の単体の比較(開発用 1127 問、1 番目だけ)

公式の llama.cpp(b11259、CUDA)の `llama-server` で、文脈つきのプロンプト(`\uEE02文脈\uEE00読み\uEE01`)を貪欲に
生成した。全角・半角は揃えて比べた。製品の経路(辞書・選び直し・LLM の採点)は通していない。

| セット | genmai-310M | nagamochi-v1 |
| --- | ---: | ---: |
| choice-dev(300) | **225** | 204 |
| passage-dev(240) | **208** | 197 |
| short-dev(120) | **119** | 117 |
| romaji-clean-dev(241) | **238** | 230 |
| daily(81) | **80** | 78 |
| homophone(40) | **39** | 35 |
| nuance(20) | **16** | 14 |
| idioms(25) | **25** | 22 |
| notation(60) | **58** | 56 |
| 計 | **1008** | 953 |

- nagamochi だけが当てた問は 28、genmai だけが当てた問は 83。nagamochi だけの例: ニッポン郵政公社 → 日本郵政公社、
  朝は洗浄 → 戦場、火事の日 → 家事の日。
- 製品の GPU の経路は 1031(v5.11.0 と同じ)。
- nagamochi の売りは過去の確定と訂正を手がかりにすること(開発記事、2026-12-06)で、このセットでは測れない。
  記事にも精度の数字はない。

## 製品の経路に入れるには

- 置き場の genmai を nagamochi に差し替えて `ab_suite.py` を流すと、文脈の選択が 238 → 128 に落ちた
  (「派が痛いので」「この薬ハイに優しい」)。エンジンの採点(`crates/asteria-lm/src/score.rs`)は、候補を木の形に
  まとめて KV キャッシュを途中で切り詰める作りで、RWKV のように前から状態を持ち越すモデルでは点が正しく出ない。
- `KOTORI_ZENZ_MODEL` だけを替えても、GPU ではエンジンが置き場の genmai を名指しで読むので結果は変わらない
  (1 問も変わらなかった)。

## 結論

- 今は取り込まない。単体で genmai より 55 問少なく、入れるには採点と生成を RWKV 用に作り直す必要がある。
- 次に見る: nagamochi の履歴の使い方(訂正を覚えて次の変換に効かせる)が Asteria の学習より強いか。zenz-v3.x の
  大きいもの(small より上)が出たら、llama.cpp の字の分け方の対応とあわせて試す。

結果のファイル: `D:\Asteria\builds\gpu-models\`(`greedy\genmai.json`・`naga.json`、`dev1`・`dev2`)。
